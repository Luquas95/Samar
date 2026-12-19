//! Embedy poznámek a sekcí (`![[Poznámka#Nadpis]]`) v Live Preview a režimu čtení: obsah dodá
//! index, tady se z něj udělají řádky panelu pod nadpisem poznámky.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use samar_md::{Class, Highlighter, LineBlock, LineMarks};

/// Embed poznámky, sekce nebo bloku podle zápisu v odkazu.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EmbedKey {
    pub target: String,
    pub heading: Option<String>,
    pub block: Option<String>,
}

impl EmbedKey {
    pub fn of(embed: &samar_md::NoteEmbed) -> Self {
        Self {
            target: embed.target.clone(),
            heading: embed.heading.clone(),
            block: embed.block.clone(),
        }
    }

    /// Jak se embed pojmenuje v záhlaví panelu, dokud nemá načtený titulek.
    pub fn name(&self) -> String {
        let note = if self.target.is_empty() {
            "Tato poznámka"
        } else {
            self.target.as_str()
        };
        match (&self.heading, &self.block) {
            (Some(heading), _) => format!("{note} › {heading}"),
            (None, Some(block)) => format!("{note} › ^{block}"),
            (None, None) => note.to_owned(),
        }
    }
}

/// Načtený obsah embedu; `None` v úložišti znamená, že cíl neexistuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Embedded {
    /// Cesta vložené poznámky ve vaultu (podle ní se pozná cyklus a hledají cíle odkazů
    /// uvnitř panelu, #271); prázdná, když ji index nezná.
    pub path: String,
    pub title: String,
    /// Zdrojový Markdown úryvku.
    pub text: String,
    /// Nadpis nebo blok z odkazu v poznámce není, ukazuje se celá poznámka.
    pub fragment_missing: bool,
    /// Řádek souboru (od nuly), kterým `text` začíná (#281).
    pub line: usize,
}

/// Dotaz na obsah embedu: zápis embedu a poznámka, ve které je (cesta ve vaultu, prázdná =
/// otevřená poznámka). Cíl embedu ve vložené poznámce se hledá od ní, ne od otevřené (#271).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EmbedQuery {
    pub from: String,
    pub key: EmbedKey,
}

impl From<EmbedKey> for EmbedQuery {
    /// Embed přímo v otevřené poznámce.
    fn from(key: EmbedKey) -> Self {
        Self {
            from: String::new(),
            key,
        }
    }
}

impl PartialEq<EmbedKey> for EmbedQuery {
    fn eq(&self, other: &EmbedKey) -> bool {
        self.key == *other
    }
}

pub(super) type EmbedStore = Arc<HashMap<EmbedKey, Option<Embedded>>>;

/// Nejvíc řádků obsahu v jednom panelu; zbytek zkrátí „…“.
pub const MAX_LINES: usize = 14;

/// Nejvíc úrovní vnořených embedů, které se sází jako náhled (#271). Embed v nejhlubší úrovni
/// se ukáže jen jako text ([`display_lines`]), takže řetěz A → B → C → … nikdy neroste do
/// nekonečna.
pub const MAX_DEPTH: usize = 3;

/// Nejvíc řádků zdroje, které se v náhledu embedu sázejí; delší poznámka se zkrátí „…“.
pub const MAX_SOURCE_LINES: usize = 200;

/// Jak se kreslí obsah panelu embedu (počítá stav editoru, čte sazba řádku s embedem).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmbedBody {
    /// Obsah je vysázený vnořeným editorem v režimu čtení: výška plochy obsahu a zda se
    /// obsah do panelu nevešel celý (pod ním je „…“).
    Preview { height: f32, truncated: bool },
    /// Embed vede zpátky do poznámky nebo sekce, ve které už je (A → B → A).
    Cycle,
}

/// Text panelu embedu, který vede do cyklu (Live Preview i export, #281).
pub const CYCLE_WARNING: &str =
    "Embed vede zpátky do poznámky, ve které už je; obsah se neukazuje.";

/// Jeden článek řetězu vnořených embedů: poznámka (cesta ve vaultu bez `.md`, malými
/// písmeny) a sekce nebo blok. Podle řetězu se pozná cyklus; dvě poznámky se stejným názvem
/// v různých složkách jsou různé články.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainLink {
    pub note: String,
    pub heading: Option<String>,
    pub block: Option<String>,
}

impl ChainLink {
    /// Poznámka z cesty ve vaultu: bez `.md` na konci a malými písmeny, složky zůstanou.
    pub fn note_path(path: &str) -> String {
        let path = path.trim().trim_start_matches("./");
        let stem = match path.len().checked_sub(3) {
            Some(cut) if path.is_char_boundary(cut) && path[cut..].eq_ignore_ascii_case(".md") => {
                &path[..cut]
            }
            _ => path,
        };
        stem.trim().to_lowercase()
    }

    /// Článek pro embed `key`, jehož obsah je v poznámce `path` (cesta ve vaultu).
    pub fn at(path: &str, key: &EmbedKey) -> Self {
        Self {
            note: Self::note_path(path),
            heading: key.heading.as_ref().map(|h| h.trim().to_lowercase()),
            block: key.block.as_ref().map(|b| b.trim().to_lowercase()),
        }
    }

    /// Celá poznámka (bez nadpisu a bloku)?
    pub fn whole(&self) -> bool {
        self.heading.is_none() && self.block.is_none()
    }
}

/// Vede embed `link` do cyklu? `chain` je řetěz od otevřené poznámky (první článek) po
/// poznámku, ve které embed je. Cyklus je embed celé poznámky, která už v řetězu je, nebo
/// stejná sekce či blok znovu. Poznámka smí vložit vlastní sekci (`![[#Cíl]]`); ta se pak
/// už sama vložit nesmí. Ostatní řetězy (sekce X → sekce Y → sekce X…) zastaví nejpozději
/// [`MAX_DEPTH`].
pub fn is_cycle(chain: &[ChainLink], link: &ChainLink) -> bool {
    chain.iter().any(|step| {
        step.note == link.note
            && (link.whole() || (step.heading == link.heading && step.block == link.block))
    })
}

/// Zdroj, který se v panelu embedu vysází: bez frontmatteru, bez úvodního nadpisu, který už
/// nese titulek panelu (`title`), a nejvýš [`MAX_SOURCE_LINES`] řádků (pak „…“).
pub fn preview_source(text: &str, title: &str) -> String {
    let (_, mut lines) = preview_lines(text, title);
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let truncated = lines.len() > MAX_SOURCE_LINES;
    lines.truncate(MAX_SOURCE_LINES);
    let mut out = lines.join("\n");
    if truncated {
        out.push_str("\n\n…");
    }
    out
}

/// Kolik řádků z `text` vynechá [`preview_source`] na začátku: řádek `n` náhledu je řádek
/// `n + preview_offset` úryvku (#281, přepnutí úkolu v panelu ve zdrojové poznámce).
pub fn preview_offset(text: &str, title: &str) -> usize {
    preview_lines(text, title).0
}

/// Řádky úryvku bez frontmatteru, úvodních prázdných řádků a úvodního nadpisu s titulkem,
/// a počet vynechaných řádků na začátku.
fn preview_lines<'a>(text: &'a str, title: &str) -> (usize, Vec<&'a str>) {
    let mut lines: Vec<&str> = text.lines().collect();
    let mut skipped = 0;
    if lines.first().is_some_and(|line| line.trim_end() == "---")
        && let Some(end) = lines
            .iter()
            .skip(1)
            .position(|line| matches!(line.trim_end(), "---" | "..."))
    {
        lines.drain(..end + 2);
        skipped += end + 2;
    }
    fn drop_blank(lines: &mut Vec<&str>, skipped: &mut usize) {
        while lines.first().is_some_and(|line| line.trim().is_empty()) {
            lines.remove(0);
            *skipped += 1;
        }
    }
    drop_blank(&mut lines, &mut skipped);
    let title = title.trim().to_lowercase();
    if lines
        .first()
        .and_then(|line| heading_text(line.trim_end()))
        .is_some_and(|heading| heading.to_lowercase() == title)
    {
        lines.remove(0);
        skipped += 1;
        drop_blank(&mut lines, &mut skipped);
    }
    (skipped, lines)
}

/// Text nadpisu ATX (`## Cíl ^id` → `Cíl`), nebo `None`, když řádek nadpis není.
fn heading_text(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = strip_block_id(rest.trim()).trim_end_matches('#').trim();
    Some(rest.to_owned())
}

/// Odstraní z řádků úvodní nadpis, který panel už ukazuje v titulku (shoduje se s `title`
/// bez ohledu na velikost písmen), a prázdný řádek za ním.
pub fn drop_leading_title(lines: &mut Vec<EmbedLine>, title: &str) {
    let is_title = lines
        .first()
        .is_some_and(|(text, bold)| *bold && text.to_lowercase() == title.trim().to_lowercase());
    if is_title {
        lines.remove(0);
        if lines.first().is_some_and(|(text, _)| text.is_empty()) {
            lines.remove(0);
        }
    }
}

/// Řádek panelu: text a zda je tučný (nadpis).
pub type EmbedLine = (String, bool);

/// Řádky panelu pro zdrojový Markdown úryvku: rozebrané stejně jako v editoru (bez značek,
/// které Live Preview skrývá), zalomené na `columns` znaků, nejvýš [`MAX_LINES`]. Nadpisy
/// (i Setext) a záhlaví tabulek jsou tučně, odrážky a úkoly mají symboly, buňky tabulky
/// oddělují svislé čáry a obrázek se ukáže jako jeho název.
pub fn display_lines(text: &str, columns: usize) -> Vec<EmbedLine> {
    let columns = columns.max(12);
    let source: Vec<&str> = text.lines().collect();
    let mut marks: Vec<Option<LineMarks>> = vec![None; source.len()];
    let mut highlighter = Highlighter::default();
    highlighter.reset(source.len());
    highlighter.update(
        0,
        usize::MAX,
        |index| source[index].to_owned(),
        |index, line_marks| marks[index] = Some(line_marks),
    );
    let mut out: Vec<EmbedLine> = Vec::new();
    let mut previous_blank = true;
    for (index, raw) in source.iter().enumerate() {
        let Some(line_marks) = &marks[index] else {
            continue;
        };
        let line = raw.trim_end();
        let code = matches!(line_marks.block, Some(LineBlock::Code)) || line_marks.indented_code;
        if matches!(
            line_marks.block,
            Some(
                LineBlock::FenceOpen
                    | LineBlock::FenceClose
                    | LineBlock::FrontmatterStart
                    | LineBlock::Frontmatter
                    | LineBlock::FrontmatterEnd
            )
        ) {
            continue;
        }
        if line.trim().is_empty() {
            if !previous_blank {
                out.push((String::new(), false));
            }
            previous_blank = true;
            continue;
        }
        previous_blank = false;
        let header = line_marks
            .table
            .as_ref()
            .is_some_and(|row| !row.is_delimiter())
            && marks
                .get(index + 1)
                .and_then(Option::as_ref)
                .and_then(|next| next.table.as_ref())
                .is_some_and(|row| row.is_delimiter());
        let (content, bold) = if code {
            (line.trim_start().to_owned(), false)
        } else if let Some(image) = &line_marks.image {
            let name = image.target.rsplit('/').next().unwrap_or(&image.target);
            (format!("▣ {name}"), false)
        } else if line_marks.table_formula
            || line_marks.comment_line
            || line_marks
                .table
                .as_ref()
                .is_some_and(|row| row.is_delimiter())
        {
            continue;
        } else if let Some(row) = &line_marks.table {
            let cells: Vec<String> = row
                .cells
                .iter()
                .map(|cell| rendered(line, line_marks, cell.content.clone()))
                .collect();
            (cells.join(" │ "), header)
        } else {
            let shown = rendered(line, line_marks, 0..line.len());
            if shown.trim().is_empty() {
                // Podtržení nadpisu Setext, řádek jen se značkami.
                continue;
            }
            (shown, line_marks.heading.is_some())
        };
        let content = strip_block_id(content.trim_end()).to_owned();
        for wrapped in wrap(&content, columns) {
            out.push((wrapped, bold));
        }
        if out.len() > MAX_LINES {
            break;
        }
    }
    while out.last().is_some_and(|(line, _)| line.is_empty()) {
        out.pop();
    }
    if out.len() > MAX_LINES {
        out.truncate(MAX_LINES);
        out.push(("…".to_owned(), false));
    }
    out
}

/// Text části řádku `range` tak, jak ho ukazuje Live Preview: bez skrytých značek a
/// komentářů, s tečkou místo odrážky, symbolem místo `[ ]` a pruhem místo `>`.
fn rendered(line: &str, marks: &LineMarks, range: Range<usize>) -> String {
    let hidden = |at: usize| {
        marks.hidden.iter().any(|hidden| hidden.contains(&at))
            || marks
                .segments
                .iter()
                .any(|segment| segment.style.class == Class::Comment && segment.range.contains(&at))
    };
    let mut out = String::new();
    for (at, c) in line[range.clone()].char_indices() {
        let at = range.start + at;
        if marks
            .bullet
            .as_ref()
            .is_some_and(|bullet| bullet.start == at)
        {
            out.push('•');
        } else if let Some(task) = marks.task.as_ref().filter(|task| task.range.contains(&at)) {
            if at == task.range.start {
                out.push(if task.status == ' ' { '□' } else { '■' });
            }
        } else if !hidden(at) {
            out.push(c);
        }
    }
    let indent = out.len() - out.trim_start().len();
    let body = out.trim_start();
    let indent = if marks.quote > 0 || marks.block.is_some() {
        0
    } else {
        indent.min(8)
    };
    let bars = if marks.quote > 0 || matches!(marks.block, Some(LineBlock::CalloutBody)) {
        "│ ".repeat(usize::from(marks.quote.max(1)))
    } else {
        String::new()
    };
    format!("{}{bars}{body}", " ".repeat(indent))
}

fn strip_block_id(text: &str) -> &str {
    match text.rsplit_once(" ^") {
        Some((head, id)) if id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => head,
        _ => text,
    }
}

/// Zalomí text po slovech na nejvýš `columns` znaků; delší slovo se nechá celé.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let indent: String = text.chars().take_while(|c| *c == ' ').collect();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            format!("{indent}{word}")
        } else {
            format!("{current} {word}")
        };
        if candidate.chars().count() > columns && !current.is_empty() {
            lines.push(std::mem::replace(&mut current, format!("{indent}{word}")));
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_become_bold_lines_and_markup_is_dropped() {
        let lines = display_lines(
            "## Cíl ^h1\nPoznámkový **nástroj** s [[Samar|odkazem]] a ==zvýrazněním==.\n\n- položka\n\n![[obr.png]]\n",
            80,
        );
        assert_eq!(
            lines,
            [
                ("Cíl".to_owned(), true),
                (
                    "Poznámkový nástroj s odkazem a zvýrazněním.".to_owned(),
                    false
                ),
                (String::new(), false),
                ("• položka".to_owned(), false),
                (String::new(), false),
                ("▣ obr.png".to_owned(), false),
            ]
        );
    }

    #[test]
    fn tables_tasks_quotes_and_setext_headings_are_formatted() {
        let lines = display_lines(
            "Nadpis\n===\n\n| A | B |\n|---|---|\n| 1 | **2** |\n\n- [ ] úkol\n- [x] hotovo\n\n> citace \\*hvězda\\*\n",
            80,
        );
        assert_eq!(
            lines,
            [
                ("Nadpis".to_owned(), true),
                (String::new(), false),
                ("A │ B".to_owned(), true),
                ("1 │ 2".to_owned(), false),
                (String::new(), false),
                ("□ úkol".to_owned(), false),
                ("■ hotovo".to_owned(), false),
                (String::new(), false),
                ("│ citace *hvězda*".to_owned(), false),
            ]
        );
    }

    #[test]
    fn long_lines_wrap_and_long_texts_are_cut() {
        let lines = display_lines("slovo ".repeat(30).trim(), 24);
        assert!(lines.len() > 5);
        assert!(lines.iter().all(|(l, _)| l.chars().count() <= 24));

        let many = (0..40)
            .map(|i| format!("řádek {i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let cut = display_lines(&many, 80);
        assert_eq!(cut.len(), MAX_LINES + 1);
        assert_eq!(cut.last().unwrap().0, "…");
    }

    #[test]
    fn a_leading_heading_that_repeats_the_title_is_dropped() {
        let mut lines = display_lines("# Samar\n\nPopis.", 80);
        drop_leading_title(&mut lines, "samar");
        assert_eq!(lines, [("Popis.".to_owned(), false)]);

        let mut other = display_lines("## Cíl\nPopis.", 80);
        drop_leading_title(&mut other, "Samar");
        assert_eq!(other.len(), 2);
    }

    fn key(target: &str, heading: Option<&str>, block: Option<&str>) -> EmbedKey {
        EmbedKey {
            target: target.into(),
            heading: heading.map(Into::into),
            block: block.map(Into::into),
        }
    }

    #[test]
    fn preview_source_drops_frontmatter_and_the_repeated_title() {
        let text = "---\ntags: [a]\n---\n\n# Plán\n\nPrvní **odstavec**.\n\n- [ ] úkol\n\n";
        assert_eq!(
            preview_source(text, "plán"),
            "První **odstavec**.\n\n- [ ] úkol"
        );
        // Jiný nadpis zůstane, oddělovač bez konce frontmatter není.
        assert_eq!(preview_source("## Cíl ^h1\ntext", "Cíl"), "text");
        // Řádky náhledu se dají přepočítat na řádky úryvku (#281).
        assert_eq!(preview_offset("## Cíl ^h1\n\ntext", "Cíl"), 2);
        assert_eq!(preview_offset("---\na: 1\n---\n\n# X\ntext", "x"), 5);
        assert_eq!(preview_offset("## Jiný\ntext", "Cíl"), 0);
        assert_eq!(preview_source("## Jiný\ntext", "Cíl"), "## Jiný\ntext");
        assert_eq!(preview_source("---\ntext", "x"), "---\ntext");

        let long = (0..MAX_SOURCE_LINES + 10)
            .map(|i| format!("řádek {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let cut = preview_source(&long, "x");
        assert_eq!(cut.lines().count(), MAX_SOURCE_LINES + 2);
        assert!(cut.ends_with("\n\n…"));
    }

    #[test]
    fn note_paths_keep_folders_and_ignore_extension_and_case() {
        assert_eq!(ChainLink::note_path("Složka/Plán.md"), "složka/plán");
        assert_eq!(ChainLink::note_path("Plán.MD"), "plán");
        assert_eq!(ChainLink::note_path(""), "");
        let link = ChainLink::at("A.md", &key("", Some("Cíl"), None));
        assert_eq!(link.note, "a");
        assert_eq!(link.heading.as_deref(), Some("cíl"));
    }

    #[test]
    fn cycles_are_found_in_the_embed_chain() {
        let whole = key("x", None, None);
        let root = ChainLink::at("Složka/A.md", &whole);
        let b = ChainLink::at("B.md", &whole);
        // A → B → A (celá poznámka) je cyklus, A → A taky.
        assert!(is_cycle(&[root.clone(), b.clone()], &root));
        assert!(is_cycle(std::slice::from_ref(&root), &root));
        // Poznámka se stejným názvem v jiné složce cyklus není.
        let other_a = ChainLink::at("Jiná/A.md", &whole);
        assert!(!is_cycle(&[root.clone(), b.clone()], &other_a));
        // Otevřená poznámka smí vložit vlastní sekci, ta pak sama sebe už ne.
        let section = ChainLink::at("Složka/A.md", &key("", Some("Cíl"), None));
        assert!(!is_cycle(std::slice::from_ref(&root), &section));
        assert!(is_cycle(&[root.clone(), section.clone()], &section));
        // Jiná sekce téže poznámky cyklus není, ani vlastní blok vložené poznámky B.
        let other = ChainLink::at("Složka/A.md", &key("A", Some("Jiný"), None));
        assert!(!is_cycle(&[root.clone(), b.clone(), section], &other));
        let b_part = ChainLink::at("B.md", &key("", None, Some("x1")));
        assert!(!is_cycle(&[root.clone(), b.clone()], &b_part));
        assert!(is_cycle(&[root.clone(), b, b_part.clone()], &b_part));
        // Jiná poznámka cyklus není.
        let c = ChainLink::at("C.md", &whole);
        assert!(!is_cycle(&[root], &c));
    }

    #[test]
    fn keys_are_named_after_their_target() {
        let key = |target: &str, heading: Option<&str>, block: Option<&str>| EmbedKey {
            target: target.into(),
            heading: heading.map(Into::into),
            block: block.map(Into::into),
        };
        assert_eq!(key("Plán", None, None).name(), "Plán");
        assert_eq!(key("Plán", Some("Cíl"), None).name(), "Plán › Cíl");
        assert_eq!(key("Plán", None, Some("ab")).name(), "Plán › ^ab");
        assert_eq!(key("", Some("Cíl"), None).name(), "Tato poznámka › Cíl");
    }
}
