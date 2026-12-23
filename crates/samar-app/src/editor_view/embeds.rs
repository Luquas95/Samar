//! Embedy poznámek a sekcí (`![[Poznámka#Nadpis]]`) v Live Preview a režimu čtení: obsah dodá
//! index, tady se z něj udělají řádky panelu pod nadpisem poznámky.

use std::collections::HashMap;
use std::sync::Arc;

use samar_md::strip_block_id;
pub use samar_md::{EmbedLine, display_lines, drop_leading_title};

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

#[cfg(test)]
mod tests {
    use super::*;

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
