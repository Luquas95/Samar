//! Barvy zvýraznění Markdownu, režimy editoru a přenos vzhledu do sazby (atributy řádků cosmic-textu).
//!
//! Ve zdrojovém režimu se řádky jen barví. V Live Preview se navíc mimo řádky s kurzorem skryjí
//! značky (`**`, `#`, hranaté závorky…): jejich úsek dostane zanedbatelnou velikost písma a
//! průhlednou barvu, takže zabírá nulovou šířku, a nadpisy dostanou větší písmo.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use iced::advanced::graphics::text::cosmic_text::{
    Attrs, AttrsList, Buffer, Color as TextColor, Metrics, Style as FontStyle, Weight,
};
use iced::{Color, Size};
use samar_core::EditorMode;
use samar_md::{
    Class, Fill, Fold, FootnoteKind, Highlighter, LineBlock, LineMarks, Segment, TaskBox, Token,
};

use super::embeds::{self, EmbedKey, EmbedLine, EmbedStore};
use super::images::{self, ImageLoader, LoadedImage};
use super::state::{FamilySpec, LINE_HEIGHT_FACTOR, Tone};

/// Velikost písma skrytých značek: dost malá, aby značka nezabírala místo.
const HIDDEN_SIZE: f32 = 0.01;

/// Barva každého druhu kódu ve zvýrazněném bloku.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenColors {
    pub keyword: Color,
    pub function: Color,
    pub type_: Color,
    pub constant: Color,
    pub number: Color,
    pub string: Color,
    pub comment: Color,
    pub operator: Color,
    pub property: Color,
    pub variable: Color,
}

impl TokenColors {
    fn color(&self, token: Token) -> Color {
        match token {
            Token::Keyword => self.keyword,
            Token::Function => self.function,
            Token::Type => self.type_,
            Token::Constant => self.constant,
            Token::Number => self.number,
            Token::String => self.string,
            Token::Comment => self.comment,
            Token::Operator => self.operator,
            Token::Property => self.property,
            Token::Variable => self.variable,
        }
    }
}

/// Barva každého druhu textu; obyčejný text má barvu widgetu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxColors {
    pub marker: Color,
    pub heading: Color,
    pub quote: Color,
    pub code: Color,
    pub link: Color,
    pub tag: Color,
    pub highlight: Color,
    pub comment: Color,
    pub strike: Color,
    pub frontmatter: Color,
    pub footnote: Color,
    /// Barvy zvýrazněného kódu v blocích s jazykem.
    pub tokens: TokenColors,
    /// Pozadí editoru; podle něj se volí barva tagů s dostatečným kontrastem a barva textu
    /// na zvýraznění.
    pub background: Color,
    /// Podbarvení `==zvýraznění==` bez vlastní barvy.
    pub default_fill: Color,
    /// Tagy mají každý svou barvu z názvu (jinak všechny barvu `tag`).
    pub colored_tags: bool,
}

impl SyntaxColors {
    fn color(&self, class: Class) -> Option<Color> {
        Some(match class {
            Class::Text => return None,
            Class::Marker => self.marker,
            Class::Heading => self.heading,
            Class::Quote => self.quote,
            Class::Code => self.code,
            Class::Link => self.link,
            Class::Tag => self.tag,
            Class::Highlight => self.highlight,
            Class::Comment => self.comment,
            Class::Strike => self.strike,
            Class::Frontmatter => self.frontmatter,
            Class::Footnote => self.footnote,
            Class::Token(token) => self.tokens.color(token),
        })
    }

    /// Barva podbarvení: vlastní z `<mark>`, jinak výchozí.
    pub fn fill(&self, fill: &Fill) -> Color {
        fill.color.map_or(self.default_fill, |c| {
            Color::from_rgba8(c[0], c[1], c[2], f32::from(c[3]) / 255.0)
        })
    }

    /// Barva písma na podbarvení: černá nebo bílá podle toho, co je proti podbarvení (smíchanému
    /// s pozadím) čitelnější.
    pub fn text_on(&self, fill: Color) -> Color {
        let mix = |top: f32, bottom: f32| top * fill.a + bottom * (1.0 - fill.a);
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let under = samar_theme::Rgba::rgb(
            channel(mix(fill.r, self.background.r)),
            channel(mix(fill.g, self.background.g)),
            channel(mix(fill.b, self.background.b)),
        );
        let black = samar_theme::Rgba::rgb(0, 0, 0);
        let white = samar_theme::Rgba::rgb(255, 255, 255);
        if samar_theme::contrast_ratio(under, black) >= samar_theme::contrast_ratio(under, white) {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    /// Barva tagu `name`: z názvu s kontrastem proti pozadí, nebo společná barva tagů.
    pub fn tag_color(&self, name: &str) -> Color {
        if !self.colored_tags {
            return self.tag;
        }
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let background = samar_theme::Rgba::rgb(
            channel(self.background.r),
            channel(self.background.g),
            channel(self.background.b),
        );
        let color = samar_theme::tag_color(name, background);
        Color::from_rgb8(color.r, color.g, color.b)
    }
}

fn text_color(color: Color) -> TextColor {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    TextColor::rgba(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    )
}

/// Násobek velikosti písma nadpisu dané úrovně (jen v Live Preview).
fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 1.6,
        2 => 1.4,
        3 => 1.2,
        4 => 1.1,
        _ => 1.0,
    }
}

/// Jak se řádek v dané chvíli kreslí.
#[derive(Debug, Clone, Copy)]
struct Look {
    /// Skrýt značky a zvětšit nadpis (Live Preview mimo řádek s kurzorem).
    conceal: bool,
    /// Zvětšit nadpis (Live Preview, i na řádku s kurzorem).
    scale_headings: bool,
    /// Řádek je vykreslený obrázek nebo blok této výšky: celý zdroj se skryje, výška se rezervuje.
    collapsed: Option<f32>,
    /// Řádek bloku kódu se sází neproporcionálním písmem.
    monospace: bool,
    /// Komentáře `%% %%` zmizí (režim čtení).
    hide_comments: bool,
}

/// Co sazba potřebuje vědět o okolí: písmo, velikost, obrázky a rozměry editoru.
#[derive(Debug, Clone)]
pub(super) struct Env {
    pub family: FamilySpec,
    pub size: f32,
    pub images: Option<ImageLoader>,
    pub view: Size,
    /// Obsah embedů poznámek načtený z indexu.
    pub embeds: EmbedStore,
}

/// Panel vykresleného embedu poznámky: titulek a řádky obsahu.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct EmbedView {
    pub title: String,
    pub lines: Vec<EmbedLine>,
    pub tone: Tone,
}

/// Vnitřní okraj panelu embedu nahoře a dole dohromady.
pub(super) const EMBED_PAD: f32 = 8.0;
/// Odsazení obsahu embedu od levého okraje (pruh + mezera).
pub(super) const EMBED_INSET: f32 = 12.0;

impl EmbedView {
    /// Výška, kterou panel zabírá místo skrytého zdrojového řádku.
    pub fn height(&self, size: f32) -> f32 {
        (1 + self.lines.len()) as f32 * size * LINE_HEIGHT_FACTOR + EMBED_PAD
    }
}

/// Atributy řádku se zvýrazněnými úseky (bajtové rozsahy v řádku).
fn attrs_list(
    family: FamilySpec,
    size: f32,
    marks: &LineMarks,
    colors: &SyntaxColors,
    look: Look,
) -> AttrsList {
    let family = if look.monospace {
        FamilySpec::Monospace
    } else {
        family
    };
    if let Some(height) = look.collapsed {
        let hidden = family
            .attrs()
            .color(TextColor::rgba(0, 0, 0, 0))
            .metrics(Metrics::new(HIDDEN_SIZE, height));
        return AttrsList::new(&hidden);
    }
    let scale = match marks.heading {
        Some(level) if look.scale_headings => heading_scale(level),
        _ => 1.0,
    };
    let line_metrics = Metrics::new(size * scale, size * scale * LINE_HEIGHT_FACTOR);
    let with_metrics = |attrs: Attrs<'static>| {
        if scale == 1.0 {
            attrs
        } else {
            attrs.metrics(line_metrics)
        }
    };
    let mut list = AttrsList::new(&with_metrics(family.attrs()));
    for Segment { range, style } in &marks.segments {
        let mut attrs: Attrs<'static> = with_metrics(family.attrs());
        if let Some(color) = colors.color(style.class) {
            attrs = attrs.color(text_color(color));
        }
        if style.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if style.italic {
            attrs = attrs.style(FontStyle::Italic);
        }
        list.add_span(range.clone(), &attrs);
    }
    // Barvy z formátování: podbarvení (písmo se přizpůsobí), vlastní barva textu, barva tagu.
    for fill in &marks.fills {
        let text = colors.text_on(colors.fill(fill));
        list.add_span(
            fill.range.clone(),
            &with_metrics(family.attrs()).color(text_color(text)),
        );
    }
    for tag in &marks.tags {
        let attrs = with_metrics(family.attrs()).color(text_color(colors.tag_color(&tag.name)));
        list.add_span(tag.range.clone(), &attrs);
    }
    for tint in &marks.tints {
        let [r, g, b, a] = tint.color;
        list.add_span(
            tint.range.clone(),
            &with_metrics(family.attrs()).color(TextColor::rgba(r, g, b, a)),
        );
    }
    if look.conceal {
        // Odkaz na poznámku pod čarou se ukáže jako malé číslo.
        for note in marks
            .footnotes
            .iter()
            .filter(|note| note.kind == FootnoteKind::Reference)
        {
            let attrs = family
                .attrs()
                .color(text_color(colors.footnote))
                .metrics(Metrics::new(size * 0.75, line_metrics.line_height));
            list.add_span(note.range.clone(), &attrs);
        }
    }
    if look.hide_comments {
        for segment in marks
            .segments
            .iter()
            .filter(|segment| segment.style.class == Class::Comment)
        {
            let hidden = family
                .attrs()
                .color(TextColor::rgba(0, 0, 0, 0))
                .metrics(Metrics::new(HIDDEN_SIZE, line_metrics.line_height));
            list.add_span(segment.range.clone(), &hidden);
        }
    }
    if look.conceal {
        // Zaškrtávátko úkolu zabírá své místo a kreslí se přes průhledný text `[ ]`.
        if let Some(task) = &marks.task {
            let clear = with_metrics(family.attrs()).color(TextColor::rgba(0, 0, 0, 0));
            list.add_span(task.range.clone(), &clear);
        }
        for range in &marks.hidden {
            let hidden = family
                .attrs()
                .color(TextColor::rgba(0, 0, 0, 0))
                .metrics(Metrics::new(HIDDEN_SIZE, line_metrics.line_height));
            list.add_span(range.clone(), &hidden);
        }
    }
    list
}

/// Vzhled všech řádků: zvýraznění s přírůstkovým přepočtem, rozbor každého řádku a řádky,
/// které ukazují zdroj, protože jsou v nich kurzory.
#[derive(Debug, Default)]
pub(super) struct Styler {
    highlighter: Highlighter,
    marks: Vec<LineMarks>,
    colors: Option<SyntaxColors>,
    mode: EditorMode,
    /// Řádky s kurzory nebo výběrem; v Live Preview ukazují zdroj.
    active: Vec<RangeInclusive<usize>>,
    /// Hlavičky calloutů, jejichž sbalení se liší od výchozího (klik na hlavičku).
    toggled_folds: BTreeSet<usize>,
}

/// Výška závěrečné ohrady bloku kódu: jen odsazení panelu.
const CODE_PAD: f32 = 6.0;
/// Výška sbalených řádků: skoro nulová, ale řádek zůstane v sazbě.
const COLLAPSED: f32 = 1.0;

impl Styler {
    pub fn new(colors: Option<SyntaxColors>, mode: EditorMode) -> Self {
        Self {
            colors,
            mode,
            ..Self::default()
        }
    }

    pub fn colors(&self) -> Option<SyntaxColors> {
        self.colors
    }

    pub fn mode(&self) -> EditorMode {
        self.mode
    }

    pub fn set_colors(&mut self, colors: Option<SyntaxColors>) {
        self.colors = colors;
    }

    pub fn set_mode(&mut self, mode: EditorMode) {
        self.mode = mode;
    }

    /// Zahodí vše a počítá znovu pro `lines` řádků.
    pub fn reset(&mut self, lines: usize) {
        self.highlighter.reset(lines);
        self.marks.clear();
        self.marks.resize(lines, LineMarks::default());
    }

    /// Řádky `first..first + removed` jsou teď `first..first + inserted`.
    pub fn splice(&mut self, first: usize, removed: usize, inserted: usize) {
        self.highlighter.splice(first, removed, inserted);
        let first = first.min(self.marks.len());
        let end = (first + removed).min(self.marks.len());
        self.marks.splice(
            first..end,
            std::iter::repeat_n(LineMarks::default(), inserted),
        );
        // Sbalení calloutů sleduje své řádky: smazané se zahodí, pozdější se posunou.
        self.toggled_folds = std::mem::take(&mut self.toggled_folds)
            .into_iter()
            .filter_map(|line| {
                if line < first {
                    Some(line)
                } else if line >= first + removed {
                    Some(line + inserted - removed)
                } else {
                    None
                }
            })
            .collect();
    }

    /// Řádek ukazuje zdroj, protože je v něm kurzor. V režimu čtení nic zdroj neukazuje.
    fn is_active(&self, line: usize) -> bool {
        self.mode != EditorMode::Reading && self.active.iter().any(|range| range.contains(&line))
    }

    /// Syntaxe se skrývá a bloky se vykreslují (Live Preview a čtení).
    fn is_rendering(&self) -> bool {
        self.mode != EditorMode::Source
    }

    fn look(&self, line: usize, env: &Env) -> Look {
        let live = self.is_rendering();
        let conceal = live && !self.is_active(line);
        let reading = self.mode == EditorMode::Reading;
        let collapsed = if conceal {
            // Řádek, který je celý komentář, v režimu čtení zmizí.
            let comment = reading
                .then(|| self.marks.get(line))
                .flatten()
                .is_some_and(|marks| marks.comment_line)
                .then_some(COLLAPSED);
            comment
                .or_else(|| {
                    self.image(line, env)
                        .map(|(_, size)| size.height + images::GAP)
                })
                .or_else(|| self.block_height(line, env.size * LINE_HEIGHT_FACTOR))
                .or_else(|| self.embed_view(line, env).map(|view| view.height(env.size)))
        } else {
            None
        };
        let code = matches!(
            self.marks.get(line).map(|marks| &marks.block),
            Some(Some(LineBlock::Code))
        );
        Look {
            conceal,
            scale_headings: live,
            collapsed,
            monospace: live && code,
            hide_comments: conceal && reading,
        }
    }

    /// Výška, na kterou se vykreslený řádek bloku sbalí (zdroj je skrytý, blok kreslí widget).
    fn block_height(&self, line: usize, text_height: f32) -> Option<f32> {
        match self.marks.get(line)?.block.as_ref()? {
            LineBlock::Rule => Some(text_height),
            // Úvodní ohrada nese jazyk a tlačítko „kopírovat“.
            LineBlock::FenceOpen => Some(text_height),
            LineBlock::FenceClose => Some(CODE_PAD),
            LineBlock::Code => None,
            // Nezavřený frontmatter blok netvoří, je to obyčejný text.
            LineBlock::FrontmatterStart => self.extent(line).map(|_| text_height),
            LineBlock::Frontmatter | LineBlock::FrontmatterEnd => {
                self.extent(line).map(|_| COLLAPSED)
            }
            LineBlock::CalloutHeader { .. } => Some(text_height * 1.3),
            LineBlock::CalloutBody => {
                let header = *self.extent(line)?.start();
                self.is_folded(header).then_some(COLLAPSED)
            }
        }
    }

    /// Rozsah řádků bloku, ke kterému řádek patří (ohrady kódu, frontmatter, callout), nebo
    /// `None` mimo blok a u nezavřeného frontmatteru.
    pub fn extent(&self, line: usize) -> Option<RangeInclusive<usize>> {
        let last = self.marks.len().checked_sub(1)?;
        let is = |index: usize, kind: fn(&LineBlock) -> bool| {
            self.marks
                .get(index)
                .and_then(|marks| marks.block.as_ref())
                .is_some_and(kind)
        };
        let fence_open: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::FenceOpen);
        let fence_close: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::FenceClose);
        let code: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::Code);
        let front_end: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::FrontmatterEnd);
        let front: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::Frontmatter);
        let header: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::CalloutHeader { .. });
        let body: fn(&LineBlock) -> bool = |b| matches!(b, LineBlock::CalloutBody);

        match self.marks.get(line)?.block.as_ref()? {
            LineBlock::Rule => Some(line..=line),
            LineBlock::FenceOpen | LineBlock::Code | LineBlock::FenceClose => {
                let mut start = line;
                while !is(start, fence_open) {
                    start = start.checked_sub(1)?;
                }
                let mut end = line;
                if !is(end, fence_close) {
                    while end < last && is(end + 1, code) {
                        end += 1;
                    }
                    if end < last && is(end + 1, fence_close) {
                        end += 1;
                    }
                }
                Some(start..=end)
            }
            LineBlock::FrontmatterStart | LineBlock::Frontmatter | LineBlock::FrontmatterEnd => {
                let mut end = line;
                if !is(end, front_end) {
                    while end < last && is(end + 1, front) {
                        end += 1;
                    }
                    if end < last && is(end + 1, front_end) {
                        end += 1;
                    } else {
                        return None;
                    }
                }
                Some(0..=end)
            }
            LineBlock::CalloutHeader { .. } | LineBlock::CalloutBody => {
                let mut start = line;
                while !is(start, header) {
                    start = start.checked_sub(1)?;
                }
                let mut end = line;
                while end < last && is(end + 1, body) {
                    end += 1;
                }
                Some(start..=end)
            }
        }
    }

    /// Je callout s touto hlavičkou sbalený? Výchozí stav určuje `-` za `]`, klik ho obrací.
    pub fn is_folded(&self, header: usize) -> bool {
        let default = matches!(
            self.marks.get(header).and_then(|m| m.block.as_ref()),
            Some(LineBlock::CalloutHeader {
                fold: Fold::Closed,
                ..
            })
        );
        default != self.toggled_folds.contains(&header)
    }

    /// Přepne sbalení calloutu s hlavičkou na řádku `header`; vrací `true`, když se sazba změnila.
    pub fn toggle_fold(&mut self, buffer: &mut Buffer, env: &Env, header: usize) -> bool {
        let foldable = matches!(
            self.marks.get(header).and_then(|m| m.block.as_ref()),
            Some(LineBlock::CalloutHeader { fold, .. }) if *fold != Fold::None
        );
        if !foldable || self.is_active(header) {
            return false;
        }
        if !self.toggled_folds.remove(&header) {
            self.toggled_folds.insert(header);
        }
        if let Some(range) = self.extent(header) {
            for line in range {
                if line < buffer.lines.len() {
                    self.apply(buffer, env, line);
                }
            }
        }
        true
    }

    /// Rozbor řádku.
    pub fn marks(&self, line: usize) -> Option<&LineMarks> {
        self.marks.get(line)
    }

    /// Řádek je vykreslený (Live Preview a v něm není kurzor), takže bloky kreslí widget.
    pub fn rendered(&self, line: usize) -> bool {
        self.colors.is_some() && self.is_rendering() && !self.is_active(line)
    }

    /// Rozšíří rozsahy řádků tak, aby obsahovaly celé bloky: kurzor v bloku ho rozbalí do zdroje.
    fn expand_to_blocks(&self, ranges: Vec<RangeInclusive<usize>>) -> Vec<RangeInclusive<usize>> {
        let mut expanded: Vec<RangeInclusive<usize>> = ranges
            .into_iter()
            .map(|range| {
                let start = self
                    .extent(*range.start())
                    .map_or(*range.start(), |e| *e.start());
                let end = self.extent(*range.end()).map_or(*range.end(), |e| *e.end());
                start..=end
            })
            .collect();
        expanded.sort_by_key(|range| *range.start());
        expanded
    }

    /// Obrázek, který tvoří vykreslený řádek, a jeho velikost na obrazovce.
    pub fn image(&self, line: usize, env: &Env) -> Option<(LoadedImage, Size)> {
        if self.colors.is_none() || !self.is_rendering() || self.is_active(line) {
            return None;
        }
        let embed = self.marks.get(line)?.image.as_ref()?;
        let loaded = env.images.as_ref()?.get(&embed.target)?;
        let size = images::display_size(embed, &loaded, env.view);
        Some((loaded, size))
    }

    /// Panel embedu poznámky, který tvoří vykreslený řádek.
    pub fn embed_view(&self, line: usize, env: &Env) -> Option<EmbedView> {
        if self.colors.is_none() || !self.is_rendering() || self.is_active(line) {
            return None;
        }
        let embed = self.marks.get(line)?.note_embed.as_ref()?;
        let key = EmbedKey::of(embed);
        let columns = ((env.view.width - 2.0 * EMBED_INSET) / (env.size * 0.55)) as usize;
        Some(match env.embeds.get(&key) {
            None => EmbedView {
                title: key.name(),
                lines: Vec::new(),
                tone: Tone::Muted,
            },
            Some(None) => EmbedView {
                title: key.name(),
                lines: vec![("Cíl odkazu v tomto vaultu neexistuje.".to_owned(), false)],
                tone: Tone::Warning,
            },
            Some(Some(loaded)) => {
                let title = match (&key.heading, &key.block) {
                    (Some(heading), _) => format!("{} › {heading}", loaded.title),
                    (None, Some(block)) => format!("{} › ^{block}", loaded.title),
                    (None, None) => loaded.title.clone(),
                };
                let mut lines = embeds::display_lines(&loaded.text, columns);
                // Titulek panelu už nese nadpis sekce, případně název poznámky.
                embeds::drop_leading_title(
                    &mut lines,
                    key.heading.as_deref().unwrap_or(&loaded.title),
                );
                if loaded.fragment_missing {
                    lines.insert(0, ("Nadpis nebo blok v poznámce není.".to_owned(), false));
                }
                EmbedView {
                    title,
                    lines,
                    tone: if loaded.fragment_missing {
                        Tone::Warning
                    } else {
                        Tone::Accent
                    },
                }
            }
        })
    }

    /// Je v dokumentu embed poznámky?
    pub fn has_embeds(&self) -> bool {
        self.marks.iter().any(|marks| marks.note_embed.is_some())
    }

    /// Embedy poznámek v dokumentu (pro načtení obsahu z indexu).
    pub fn note_embeds(&self) -> impl Iterator<Item = EmbedKey> + '_ {
        self.marks
            .iter()
            .filter_map(|marks| marks.note_embed.as_ref().map(EmbedKey::of))
    }

    /// Zaškrtávátko úkolu na řádku, který je vykreslený (ne zdroj).
    pub fn task_box(&self, line: usize) -> Option<&TaskBox> {
        if self.colors.is_none() || !self.is_rendering() || self.is_active(line) {
            return None;
        }
        self.marks.get(line)?.task.as_ref()
    }

    fn apply(&self, buffer: &mut Buffer, env: &Env, line: usize) {
        let Some(colors) = &self.colors else {
            return;
        };
        let look = self.look(line, env);
        let list = attrs_list(env.family, env.size, &self.marks[line], colors, look);
        buffer.lines[line].set_attrs_list(list);
    }

    /// Přepočítá zvýraznění řádků od `from` (nejméně `count`, pak dokud se mění stav) a uloží ho
    /// do sazby. Bez barev se nic neděje.
    pub fn rehighlight(&mut self, buffer: &mut Buffer, env: &Env, from: usize, count: usize) {
        if self.colors.is_none() {
            return;
        }
        if self.highlighter.len() != buffer.lines.len() || self.marks.len() != buffer.lines.len() {
            self.reset(buffer.lines.len());
            return self.rehighlight(buffer, env, 0, usize::MAX);
        }
        let mut results = Vec::new();
        {
            let lines = &buffer.lines;
            self.highlighter.update(
                from,
                count,
                |index| lines[index].text().to_owned(),
                |index, marks| results.push((index, marks)),
            );
        }
        // Rozsah bloku čte rozbor sousedních řádků, proto se nejdřív uloží všechny a pak se aplikují.
        let changed: Vec<usize> = results.iter().map(|(index, _)| *index).collect();
        for (index, marks) in results {
            self.marks[index] = marks;
        }
        for index in changed {
            self.apply(buffer, env, index);
        }
    }

    /// Znovu obarví všechny řádky bez nového rozboru (po změně barev, písma nebo režimu).
    pub fn restyle(&mut self, buffer: &mut Buffer, env: &Env) {
        for line in &mut buffer.lines {
            line.set_attrs_list(AttrsList::new(&env.family.attrs()));
        }
        self.reset(buffer.lines.len());
        self.rehighlight(buffer, env, 0, usize::MAX);
    }

    /// Znovu spočítá výšku řádků s obrázky (po změně šířky editoru). Vrací `true`, když nějaké jsou.
    pub fn refresh_images(&self, buffer: &mut Buffer, env: &Env) -> bool {
        let lines: Vec<usize> = (0..self.marks.len().min(buffer.lines.len()))
            .filter(|line| {
                self.marks[*line].image.is_some() || self.marks[*line].note_embed.is_some()
            })
            .collect();
        for line in &lines {
            self.apply(buffer, env, *line);
        }
        !lines.is_empty()
    }

    /// Nastaví řádky, které ukazují zdroj. Vrací `true`, když se kvůli tomu změnila sazba.
    pub fn set_active(
        &mut self,
        buffer: &mut Buffer,
        env: &Env,
        active: Vec<RangeInclusive<usize>>,
    ) -> bool {
        let active = self.expand_to_blocks(active);
        if active == self.active {
            return false;
        }
        let previous = std::mem::replace(&mut self.active, active);
        if self.colors.is_none() || !self.is_rendering() {
            return false;
        }
        let was_active = |line: usize| previous.iter().any(|range| range.contains(&line));
        let mut changed: Vec<usize> = previous
            .iter()
            .flat_map(|range| range.clone())
            .filter(|line| !self.is_active(*line))
            .chain(
                self.active
                    .iter()
                    .flat_map(|range| range.clone())
                    .filter(|line| !was_active(*line)),
            )
            .filter(|line| *line < buffer.lines.len() && *line < self.marks.len())
            .collect();
        changed.sort_unstable();
        changed.dedup();
        for line in &changed {
            self.apply(buffer, env, *line);
        }
        !changed.is_empty()
    }
}
