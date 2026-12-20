//! Zvýraznění Markdown syntaxe pro zdrojový režim editoru. Zvýrazňuje se po řádcích; mezi
//! řádky se přenáší jen [`State`] (frontmatter, blok kódu, matematika, komentář), takže po
//! úpravě stačí přepočítat změněné řádky a jít dál, jen dokud se stav na konci řádku mění
//! ([`Highlighter`]).

use std::ops::Range;

use crate::code::{self, Code, Token};
use crate::table::{TableLine, formula_line, table_line};

/// Druh textu pro obarvení.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Class {
    #[default]
    Text,
    /// Syntaktické značky: `#`, `**`, `-`, `>`, `|`, hranaté závorky u odkazů…
    Marker,
    Heading,
    Quote,
    /// Kód v řádku i v bloku, matematika.
    Code,
    Link,
    Tag,
    Highlight,
    Comment,
    Strike,
    Frontmatter,
    /// Odkaz na poznámku pod čarou `[^1]`, její definice a inline poznámka `^[text]`.
    Footnote,
    /// Metadata úkolu (`📅 2026-11-01`, `🔁 every week`, priorita…).
    TaskMeta,
    /// Úsek zvýrazněného kódu v bloku s jazykem (klíčové slovo, řetězec…).
    Token(Token),
}

/// Styl úseku: druh a tučné/kurzíva (kombinuje se s druhem, např. tučný nadpis).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub class: Class,
    pub bold: bool,
    pub italic: bool,
}

impl Style {
    const fn of(class: Class) -> Self {
        Self {
            class,
            bold: false,
            italic: false,
        }
    }
}

/// Úsek řádku (bajtové pozice v řádku) s jiným stylem než obyčejný text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub range: Range<usize>,
    pub style: Style,
}

/// Podbarvení úseku: `==text==` (výchozí barva) nebo `<mark style="background: #…">`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fill {
    /// Podbarvený text bez značek.
    pub range: Range<usize>,
    /// Text se značkami (`==…==`, `<mark …>…</mark>`).
    pub outer: Range<usize>,
    /// RGBA; `None` u `==text==` (barvu zvýraznění určuje téma).
    pub color: Option<[u8; 4]>,
}

/// Barevný text: `<span style="color: …">`, `<font color="…">`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tint {
    /// Obarvený text bez značek.
    pub range: Range<usize>,
    /// Text se značkami (`<span …>…</span>`).
    pub outer: Range<usize>,
    pub color: [u8; 4],
}

/// Tag `#projekt/podtag` na řádku (rozsah včetně `#`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagSpan {
    pub range: Range<usize>,
    /// Název bez `#`, např. `stav/hotovo`.
    pub name: String,
}

/// Inline vzorec `$…$` na řádku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathSpan {
    /// Rozsah včetně obou `$`.
    pub range: Range<usize>,
    /// LaTeX mezi `$`.
    pub latex: String,
}

/// Druh výskytu poznámky pod čarou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootnoteKind {
    /// Odkaz v textu `[^1]`.
    Reference,
    /// Definice na začátku řádku `[^1]:`.
    Definition,
    /// Inline poznámka `^[text]`.
    Inline,
}

/// Výskyt poznámky pod čarou na řádku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteSpan {
    pub range: Range<usize>,
    /// Identifikátor bez `[^` a `]` (u inline poznámky prázdný).
    pub id: String,
    pub kind: FootnoteKind,
}

/// Co se přenáší na další řádek.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Normal,
    Frontmatter,
    /// Ohrazený blok kódu: znak ohrady, její délka a zvýraznění jazyka (`None` u neznámého
    /// nebo chybějícího jazyka).
    Fence(char, usize, Option<Code>),
    /// Blok matematiky `$$`.
    Math,
    /// Víceřádkový komentář `%%`.
    Comment,
    /// Callout: další řádky uvozené `>` do něj patří.
    Callout,
    /// Za prázdným řádkem mimo seznam: odsazený řádek (4 mezery, tabulátor) tu začne blok kódu.
    AfterBlank,
    /// Odsazený blok kódu.
    Indented,
    /// Uvnitř seznamu (položka, pokračování, prázdný řádek mezi položkami): odsazený řádek
    /// tu kódem není.
    List,
}

impl State {
    /// Běžný tok textu (mimo bloky kódu, frontmatter, komentář a callout).
    fn is_flow(&self) -> bool {
        matches!(self, Self::Normal | Self::AfterBlank | Self::List)
    }
}

/// Výsledek rozboru řádku: barvy a to, co Live Preview mimo řádek s kurzorem skryje.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineMarks {
    pub segments: Vec<Segment>,
    /// Bajtové rozsahy značek, které Live Preview skryje (`**`, `#`, hranaté závorky…),
    /// seřazené a bez překryvů.
    pub hidden: Vec<Range<usize>>,
    /// Úroveň nadpisu (1–6), je-li řádek nadpis.
    pub heading: Option<u8>,
    /// Zaškrtávátko úkolu na řádku seznamu.
    pub task: Option<TaskBox>,
    /// Řádek je celý jeden obrázek (`![[obr.png|300]]`, `![alt](obr.png)`).
    pub image: Option<ImageEmbed>,
    /// Řádek je celý jeden embed poznámky nebo její části (`![[Poznámka#Nadpis]]`).
    pub note_embed: Option<NoteEmbed>,
    /// Blok, ke kterému řádek patří (čára, kód, frontmatter, callout).
    pub block: Option<LineBlock>,
    /// Jazyk bloku kódu z úvodní ohrady (`rust`), malými písmeny; jen u řádku `FenceOpen`.
    pub code_language: Option<String>,
    /// Podbarvené úseky (zvýraznění).
    pub fills: Vec<Fill>,
    /// Úseky s vlastní barvou textu.
    pub tints: Vec<Tint>,
    /// Tagy na řádku.
    pub tags: Vec<TagSpan>,
    /// Poznámky pod čarou na řádku.
    pub footnotes: Vec<FootnoteSpan>,
    /// Inline vzorce `$…$` (mimo kód).
    pub math: Vec<MathSpan>,
    /// Obrázky uvnitř řádku s dalším textem (`text ![[obr.png]] text`, UX-08). Řádek, který je
    /// celý jeden obrázek, je v `image` a tady nic nemá.
    pub images: Vec<ImageSpan>,
    /// Celý řádek je komentář `%% %%` (nebo prázdný řádek uvnitř víceřádkového); v čtení zmizí.
    pub comment_line: bool,
    /// Řádek může být řádkem tabulky (má svislice); zda tabulku tvoří, určí sousední řádky.
    pub table: Option<TableLine>,
    /// Řádek se vzorci tabulky `<!-- TBLFM: … -->`.
    pub table_formula: bool,
    /// Odrážka `-`, `*`, `+` položky seznamu (ne úkolu); Live Preview ji kreslí jako tečku.
    pub bullet: Option<Range<usize>>,
    /// Hloubka citace `>` (0 mimo citaci); Live Preview značky skryje a kreslí pruhy.
    pub quote: u8,
    /// Řádek odsazeného bloku kódu.
    pub indented_code: bool,
    /// Obyčejný odstavcový text: pod ním může být podtržení nadpisu (`===`, `---`).
    pub paragraph: bool,
    /// Podtržení nadpisu Setext; Live Preview řádek sbalí.
    pub setext_underline: bool,
}

/// Jazyk, pod kterým se vykresluje blok matematiky `$$…$$` (i ohrada ` ```math `).
pub const MATH_LANGUAGE: &str = "math";

/// Poznámka k bloku pluginu Obsidianu, když se ukazuje jako kód (` ```dataview `,
/// ` ```dataviewjs `): výsledek ukáže Live Preview se zapnutým modulem Deklarativní bloky
/// (ADR 0052). Ostatní jazyky dají `None`.
pub fn foreign_block_note(language: &str) -> Option<&'static str> {
    match language.trim().to_ascii_lowercase().as_str() {
        "dataview" | "dataviewjs" => Some("dotaz Dataview, výsledek s modulem Deklarativní bloky"),
        _ => None,
    }
}

/// Jazyk ohrady, kterou aplikace vykresluje jako diagram mermaid.
pub const MERMAID_LANGUAGE: &str = "mermaid";

/// Čím je řádek v blokovém prvku, který Live Preview vykresluje na místě.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineBlock {
    /// Vodorovná čára (`---`, `***`, `___`).
    Rule,
    /// Úvodní ohrada bloku kódu, řádky kódu a závěrečná ohrada.
    FenceOpen,
    Code,
    FenceClose,
    /// Úvodní ohrada frontmatteru, jeho řádky a závěrečná ohrada.
    FrontmatterStart,
    Frontmatter,
    FrontmatterEnd,
    /// První řádek calloutu `> [!typ]+ Titulek`.
    CalloutHeader {
        /// Typ malými písmeny (`note`, `warning`…).
        kind: String,
        /// Titulek, prázdný bez vlastního.
        title: String,
        fold: Fold,
    },
    /// Další řádky calloutu uvozené `>`.
    CalloutBody,
}

/// Sbalení calloutu podle znaménka za `]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    /// Bez znaménka: nesbaluje se.
    None,
    /// `-`: ve výchozím stavu sbalený.
    Closed,
    /// `+`: ve výchozím stavu rozbalený, ale jde sbalit.
    Open,
}

/// Obrázek, který tvoří celý řádek. Cíl je cesta nebo název souboru ve vaultu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageEmbed {
    /// Cíl odkazu bez kódování procent.
    pub target: String,
    /// Požadovaná šířka a výška v bodech (`|300`, `|300x200`).
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Obrázek uprostřed řádku: kde je ve zdroji a co se má vykreslit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageSpan {
    /// Bajtový rozsah celého zápisu (`![[…]]`, `![…](…)`).
    pub range: Range<usize>,
    pub embed: ImageEmbed,
}

/// Embed poznámky, sekce nebo bloku, který tvoří celý řádek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEmbed {
    /// Cíl bez `#…`; prázdný u `![[#Nadpis]]` (poznámka sama).
    pub target: String,
    pub heading: Option<String>,
    pub block: Option<String>,
}

/// Přípony příloh, které nejsou poznámky: `![[plán.pdf]]` se jako poznámka nevykresluje.
const ATTACHMENT_EXTENSIONS: [&str; 18] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "pdf", "mp3", "wav", "ogg", "m4a", "flac",
    "mp4", "webm", "mov", "mkv", "canvas",
];

/// Rozpozná řádek, který je jen `![[Poznámka]]`, `![[Poznámka#Nadpis]]` nebo `![[Poznámka#^blok]]`.
fn note_embed(line: &str) -> Option<NoteEmbed> {
    let inner = line.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("[[") || inner.contains("]]") {
        return None;
    }
    let reference = inner
        .split_once('|')
        .map_or(inner, |(reference, _)| reference);
    let (target, fragment) = match reference.split_once('#') {
        Some((target, fragment)) => (target.trim(), Some(fragment.trim())),
        None => (reference.trim(), None),
    };
    if target.is_empty() && fragment.is_none_or(str::is_empty) {
        return None;
    }
    let lower = target.to_lowercase();
    if lower
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ATTACHMENT_EXTENSIONS.contains(&ext))
    {
        return None;
    }
    let (heading, block) = match fragment.filter(|f| !f.is_empty()) {
        Some(fragment) => match fragment.strip_prefix('^') {
            Some(block) => (None, Some(block.to_owned())),
            None => (Some(fragment.to_owned()), None),
        },
        None => (None, None),
    };
    Some(NoteEmbed {
        target: target.to_owned(),
        heading,
        block,
    })
}

/// Přípony obrázků, které umí editor vykreslit (SVG přes `samar_render::svg`).
const IMAGE_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

/// Rozpozná řádek, který je jen obrázek: Obsidianův embed `![[obr.png|300x200]]` nebo
/// Markdown `![alt|300](cesta/obr.png)`. Adresa `http(s)://` se pozná bez ohledu na příponu
/// (stahuje ji aplikace jen se svolením), jiná schémata a jiné přípony ne.
fn image_embed(line: &str) -> Option<ImageEmbed> {
    let line = line.trim();
    let (target, hint) =
        if let Some(inner) = line.strip_prefix("![[").and_then(|l| l.strip_suffix("]]")) {
            if inner.contains("]]") || inner.contains("[[") {
                return None;
            }
            match inner.split_once('|') {
                // V tabulce se svislice escapuje: `![[obr.png\|100]]`.
                Some((target, rest)) => (
                    target.trim().trim_end_matches('\\').trim_end().to_owned(),
                    rest.rsplit('|').next().map(str::to_owned),
                ),
                None => (inner.trim().to_owned(), None),
            }
        } else {
            let rest = line.strip_prefix("![")?.strip_suffix(')')?;
            let (alt, dest) = rest.split_once("](")?;
            if alt.contains(']') || dest.contains(')') {
                return None;
            }
            let dest = dest.trim();
            // Titulek za mezerou (`obr.png "popis"`) se zahodí, `<…>` dovoluje mezery v cestě.
            let dest = match dest.strip_prefix('<') {
                Some(inner) => inner.split_once('>')?.0,
                None => dest.split(' ').next()?,
            };
            (
                crate::inline::percent_decode(dest),
                alt.rsplit_once('|').map(|(_, size)| size.to_owned()),
            )
        };
    let lower = target.to_lowercase();
    let remote = lower.starts_with("https://") || lower.starts_with("http://");
    if !remote {
        let extension = lower.rsplit_once('.')?.1;
        if target.contains("://") || !IMAGE_EXTENSIONS.contains(&extension) {
            return None;
        }
    }
    let (width, height) = hint.as_deref().map_or((None, None), image_size);
    Some(ImageEmbed {
        target,
        width,
        height,
    })
}

/// `300` nebo `300x200` (Obsidian).
fn image_size(hint: &str) -> (Option<u32>, Option<u32>) {
    let number = |text: &str| text.trim().parse::<u32>().ok().filter(|n| *n > 0);
    match hint.split_once('x') {
        Some((width, height)) => (number(width), number(height)),
        None => (number(hint), None),
    }
}

/// Zaškrtávátko úkolu `[ ]`, `[x]` nebo s vlastním stavem (`[/]`, `[-]`, `[?]`…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskBox {
    /// Bajtový rozsah `[`, znaku stavu a `]` v řádku.
    pub range: Range<usize>,
    /// Znak stavu.
    pub status: char,
}

impl TaskBox {
    /// Hotový úkol (`x` / `X`).
    pub fn checked(&self) -> bool {
        matches!(self.status, 'x' | 'X')
    }
}

/// Zvýrazní jeden řádek; `first` říká, zda je to první řádek dokumentu (frontmatter).
pub fn highlight_line(line: &str, state: State, first: bool) -> (Vec<Segment>, State) {
    let (marks, next) = analyze_line(line, state, first);
    (marks.segments, next)
}

/// Rozebere jeden řádek: zvýraznění, skrývané značky a nadpis; `first` říká, zda je to první
/// řádek dokumentu (frontmatter).
pub fn analyze_line(line: &str, state: State, first: bool) -> (LineMarks, State) {
    let mut paint = Paint::new(line);
    let mut table = None;
    let next = match state {
        State::Frontmatter => {
            paint.all(Class::Frontmatter);
            if matches!(line.trim_end(), "---" | "...") {
                paint.all(Class::Marker);
                paint.block = Some(LineBlock::FrontmatterEnd);
                State::Normal
            } else {
                if let Some(colon) = line.find(':') {
                    paint.range(0..colon + 1, Style::of(Class::Marker));
                }
                paint.block = Some(LineBlock::Frontmatter);
                State::Frontmatter
            }
        }
        State::Fence(mark, length, ref code) => {
            // Zvýrazněný kód má obyčejný text barvy editoru, nezvýrazněný barvu kódu.
            paint.all(if code.is_some() {
                Class::Text
            } else {
                Class::Code
            });
            match fence_of(line) {
                Some((m, l, rest)) if m == mark && l >= length && rest.trim().is_empty() => {
                    paint.all(Class::Marker);
                    paint.block = Some(LineBlock::FenceClose);
                    State::Normal
                }
                _ => {
                    paint.block = Some(LineBlock::Code);
                    match code {
                        Some(code) => {
                            let (tokens, next) = code.line(line);
                            for (range, token) in tokens {
                                paint.range(range, Style::of(Class::Token(token)));
                            }
                            State::Fence(mark, length, Some(next))
                        }
                        None => state.clone(),
                    }
                }
            }
        }
        State::Math => {
            paint.all(Class::Code);
            if line.trim() == "$$" {
                paint.all(Class::Marker);
                paint.block = Some(LineBlock::FenceClose);
                State::Normal
            } else {
                paint.block = Some(LineBlock::Code);
                State::Math
            }
        }
        State::Comment => match line.find("%%") {
            Some(end) => {
                paint.range(0..end + 2, Style::of(Class::Comment));
                paint.inline(end + 2, Style::default());
                State::Normal
            }
            None => {
                paint.all(Class::Comment);
                State::Comment
            }
        },
        State::Normal | State::AfterBlank | State::List | State::Indented
            if matches!(state, State::AfterBlank | State::Indented)
                || (first && state == State::Normal) =>
        {
            if indent_width(line) >= 4 && !line.trim().is_empty() {
                paint.all(Class::Code);
                paint.indented_code = true;
                State::Indented
            } else {
                flow_line(line, first, &state, &mut paint, &mut table)
            }
        }
        State::Normal | State::AfterBlank | State::List | State::Indented => {
            flow_line(line, first, &state, &mut paint, &mut table)
        }
        State::Callout if line.trim_start().starts_with('>') => {
            paint.in_callout = true;
            let next = normal_line(line, false, &mut paint);
            // Značka `>` se v Live Preview skryje; mezera za ní zůstane jako odsazení od pruhu.
            let indent = line.len() - line.trim_start().len();
            paint.hide(indent..indent + 1);
            paint.block = Some(LineBlock::CalloutBody);
            if next == State::Normal {
                State::Callout
            } else {
                next
            }
        }
        State::Callout => normal_line(line, false, &mut paint),
    };
    let mut marks = paint.finish();
    marks.table = table;
    if state.is_flow() && formula_line(line).is_some() {
        marks.table_formula = true;
        marks.segments = vec![Segment {
            range: 0..line.len(),
            style: Style::of(Class::Comment),
        }];
    }
    if state == State::Comment && line.trim().is_empty() {
        marks.comment_line = true;
    }
    marks.paragraph = state.is_flow()
        && next.is_flow()
        && !line.trim().is_empty()
        && indent_width(line) < 4
        && marks.block.is_none()
        && marks.heading.is_none()
        && marks.task.is_none()
        && marks.bullet.is_none()
        && !matches!(next, State::List)
        && marks.quote == 0
        && marks.table.is_none()
        && !marks.table_formula
        && !is_reference_definition(line);
    if state.is_flow() && next != State::Indented {
        marks.image = image_embed(line);
        marks.note_embed = note_embed(line);
        if marks.block == Some(LineBlock::FenceOpen) {
            marks.code_language = if line.trim() == "$$" {
                // Blok matematiky se vykresluje jako blok jazyka `math` (ADR 0033).
                Some(MATH_LANGUAGE.to_owned())
            } else {
                fence_of(line).and_then(|(_, _, info)| code::language(info))
            };
        }
    }
    if marks.image.is_some() || marks.note_embed.is_some() {
        marks.paragraph = false;
    }
    // Obrázek, který tvoří celý řádek, se kreslí místo řádku (`image`), ne uvnitř textu.
    // Obrázky v buňkách tabulky zůstávají: editor je kreslí uvnitř vykreslené tabulky.
    if marks.image.is_some() || !state.is_flow() || marks.block.is_some() {
        marks.images.clear();
    }
    (marks, next)
}

/// Řádek v běžném toku textu: rozbor, tabulka a stav pro další řádek (prázdný řádek, seznam).
fn flow_line(
    line: &str,
    first: bool,
    state: &State,
    paint: &mut Paint,
    table: &mut Option<TableLine>,
) -> State {
    let next = normal_line(line, first, paint);
    if next == State::Normal && paint.block.is_none() && paint.heading.is_none() {
        *table = table_line(line);
    }
    if let Some(row) = table.as_ref() {
        if row.is_delimiter() {
            paint.all(Class::Marker);
        } else {
            let plain: Vec<usize> = row
                .pipes
                .iter()
                .copied()
                .filter(|pipe| paint.is_plain(*pipe))
                .collect();
            for pipe in plain {
                paint.range(pipe..pipe + 1, Style::of(Class::Marker));
            }
        }
    }
    if next != State::Normal {
        return next;
    }
    let blank = line.trim().is_empty();
    let in_list = matches!(state, State::List);
    if paint.list || (in_list && (blank || line.starts_with([' ', '\t']))) {
        State::List
    } else if blank {
        State::AfterBlank
    } else {
        State::Normal
    }
}

/// Šířka odsazení řádku (tabulátor do další čtyřky).
fn indent_width(line: &str) -> usize {
    let mut width = 0;
    for c in line.chars() {
        match c {
            ' ' => width += 1,
            '\t' => width += 4 - width % 4,
            _ => break,
        }
    }
    width
}

/// Definice odkazu `[název]: adresa` (ne poznámka pod čarou `[^1]:`).
fn is_reference_definition(line: &str) -> bool {
    reference_definition(line).is_some()
}

/// Rozsah štítku včetně `]:` a adresy u definice odkazu `[název]: adresa "titulek"`.
fn reference_definition(line: &str) -> Option<(Range<usize>, Range<usize>)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 || !line[indent..].starts_with('[') || line[indent..].starts_with("[^") {
        return None;
    }
    let close = line[indent..].find("]:")? + indent;
    let label = &line[indent + 1..close];
    if label.trim().is_empty() || label.contains(['[', ']']) {
        return None;
    }
    let rest = &line[close + 2..];
    let url_start = close + 2 + (rest.len() - rest.trim_start().len());
    let url = line[url_start..].split_whitespace().next()?;
    Some((indent..close + 2, url_start..url_start + url.len()))
}

/// Podtržení nadpisu Setext: `===` dá úroveň 1, `---` úroveň 2 (odsazení nejvýš 3 mezery).
pub fn setext_underline(line: &str) -> Option<u8> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let trimmed = trimmed.trim_end();
    let first = trimmed.chars().next()?;
    let level = match first {
        '=' => 1,
        '-' => 2,
        _ => return None,
    };
    trimmed.chars().all(|c| c == first).then_some(level)
}

/// Rozbor odstavcového řádku jako nadpisu Setext dané úrovně.
fn setext_heading(line: &str, level: u8) -> LineMarks {
    let mut paint = Paint::new(line);
    let indent = line.len() - line.trim_start().len();
    let base = Style {
        class: Class::Heading,
        bold: true,
        italic: false,
    };
    paint.heading = Some(level);
    paint.range(indent..line.len(), base);
    paint.inline(indent, base);
    paint.finish()
}

/// Odstavcový řádek, pod kterým je podtržení, se ukáže jako nadpis; jinak beze změny.
fn setext_or(line: &str, marks: LineMarks, next: Option<&str>) -> LineMarks {
    match next.and_then(setext_underline) {
        Some(level) if marks.paragraph => setext_heading(line, level),
        _ => marks,
    }
}

/// Rozbor podtržení nadpisu Setext: značka, kterou Live Preview skryje.
fn setext_rule(line: &str) -> LineMarks {
    let mut paint = Paint::new(line);
    paint.all(Class::Marker);
    paint.hide(0..line.len());
    let mut marks = paint.finish();
    marks.setext_underline = true;
    marks
}

/// Běžný řádek mimo speciální bloky; vrací stav pro další řádek.
fn normal_line(line: &str, first: bool, paint: &mut Paint) -> State {
    if first && line.trim_end() == "---" {
        paint.all(Class::Marker);
        paint.block = Some(LineBlock::FrontmatterStart);
        return State::Frontmatter;
    }
    if let Some((mark, length, info)) = fence_of(line) {
        paint.all(Class::Marker);
        paint.block = Some(LineBlock::FenceOpen);
        return State::Fence(mark, length, Code::for_info(info));
    }
    if line.trim() == "$$" {
        paint.all(Class::Marker);
        paint.block = Some(LineBlock::FenceOpen);
        return State::Math;
    }
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();

    // Nadpis.
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && indent < 4 {
        let after = &trimmed[hashes..];
        if after.is_empty() || after.starts_with(' ') {
            paint.range(indent..indent + hashes, Style::of(Class::Marker));
            paint.hide(indent..indent + hashes + usize::from(after.starts_with(' ')));
            paint.heading = u8::try_from(hashes).ok();
            let base = Style {
                class: Class::Heading,
                bold: true,
                italic: false,
            };
            paint.range(indent + hashes..line.len(), base);
            paint.inline(indent + hashes, base);
            return State::Normal;
        }
    }
    // Vodorovná čára.
    if is_rule(trimmed) {
        paint.all(Class::Marker);
        paint.block = Some(LineBlock::Rule);
        return State::Normal;
    }
    let mut start = indent;
    let mut base = Style::default();
    // Citace a callouty.
    if trimmed.starts_with('>') {
        let mut i = indent;
        let mut depth = 0;
        while line[i..].starts_with('>') {
            paint.range(i..i + 1, Style::of(Class::Marker));
            i += 1;
            depth += 1;
            while line[i..].starts_with(' ') {
                i += 1;
            }
        }
        start = i;
        base = Style::of(Class::Quote);
        let callout = line[start..].starts_with("[!") && line[start..].contains(']');
        if !callout && !paint.in_callout {
            // Citace: značky `>` se skryjí a místo nich se kreslí pruhy; mezery za nimi
            // zůstanou jako odsazení od pruhu.
            for (offset, c) in line[indent..start].char_indices() {
                if c == '>' {
                    paint.hide(indent + offset..indent + offset + 1);
                }
            }
            paint.quote = u8::try_from(depth).unwrap_or(u8::MAX);
        }
        if line[start..].starts_with("[!")
            && let Some(close) = line[start..].find(']')
        {
            paint.range(start..start + close + 1, Style::of(Class::Highlight));
            paint.range(start + close + 1..line.len(), base);
            paint.inline(start + close + 1, base);
            if depth == 1 {
                paint.block = Some(callout_header(&line[start..], close));
                return State::Callout;
            }
            return State::Normal;
        }
        paint.range(start..line.len(), base);
    }
    // Odrážka, číslování a zaškrtávátko.
    start = list_marker(line, start, paint);
    if line.trim_start().starts_with('|') {
        paint.inline(start, base);
        // Svislice tabulky jsou značky.
        for (i, c) in line.char_indices() {
            if c == '|' && paint.is_plain(i) {
                paint.range(i..i + 1, Style::of(Class::Marker));
            }
        }
        return State::Normal;
    }
    // Definice odkazu `[název]: adresa`: štítek jako značka, adresa jako odkaz.
    if let Some((label, url)) = reference_definition(line) {
        paint.range(label, Style::of(Class::Marker));
        paint.range(url.clone(), Style::of(Class::Link));
        paint.range(url.end..line.len(), Style::of(Class::Marker));
        return State::Normal;
    }
    // Definice poznámky pod čarou `[^1]:`.
    if line[start..].starts_with("[^")
        && let Some(close) = line[start..].find("]:")
    {
        paint.range(start..start + close + 2, Style::of(Class::Footnote));
        paint.footnotes.push(FootnoteSpan {
            range: start..start + close + 2,
            id: line[start + 2..start + close].to_owned(),
            kind: FootnoteKind::Definition,
        });
        start += close + 2;
    }
    // Hotový a zrušený úkol je přeškrtnutý (tlumený); metadata úkolu jsou tlumená.
    let closed = paint
        .task
        .as_ref()
        .is_some_and(|task| matches!(task.status, 'x' | 'X' | '-'));
    if closed {
        base = Style::of(Class::Strike);
        paint.range(start..line.len(), base);
    }
    // Komentář `%%` otevřený na řádku a nezavřený.
    paint.inline(start, base);
    if paint.task.is_some() && !closed {
        task_metadata(line, start, base, paint);
    }
    if let Some(open) = unclosed_comment(line, &paint.skip_code(start)) {
        paint.range(open..line.len(), Style::of(Class::Comment));
        return State::Comment;
    }
    State::Normal
}

/// Hlavička calloutu z textu od `[!`; `close` je pozice `]`.
fn callout_header(rest: &str, close: usize) -> LineBlock {
    let kind = rest[2..close]
        .split('|')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let after = &rest[close + 1..];
    let (fold, title) = match after.chars().next() {
        Some('-') => (Fold::Closed, &after[1..]),
        Some('+') => (Fold::Open, &after[1..]),
        _ => (Fold::None, after),
    };
    LineBlock::CalloutHeader {
        kind,
        title: title.trim().to_owned(),
        fold,
    }
}

/// Ohrazení bloku kódu: znak, délka (alespoň 3), zbytek řádku. Odsazení nejvýše 3 mezery.
fn fence_of(line: &str) -> Option<(char, usize, &str)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let mark = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = trimmed.chars().take_while(|c| *c == mark).count();
    let rest = &trimmed[length..];
    // Informační řetězec zahajující ohrady z `` ` `` nesmí obsahovat `` ` ``.
    (length >= 3 && !(mark == '`' && rest.contains('`'))).then_some((mark, length, rest))
}

fn is_rule(trimmed: &str) -> bool {
    let symbols: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    symbols.len() >= 3
        && symbols
            .chars()
            .all(|c| c == symbols.chars().next().unwrap_or(' '))
        && matches!(symbols.chars().next(), Some('-' | '*' | '_'))
}

/// Obarví odrážku nebo číslo a zaškrtávátko od `start`; vrací pozici za nimi.
fn list_marker(line: &str, start: usize, paint: &mut Paint) -> usize {
    let rest = &line[start..];
    let bullet = rest.starts_with(['-', '*', '+']) && rest[1..].starts_with(' ');
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = (1..=9).contains(&digits)
        && rest[digits..].starts_with(['.', ')'])
        && rest[digits + 1..].starts_with(' ');
    let width = if bullet {
        1
    } else if numbered {
        digits + 1
    } else {
        return start;
    };
    paint.range(start..start + width, Style::of(Class::Marker));
    paint.list = true;
    if bullet {
        paint.bullet = Some(start..start + 1);
    }
    let mut end = start + width + 1;
    let mut chars = line[end..].chars();
    if chars.next() == Some('[')
        && let Some(status) = chars.next().filter(|c| !matches!(c, ']' | '\t'))
        && chars.next() == Some(']')
        && matches!(chars.next(), None | Some(' ' | '\t'))
    {
        let width = 2 + status.len_utf8();
        paint.range(end..end + width, Style::of(Class::Marker));
        // Úkol ukáže místo odrážky zaškrtávátko, které se kreslí přes `[ ]`.
        paint.hide(start..start + width_of_marker(line, start) + 1);
        paint.task = Some(TaskBox {
            range: end..end + width,
            status,
        });
        paint.bullet = None;
        end += width;
    }
    end
}

/// Šířka odrážky nebo čísla s tečkou na pozici `start`.
fn width_of_marker(line: &str, start: usize) -> usize {
    let rest = &line[start..];
    if rest.starts_with(['-', '*', '+']) {
        1
    } else {
        rest.bytes().take_while(u8::is_ascii_digit).count() + 1
    }
}

/// Značky metadat úkolu; u dat se obarví i datum, u `🔁` a `⛔` text do další značky.
const TASK_MARKERS: [&str; 14] = [
    "📅", "⏳", "🛫", "➕", "✅", "❌", "🔁", "🆔", "⛔", "🔺", "⏫", "🔼", "🔽", "⏬",
];

/// Obarví metadata úkolu za zaškrtávátkem (od `start`) mimo kód a odkazy.
fn task_metadata(line: &str, start: usize, base: Style, paint: &mut Paint) {
    let free = |paint: &Paint, i: usize| paint.styles.get(i).is_some_and(|s| *s == base);
    let mut marks: Vec<(usize, &str)> = TASK_MARKERS
        .iter()
        .flat_map(|marker| line[start..].match_indices(marker))
        .map(|(at, marker)| (start + at, marker))
        .filter(|(at, _)| free(paint, *at))
        .collect();
    marks.sort_unstable();
    for (n, (at, marker)) in marks.iter().enumerate() {
        let limit = marks.get(n + 1).map_or(line.len(), |m| m.0);
        let mut end = at + marker.len();
        if line[end..].starts_with('\u{fe0f}') {
            end += '\u{fe0f}'.len_utf8();
        }
        let rest = &line[end..limit];
        let value = rest.trim_start();
        let skipped = rest.len() - value.len();
        end += match *marker {
            "🔁" | "⛔" => rest.trim_end().len(),
            "🔺" | "⏫" | "🔼" | "🔽" | "⏬" => 0,
            _ => skipped + value.split_whitespace().next().map_or(0, str::len),
        };
        let range = *at..end;
        if (range.start..range.end).all(|i| free(paint, i)) {
            paint.range(range, Style::of(Class::TaskMeta));
        }
    }
}

/// Začátek `%%`, který se na řádku neuzavře (mimo kód).
fn unclosed_comment(line: &str, plain: &[bool]) -> Option<usize> {
    let mut open: Option<usize> = None;
    let mut i = 0;
    while let Some(found) = line[i..].find("%%") {
        let at = i + found;
        i = at + 2;
        if !plain.get(at).copied().unwrap_or(true) {
            continue;
        }
        open = match open {
            Some(_) => None,
            None => Some(at),
        };
    }
    open
}

/// Malířské plátno nad řádkem: styl každého bajtu.
struct Paint<'a> {
    line: &'a str,
    styles: Vec<Style>,
    /// Bajty, které zabírá kód v řádku (v něm se nehledají další konstrukce).
    code: Vec<bool>,
    /// Bajty značek, které se v Live Preview skryjí.
    hidden: Vec<bool>,
    heading: Option<u8>,
    task: Option<TaskBox>,
    block: Option<LineBlock>,
    fills: Vec<Fill>,
    tints: Vec<Tint>,
    tags: Vec<TagSpan>,
    footnotes: Vec<FootnoteSpan>,
    math: Vec<MathSpan>,
    images: Vec<ImageSpan>,
    /// Řádek je položka seznamu.
    list: bool,
    bullet: Option<Range<usize>>,
    quote: u8,
    indented_code: bool,
    /// Řádek těla calloutu: `>` patří calloutu, ne citaci.
    in_callout: bool,
}

impl<'a> Paint<'a> {
    fn new(line: &'a str) -> Self {
        Self {
            line,
            styles: vec![Style::default(); line.len()],
            code: vec![false; line.len()],
            hidden: vec![false; line.len()],
            heading: None,
            task: None,
            block: None,
            fills: Vec::new(),
            tints: Vec::new(),
            tags: Vec::new(),
            footnotes: Vec::new(),
            math: Vec::new(),
            images: Vec::new(),
            list: false,
            bullet: None,
            quote: 0,
            indented_code: false,
            in_callout: false,
        }
    }

    /// Označí značky, které Live Preview skryje.
    fn hide(&mut self, range: Range<usize>) {
        let end = range.end.min(self.hidden.len());
        if range.start < end {
            self.hidden[range.start..end].fill(true);
        }
    }

    fn all(&mut self, class: Class) {
        let style = Style::of(class);
        self.styles.fill(style);
    }

    fn range(&mut self, range: Range<usize>, style: Style) {
        let end = range.end.min(self.styles.len());
        if range.start < end {
            self.styles[range.start..end].fill(style);
        }
    }

    fn is_plain(&self, index: usize) -> bool {
        self.styles.get(index) == Some(&Style::default())
    }

    fn skip_code(&self, _from: usize) -> Vec<bool> {
        self.code.iter().map(|code| !code).collect()
    }

    /// Obarví inline konstrukce v části řádku od `from`; `base` je styl okolního textu.
    fn inline(&mut self, from: usize, base: Style) {
        let end = self.line.len();
        self.scan(from, end, base);
    }

    fn scan(&mut self, from: usize, to: usize, base: Style) {
        let line = self.line;
        let bytes = line.as_bytes();
        let mut i = from;
        while i < to {
            let c = bytes[i];
            match c {
                b'\\' => {
                    // `\*` ukáže jen `*`: zpětné lomítko před interpunkcí se skryje.
                    if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) {
                        self.range(i..i + 1, Style::of(Class::Marker));
                        self.hide(i..i + 1);
                    }
                    i += 2;
                }
                b'h' | b'H' | b'w' | b'W' if self.bare_url(i, to) > i => {
                    let end = self.bare_url(i, to);
                    self.range(i..end, Style::of(Class::Link));
                    i = end;
                }
                b'`' => {
                    let run = bytes[i..to].iter().take_while(|b| **b == b'`').count();
                    let fence = "`".repeat(run);
                    match line[i + run..to].find(&fence) {
                        Some(found) => {
                            let end = i + run + found + run;
                            self.range(i..end, Style::of(Class::Code));
                            self.code[i..end].fill(true);
                            self.hide(i..i + run);
                            self.hide(end - run..end);
                            i = end;
                        }
                        None => i += run,
                    }
                }
                b'$' if line[i..to].starts_with('$') && !line[i + 1..to].starts_with(' ') => {
                    // Matematika v řádku `$x$`; cena `5 $` s mezerou za `$` se nebere.
                    match line[i + 1..to].find('$') {
                        Some(found) if found > 0 && !line[i + 1..i + 1 + found].ends_with(' ') => {
                            let end = i + found + 2;
                            self.range(i..end, Style::of(Class::Code));
                            self.code[i..end].fill(true);
                            self.math.push(MathSpan {
                                range: i..end,
                                latex: line[i + 1..end - 1].to_owned(),
                            });
                            i = end;
                        }
                        _ => i += 1,
                    }
                }
                b'[' if line[i..to].starts_with("[^") => i = self.footnote(i, to, base),
                b'^' if line[i..to].starts_with("^[") => i = self.inline_footnote(i, to),
                b'<' if line[i..to].starts_with("<%") && line[i + 2..to].contains("%>") => {
                    // Příkaz Templateru `<% tp.date.now() %>`: Samar ho nevykonává, ukáže ho jako kód.
                    let end = i + 2 + line[i + 2..to].find("%>").unwrap_or_default() + 2;
                    self.range(i..end, Style::of(Class::Code));
                    self.code[i..end].fill(true);
                    i = end;
                }
                b'<' if self.autolink(i, to) > i => {
                    let end = self.autolink(i, to);
                    self.range(i..end, Style::of(Class::Link));
                    self.range(i..i + 1, Style::of(Class::Marker));
                    self.range(end - 1..end, Style::of(Class::Marker));
                    self.hide(i..i + 1);
                    self.hide(end - 1..end);
                    i = end;
                }
                b'<' => i = self.html_span(i, to, base),
                b'[' | b'!' => i = self.link(i, to, base),
                b'=' if line[i..to].starts_with("==") => {
                    i = self.pair(i, to, "==", Style::of(Class::Highlight), base);
                }
                b'~' if line[i..to].starts_with("~~") => {
                    i = self.pair(i, to, "~~", Style::of(Class::Strike), base);
                }
                b'%' if line[i..to].starts_with("%%") => match line[i + 2..to].find("%%") {
                    Some(found) => {
                        let end = i + 2 + found + 2;
                        self.range(i..end, Style::of(Class::Comment));
                        i = end;
                    }
                    None => i += 2,
                },
                b'*' | b'_' => i = self.emphasis(i, to, base),
                b'#' if self.tag_at(i, to) > i => {
                    let end = self.tag_at(i, to);
                    self.range(i..end, Style::of(Class::Tag));
                    self.tags.push(TagSpan {
                        range: i..end,
                        name: line[i + 1..end].to_owned(),
                    });
                    i = end;
                }
                b'^' if self.block_id_at(i, to) => {
                    self.range(i..to, Style::of(Class::Marker));
                    i = to;
                }
                _ => i += 1,
            }
            // Přeskočení vícebajtového znaku neleží na hranici, proto vždy dorovnáme.
            while i < to && !line.is_char_boundary(i) {
                i += 1;
            }
        }
    }

    /// Wikilink, embed a Markdown odkaz; vrací pozici za konstrukcí (nebo `i + 1`).
    fn link(&mut self, i: usize, to: usize, base: Style) -> usize {
        let line = self.line;
        let embed = line[i..to].starts_with("![[");
        let wiki = embed || line[i..to].starts_with("[[");
        if wiki {
            let open = i + if embed { 3 } else { 2 };
            if let Some(found) = line[open..to].find("]]") {
                let end = open + found + 2;
                self.range(i..end, Style::of(Class::Link));
                if embed {
                    self.image(i..end);
                } else {
                    // `[[cíl|text]]` ukáže jen text, `[[cíl]]` jen cíl.
                    let target = &line[open..open + found];
                    let shown = target.find('|').map_or(open, |bar| open + bar + 1);
                    self.hide(i..shown);
                    self.hide(end - 2..end);
                }
                return end;
            }
            return i + 1;
        }
        let bracket = if line[i..to].starts_with("![") {
            i + 1
        } else {
            i
        };
        if !line[bracket..to].starts_with('[') {
            return i + 1;
        }
        // `[text][štítek]` a `[text][]`: odkaz přes definici `[štítek]: adresa`.
        if let Some(close) = line[bracket + 1..to].find("][") {
            let text_end = bracket + 1 + close;
            let text = &line[bracket + 1..text_end];
            if let Some(label) = line[text_end + 2..to].find(']')
                && !text.contains(['[', ']'])
                && !line[text_end + 2..text_end + 2 + label].contains('[')
            {
                let end = text_end + 2 + label + 1;
                self.range(i..end, Style::of(Class::Link));
                self.range(text_end..end, Style::of(Class::Marker));
                if bracket == i {
                    self.hide(i..i + 1);
                    self.hide(text_end..end);
                }
                self.scan(bracket + 1, text_end, Style::of(Class::Link));
                return end;
            }
        }
        // `[text](cíl)`; závorky v adrese se párují (`…/Rust_(jazyk))`), `<…>` smí mít mezery.
        if let Some(close) = line[bracket + 1..to].find("](") {
            let text_end = bracket + 1 + close;
            if let Some(paren) = destination_end(&line[text_end + 2..to]) {
                let end = text_end + 2 + paren + 1;
                self.range(i..end, Style::of(Class::Link));
                self.range(text_end..end, Style::of(Class::Marker));
                if bracket == i {
                    self.hide(i..i + 1);
                    self.hide(text_end..end);
                }
                self.scan(bracket + 1, text_end, Style::of(Class::Link));
                if bracket > i {
                    self.image(i..end);
                }
                let _ = base;
                return end;
            }
        }
        i + 1
    }

    /// Zapamatuje obrázek v řádku, je-li zápis na `range` obrázek, který umí editor vykreslit.
    fn image(&mut self, range: Range<usize>) {
        if let Some(embed) = image_embed(&self.line[range.clone()]) {
            self.images.push(ImageSpan { range, embed });
        }
    }

    /// Konec autolinku `<https://…>` nebo `<adresa@domena.cz>` začínajícího na `i`, jinak `i`.
    fn autolink(&self, i: usize, to: usize) -> usize {
        let line = self.line;
        let Some(close) = line[i + 1..to].find('>') else {
            return i;
        };
        let inner = &line[i + 1..i + 1 + close];
        if inner.is_empty() || inner.contains(|c: char| c.is_whitespace() || c == '<') {
            return i;
        }
        let scheme = inner.split_once(':').map(|(scheme, _)| scheme);
        let uri = scheme.is_some_and(|scheme| {
            (2..=32).contains(&scheme.len())
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        });
        let email = !uri
            && inner.split_once('@').is_some_and(|(user, domain)| {
                !user.is_empty() && domain.contains('.') && !domain.starts_with('.')
            });
        if uri || email { i + 1 + close + 1 } else { i }
    }

    /// Konec holé adresy `https://…`, `http://…` nebo `www.…` začínající na `i`, jinak `i`.
    /// Interpunkce na konci a nepárová `)` do adresy nepatří.
    fn bare_url(&self, i: usize, to: usize) -> usize {
        let line = self.line;
        let rest = &line[i..to];
        let lower = rest.get(..8).unwrap_or(rest).to_ascii_lowercase();
        let prefix = ["https://", "http://", "www."]
            .into_iter()
            .find(|prefix| lower.starts_with(prefix));
        let Some(prefix) = prefix else {
            return i;
        };
        if line[..i]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '/' | '.' | '@' | '<' | '(' | '['))
        {
            return i;
        }
        let mut end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`'))
            .unwrap_or(rest.len());
        loop {
            let url = &rest[..end];
            let last = url.chars().next_back();
            let unbalanced =
                last == Some(')') && url.matches('(').count() < url.matches(')').count();
            if last.is_some_and(|c| {
                matches!(
                    c,
                    '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '*' | '_' | '~'
                )
            }) || unbalanced
            {
                end -= 1;
            } else {
                break;
            }
        }
        if end <= prefix.len() {
            return i;
        }
        i + end
    }

    /// Dvojice `open`…`open` (zvýraznění, přeškrtnutí).
    fn pair(&mut self, i: usize, to: usize, mark: &str, style: Style, base: Style) -> usize {
        let line = self.line;
        let inner = i + mark.len();
        match line[inner..to].find(mark) {
            Some(found) if found > 0 => {
                let end = inner + found + mark.len();
                self.range(i..end, style);
                self.hide(i..inner);
                self.hide(end - mark.len()..end);
                if mark == "==" {
                    self.fills.push(Fill {
                        range: inner..inner + found,
                        outer: i..end,
                        color: None,
                    });
                }
                self.scan(
                    inner,
                    inner + found,
                    Style {
                        bold: base.bold,
                        italic: base.italic,
                        ..style
                    },
                );
                end
            }
            _ => i + mark.len(),
        }
    }

    /// Odkaz na poznámku pod čarou `[^id]`; vrací pozici za ním (nebo `i + 1`).
    fn footnote(&mut self, i: usize, to: usize, base: Style) -> usize {
        let _ = base;
        let line = self.line;
        let Some(close) = line[i + 2..to].find(']') else {
            return i + 1;
        };
        let id = &line[i + 2..i + 2 + close];
        if id.is_empty() || id.contains(char::is_whitespace) || id.contains('[') {
            return i + 1;
        }
        let end = i + 2 + close + 1;
        self.range(i..end, Style::of(Class::Footnote));
        self.hide(i..i + 2);
        self.hide(end - 1..end);
        self.footnotes.push(FootnoteSpan {
            range: i..end,
            id: id.to_owned(),
            kind: FootnoteKind::Reference,
        });
        end
    }

    /// Inline poznámka `^[text]`; vrací pozici za ní (nebo `i + 1`).
    fn inline_footnote(&mut self, i: usize, to: usize) -> usize {
        let line = self.line;
        let mut depth = 0usize;
        for (offset, c) in line[i + 1..to].char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        let end = i + 1 + offset + 1;
                        if end - i <= 3 {
                            return i + 1;
                        }
                        self.range(i..end, Style::of(Class::Footnote));
                        self.footnotes.push(FootnoteSpan {
                            range: i..end,
                            id: String::new(),
                            kind: FootnoteKind::Inline,
                        });
                        return end;
                    }
                }
                _ => {}
            }
        }
        i + 1
    }

    /// `<mark style="background: …">`, `<span style="color: …">` a `<font color="…">` s obsahem
    /// na tomtéž řádku; vrací pozici za koncovou značkou (nebo `i + 1`).
    fn html_span(&mut self, i: usize, to: usize, base: Style) -> usize {
        let line = self.line;
        let Some(open_len) = line[i..to].find('>') else {
            return i + 1;
        };
        let open_end = i + open_len + 1;
        let tag = &line[i..open_end];
        if matches!(
            tag.to_ascii_lowercase().as_str(),
            "<br>" | "<br/>" | "<br />"
        ) {
            // Zlom řádku se neskrývá, jen ztlumí: bez něj by se slova slila.
            self.range(i..open_end, Style::of(Class::Marker));
            return open_end;
        }
        if let Some((name, style)) = html_format_tag(tag, base) {
            let closing = format!("</{name}>");
            let lower = line[open_end..to].to_ascii_lowercase();
            let Some(found) = lower.find(&closing) else {
                return i + 1;
            };
            let close_start = open_end + found;
            let end = close_start + closing.len();
            self.range(i..open_end, Style::of(Class::Marker));
            self.range(close_start..end, Style::of(Class::Marker));
            self.hide(i..open_end);
            self.hide(close_start..end);
            self.range(open_end..close_start, style);
            if style.class == Class::Code {
                self.code[open_end..close_start].fill(true);
            } else {
                self.scan(open_end, close_start, style);
            }
            return end;
        }
        let Some((name, color)) = html_open_tag(tag) else {
            // Jiná značka HTML (`<div style="… #00aa00">`): uvnitř nejsou tagy ani formát
            // (UX-14). Text za ní se rozebírá dál.
            return if is_html_tag(tag) { open_end } else { i + 1 };
        };
        let closing = format!("</{name}>");
        let Some(found) = line[open_end..to].find(&closing) else {
            return i + 1;
        };
        let close_start = open_end + found;
        let end = close_start + closing.len();
        self.range(i..open_end, Style::of(Class::Marker));
        self.range(close_start..end, Style::of(Class::Marker));
        self.hide(i..open_end);
        self.hide(close_start..end);
        let inner = open_end..close_start;
        match name {
            "mark" => self.fills.push(Fill {
                range: inner.clone(),
                outer: i..end,
                color: Some(color),
            }),
            _ => self.tints.push(Tint {
                range: inner.clone(),
                outer: i..end,
                color,
            }),
        }
        self.scan(inner.start, inner.end, base);
        end
    }

    /// Tučné (`**`, `__`) a kurzíva (`*`, `_`).
    fn emphasis(&mut self, i: usize, to: usize, base: Style) -> usize {
        let line = self.line;
        let bytes = line.as_bytes();
        let mark = bytes[i];
        let run = bytes[i..to].iter().take_while(|b| **b == mark).count();
        let width = if run >= 3 { 3 } else { run };
        let delimiter = &line[i..i + width];
        let inner = i + width;
        let next = line[inner..to].chars().next();
        if next.is_none_or(char::is_whitespace) {
            return i + run;
        }
        // `_` uvnitř slova (snake_case) kurzívou není.
        let previous = line[..i].chars().next_back();
        if mark == b'_' && previous.is_some_and(char::is_alphanumeric) {
            return i + run;
        }
        let mut search = inner;
        while let Some(found) = line[search..to].find(delimiter) {
            let close = search + found;
            let before = line[..close].chars().next_back();
            let after = line[close + width..to].chars().next();
            let closes = close > inner
                && before.is_some_and(|c| !c.is_whitespace())
                && !(mark == b'_' && after.is_some_and(char::is_alphanumeric))
                // U jednoduché hvězdičky nesmí zavírat část `**`.
                && !(width == 1 && line[close + 1..to].starts_with(delimiter));
            if closes {
                let style = Style {
                    bold: base.bold || width >= 2,
                    italic: base.italic || width != 2,
                    class: base.class,
                };
                self.range(i..i + width, Style::of(Class::Marker));
                self.range(close..close + width, Style::of(Class::Marker));
                self.hide(i..inner);
                self.hide(close..close + width);
                self.range(inner..close, style);
                self.scan(inner, close, style);
                return close + width;
            }
            search = close + width;
        }
        i + run
    }

    /// Konec tagu `#tag` začínajícího na `i`, jinak `i`.
    fn tag_at(&self, i: usize, to: usize) -> usize {
        let line = self.line;
        let previous = line[..i].chars().next_back();
        if previous.is_some_and(|c| !c.is_whitespace() && !"([{,;".contains(c)) {
            return i;
        }
        let body: usize = line[i + 1..to]
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
            .map(char::len_utf8)
            .sum();
        let text = &line[i + 1..i + 1 + body];
        if body == 0 || text.chars().all(|c| c.is_ascii_digit()) {
            return i;
        }
        i + 1 + body
    }

    /// `^id` na konci řádku (ID bloku).
    fn block_id_at(&self, i: usize, to: usize) -> bool {
        let rest = &self.line[i + 1..to];
        let previous = self.line[..i].chars().next_back();
        previous.is_none_or(char::is_whitespace)
            && !rest.is_empty()
            && rest.chars().all(|c| c.is_alphanumeric() || c == '-')
    }

    /// Souvislé úseky se stejným stylem (obyčejný text se nevrací) a skrývané rozsahy.
    fn finish(self) -> LineMarks {
        let mut hidden: Vec<Range<usize>> = Vec::new();
        for (index, hide) in self.hidden.iter().enumerate() {
            if !hide {
                continue;
            }
            match hidden.last_mut() {
                Some(last) if last.end == index => last.end = index + 1,
                _ => hidden.push(index..index + 1),
            }
        }
        let mut out: Vec<Segment> = Vec::new();
        for (index, style) in self.styles.iter().enumerate() {
            if *style == Style::default() {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.range.end == index && last.style == *style => {
                    last.range.end = index + 1;
                }
                _ => out.push(Segment {
                    range: index..index + 1,
                    style: *style,
                }),
            }
        }
        let comment_line = {
            let mut covered = vec![false; self.line.len()];
            for segment in out.iter().filter(|s| s.style.class == Class::Comment) {
                covered[segment.range.clone()].fill(true);
            }
            covered.iter().any(|c| *c)
                && self
                    .line
                    .char_indices()
                    .all(|(i, c)| c.is_whitespace() || covered[i])
        };
        LineMarks {
            segments: out,
            hidden,
            heading: self.heading,
            task: self.task,
            image: None,
            note_embed: None,
            block: self.block,
            code_language: None,
            fills: self.fills,
            tints: self.tints,
            tags: self.tags,
            footnotes: self.footnotes,
            math: self.math,
            images: self.images,
            comment_line,
            table: None,
            table_formula: false,
            bullet: self.bullet,
            quote: self.quote,
            indented_code: self.indented_code,
            paragraph: false,
            setext_underline: false,
        }
    }
}

/// Konec adresy odkazu za `](`: pozice závorky `)`, která ji uzavírá (závorky uvnitř se
/// párují, `<…>` smí obsahovat mezery a závorky).
fn destination_end(rest: &str) -> Option<usize> {
    if let Some(inner) = rest.strip_prefix('<') {
        let close = inner.find('>')? + 1;
        return rest[close + 1..].find(')').map(|paren| close + 1 + paren);
    }
    let mut depth = 0usize;
    let mut escaped = false;
    for (index, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth == 0 => return Some(index),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Jednoduchá HTML značka bez barvy: `b`/`strong`, `i`/`em`, `s`/`del`/`strike`, `code`/`kbd`.
/// Vrací název (malými písmeny, pro koncovou značku) a styl obsahu. Atributy se ignorují.
/// Vypadá `tag` (`<…>`) jako značka HTML: `<jméno`, `</jméno` a za jménem mezera, `/` nebo `>`?
/// Automatický odkaz `<https://…>` značka není.
fn is_html_tag(tag: &str) -> bool {
    let inner = tag.trim_start_matches('<').trim_start_matches('/');
    let name_len = inner
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(inner.len());
    name_len > 0
        && inner.starts_with(|c: char| c.is_ascii_alphabetic())
        && inner[name_len..].starts_with([' ', '/', '>'])
}

fn html_format_tag(tag: &str, base: Style) -> Option<(&'static str, Style)> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?.trim();
    let name = inner
        .split(char::is_whitespace)
        .next()?
        .to_ascii_lowercase();
    let (name, style) = match name.as_str() {
        "b" => ("b", Style { bold: true, ..base }),
        "strong" => ("strong", Style { bold: true, ..base }),
        "i" => (
            "i",
            Style {
                italic: true,
                ..base
            },
        ),
        "em" => (
            "em",
            Style {
                italic: true,
                ..base
            },
        ),
        "s" => ("s", Style::of(Class::Strike)),
        "del" => ("del", Style::of(Class::Strike)),
        "strike" => ("strike", Style::of(Class::Strike)),
        "code" => ("code", Style::of(Class::Code)),
        "kbd" => ("kbd", Style::of(Class::Code)),
        _ => return None,
    };
    Some((name, style))
}

/// Otevírací HTML značka formátování: název (`mark`, `span`, `font`) a její barva. `mark` bere
/// `background`, `span` a `font` barvu textu; jiné značky a značky bez barvy se nepoznají.
fn html_open_tag(tag: &str) -> Option<(&'static str, [u8; 4])> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?.trim();
    let (name, attributes) = inner.split_once(char::is_whitespace)?;
    let name = match name.to_ascii_lowercase().as_str() {
        "mark" => "mark",
        "span" => "span",
        "font" => "font",
        _ => return None,
    };
    let style = attribute(attributes, "style");
    let value = match name {
        "mark" => css_property(&style?, &["background", "background-color"]),
        "span" => css_property(&style?, &["color"]),
        _ => attribute(attributes, "color"),
    }?;
    parse_color(&value).map(|color| (name, color))
}

/// Hodnota atributu `name="…"` (nebo s apostrofy) z textu atributů.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let lower = attributes.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let before_ok = at == 0 || lower[..at].ends_with(char::is_whitespace);
        let rest = attributes[at + name.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        if !before_ok {
            continue;
        }
        let body = &rest[1..];
        let end = body.find(quote)?;
        return Some(body[..end].to_owned());
    }
    None
}

/// Hodnota CSS vlastnosti z `style`; bere první z `names`.
fn css_property(style: &str, names: &[&str]) -> Option<String> {
    style.split(';').find_map(|declaration| {
        let (key, value) = declaration.split_once(':')?;
        let key = key.trim().to_ascii_lowercase();
        names
            .contains(&key.as_str())
            .then(|| value.trim().to_owned())
    })
}

/// Barva z CSS: `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)`, `rgba(r, g, b, a)` a základní
/// anglické názvy. Vrací RGBA bajty.
pub fn parse_color(text: &str) -> Option<[u8; 4]> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let digit = |index: usize| u8::from_str_radix(&hex[index..=index], 16).ok();
        let byte = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).ok();
        return match hex.len() {
            3 => Some([digit(0)? * 17, digit(1)? * 17, digit(2)? * 17, 255]),
            6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
            8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
            _ => None,
        };
    }
    if let Some(args) = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let parts: Vec<&str> = args.split(',').map(str::trim).collect();
        if !(3..=4).contains(&parts.len()) {
            return None;
        }
        let channel = |index: usize| parts[index].parse::<u8>().ok();
        let alpha = match parts.get(3) {
            Some(a) => (a.parse::<f32>().ok()?.clamp(0.0, 1.0) * 255.0).round() as u8,
            None => 255,
        };
        return Some([channel(0)?, channel(1)?, channel(2)?, alpha]);
    }
    let rgb = match text.as_str() {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "lime" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "orange" => [255, 165, 0],
        "purple" => [128, 0, 128],
        "pink" => [255, 192, 203],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        "gray" | "grey" => [128, 128, 128],
        "brown" => [165, 42, 42],
        "teal" => [0, 128, 128],
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], 255])
}

/// Stav zvýraznění celého dokumentu pro přírůstkový přepočet: stav na konci každého řádku.
#[derive(Debug, Clone, Default)]
pub struct Highlighter {
    /// Stav na konci každého řádku; `None` u řádků, které se ještě nepočítaly (nové řádky),
    /// aby se nikdy nepovažovaly za nezměněné.
    ends: Vec<Option<State>>,
}

impl Highlighter {
    /// Zahodí vše a počítá znovu pro `lines` řádků.
    pub fn reset(&mut self, lines: usize) {
        self.ends.clear();
        self.ends.resize(lines, None);
    }

    /// Počet řádků, pro které se drží stav.
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Odpovídá úpravě řádků v textu: řádky `first..first + removed` jsou teď
    /// `first..first + inserted`. Nové řádky se musí přepočítat ([`Highlighter::update`]).
    pub fn splice(&mut self, first: usize, removed: usize, inserted: usize) {
        let first = first.min(self.ends.len());
        let end = (first + removed).min(self.ends.len());
        self.ends
            .splice(first..end, std::iter::repeat_n(None, inserted));
    }

    /// Přepočítá řádky od `from`: nejméně `count` řádků (změněná oblast) a pak dál, dokud se
    /// stav na konci řádku liší od uloženého. `line(i)` vrátí text řádku, `emit` dostane
    /// rozbor každého přepočítaného řádku. Vrací počet přepočítaných řádků.
    pub fn update(
        &mut self,
        from: usize,
        count: usize,
        line: impl Fn(usize) -> String,
        emit: impl FnMut(usize, LineMarks),
    ) -> usize {
        self.run(from, count, false, usize::MAX, line, emit)
    }

    /// Jako [`Highlighter::update`], ale za změněnou oblastí se zastaví u prvního řádku, který
    /// se ještě nikdy nepočítal: ten dopočítá [`Highlighter::step`]. Díky tomu se dlouhá
    /// poznámka otevře po částech.
    pub fn update_lazy(
        &mut self,
        from: usize,
        count: usize,
        line: impl Fn(usize) -> String,
        emit: impl FnMut(usize, LineMarks),
    ) -> usize {
        self.run(from, count, true, usize::MAX, line, emit)
    }

    /// Je ještě co dopočítat (řádky, které se nikdy nepočítaly)?
    pub fn is_pending(&self) -> bool {
        self.ends.iter().any(Option::is_none)
    }

    /// Dopočítá nejvýš `budget` řádků od prvního nepočítaného. Vrací jejich počet (0, když
    /// už není co počítat).
    pub fn step(
        &mut self,
        budget: usize,
        line: impl Fn(usize) -> String,
        emit: impl FnMut(usize, LineMarks),
    ) -> usize {
        match self.ends.iter().position(Option::is_none) {
            Some(from) => self.run(from, 0, false, budget.max(1), line, emit),
            None => 0,
        }
    }

    fn run(
        &mut self,
        from: usize,
        count: usize,
        lazy: bool,
        limit: usize,
        line: impl Fn(usize) -> String,
        mut emit: impl FnMut(usize, LineMarks),
    ) -> usize {
        let region_end = from.saturating_add(count);
        let mut index = from;
        let mut done = 0;
        let start_of = |ends: &[Option<State>], index: usize| {
            if index == 0 {
                State::Normal
            } else {
                ends[index - 1].clone().unwrap_or_default()
            }
        };
        // Nadpis Setext závisí na dalším řádku: řádek před oblastí se rozebere znovu, aby
        // přidané nebo smazané podtržení změnilo i jeho.
        let mut previous: Option<LineMarks> = None;
        if from > 0 && from <= self.ends.len() && self.ends[from - 1].is_some() {
            let text = line(from - 1);
            let (marks, _) = analyze_line(&text, start_of(&self.ends, from - 1), from == 1);
            if marks.paragraph && from < self.ends.len() {
                let next = line(from);
                emit(from - 1, setext_or(&text, marks.clone(), Some(&next)));
            }
            previous = Some(marks);
        }
        while index < self.ends.len() {
            if lazy && index >= region_end && self.ends[index].is_none() {
                break;
            }
            let start = start_of(&self.ends, index);
            let text = line(index);
            let (marks, end) = analyze_line(&text, start, index == 0);
            let underline = previous.as_ref().is_some_and(|p| p.paragraph)
                && setext_underline(&text).is_some()
                && end.is_flow();
            let next_text = (index + 1 < self.ends.len()).then(|| line(index + 1));
            let shown = if underline {
                setext_rule(&text)
            } else {
                setext_or(&text, marks.clone(), next_text.as_deref())
            };
            let mut raw = marks;
            if underline {
                raw.paragraph = false;
            }
            previous = Some(raw);
            emit(index, shown);
            done += 1;
            let changed = self.ends[index].as_ref() != Some(&end);
            self.ends[index] = Some(end);
            index += 1;
            if index >= region_end && !changed {
                break;
            }
            if done >= limit {
                // Další řádek už nezná správný počáteční stav, musí se přepočítat.
                if changed && let Some(next) = self.ends.get_mut(index) {
                    *next = None;
                }
                break;
            }
        }
        done
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod note_embed_tests {
    use super::*;

    fn embed(line: &str) -> Option<(String, Option<String>, Option<String>)> {
        note_embed(line).map(|e| (e.target, e.heading, e.block))
    }

    #[test]
    fn whole_line_embeds_of_notes_sections_and_blocks() {
        assert_eq!(embed("![[Plán]]"), Some(("Plán".into(), None, None)));
        assert_eq!(
            embed("  ![[Plán#Cíl]]  "),
            Some(("Plán".into(), Some("Cíl".into()), None))
        );
        assert_eq!(
            embed("![[Plán#^ab|alias]]"),
            Some(("Plán".into(), None, Some("ab".into())))
        );
        assert_eq!(
            embed("![[#Tady]]"),
            Some((String::new(), Some("Tady".into()), None))
        );
        assert_eq!(
            embed("![[Verze 1.2]]"),
            Some(("Verze 1.2".into(), None, None))
        );
    }

    #[test]
    fn attachments_text_around_and_several_embeds_are_not_note_embeds() {
        assert_eq!(embed("![[obr.png]]"), None);
        assert_eq!(embed("![[Smlouva.PDF]]"), None);
        assert_eq!(embed("text ![[Plán]]"), None);
        assert_eq!(embed("![[A]] ![[B]]"), None);
        assert_eq!(embed("[[Plán]]"), None);
        assert_eq!(embed("![[]]"), None);
    }
}
