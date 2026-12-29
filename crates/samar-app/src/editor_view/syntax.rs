//! Barvy zvýraznění Markdownu, režimy editoru a přenos vzhledu do sazby (atributy řádků cosmic-textu).
//!
//! Ve zdrojovém režimu se řádky jen barví. V Live Preview se navíc mimo řádky s kurzorem skryjí
//! značky (`**`, `#`, hranaté závorky…): jejich úsek dostane zanedbatelnou velikost písma a
//! průhlednou barvu, takže zabírá nulovou šířku, a nadpisy dostanou větší písmo.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use iced::advanced::graphics::text::cosmic_text::{
    Attrs, AttrsList, Buffer, BufferLine, Color as TextColor, Metrics, Style as FontStyle, Weight,
};
use iced::{Color, Size};
use samar_core::EditorMode;
use samar_md::{
    Class, Fill, Fold, FootnoteKind, Highlighter, LineBlock, LineMarks, Segment, TaskBox, Token,
};

use super::embeds::{self, EmbedBody, EmbedKey, EmbedLine, EmbedStore};
use super::images::{self, ImageLoader, LoadedImage};
use super::state::{FamilySpec, LINE_HEIGHT_FACTOR, Tone};

mod inline_math;
mod script_block;
mod tables;
mod task_query;
mod toc;

pub(crate) use inline_math::{InlineBody, InlineMath};
pub(crate) use script_block::{
    BOX_PAD, CHART_HEIGHT, DIAGRAM_PAD, HEAT_CELL, HEAT_GAP, MATH_PAD, NODE_GAP, ScriptResults,
    ScriptView, card_height, column_gap, column_height, column_width, diagram_font, diagram_size,
    diagram_theme, header_height, math_style, node_height, script_width, timeline_row,
    wrap_inlines,
};
pub(crate) use tables::unwrapped_layout;
pub(super) use tables::{TableGeometry, TablePart};
pub(super) use task_query::{QueryRow, TaskBlock};
pub(super) use toc::Toc;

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
    /// Metadata úkolů (`📅 2026-11-01`, `🔁 every week`).
    pub task_meta: Color,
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
            Class::TaskMeta => self.task_meta,
            Class::Token(token) => self.tokens.color(token),
        })
    }

    /// Plné podbarvení aktuální shody hledání: barva zvýraznění (nadpisy, odkazy), jako
    /// `found_current` widgetu (`view.rs`, `editor_colors`).
    pub fn found_current(&self) -> Color {
        Color {
            a: 1.0,
            ..self.heading
        }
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

pub(super) fn text_color(color: Color) -> TextColor {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    TextColor::rgba(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    )
}

/// Přebarví písmo v bajtovém rozsahu `range` řádku na `color`; ostatní atributy úseků
/// (tučné, velikost) zůstanou. Skryté značky (průhledné písmo) zůstanou skryté.
/// Bajtové rozsahy wikilinků `[[cíl…]]` na řádku, jejichž cíl je v `missing` (ne embedy).
pub(super) fn missing_link_ranges(
    line: &str,
    missing: &std::collections::HashSet<String>,
) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(found) = line[from..].find("[[") {
        let start = from + found;
        let Some(close) = line[start + 2..].find("]]") else {
            break;
        };
        let end = start + 2 + close + 2;
        let inner = &line[start + 2..end - 2];
        let target = inner
            .split(['|', '#', '^'])
            .next()
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let embed = line[..start].ends_with('!');
        if !embed && !target.is_empty() && missing.contains(&target) {
            ranges.push(start..end);
        }
        from = end;
    }
    ranges
}

pub(super) fn recolor(
    list: AttrsList,
    range: &std::ops::Range<usize>,
    color: TextColor,
) -> AttrsList {
    let mut cuts: Vec<usize> = vec![range.start, range.end];
    for (span, _) in list.spans_iter() {
        for cut in [span.start, span.end] {
            if range.contains(&cut) {
                cuts.push(cut);
            }
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = list.clone();
    for pair in cuts.windows(2) {
        let [from, to] = [pair[0], pair[1]];
        let attrs = list.get_span(from);
        if attrs.color_opt.is_some_and(|c| c.a() == 0) {
            continue;
        }
        out.add_span(from..to, &attrs.color(color));
    }
    out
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
    /// Řádek tabulky: zdroj (neproporcionální písmo) nebo vykreslený řádek mřížky.
    table: Option<TableLook>,
}

/// Jak se kreslí řádek tabulky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableLook {
    /// Zdroj tabulky (Zdroj, nebo kurzor v tabulce): neproporcionální písmo, aby šlo zarovnat
    /// mezerami.
    Source,
    /// Vykreslený řádek: svislice jsou průhledné a za nimi je mezera do dalšího sloupce, mezery
    /// kolem obsahu buněk zmizí. `fallback`: tabulka se nevejde na šířku, svislice zůstanou
    /// vidět a nic se nezarovnává.
    Rendered { header: bool, fallback: bool },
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
    /// Jak se kreslí obsah embedů: vysázený náhled (výška) nebo cyklus (#271).
    pub embed_bodies: std::sync::Arc<std::collections::HashMap<EmbedKey, EmbedBody>>,
    /// Úkoly vaultu a jejich nastavení (bloky `tasks`).
    pub tasks: std::sync::Arc<super::state::TaskSettings>,
    /// Cesta poznámky v editoru.
    pub note: Option<std::sync::Arc<str>>,
    /// Jazyky bloků, které vykreslují zapnuté moduly (`toc`, `tasks`); ostatní jsou kód.
    pub blocks: std::sync::Arc<BTreeSet<&'static str>>,
    /// Výsledky bloků `samar-js` podle zdroje.
    pub scripts: std::sync::Arc<ScriptResults>,
    /// Jazyky bloků, které vykreslují načtená Wasm rozšíření.
    pub extensions: std::sync::Arc<BTreeSet<String>>,
    /// Řádky tabulek a kódu se nezalamují a posouvají se po pásech (zalamování zapnuté,
    /// ADR 0053): tabulka se zarovná, i když je širší než editor.
    pub scroll_blocks: bool,
    /// Aktuální shoda hledání (řádek a bajtový rozsah v něm): kreslí se na plném podbarvení
    /// barvou zvýraznění, písmo dostane čitelnou barvu proti němu (#281).
    pub find_current: Option<(usize, std::ops::Range<usize>)>,
    /// Cíle wikilinků otevřené poznámky, které nikam nevedou (malými písmeny); kreslí se
    /// tlumeně (UX-10).
    pub missing_links: std::sync::Arc<std::collections::HashSet<String>>,
}

/// Panel vykresleného embedu poznámky: titulek a řádky obsahu.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct EmbedView {
    pub key: EmbedKey,
    pub title: String,
    /// Řádky textu pod titulkem (varování, nebo obsah jako text, když náhled není).
    pub lines: Vec<EmbedLine>,
    pub tone: Tone,
    /// Vysázený obsah pod řádky: výška plochy náhledu a zda je pod ním „…“ (#271).
    pub body: Option<(f32, bool)>,
}

/// Vnitřní okraj panelu embedu nahoře a dole dohromady.
pub(super) const EMBED_PAD: f32 = 8.0;
/// Značka (`Attrs::metadata`) přeškrtnutého textu: editor přes jeho glyfy nakreslí čáru (UX-09).
pub(super) const STRIKE_META: usize = 1;
/// Odsazení obsahu embedu od levého okraje (pruh + mezera).
pub(super) const EMBED_INSET: f32 = 12.0;

impl EmbedView {
    /// Výška, kterou panel zabírá místo skrytého zdrojového řádku.
    pub fn height(&self, size: f32) -> f32 {
        let text_height = size * LINE_HEIGHT_FACTOR;
        let body = self.body.map_or(0.0, |(height, truncated)| {
            height + if truncated { text_height } else { 0.0 }
        });
        (1 + self.lines.len()) as f32 * text_height + EMBED_PAD + body
    }
}

/// Atributy řádku se zvýrazněnými úseky (bajtové rozsahy v řádku).
fn attrs_list(
    family: FamilySpec,
    size: f32,
    marks: &LineMarks,
    colors: &SyntaxColors,
    look: Look,
    spacing: Option<&[f32]>,
    math: &[inline_math::MathHide],
) -> AttrsList {
    let family = if look.monospace || look.table == Some(TableLook::Source) {
        FamilySpec::Monospace
    } else {
        family
    };
    // Záhlaví vykreslené tabulky je celé tučné.
    let header = matches!(look.table, Some(TableLook::Rendered { header: true, .. }));
    let plain = move || {
        let attrs = family.attrs();
        if header {
            attrs.weight(Weight::BOLD)
        } else {
            attrs
        }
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
    let mut list = AttrsList::new(&with_metrics(plain()));
    for Segment { range, style } in &marks.segments {
        let mut attrs: Attrs<'static> = with_metrics(plain());
        if let Some(color) = colors.color(style.class) {
            attrs = attrs.color(text_color(color));
        }
        if style.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if style.italic {
            attrs = attrs.style(FontStyle::Italic);
        }
        if style.class == Class::Strike {
            attrs = attrs.metadata(STRIKE_META);
        }
        list.add_span(range.clone(), &attrs);
    }
    // Barvy z formátování: podbarvení (písmo se přizpůsobí), vlastní barva textu, barva tagu.
    for fill in &marks.fills {
        let text = colors.text_on(colors.fill(fill));
        list.add_span(
            fill.range.clone(),
            &with_metrics(plain()).color(text_color(text)),
        );
    }
    for tag in &marks.tags {
        let attrs = with_metrics(plain()).color(text_color(colors.tag_color(&tag.name)));
        list.add_span(tag.range.clone(), &attrs);
    }
    for tint in &marks.tints {
        let [r, g, b, a] = tint.color;
        list.add_span(
            tint.range.clone(),
            &with_metrics(plain()).color(TextColor::rgba(r, g, b, a)),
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
    if let (Some(TableLook::Rendered { fallback, .. }), Some(row)) = (look.table, &marks.table) {
        let hidden = plain()
            .color(TextColor::rgba(0, 0, 0, 0))
            .metrics(Metrics::new(HIDDEN_SIZE, line_metrics.line_height));
        if !fallback {
            // Mezery kolem obsahu buněk zmizí, odsazení dělá mezera za svislicí.
            for cell in &row.cells {
                list.add_span(cell.raw.start..cell.content.start, &hidden);
                list.add_span(cell.content.end..cell.raw.end, &hidden);
            }
            // `\|` v buňce se ukáže jako `|`.
            for escape in &row.escapes {
                list.add_span(*escape..escape + 1, &hidden);
            }
            for (index, pipe) in row.pipes.iter().enumerate() {
                let mut attrs = with_metrics(plain()).color(TextColor::rgba(0, 0, 0, 0));
                if let Some(extra) = spacing.and_then(|spacing| spacing.get(index)) {
                    attrs = attrs.letter_spacing(*extra);
                }
                list.add_span(*pipe..pipe + 1, &attrs);
            }
        }
    }
    if look.conceal {
        // Zaškrtávátko úkolu zabírá své místo a kreslí se přes průhledný text `[ ]`.
        if let Some(task) = &marks.task {
            let clear = with_metrics(plain()).color(TextColor::rgba(0, 0, 0, 0));
            list.add_span(task.range.clone(), &clear);
        }
        // Odrážka seznamu: místo `-`, `*`, `+` se kreslí tečka (viz `Decor::Dot`).
        if let Some(bullet) = &marks.bullet {
            let clear = with_metrics(plain()).color(TextColor::rgba(0, 0, 0, 0));
            list.add_span(bullet.clone(), &clear);
        }
        for range in &marks.hidden {
            let hidden = family
                .attrs()
                .color(TextColor::rgba(0, 0, 0, 0))
                .metrics(Metrics::new(HIDDEN_SIZE, line_metrics.line_height));
            list.add_span(range.clone(), &hidden);
        }
    }
    // Inline vzorec: zdroj je průhledný a mezery za znaky srovnají šířku (obrázek se kreslí přes něj).
    for hide in math {
        let clear = plain()
            .color(TextColor::rgba(0, 0, 0, 0))
            .metrics(Metrics::new(
                size * scale,
                line_metrics.line_height.max(hide.height),
            ));
        list.add_span(hide.range.clone(), &clear.letter_spacing(hide.spacing));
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
    /// Sbalené nadpisy a položky seznamu (modul Skládání): řádek nadpisu či položky.
    section_folds: BTreeSet<usize>,
    /// Řádky skryté sbalením nadpisů a položek (spočtené z `section_folds`).
    fold_hidden: Vec<RangeInclusive<usize>>,
    /// Smí se nadpisy a položky skládat (zapnutý modul)?
    folding: bool,
    /// Je vypnutý modul Tabulky? Řádky se svislicemi jsou pak prostý text: žádná mřížka,
    /// zarovnání ani úpravy tabulky.
    tables_off: bool,
    /// Hranice sloupců vykreslených tabulek; klíč je řádek záhlaví.
    tables: BTreeMap<usize, TableGeometry>,
    /// Mezery za svislicemi řádků vykreslených tabulek (em); `None` = tabulka se nevejde
    /// na šířku a nezarovnává se. Řádek bez záznamu se právě měří.
    spacing: BTreeMap<usize, Option<Vec<f32>>>,
    /// Tabulky (řádky záhlaví), jejichž řádky se změnily a mají se znovu zarovnat.
    pending: RefCell<BTreeSet<usize>>,
    /// Obsah bloků ` ```toc `; klíč je řádek úvodní ohrady.
    tocs: BTreeMap<usize, Toc>,
    /// Výsledky bloků ` ```tasks `; klíč je řádek úvodní ohrady.
    task_blocks: BTreeMap<usize, TaskBlock>,
    /// Bloky ` ```samar-js `: zdroj a výstup; klíč je řádek úvodní ohrady.
    script_blocks: BTreeMap<usize, (String, ScriptView)>,
    /// Vykreslené inline vzorce `$…$` podle řádku.
    inline_math: BTreeMap<usize, Vec<InlineMath>>,
    /// Řádky, jejichž inline vzorce se mají znovu změřit.
    math_pending: RefCell<BTreeSet<usize>>,
}

/// Kolik řádků se zvýrazní hned při otevření; zbytek dlouhé poznámky po dávkách.
pub(super) const FIRST_WINDOW: usize = 400;
/// Kolik řádků se zvýrazní v jedné dávce.
pub(super) const STEP_LINES: usize = 500;

/// Co má `Styler::highlight` přepočítat.
#[derive(Debug, Clone, Copy)]
enum Pass {
    /// Změněná oblast a řádky, kterým se kvůli ní změnil stav.
    Range { from: usize, count: usize },
    /// Totéž, ale nikdy nepočítané řádky za oblastí se přeskočí.
    Window { from: usize, count: usize },
    /// Další dávka nepočítaných řádků.
    Step(usize),
}

/// Výška závěrečné ohrady bloku kódu: jen odsazení panelu.
const CODE_PAD: f32 = 6.0;
/// Výška sbalených řádků: skoro nulová, ale řádek zůstane v sazbě.
const COLLAPSED: f32 = 1.0;
/// Výška oddělovacího řádku vykreslené tabulky (čára pod záhlavím).
const TABLE_RULE: f32 = 1.0;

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
        self.tables.clear();
        self.spacing.clear();
        self.pending.borrow_mut().clear();
        self.tocs.clear();
        self.task_blocks.clear();
        self.script_blocks.clear();
        self.inline_math.clear();
        self.math_pending.borrow_mut().clear();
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
        // Sbalení calloutů a zarovnání tabulek sledují své řádky: smazané se zahodí, pozdější
        // se posunou.
        let shift = |line: usize| {
            if line < first {
                Some(line)
            } else if line >= first + removed {
                Some(line + inserted - removed)
            } else {
                None
            }
        };
        self.toggled_folds = std::mem::take(&mut self.toggled_folds)
            .into_iter()
            .filter_map(shift)
            .collect();
        self.section_folds = std::mem::take(&mut self.section_folds)
            .into_iter()
            .filter_map(shift)
            .collect();
        self.tables = std::mem::take(&mut self.tables)
            .into_iter()
            .filter_map(|(line, geometry)| Some((shift(line)?, geometry)))
            .collect();
        self.spacing = std::mem::take(&mut self.spacing)
            .into_iter()
            .filter_map(|(line, spacing)| Some((shift(line)?, spacing)))
            .collect();
        let pending = std::mem::take(&mut *self.pending.borrow_mut());
        *self.pending.borrow_mut() = pending.into_iter().filter_map(shift).collect();
        self.inline_math = std::mem::take(&mut self.inline_math)
            .into_iter()
            .filter_map(|(line, math)| Some((shift(line)?, math)))
            .collect();
        let math_pending = std::mem::take(&mut *self.math_pending.borrow_mut());
        *self.math_pending.borrow_mut() = math_pending.into_iter().filter_map(shift).collect();
        self.tocs = std::mem::take(&mut self.tocs)
            .into_iter()
            .filter_map(|(line, toc)| Some((shift(line)?, toc)))
            .collect();
        self.task_blocks = std::mem::take(&mut self.task_blocks)
            .into_iter()
            .filter_map(|(line, block)| Some((shift(line)?, block)))
            .collect();
        self.script_blocks = std::mem::take(&mut self.script_blocks)
            .into_iter()
            .filter_map(|(line, block)| Some((shift(line)?, block)))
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
        let part = self
            .colors
            .is_some()
            .then(|| self.table_part(line))
            .flatten();
        let table = part.and_then(|(_, part)| {
            if !conceal {
                return Some(TableLook::Source);
            }
            let fallback = matches!(self.spacing.get(&line), Some(None));
            match part {
                TablePart::Header => Some(TableLook::Rendered {
                    header: true,
                    fallback,
                }),
                TablePart::Body => Some(TableLook::Rendered {
                    header: false,
                    fallback,
                }),
                TablePart::Delimiter | TablePart::Formula => None,
            }
        });
        // Řádek uvnitř sbaleného nadpisu nebo položky zmizí v každém režimu.
        let folded = self.is_fold_hidden(line).then_some(COLLAPSED);
        let collapsed = if folded.is_some() {
            folded
        } else if conceal {
            // Řádek, který je celý komentář, v režimu čtení zmizí.
            let comment = reading
                .then(|| self.marks.get(line))
                .flatten()
                .is_some_and(|marks| marks.comment_line)
                .then_some(COLLAPSED);
            // Oddělovač tabulky je čára pod záhlavím, vzorce se skryjí.
            let table_line = part.and_then(|(_, part)| match part {
                TablePart::Delimiter => Some(TABLE_RULE),
                TablePart::Formula => Some(COLLAPSED),
                TablePart::Header | TablePart::Body => None,
            });
            let underline = self
                .marks
                .get(line)
                .is_some_and(|marks| marks.setext_underline)
                .then_some(COLLAPSED);
            comment
                .or(underline)
                .or(table_line)
                .or_else(|| {
                    self.image(line, env)
                        .map(|(_, size)| size.height + images::GAP)
                })
                .or_else(|| self.block_height(line, env.size * LINE_HEIGHT_FACTOR, env.view.width))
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
            table,
        }
    }

    /// Výška, na kterou se vykreslený řádek bloku sbalí (zdroj je skrytý, blok kreslí widget).
    fn block_height(&self, line: usize, text_height: f32, view_width: f32) -> Option<f32> {
        match self.marks.get(line)?.block.as_ref()? {
            LineBlock::Rule => Some(text_height),
            // Úvodní ohrada nese jazyk a tlačítko „kopírovat“, u bloku `toc` celý obsah.
            LineBlock::FenceOpen => Some(
                self.toc(line)
                    .map(Toc::rows)
                    .or_else(|| self.task_block(line).map(TaskBlock::rows))
                    .map(|rows| rows as f32 * text_height)
                    .or_else(|| {
                        self.script_block(line)
                            .map(|view| view.height(text_height, script_width(view_width)))
                    })
                    .map_or(text_height, |height| height + CODE_PAD),
            ),
            LineBlock::FenceClose => Some(if self.in_rendered_block(line) {
                COLLAPSED
            } else {
                CODE_PAD
            }),
            LineBlock::Code => self.in_rendered_block(line).then_some(COLLAPSED),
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

    /// Patří řádek do bloku, jehož zdroj se skrývá a kreslí se výsledek (`toc`, `tasks`,
    /// `samar-js`)?
    pub(crate) fn in_rendered_block(&self, line: usize) -> bool {
        self.in_toc(line) || self.in_task_block(line) || self.in_script_block(line)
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

        if self.marks.get(line)?.block.is_none() {
            return self.table_extent(line);
        }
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
        if self.section_folds.contains(&header) || self.fold_range_in(buffer, header).is_some() {
            return self.toggle_section(buffer, env, header);
        }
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

    /// Je skládání nadpisů a položek zapnuté?
    pub fn folding(&self) -> bool {
        self.folding
    }

    /// Vykreslují se tabulky (zapnutý modul Tabulky)?
    pub fn tables(&self) -> bool {
        !self.tables_off
    }

    /// Zapne nebo vypne tabulky; přestylovat musí volající (`restyle`).
    pub fn set_tables(&mut self, on: bool) {
        self.tables_off = !on;
    }

    /// Zapne nebo vypne skládání nadpisů a položek; vypnutí všechno rozbalí.
    pub fn set_folding(&mut self, buffer: &mut Buffer, env: &Env, on: bool) {
        self.folding = on;
        if !on && !self.section_folds.is_empty() {
            self.set_section_folds(buffer, env, BTreeSet::new());
        }
    }

    /// Řádky, které sbalení nadpisu nebo položky na řádku `line` skryje: sekce do dalšího nadpisu
    /// stejné nebo vyšší úrovně, u položky seznamu víc odsazené řádky pod ní. `None`, když
    /// řádek nadpisem ani položkou není nebo pod ním nic není.
    pub fn section_range(&self, line: usize) -> Option<RangeInclusive<usize>> {
        if !self.folding {
            return None;
        }
        let marks = self.marks.get(line)?;
        let last = self.marks.len().checked_sub(1)?;
        if let Some(level) = marks.heading {
            if marks.setext_underline {
                return None;
            }
            let mut end = line;
            while end < last
                && !self.marks[end + 1]
                    .heading
                    .is_some_and(|other| other <= level)
            {
                end += 1;
            }
            // Podtržení vlastního nadpisu Setext se nesbaluje.
            let start = if self.marks.get(line + 1).is_some_and(|m| m.setext_underline) {
                line + 2
            } else {
                line + 1
            };
            return (end >= start).then_some(start..=end);
        }
        None
    }

    /// Rozsah vnořených řádků položky seznamu (podle odsazení v textu řádků).
    pub fn list_range(&self, lines: &[&str], line: usize) -> Option<RangeInclusive<usize>> {
        if !self.folding {
            return None;
        }
        let text = lines.get(line)?;
        if !is_list_item(text) {
            return None;
        }
        let indent = indent_of(text);
        let mut end = line;
        let mut probe = line + 1;
        while let Some(next) = lines.get(probe) {
            if next.trim().is_empty() {
                probe += 1;
                continue;
            }
            if indent_of(next) <= indent {
                break;
            }
            end = probe;
            probe += 1;
        }
        (end > line).then_some(line + 1..=end)
    }

    /// Je řádek sbalený nadpis či položka?
    pub fn is_section_folded(&self, line: usize) -> bool {
        self.section_folds.contains(&line)
    }

    /// Je řádek skrytý sbalením nadpisu nebo položky?
    pub fn is_fold_hidden(&self, line: usize) -> bool {
        self.fold_hidden.iter().any(|range| range.contains(&line))
    }

    /// Sbalí nebo rozbalí nadpis či položku na řádku `line`.
    fn toggle_section(&mut self, buffer: &mut Buffer, env: &Env, line: usize) -> bool {
        let mut folds = self.section_folds.clone();
        if !folds.remove(&line) {
            if self.fold_range_in(buffer, line).is_none() {
                return false;
            }
            folds.insert(line);
        }
        self.set_section_folds(buffer, env, folds);
        true
    }

    /// Co sbalit z řádku `line`: řádek sám (nadpis, položka, už sbalený řádek), jinak nejbližší
    /// nadpis nebo položka nad ním, jejíž sekce řádek obsahuje.
    pub fn fold_target(&self, buffer: &Buffer, line: usize) -> Option<usize> {
        if self.section_folds.contains(&line) || self.fold_range_in(buffer, line).is_some() {
            return Some(line);
        }
        (0..line).rev().find(|candidate| {
            self.fold_range_in(buffer, *candidate)
                .is_some_and(|range| range.contains(&line))
        })
    }

    /// Sbalí všechny nadpisy (`true`), nebo všechno rozbalí.
    pub fn fold_all(&mut self, buffer: &mut Buffer, env: &Env, fold: bool) -> bool {
        let folds: BTreeSet<usize> = if fold {
            (0..self.marks.len())
                .filter(|line| self.section_range(*line).is_some())
                .collect()
        } else {
            BTreeSet::new()
        };
        if folds == self.section_folds {
            return false;
        }
        self.set_section_folds(buffer, env, folds);
        true
    }

    /// Rozsah sbalení nadpisu nebo položky na řádku.
    fn fold_range_in(&self, buffer: &Buffer, line: usize) -> Option<RangeInclusive<usize>> {
        self.section_range(line).or_else(|| {
            let texts: Vec<&str> = buffer.lines.iter().map(BufferLine::text).collect();
            self.list_range(&texts, line)
        })
    }

    /// Nastaví sbalené řádky, přepočítá skryté rozsahy a přestyluje dotčené řádky.
    fn set_section_folds(&mut self, buffer: &mut Buffer, env: &Env, folds: BTreeSet<usize>) {
        let before = std::mem::take(&mut self.fold_hidden);
        self.section_folds = folds;
        self.refresh_fold_hidden(buffer);
        let lines: BTreeSet<usize> = before
            .iter()
            .chain(self.fold_hidden.iter())
            .flat_map(Clone::clone)
            .chain(self.section_folds.iter().copied())
            .filter(|line| *line < buffer.lines.len())
            .collect();
        for line in lines {
            self.apply(buffer, env, line);
        }
    }

    /// Spočte skryté rozsahy ze sbalených řádků; sbalení, které už nemá co skrýt, zahodí.
    fn refresh_fold_hidden(&mut self, buffer: &Buffer) {
        let texts: Vec<&str> = buffer.lines.iter().map(BufferLine::text).collect();
        let folds = std::mem::take(&mut self.section_folds);
        let mut hidden = Vec::new();
        for line in folds {
            let range = self
                .section_range(line)
                .or_else(|| self.list_range(&texts, line));
            // Sbalení, ve kterém je kurzor nebo výběr, neplatí: kurzor do skrytého řádku nesmí.
            let touches_active = |range: &RangeInclusive<usize>| {
                self.active
                    .iter()
                    .any(|active| active.start() <= range.end() && range.start() <= active.end())
            };
            if let Some(range) = range.filter(|range| !touches_active(range)) {
                hidden.push(range);
                self.section_folds.insert(line);
            }
        }
        self.fold_hidden = hidden;
    }

    /// Rozbalí sbalení, ve kterých je kurzor nebo výběr (kurzor do skrytého řádku nesmí).
    fn unfold_around(&mut self, buffer: &mut Buffer, env: &Env) {
        let touched = self.fold_hidden.iter().any(|range| {
            self.active
                .iter()
                .any(|active| active.start() <= range.end() && range.start() <= active.end())
        });
        if touched {
            self.set_section_folds(buffer, env, self.section_folds.clone());
        }
    }

    /// Rozbor řádku.
    pub fn marks(&self, line: usize) -> Option<&LineMarks> {
        self.marks.get(line)
    }

    /// Styler zatím nemá žádné řádky (vypůjčený přes `mem::take`).
    pub(crate) fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    /// Blok, který se při zalamování posouvá vodorovně jako celek (ADR 0053): první řádek
    /// tabulky, do které `line` patří, nebo první řádek kódu v ohrazeném bloku.
    pub(crate) fn scroll_block(&self, line: usize) -> Option<usize> {
        if let Some((header, _)) = self.table_part(line) {
            return Some(header);
        }
        let code = |index: usize| {
            matches!(
                self.marks.get(index).and_then(|marks| marks.block.as_ref()),
                Some(LineBlock::Code)
            )
        };
        // Blok vykreslený místo kódu (obsah, úkoly, skript) se neposouvá.
        if !code(line) || self.in_rendered_block(line) {
            return None;
        }
        let mut start = line;
        while start > 0 && code(start - 1) {
            start -= 1;
        }
        Some(start)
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

    /// Panel embedu poznámky, který tvoří vykreslený řádek. Má-li embed vysázený náhled
    /// (`env.embed_bodies`), nese jen jeho výšku a obsah kreslí vnořený editor; jinak (náhled
    /// v nejhlubší úrovni, obsah ještě nepřišel) se obsah ukáže jako text.
    pub fn embed_view(&self, line: usize, env: &Env) -> Option<EmbedView> {
        if self.colors.is_none() || !self.is_rendering() || self.is_active(line) {
            return None;
        }
        let embed = self.marks.get(line)?.note_embed.as_ref()?;
        let key = EmbedKey::of(embed);
        let body = env.embed_bodies.get(&key).copied();
        if body == Some(EmbedBody::Cycle) {
            return Some(EmbedView {
                title: key.name(),
                lines: vec![(embeds::CYCLE_WARNING.to_owned(), false)],
                tone: Tone::Warning,
                body: None,
                key,
            });
        }
        let columns = ((env.view.width - 2.0 * EMBED_INSET) / (env.size * 0.55)) as usize;
        Some(match env.embeds.get(&key) {
            None => EmbedView {
                title: key.name(),
                lines: Vec::new(),
                tone: Tone::Muted,
                body: None,
                key,
            },
            Some(None) => EmbedView {
                title: key.name(),
                lines: vec![("Cíl odkazu v tomto vaultu neexistuje.".to_owned(), false)],
                tone: Tone::Warning,
                body: None,
                key,
            },
            Some(Some(loaded)) => {
                let title = match (&key.heading, &key.block) {
                    (Some(heading), _) => format!("{} › {heading}", loaded.title),
                    (None, Some(block)) => format!("{} › ^{block}", loaded.title),
                    (None, None) => loaded.title.clone(),
                };
                let preview = match body {
                    Some(EmbedBody::Preview { height, truncated }) => Some((height, truncated)),
                    _ => None,
                };
                let mut lines = if preview.is_some() {
                    Vec::new()
                } else {
                    let mut lines = embeds::display_lines(&loaded.text, columns);
                    // Titulek panelu už nese nadpis sekce, případně název poznámky.
                    embeds::drop_leading_title(
                        &mut lines,
                        key.heading.as_deref().unwrap_or(&loaded.title),
                    );
                    lines
                };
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
                    body: preview,
                    key,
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
        let spacing = self
            .spacing
            .get(&line)
            .and_then(|spacing| spacing.as_deref());
        let list = attrs_list(
            env.family,
            env.size,
            &self.marks[line],
            colors,
            look,
            spacing,
            &self.math_hides(line),
        );
        let list = if self.is_rendering() && !env.missing_links.is_empty() && !self.is_active(line)
        {
            let text = buffer.lines[line].text();
            missing_link_ranges(text, &env.missing_links)
                .into_iter()
                .fold(list, |list, range| {
                    recolor(list, &range, text_color(colors.marker))
                })
        } else {
            list
        };
        let list = match &env.find_current {
            Some((found, range)) if *found == line => recolor(
                list,
                range,
                text_color(colors.text_on(colors.found_current())),
            ),
            _ => list,
        };
        buffer.lines[line].set_attrs_list(list);
        if let Some((header, _)) = self.table_part(line) {
            self.pending.borrow_mut().insert(header);
        }
    }

    /// Znovu nastaví atributy už rozebraného řádku (změnila se aktuální shoda hledání).
    pub fn reapply(&self, buffer: &mut Buffer, env: &Env, line: usize) {
        if line < buffer.lines.len() && line < self.marks.len() {
            self.apply(buffer, env, line);
        }
    }

    /// Přepočítá zvýraznění řádků od `from` (nejméně `count`) a uloží ho do sazby; nepočítané
    /// řádky za změněnou oblastí nechá na [`Styler::highlight_step`]: dlouhá poznámka se otevře hned a dobarví se po částech.
    pub fn rehighlight_lazy(&mut self, buffer: &mut Buffer, env: &Env, from: usize, count: usize) {
        self.highlight(buffer, env, Pass::Window { from, count });
    }

    /// Zbývají řádky, které se ještě nezvýraznily?
    pub fn is_pending(&self) -> bool {
        self.colors.is_some() && self.highlighter.is_pending()
    }

    /// Zvýrazní další dávku nejvýš `budget` řádků. Vrací `true`, když ještě něco zbývá.
    pub fn highlight_step(&mut self, buffer: &mut Buffer, env: &Env, budget: usize) -> bool {
        if self.colors.is_none() {
            return false;
        }
        self.highlight(buffer, env, Pass::Step(budget));
        self.highlighter.is_pending()
    }

    fn highlight(&mut self, buffer: &mut Buffer, env: &Env, pass: Pass) {
        if self.colors.is_none() {
            return;
        }
        if self.highlighter.len() != buffer.lines.len() || self.marks.len() != buffer.lines.len() {
            self.reset(buffer.lines.len());
            return self.highlight(
                buffer,
                env,
                Pass::Range {
                    from: 0,
                    count: usize::MAX,
                },
            );
        }
        let mut results = Vec::new();
        {
            let lines = &buffer.lines;
            let text = |index: usize| lines[index].text().to_owned();
            let emit = |index, marks| results.push((index, marks));
            match pass {
                Pass::Range { from, count } => {
                    self.highlighter.update(from, count, text, emit);
                }
                Pass::Window { from, count } => {
                    self.highlighter.update_lazy(from, count, text, emit);
                }
                Pass::Step(budget) => {
                    self.highlighter.step(budget, text, emit);
                }
            }
        }
        // Rozsah bloku čte rozbor sousedních řádků, proto se nejdřív uloží všechny a pak se aplikují.
        let changed: Vec<usize> = results.iter().map(|(index, _)| *index).collect();
        for (index, marks) in results {
            self.marks[index] = marks;
        }
        if !self.section_folds.is_empty() {
            self.refresh_fold_hidden(buffer);
        }
        // Rozsahy starých vzorců už neplatí; přeměří se po přestylování.
        for index in &changed {
            self.inline_math.remove(index);
            self.mark_math(*index);
        }
        // Zda řádek patří do tabulky, záleží na sousedech: přestyluje se celý souvislý úsek
        // řádků se svislicemi kolem změny.
        let mut lines: BTreeSet<usize> = changed.iter().copied().collect();
        let mut covered = BTreeSet::new();
        for index in &changed {
            for probe in index.saturating_sub(1)..=index + 1 {
                if covered.insert(probe) {
                    for line in self.table_run(probe) {
                        covered.insert(line);
                        lines.insert(line);
                    }
                }
            }
        }
        for index in lines {
            if index < buffer.lines.len() {
                self.apply(buffer, env, index);
            }
        }
        self.refresh_tocs(buffer, env);
        self.refresh_task_blocks(buffer, env);
        self.refresh_script_blocks(buffer, env);
    }

    /// Znovu obarví všechny řádky bez nového rozboru (po změně barev, písma nebo režimu).
    pub fn restyle(&mut self, buffer: &mut Buffer, env: &Env) {
        for line in &mut buffer.lines {
            line.set_attrs_list(AttrsList::new(&env.family.attrs()));
        }
        self.reset(buffer.lines.len());
        self.rehighlight_lazy(buffer, env, 0, FIRST_WINDOW);
    }

    /// Znovu spočítá výšku řádků s obrázky (po změně šířky editoru). Vrací `true`, když nějaké jsou.
    pub fn refresh_images(&self, buffer: &mut Buffer, env: &Env) -> bool {
        // Výška obrázků, embedů a výstupů bloků (zalomený text) závisí na šířce.
        let lines: Vec<usize> = (0..self.marks.len().min(buffer.lines.len()))
            .filter(|line| {
                self.marks[*line].image.is_some()
                    || self.marks[*line].note_embed.is_some()
                    || self.script_blocks.contains_key(line)
            })
            .collect();
        for line in &lines {
            self.apply(buffer, env, *line);
        }
        // Zalomení řádků závisí na šířce, takže se přeměří i inline vzorce.
        let math_lines: Vec<usize> = (0..self.marks.len())
            .filter(|line| {
                !self.marks[*line].math.is_empty() || !self.marks[*line].images.is_empty()
            })
            .collect();
        for line in &math_lines {
            self.mark_math(*line);
        }
        // Zda se tabulka vejde, záleží na šířce.
        let headers: Vec<usize> = self.tables.keys().copied().collect();
        self.pending.borrow_mut().extend(headers);
        self.pending.borrow_mut().extend(
            self.spacing
                .iter()
                .filter(|(_, spacing)| spacing.is_none())
                .filter_map(|(line, _)| self.table_part(*line).map(|(header, _)| header)),
        );
        !lines.is_empty() || !math_lines.is_empty() || !self.pending.borrow().is_empty()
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
        self.unfold_around(buffer, env);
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
            self.mark_math(*line);
            self.apply(buffer, env, *line);
        }
        !changed.is_empty()
    }
}

/// Je řádek položkou seznamu (`-`, `*`, `+`, `1.`, `1)`)?
fn is_list_item(line: &str) -> bool {
    let rest = line.trim_start();
    if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
        return after.starts_with(' ') || after.is_empty();
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && rest[digits..].starts_with(['.', ')']) && rest[digits + 1..].starts_with(' ')
}

/// Šířka odsazení řádku (tabulátor jako čtyři mezery).
fn indent_of(line: &str) -> usize {
    line.chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}
