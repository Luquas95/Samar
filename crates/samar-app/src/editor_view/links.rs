//! Odkazy v textu poznámky pro klikání a najetí myší.
//!
//! Text se dělí na úseky, které se dají rozebrat samostatně (bloky začínající za prázdným
//! řádkem nebo nadpisem, mimo bloky kódu, HTML, komentáře a frontmatter). Úsek se rozebere až
//! ve chvíli, kdy je pod ním myš nebo klik, a po úpravě se rozbor nezměněných úseků převezme.
//! Dřív se po každé úpravě rozebrala celá poznámka (u 10 000 řádků ~217 ms, #272).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use iced::Point;
use samar_md::{LINKED_BLOCKS, Link, parse};

/// Odkaz s rozsahem v indexech znaků modelu (ne v bajtech).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpan {
    pub chars: Range<usize>,
    pub link: Link,
}

/// Žádost editoru, aby aplikace sledovala odkaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRequest {
    pub link: Link,
    /// Ctrl+klik: otevřít v novém tabu.
    pub new_tab: bool,
    /// Poznámka, ve které odkaz je (cesta ve vaultu), když to není otevřená poznámka (odkaz
    /// v panelu embedu, #271); cíl se hledá od ní. Prázdná = otevřená poznámka.
    pub source: String,
}

/// Žádost editoru o kontextové menu: kde ho ukázat (v okně) a odkaz pod kurzorem, je-li.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextRequest {
    pub window: Point,
    pub link: Option<Link>,
}

/// Odkaz, nad kterým myš chvíli stojí (pro náhled). `anchor` je bod v editoru.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverLink {
    pub link: Link,
    pub anchor: Point,
}

/// Úsek textu, který se rozebírá samostatně.
#[derive(Debug)]
struct Chunk {
    /// Bajty úseku v textu poznámky.
    bytes: Range<usize>,
    /// Index znaku, kterým úsek začíná.
    first_char: usize,
    /// Odkazy úseku s rozsahy relativními k jeho začátku; `None`: úsek ještě není rozebraný.
    spans: Option<Arc<[LinkSpan]>>,
}

/// Rozebraný úsek předchozího indexu: jeho text a odkazy (převezmou se po úpravě).
type KnownChunk<'a> = (&'a str, &'a Arc<[LinkSpan]>);

#[derive(Debug)]
pub(super) struct LinkIndex {
    revision: u64,
    text: String,
    /// Definice odkazů `[štítek]: cíl` z celé poznámky. Připojí se za každý rozebíraný úsek,
    /// aby odkazy `[text][štítek]` vyšly stejně jako při rozboru celé poznámky.
    definitions: String,
    chunks: Vec<Chunk>,
    /// Kolik úseků se rozebralo (jen pro testy).
    #[cfg(test)]
    parsed: usize,
}

impl LinkIndex {
    /// Rozdělí text na úseky. Úseky se stejným textem jako v `previous` převezmou jeho rozbor
    /// (pokud se nezměnily definice odkazů); ostatní se rozeberou až při dotazu.
    pub(super) fn build(text: String, revision: u64, previous: Option<Self>) -> Self {
        let (bounds, definitions) = split(&text);
        let mut chunks: Vec<Chunk> = bounds
            .into_iter()
            .map(|(bytes, first_char)| Chunk {
                bytes,
                first_char,
                spans: None,
            })
            .collect();
        if let Some(previous) = previous.filter(|previous| previous.definitions == definitions) {
            // Rozebraných úseků je málo (jen ty, nad kterými byla myš); hledá se podle délky.
            let mut known: HashMap<usize, Vec<KnownChunk<'_>>> = HashMap::new();
            for chunk in &previous.chunks {
                if let Some(spans) = &chunk.spans {
                    known
                        .entry(chunk.bytes.len())
                        .or_default()
                        .push((&previous.text[chunk.bytes.clone()], spans));
                }
            }
            if !known.is_empty() {
                for chunk in &mut chunks {
                    let Some(candidates) = known.get(&chunk.bytes.len()) else {
                        continue;
                    };
                    let slice = &text[chunk.bytes.clone()];
                    if let Some(&(_, spans)) = candidates.iter().find(|&&(old, _)| old == slice) {
                        chunk.spans = Some(Arc::clone(spans));
                    }
                }
            }
        }
        Self {
            revision,
            text,
            definitions,
            chunks,
            #[cfg(test)]
            parsed: 0,
        }
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    /// Úsek, do kterého patří znak `index` (za koncem textu poslední úsek).
    fn chunk_of(&self, index: usize) -> Option<usize> {
        self.chunks
            .partition_point(|chunk| chunk.first_char <= index)
            .checked_sub(1)
    }

    /// Rozebere úsek `i`, pokud ještě nebyl.
    fn ensure_parsed(&mut self, i: usize) {
        if self.chunks[i].spans.is_some() {
            return;
        }
        let bytes = self.chunks[i].bytes.clone();
        let spans = parse_chunk(&self.text[bytes], &self.definitions);
        self.chunks[i].spans = Some(Arc::from(spans));
        #[cfg(test)]
        {
            self.parsed += 1;
        }
    }

    /// Odkaz, jehož zápis zasahuje na znak `index`; úsek se rozebere, pokud ještě nebyl.
    pub(super) fn at(&mut self, index: usize) -> Option<LinkSpan> {
        let i = self.chunk_of(index)?;
        self.ensure_parsed(i);
        let chunk = &self.chunks[i];
        let spans = chunk.spans.as_ref()?;
        find(spans, index - chunk.first_char).map(|span| shifted(span, chunk))
    }

    /// Je na znaku `index` odkaz? `None`: úsek ještě není rozebraný (nic se nerozebírá).
    pub(super) fn parsed_at(&self, index: usize) -> Option<bool> {
        let chunk = &self.chunks[self.chunk_of(index)?];
        let spans = chunk.spans.as_ref()?;
        Some(find(spans, index - chunk.first_char).is_some())
    }

    /// Všechny odkazy poznámky (rozebere všechny úseky).
    #[cfg(test)]
    fn all(&mut self) -> Vec<LinkSpan> {
        let mut out = Vec::new();
        for i in 0..self.chunks.len() {
            self.ensure_parsed(i);
            let chunk = &self.chunks[i];
            if let Some(spans) = &chunk.spans {
                out.extend(spans.iter().map(|span| shifted(span, chunk)));
            }
        }
        out
    }
}

fn find(spans: &[LinkSpan], index: usize) -> Option<&LinkSpan> {
    spans
        .iter()
        .find(|span| span.chars.start <= index && index < span.chars.end)
}

/// Odkaz úseku s rozsahy v celé poznámce.
fn shifted(span: &LinkSpan, chunk: &Chunk) -> LinkSpan {
    let (chars, bytes) = (chunk.first_char, chunk.bytes.start);
    LinkSpan {
        chars: span.chars.start + chars..span.chars.end + chars,
        link: Link {
            range: span.link.range.start + bytes..span.link.range.end + bytes,
            ..span.link.clone()
        },
    }
}

/// Odkazy úseku; za něj se připojí definice odkazů z celé poznámky.
fn parse_chunk(chunk: &str, definitions: &str) -> Vec<LinkSpan> {
    if definitions.is_empty() {
        return spans_of(chunk, chunk.len());
    }
    let text = format!("{chunk}\n\n{definitions}");
    spans_of(&text, chunk.len())
}

/// Odkazy v `text`, které končí nejpozději na bajtu `limit`, s rozsahy ve znacích.
fn spans_of(text: &str, limit: usize) -> Vec<LinkSpan> {
    let doc = parse(text);
    // Odkazy mimo vault (`https://`, `mailto:`) se otevřou v systému (#215).
    let urls = doc.urls.into_iter().map(|url| Link {
        kind: samar_md::LinkKind::Markdown,
        target: url.url,
        heading: None,
        block: None,
        alias: None,
        range: url.range,
    });
    let mut links = doc.links;
    links.extend(urls);
    links.retain(|link| link.range.end <= limit);
    links.sort_by_key(|link| link.range.start);
    let mut marks: Vec<usize> = links
        .iter()
        .flat_map(|link| [link.range.start, link.range.end])
        .collect();
    marks.sort_unstable();
    marks.dedup();
    // Bajtové pozice -> indexy znaků jedním průchodem textem.
    let mut chars = HashMap::with_capacity(marks.len());
    let mut pending = marks.into_iter().peekable();
    let boundaries = text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()));
    for (count, byte) in boundaries.enumerate() {
        while pending.next_if(|mark| *mark == byte).is_some() {
            chars.insert(byte, count);
        }
    }
    links
        .into_iter()
        .filter_map(|link| {
            Some(LinkSpan {
                chars: *chars.get(&link.range.start)?..*chars.get(&link.range.end)?,
                link,
            })
        })
        .collect()
}

/// Rozdělí text na úseky (bajty a první znak) a vybere definice odkazů.
///
/// Úsek začíná řádkem bez odsazení, před kterým je prázdný řádek nebo který je nadpisem `#`.
/// Takový řádek ukončí každý odstavec, seznam, citaci i tabulku, takže úsek se rozebere stejně
/// jako uprostřed poznámky. Nedělí se uvnitř frontmatteru, ohrazeného bloku kódu, bloku HTML,
/// který prázdný řádek neukončí (`<!--`, `<pre>`…), a komentáře `%%`; nadpis neukončí blok
/// HTML, proto se za řádkem začínajícím `<` dělí až za prázdným řádkem. Úsek nezačíná řádkem
/// `---` (rozbor by ho vzal jako frontmatter).
fn split(text: &str) -> (Vec<(Range<usize>, usize)>, String) {
    let mut chunks = Vec::new();
    let mut definitions = String::new();
    let mut scan = Scan {
        blank: true,
        ..Scan::default()
    };
    let (mut start_byte, mut start_char) = (0, 0);
    let (mut byte, mut chars) = (0, 0);
    for (number, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\n', '\r']);
        if number > 0 && scan.can_split_before(line) {
            chunks.push((start_byte..byte, start_char));
            (start_byte, start_char) = (byte, chars);
        }
        let definition = scan.is_definition(line);
        if definition {
            definitions.push_str(line);
            definitions.push('\n');
        }
        scan.feed(line, number == 0);
        scan.definition = definition;
        byte += raw.len();
        chars += raw.chars().count();
    }
    chunks.push((start_byte..text.len(), start_char));
    (chunks, definitions)
}

/// Stav průchodu řádky při dělení na úseky.
#[derive(Debug, Default)]
struct Scan {
    /// Otevřený ohrazený blok: znak ohrady, její délka a zda jde o blok s textem poznámky
    /// (`columns`…), ve kterém se komentáře `%%` počítají jako v běžném textu.
    fence: Option<(char, usize, bool)>,
    /// Otevřený blok HTML, který končí značkou (ne prázdným řádkem).
    raw_html_end: Option<&'static str>,
    frontmatter: bool,
    /// Otevřený komentář `%%`.
    comment: bool,
    /// Předchozí řádek je prázdný (nebo jde o začátek poznámky).
    blank: bool,
    /// Od posledního prázdného řádku začal některý řádek `<` (možný blok HTML).
    html: bool,
    /// Předchozí řádek je definice odkazu.
    definition: bool,
    /// Předchozí řádek blok uzavřel (nadpis, závěrečná ohrada): může za ním být definice.
    block_end: bool,
}

impl Scan {
    fn can_split_before(&self, line: &str) -> bool {
        if self.fence.is_some() || self.raw_html_end.is_some() || self.frontmatter || self.comment {
            return false;
        }
        if !line.starts_with(|c: char| !c.is_whitespace()) || line.trim_end() == "---" {
            return false;
        }
        self.blank || (!self.html && is_atx_heading(line))
    }

    /// Definice odkazu `[štítek]: cíl` na začátku bloku (ne poznámka pod čarou).
    fn is_definition(&self, line: &str) -> bool {
        if self.fence.is_some() || self.raw_html_end.is_some() || self.frontmatter {
            return false;
        }
        if !(self.blank || self.definition || self.block_end) {
            return false;
        }
        strip_indent(line).is_some_and(|rest| {
            rest.starts_with('[') && !rest.starts_with("[^") && rest.contains("]:")
        })
    }

    fn feed(&mut self, line: &str, first: bool) {
        self.block_end = false;
        if first && line.trim_start_matches('\u{feff}').trim_end() == "---" {
            self.frontmatter = true;
        } else if self.frontmatter {
            if matches!(line.trim_end(), "---" | "...") {
                self.frontmatter = false;
            }
        } else if let Some((mark, len, linked)) = self.fence {
            if is_fence_close(line, mark, len) {
                self.fence = None;
                self.block_end = true;
            } else if linked {
                self.count_comments(line);
            }
        } else if let Some(end) = self.raw_html_end {
            if line.to_ascii_lowercase().contains(end) {
                self.raw_html_end = None;
            }
        } else if let Some(fence) = fence_open(line) {
            self.fence = Some(fence);
        } else if let Some(end) = raw_html_start(line) {
            self.raw_html_end = Some(end);
            self.html = true;
        } else {
            self.count_comments(line);
            let rest = strip_indent(line);
            if rest.is_some_and(|rest| rest.starts_with('<')) {
                self.html = true;
            }
            self.block_end = rest.is_some_and(is_atx_heading);
        }
        self.blank = line.trim().is_empty();
        if self.blank {
            self.html = false;
        }
    }

    fn count_comments(&mut self, line: &str) {
        if line.matches("%%").count() % 2 == 1 {
            self.comment = !self.comment;
        }
    }
}

/// Řádek bez nejvýš tří mezer odsazení; `None` při větším odsazení.
fn strip_indent(line: &str) -> Option<&str> {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    (spaces <= 3).then_some(&line[spaces..])
}

/// Nadpis `#` až `######` bez odsazení.
fn is_atx_heading(line: &str) -> bool {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    (1..=6).contains(&hashes)
        && line[hashes..]
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c == '\t')
}

/// Úvodní ohrada bloku kódu: znak, délka a zda jde o blok s textem poznámky.
fn fence_open(line: &str) -> Option<(char, usize, bool)> {
    let rest = strip_indent(line)?;
    let mark = rest.chars().next().filter(|c| matches!(*c, '`' | '~'))?;
    let len = rest.chars().take_while(|c| *c == mark).count();
    if len < 3 {
        return None;
    }
    let info = &rest[len..];
    if mark == '`' && info.contains('`') {
        return None;
    }
    let linked = info
        .split_whitespace()
        .next()
        .is_some_and(|language| LINKED_BLOCKS.contains(&language));
    Some((mark, len, linked))
}

fn is_fence_close(line: &str, mark: char, len: usize) -> bool {
    let Some(rest) = strip_indent(line) else {
        return false;
    };
    let run = rest.chars().take_while(|c| *c == mark).count();
    run >= len && rest[run..].trim().is_empty()
}

/// Začátek bloku HTML, který neukončí prázdný řádek (CommonMark typy 1–5); vrací koncovou
/// značku malými písmeny. `None`, když blok nezačíná nebo končí na stejném řádku.
fn raw_html_start(line: &str) -> Option<&'static str> {
    let rest = strip_indent(line)?;
    if !rest.starts_with('<') {
        return None;
    }
    let lower = rest.to_ascii_lowercase();
    let (end, start_len) = if lower.starts_with("<!--") {
        ("-->", 4)
    } else if lower.starts_with("<?") {
        ("?>", 2)
    } else if lower.starts_with("<![cdata[") {
        ("]]>", 9)
    } else if lower.starts_with("<!") && lower[2..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        (">", 2)
    } else {
        let tag = ["script", "pre", "style", "textarea"]
            .into_iter()
            .find(|tag| {
                lower[1..].starts_with(tag)
                    && lower[1 + tag.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| c.is_whitespace() || c == '>')
            })?;
        let end = match tag {
            "script" => "</script>",
            "pre" => "</pre>",
            "style" => "</style>",
            _ => "</textarea>",
        };
        (end, 1 + tag.len())
    };
    (!lower[start_len..].contains(end)).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Odkazy z rozboru celé poznámky najednou (původní chování).
    fn full(text: &str) -> Vec<LinkSpan> {
        spans_of(text, text.len())
    }

    fn index(text: &str) -> LinkIndex {
        LinkIndex::build(text.to_owned(), 1, None)
    }

    #[test]
    fn spans_use_character_indices_even_after_multibyte_text() {
        let text = "Příliš žluťoučký [[Kůň|alias]] a ![[obr.png]]";
        let mut index = LinkIndex::build(text.to_owned(), 7, None);
        assert_eq!(index.revision(), 7);
        let first = text.chars().position(|c| c == '[').unwrap();
        assert_eq!(index.at(first).unwrap().link.target, "Kůň");
        assert_eq!(
            index.at(first + 4).unwrap().link.alias.as_deref(),
            Some("alias")
        );
        assert!(index.at(first - 1).is_none());
        let embed = text.chars().position(|c| c == '!').unwrap();
        assert_eq!(index.at(embed + 3).unwrap().link.target, "obr.png");
        assert!(index.at(text.chars().count()).is_none());
    }

    /// Ukázky, kde by špatné dělení změnilo výsledek: nadpisy a prázdné řádky v kódu, HTML
    /// a komentářích, frontmatter, seznamy s odsazeným pokračováním, definice odkazů.
    const TRICKY: &[&str] = &[
        "",
        "\n\n",
        "[[bez konce řádku]]",
        "# A [[x]]\n```\n## v kódu [[y]]\n\n## pořád kód [[z]]\n```\n## B [[w]]\n",
        "  ```\nkód [[x]]\n  ```\n## [[y]]\n",
        "~~~~\n```\n## [[x]]\n~~~~\n[[y]]\n",
        "````\n```\n\n[[v kódu]]\n```\n\n````\n[[venku]]\n",
        "``` a`b\n\n[[není kód]]\n",
        "Text <!--\n\n## h [[c]]\n\n-->\n\n[[za]]\n",
        "<!--\n[[skrytý]]\n\n## h [[v komentáři]]\n-->\n[[viditelný]]\n",
        "<pre>\n\n[[v pre]]\n\n## h [[taky]]\n</pre>\n\n[[za pre]]\n",
        "<div>\n## h [[v html]]\n</div>\n\n[[venku]]\n",
        "%%\n[[a]]\n\n## h [[b]]\n%%\n[[c]]\n",
        "Text %%skrytý [[a]]%% a [[b]]\n\n## %% [[c]]\n\n%% [[d]]\n",
        "```columns\n[[a]] %%\n```\n[[b]]\n\n## c %%\n[[d]]\n",
        "Ref [x][r] a [r] a [jiný][]\n\n## h\n\n[r]: Poznámka.md\n[jiný]: https://example.com\n",
        "[r]: Cíl.md\n\nPoužití [r].\n\n## Další [r]\n",
        "# Nadpis\n[r]: Cíl.md\n```\nkód\n```\n[s]: Jiný.md\n\n[r] a [s]\n",
        "---\ntags: [a]\nodkaz: \"[[F]]\"\n\n---\n# H [[x]]\n\n---\n\n[[y]]\n---\n",
        "---\nneuzavřený frontmatter [[a]]\n\n## h [[b]]\n",
        "Odstavec\n\n---\n[[pod čarou]]\n\n---\n\n[[dál]]\n",
        "- a [[1]]\n\n    pokračování [[2]]\n\n- b\n\n        kód [[3]]\n## h [[4]]\n",
        "> citace [[q]]\n## h [[r]]\n> další\n\n[[s]]\n",
        "Para\n# Nadpis [[a]]\n#tag [[b]]\n####### sedm [[c]]\n#\n[[d]]\n",
        "| a | b |\n|---|---|\n| [[x\\|y]] | 2 |\n## h [[z]]\n",
        "Žluťoučký [[Kůň]]\n\n## Ďábel [[Ó]]\r\n\r\n[[CRLF]]\r\n",
        "<https://example.com>\n\n## h\n\n<user@user.abc> a [web](https://example.com/a)\n",
        "[^1]: poznámka [[p]]\n\n    pokračování [[q]]\n\n[[r]] a [^1]\n",
        "    odsazený kód [[x]]\n\n[[y]]\n\n    ## [[z]]\n",
        "\u{feff}---\na: 1\n---\n[[za frontmatterem]]\n\n[[další]]\n",
    ];

    #[test]
    fn chunks_give_the_same_links_as_parsing_the_whole_note() {
        for text in TRICKY {
            assert_eq!(index(text).all(), full(text), "{text:?}");
        }
    }

    fn fixture_notes(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                fixture_notes(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((path.display().to_string(), text));
            }
        }
    }

    #[test]
    fn chunks_match_whole_note_parse_for_fixture_vault() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
        let mut notes = Vec::new();
        fixture_notes(&root, &mut notes);
        assert!(notes.len() > 20, "testovací vault: {}", notes.len());
        for (name, text) in notes {
            assert_eq!(index(&text).all(), full(&text), "{name}");
        }
    }

    /// Poznámka jako v benchmarku `typing_frame_cost` (nadpis každý desátý řádek).
    fn long_note(lines: usize) -> String {
        (0..lines)
            .map(|i| match i % 10 {
                0 => format!("## Nadpis {i}\n"),
                3 => format!("- [ ] úkol {i} [[Odkaz {i}]] #tag\n"),
                5 => format!("Odstavec **tučně** a [odkaz](https://example.com/{i}) a `kód`.\n"),
                _ => format!("Běžný řádek textu číslo {i} s několika slovy navíc.\n"),
            })
            .collect()
    }

    #[test]
    fn long_note_is_split_at_headings_and_matches_whole_parse() {
        let text = long_note(500);
        let mut index = index(&text);
        assert_eq!(index.chunks.len(), 50);
        assert_eq!(index.all(), full(&text));
    }

    /// Znak, kterým začíná první výskyt `needle`.
    fn char_of(text: &str, needle: &str) -> usize {
        text[..text.find(needle).unwrap()].chars().count()
    }

    #[test]
    fn edit_reparses_only_the_changed_chunk() {
        let before = "# A\n[[Jedna]]\n\n# B\n[[Dva]]\n\n# C\n[[Tři]]\n";
        let mut first = LinkIndex::build(before.to_owned(), 1, None);
        for target in ["Jedna", "Dva", "Tři"] {
            let at = char_of(before, target);
            assert_eq!(first.at(at).unwrap().link.target, target);
        }
        assert_eq!(first.parsed, 3);
        // Úprava v prvním úseku posune ostatní; jejich rozbor se převezme a posune.
        let after = "# A úprava\n[[Jedna]] a [[Nová]]\n\n# B\n[[Dva]]\n\n# C\n[[Tři]]\n";
        let mut second = LinkIndex::build(after.to_owned(), 2, Some(first));
        assert_eq!(second.parsed_at(char_of(after, "Dva")), Some(true));
        assert_eq!(second.parsed_at(char_of(after, "Nová")), None);
        let dva = second.at(char_of(after, "Dva")).unwrap();
        let tri = second.at(char_of(after, "Tři")).unwrap();
        assert_eq!(second.parsed, 0, "nezměněné úseky se nerozebírají");
        let whole = full(after);
        assert!(whole.contains(&dva) && whole.contains(&tri), "{whole:?}");
        assert_eq!(
            second.at(char_of(after, "Nová")).unwrap().link.target,
            "Nová"
        );
        assert_eq!(second.parsed, 1);
        assert_eq!(second.all(), whole);
    }

    #[test]
    fn changed_definitions_drop_the_previous_parse() {
        let before = "Viz [r].\n\n[r]: Stará.md\n";
        let mut first = LinkIndex::build(before.to_owned(), 1, None);
        assert_eq!(first.at(5).unwrap().link.target, "Stará.md");
        let after = "Viz [r].\n\n[r]: Nová.md\n";
        let mut second = LinkIndex::build(after.to_owned(), 2, Some(first));
        assert_eq!(second.parsed_at(5), None);
        assert_eq!(second.at(5).unwrap().link.target, "Nová.md");
        assert_eq!(second.all(), full(after));
    }

    #[test]
    fn unparsed_chunk_is_not_reported_as_link_free() {
        let text = "[[A]]\n\n[[B]]\n";
        let mut index = index(text);
        assert_eq!(index.parsed_at(0), None);
        assert!(index.at(0).is_some());
        assert_eq!(index.parsed_at(0), Some(true));
        assert_eq!(index.parsed_at(char_of(text, "[[B")), None);
    }
}
