//! Kontrola pravopisu (modul `spellcheck`, #218). Slova kontroluje knihovna `spellbook` nad
//! slovníky ve formátu Hunspellu (`.aff` a `.dic`); žádný program v systému není potřeba.
//! Slovníky jsou samostatné datové soubory vedle aplikace, ne část binárky
//! (`assets/dictionaries/PUVOD.md`), a hledají se ve složkách z [`folders`].
//! Kontroluje se jen viditelný text: kód, odkazy, tagy, značky, komentáře, frontmatter a bloky
//! kódu se nahradí mezerami (bajtové pozice zůstanou). Vlastní slova jsou
//! v `.samar/slovnik.txt` (slovo na řádek).
//!
//! Samotná kontrola trvá zlomek sekundy, hledání návrhů ale až stovky milisekund na slovo.
//! Neznámá slova se proto podtrhnou hned a návrhy se doplňují po dávkách na pozadí.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iced::Task;
use samar_md::{Class, Highlighter, LineBlock, LineMarks};
use spellbook::Dictionary;

use super::modules::SPELLCHECK;
use super::{Message, Samar};

/// Osobní slovník ve vaultu.
pub(crate) const PERSONAL: &str = ".samar/slovnik.txt";
/// Nejvýš tolik návrhů v menu.
const MAX_SUGGESTIONS: usize = 6;
/// Delší „slova“ (kódované bloky a podobně) se nekontrolují.
const MAX_WORD_CHARS: usize = 100;
/// Doba hledání návrhů roste s délkou slova; u delších slov by šlo o sekundy na slovo.
const MAX_SUGGEST_CHARS: usize = 30;
/// Do téhle délky se zkusí i pomalejší hledání podobných slov (n-gramy).
const MAX_NGRAM_CHARS: usize = 16;
/// Po téhle době se dosud nalezené návrhy předají editoru a pokračuje další dávka.
const SUGGEST_BATCH: Duration = Duration::from_secs(1);
/// Nejvýš tolika neznámým slovům se při jedné kontrole hledají návrhy: poznámka v jazyce, který
/// není zvolený, by jinak zaměstnala procesor na minuty.
const MAX_SUGGESTED_WORDS: usize = 200;
/// Kolik slov s návrhy si aplikace pamatuje.
const MAX_REMEMBERED: usize = 5000;

/// Neznámé slovo: řádek, bajty v řádku, slovo a návrhy (`None` = ještě se nehledaly).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Misspelling {
    pub line: usize,
    pub range: Range<usize>,
    pub word: String,
    pub suggestions: Option<Vec<String>>,
    /// Pořadí slovníku, který znal předchozí slovo: návrhy se hledají nejdřív v něm.
    language: usize,
}

/// Výsledek kontroly poznámky; `text` je text, který se kontroloval.
#[derive(Debug, Clone)]
pub(crate) struct SpellResult {
    /// Která kontrola to je ([`Samar::spell_run`]).
    run: u64,
    pub path: String,
    pub text: String,
    pub result: Result<Vec<Misspelling>, String>,
    /// Zvolené jazyky a osobní slovník pro další dávku návrhů.
    languages: String,
    personal: Option<PathBuf>,
    /// Kolika slovům se ještě smí hledat návrhy.
    budget: usize,
}

#[cfg(test)]
impl SpellResult {
    /// Výsledek kontroly `run` s neznámým slovem „chiba“ na prvním řádku.
    pub(crate) fn for_test(run: u64, path: &str, text: &str) -> Self {
        let start = text.find("chiba").unwrap();
        Self {
            run,
            path: path.to_owned(),
            text: text.to_owned(),
            result: Ok(vec![Misspelling {
                line: 0,
                range: start..start + 5,
                word: "chiba".to_owned(),
                suggestions: Some(Vec::new()),
                language: 0,
            }]),
            languages: "cs_CZ".to_owned(),
            personal: None,
            budget: 0,
        }
    }
}

/// Řádky textu, jak je uvidí kontrola: všechno kromě běžného textu je nahrazené mezerami.
pub(crate) fn masked_lines(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut marks: Vec<Option<LineMarks>> = vec![None; lines.len()];
    let mut highlighter = Highlighter::default();
    highlighter.reset(lines.len());
    highlighter.update(
        0,
        usize::MAX,
        |index| lines[index].to_owned(),
        |index, line_marks| marks[index] = Some(line_marks),
    );
    lines
        .iter()
        .zip(marks)
        .map(|(line, marks)| mask(line, marks.as_ref()))
        .collect()
}

fn mask(line: &str, marks: Option<&LineMarks>) -> String {
    let Some(marks) = marks else {
        return " ".repeat(line.len());
    };
    let whole = marks.indented_code
        || matches!(
            marks.block,
            Some(
                LineBlock::FenceOpen
                    | LineBlock::Code
                    | LineBlock::FenceClose
                    | LineBlock::FrontmatterStart
                    | LineBlock::Frontmatter
                    | LineBlock::FrontmatterEnd
            )
        );
    if whole {
        return " ".repeat(line.len());
    }
    let mut skip = vec![false; line.len()];
    for segment in &marks.segments {
        if matches!(
            segment.style.class,
            Class::Code
                | Class::Link
                | Class::Tag
                | Class::Marker
                | Class::Comment
                | Class::Footnote
                | Class::Frontmatter
                | Class::TaskMeta
                | Class::Token(_)
        ) {
            skip[segment.range.clone()].fill(true);
        }
    }
    for range in &marks.hidden {
        skip[range.clone()].fill(true);
    }
    let mut out = String::with_capacity(line.len());
    for (index, c) in line.char_indices() {
        if skip[index] {
            out.extend(std::iter::repeat_n(' ', c.len_utf8()));
        } else {
            out.push(c);
        }
    }
    out
}

/// Úseky, které vypadají jako adresa (URL, e-mail, cesta k souboru): neobsahují slova.
fn addresses(line: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = 0;
    for chunk in line.split_inclusive(|c: char| c.is_whitespace() || "|\"„“()<>".contains(c)) {
        let end = start + chunk.len();
        let email = chunk.split_once('@').is_some_and(|(before, after)| {
            before.ends_with(char::is_alphanumeric) && after.starts_with(char::is_alphanumeric)
        });
        let path = chunk
            .strip_prefix("~/")
            .or_else(|| chunk.strip_prefix('/'))
            .is_some_and(|rest| rest.starts_with(char::is_alphanumeric));
        if email || path || chunk.contains("://") || chunk.contains(":\\") {
            found.push(start..end);
        }
        start = end;
    }
    found
}

/// Slova v řádku: souvislá písmena, apostrof jen mezi písmeny (`don't`). Číslice slova dělí.
fn words(line: &str) -> Vec<Range<usize>> {
    let skip = addresses(line);
    let mut found = Vec::new();
    let mut start = None;
    let mut chars = line.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        let inside = c.is_alphabetic()
            || (start.is_some()
                && is_apostrophe(c)
                && chars.peek().is_some_and(|(_, next)| next.is_alphabetic()));
        if inside {
            start.get_or_insert(index);
        } else if let Some(start) = start.take() {
            found.push(start..index);
        }
    }
    if let Some(start) = start {
        found.push(start..line.len());
    }
    found.retain(|word| {
        !skip.iter().any(|s| s.contains(&word.start))
            && line[word.clone()].chars().count() <= MAX_WORD_CHARS
    });
    found
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’')
}

/// Český název jazyka slovníku; u neznámého kód.
pub(crate) fn language_name(code: &str) -> String {
    const NAMES: &[(&str, &str)] = &[
        ("af", "Afrikánština"),
        ("ar", "Arabština"),
        ("be", "Běloruština"),
        ("bg", "Bulharština"),
        ("br", "Bretonština"),
        ("bs", "Bosenština"),
        ("ca", "Katalánština"),
        ("cs", "Čeština"),
        ("cy", "Velština"),
        ("da", "Dánština"),
        ("de", "Němčina"),
        ("el", "Řečtina"),
        ("en", "Angličtina"),
        ("eo", "Esperanto"),
        ("es", "Španělština"),
        ("et", "Estonština"),
        ("eu", "Baskičtina"),
        ("fa", "Perština"),
        ("fi", "Finština"),
        ("fr", "Francouzština"),
        ("ga", "Irština"),
        ("gl", "Galicijština"),
        ("he", "Hebrejština"),
        ("hi", "Hindština"),
        ("hr", "Chorvatština"),
        ("hu", "Maďarština"),
        ("id", "Indonéština"),
        ("is", "Islandština"),
        ("it", "Italština"),
        ("ko", "Korejština"),
        ("la", "Latina"),
        ("lt", "Litevština"),
        ("lv", "Lotyština"),
        ("mk", "Makedonština"),
        ("nb", "Norština (bokmål)"),
        ("nl", "Nizozemština"),
        ("nn", "Norština (nynorsk)"),
        ("no", "Norština"),
        ("pl", "Polština"),
        ("pt", "Portugalština"),
        ("ro", "Rumunština"),
        ("ru", "Ruština"),
        ("sk", "Slovenština"),
        ("sl", "Slovinština"),
        ("sq", "Albánština"),
        ("sr", "Srbština"),
        ("sv", "Švédština"),
        ("tr", "Turečtina"),
        ("uk", "Ukrajinština"),
        ("vi", "Vietnamština"),
    ];
    let language = code.split(['_', '-']).next().unwrap_or(code).to_lowercase();
    NAMES
        .iter()
        .find(|(known, _)| *known == language)
        .map_or_else(|| code.to_owned(), |(_, name)| (*name).to_owned())
}

/// Jazyky z volby (`cs_CZ, en_US`) oddělené čárkou. Jméno jazyka je i jméno souboru, proto
/// projdou jen písmena, číslice, `_` a `-`.
pub(crate) fn dictionaries(setting: &str) -> String {
    setting
        .split([',', ' '])
        .map(str::trim)
        .filter(|language| {
            !language.is_empty()
                && !language.starts_with('-')
                && language
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Složka uživatele pro další slovníky: `$XDG_DATA_HOME/samar/dictionaries`.
fn user_folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    set("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .map(|data| data.join("samar/dictionaries"))
}

/// Složky, kde se hledají slovníky; první nalezený platí.
fn folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(folder) = std::env::var_os("SAMAR_DICTIONARIES").filter(|dir| !dir.is_empty()) {
        folders.push(PathBuf::from(folder));
    }
    folders.extend(user_folder());
    if let Ok(program) = std::env::current_exe() {
        if let Some(prefix) = program.parent().and_then(Path::parent) {
            folders.push(prefix.join("share/samar/dictionaries"));
        }
        // Vývoj: binárka leží v `target/` repozitáře.
        if let Some(target) = program.ancestors().find(|dir| dir.ends_with("target")) {
            folders.push(target.with_file_name("assets").join("dictionaries"));
        }
    }
    // Vývoj s `CARGO_TARGET_DIR` jinde; do vydané binárky se cesta ke zdrojům nedostane.
    #[cfg(debug_assertions)]
    folders.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("assets/dictionaries"),
    );
    folders.push(PathBuf::from("/usr/share/hunspell"));
    folders.push(PathBuf::from("/usr/share/myspell/dicts"));
    folders
}

/// Slovníky, které jsou k dispozici (`cs_CZ`), podle abecedy.
pub(super) fn available() -> Vec<String> {
    let mut names: Vec<String> = folders()
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "aff"))
        .filter(|path| path.with_extension("dic").is_file())
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_owned()))
        // Název s jinými znaky by kontrola nepřijala.
        .filter(|name| dictionaries(name) == *name)
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Soubor `.aff` slovníku; `.dic` musí ležet vedle něj.
fn find(language: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    folders
        .iter()
        .map(|folder| folder.join(format!("{language}.aff")))
        .find(|aff| aff.is_file() && aff.with_extension("dic").is_file())
}

/// Text souboru slovníku v kódování z řádku `SET` (starší systémové slovníky nejsou v UTF-8).
fn decode(bytes: &[u8], aff: &[u8]) -> Option<String> {
    let label = aff
        .split(|byte| *byte == b'\n')
        .find_map(|line| {
            line.strip_prefix(b"\xef\xbb\xbf")
                .unwrap_or(line)
                .strip_prefix(b"SET ")
        })
        .unwrap_or(b"ISO8859-1")
        .trim_ascii();
    let label = label.strip_prefix(b"microsoft-").unwrap_or(label);
    let encoding = encoding_rs::Encoding::for_label(label)?;
    Some(encoding.decode(bytes).0.into_owned())
}

fn read_dictionary(aff_file: &Path) -> Result<Dictionary, String> {
    let read = |path: &Path| std::fs::read(path).map_err(samar_core::io_text);
    let unreadable = || "soubor je poškozený nebo v nepodporovaném kódování".to_owned();
    let aff = read(aff_file)?;
    let dic = read(&aff_file.with_extension("dic"))?;
    let dic = decode(&dic, &aff).ok_or_else(unreadable)?;
    let aff = decode(&aff, &aff).ok_or_else(unreadable)?;
    Dictionary::new(&aff, &dic).map_err(|_| unreadable())
}

/// Načtené slovníky podle souboru `.aff`: čtení velkého slovníku trvá stovky milisekund.
static LOADED: Mutex<Vec<(PathBuf, Arc<Dictionary>)>> = Mutex::new(Vec::new());

/// Už nalezené návrhy podle jazyků, pořadí prvního slovníku a slova.
type Remembered = HashMap<(String, usize, String), Vec<String>>;
static REMEMBERED: Mutex<Option<Remembered>> = Mutex::new(None);

/// Slovníky zvolených jazyků; nepoužívané z mezipaměti vypadnou.
fn load(languages: &str, folders: &[PathBuf]) -> Result<Vec<Arc<Dictionary>>, String> {
    if languages.is_empty() {
        return Err("Kontrola pravopisu: v Nastavení není žádný jazyk.".to_owned());
    }
    let files = languages
        .split(',')
        .map(|language| {
            find(language, folders)
                .map(|file| (language, file))
                .ok_or_else(|| missing(language))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    loaded.retain(|(path, _)| files.iter().any(|(_, file)| file == path));
    files
        .into_iter()
        .map(|(language, file)| {
            if let Some((_, dictionary)) = loaded.iter().find(|(path, _)| *path == file) {
                return Ok(Arc::clone(dictionary));
            }
            let dictionary = read_dictionary(&file)
                .map(Arc::new)
                .map_err(|error| format!("Slovník {language} se nepodařilo načíst: {error}."))?;
            loaded.push((file, Arc::clone(&dictionary)));
            Ok(dictionary)
        })
        .collect()
}

/// Uvolní slovníky z paměti (vypnutý modul). Na právě běžící kontrolu nečeká.
fn forget() {
    if let Ok(mut loaded) = LOADED.try_lock() {
        *loaded = Vec::new();
    }
    if let Ok(mut remembered) = REMEMBERED.try_lock() {
        *remembered = None;
    }
}

/// Hláška k jazyku, jehož slovník nikde není.
fn missing(language: &str) -> String {
    let place = user_folder()
        .filter(|_| !cfg!(target_os = "android"))
        .map(|folder| {
            format!(
                " Soubory {language}.aff a {language}.dic vlož do složky {}, nebo",
                folder.display()
            )
        })
        .unwrap_or_default();
    let change = if place.is_empty() {
        " Změň"
    } else {
        " změň"
    };
    format!(
        "Slovník {language} chybí. Samar má přibalenou češtinu (cs_CZ) a angličtinu \
         (en_US).{place}{change} jazyky v Nastavení → Psaní a úpravy → Kontrola pravopisu."
    )
}

/// Slova aplikace a běžné výrazy kolem poznámek, která slovníky neznají. Porovnává se bez
/// ohledu na velikost písmen; osobní slovník je může zakázat hvězdičkou.
const BUILTIN: &[&str] = &[
    "alt",
    "cache",
    "callout",
    "calloutu",
    "callouty",
    "calloutů",
    "canvas",
    "ctrl",
    "esc",
    "excalidraw",
    "frontmatter",
    "frontmatteru",
    "kanban",
    "kanbanu",
    "linter",
    "linteru",
    "markdown",
    "markdownu",
    "mermaid",
    "obsidian",
    "obsidianu",
    "pomodoro",
    "samar",
    "samaru",
    "samarem",
    "shift",
    "syntaxí",
    "tab",
    "tabu",
    "taby",
    "tabů",
    "tag",
    "tagu",
    "tagy",
    "tagů",
    "vault",
    "vaultu",
    "vaultem",
    "vaulty",
    "vaultů",
    "vaultech",
    "vaultům",
    "webdav",
    "wikilink",
    "wikilinku",
    "wikilinky",
    "wikilinků",
    "yaml",
];

fn is_builtin(word: &str) -> bool {
    let mut chars = word.chars();
    // Samotné velké písmeno je klávesa nebo zkratka („Ctrl+P“), ne překlep.
    if chars.next().is_some_and(char::is_uppercase) && chars.next().is_none() {
        return true;
    }
    let word = word.to_lowercase();
    BUILTIN.contains(&word.as_str())
}

/// Osobní slovník: vlastní slova a slova zakázaná hvězdičkou (`*slovo`, jako v Hunspellu).
struct Personal {
    words: Option<Dictionary>,
    forbidden: HashSet<String>,
}

impl Personal {
    /// Písmena, která se zkoušejí doplnit při hledání návrhu mezi vlastními slovy.
    const AFFIX: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzxjqáčďéěíňóřšťúůýž\n";

    fn read(file: Option<&Path>) -> Self {
        let text = file
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        let mut words = Dictionary::new(Self::AFFIX, "0\n").ok();
        let mut forbidden = HashSet::new();
        for line in text.lines() {
            // Za lomítkem je v Hunspellu vzor pro skloňování, ten se nepoužívá.
            let word = line.split('/').next().unwrap_or_default().trim();
            if let Some(word) = word.strip_prefix('*') {
                forbidden.insert(word.to_owned());
            } else if !word.is_empty()
                && let Some(words) = &mut words
            {
                let _ = words.add(word);
            }
        }
        Self { words, forbidden }
    }

    fn knows(&self, word: &str) -> bool {
        self.words.as_ref().is_some_and(|words| words.check(word))
    }

    fn suggest(&self, word: &str) -> Vec<String> {
        self.words
            .as_ref()
            .map(|words| quick_suggestions(words, word))
            .unwrap_or_default()
    }
}

/// Zkontroluje text slovníky zvolených jazyků: slovo je správně, když ho zná aspoň jeden.
/// Návrhy doplní až [`suggest`]. Chyba je zpráva pro uživatele (chybí slovník).
pub(crate) fn check(
    text: &str,
    languages: &str,
    personal: Option<&Path>,
) -> Result<Vec<Misspelling>, String> {
    check_in(text, languages, personal, &folders())
}

fn check_in(
    text: &str,
    languages: &str,
    personal: Option<&Path>,
    folders: &[PathBuf],
) -> Result<Vec<Misspelling>, String> {
    let dictionaries = load(languages, folders)?;
    let personal = Personal::read(personal);
    let mut language = 0;
    let mut found = Vec::new();
    for (index, line) in masked_lines(text).iter().enumerate() {
        for range in words(line) {
            let mut known = |word: &str| {
                if personal.forbidden.contains(word) {
                    return false;
                }
                // Začíná se slovníkem předchozího slova: text v jednom jazyce se tak drží u něj.
                let hit = (0..dictionaries.len())
                    .map(|step| (language + step) % dictionaries.len())
                    .find(|index| dictionaries[*index].check(word));
                language = hit.unwrap_or(language);
                hit.is_some() || is_builtin(word) || personal.knows(word)
            };
            let word = &line[range.clone()];
            if known(word) {
                continue;
            }
            // Neznámé slovo s apostrofem se posoudí po částech (`d'Artagnan`).
            let mut unknown = Vec::new();
            let mut start = range.start;
            for part in word.split(is_apostrophe) {
                let end = start + part.len();
                if part.len() == word.len() || !known(part) {
                    unknown.push((start..end, part.to_owned()));
                }
                start = line[end..]
                    .chars()
                    .next()
                    .map_or(end, |c| end + c.len_utf8());
            }
            found.extend(unknown.into_iter().map(|(range, word)| Misspelling {
                line: index,
                range,
                word,
                suggestions: None,
                language,
            }));
        }
    }
    Ok(found)
}

/// Návrhy na jednu nebo dvě úpravy slova.
fn quick_suggestions(dictionary: &Dictionary, word: &str) -> Vec<String> {
    let mut found = Vec::new();
    dictionary
        .suggester()
        .with_ngram_suggestions(false)
        .suggest(word, &mut found);
    found
}

/// Návrhy ze slovníků: nejdřív jazyk okolního textu, pak ostatní, nakonec podobná slova.
fn dictionary_suggestions(
    dictionaries: &[Arc<Dictionary>],
    language: usize,
    word: &str,
) -> Vec<String> {
    let length = word.chars().count();
    if length > MAX_SUGGEST_CHARS {
        return Vec::new();
    }
    let order = || {
        (0..dictionaries.len()).map(|step| &dictionaries[(language + step) % dictionaries.len()])
    };
    let mut found = order()
        .map(|dictionary| quick_suggestions(dictionary, word))
        .find(|found| !found.is_empty())
        .unwrap_or_default();
    if found.is_empty()
        && length <= MAX_NGRAM_CHARS
        && let Some(dictionary) = order().next()
    {
        dictionary.suggest(word, &mut found);
    }
    found.truncate(MAX_SUGGESTIONS);
    found
}

/// Doplní návrhy k dalším neznámým slovům, dokud nevyprší `time` nebo `budget` slov.
/// Slovům nad `budget` zůstane prázdný seznam.
fn suggest(
    found: &mut [Misspelling],
    languages: &str,
    personal: Option<&Path>,
    budget: &mut usize,
    folders: &[PathBuf],
    time: Duration,
) -> Result<(), String> {
    let dictionaries = load(languages, folders)?;
    let personal = Personal::read(personal);
    let started = Instant::now();
    for entry in found.iter_mut().filter(|m| m.suggestions.is_none()) {
        if started.elapsed() >= time {
            break;
        }
        let key = (languages.to_owned(), entry.language, entry.word.clone());
        let known = REMEMBERED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|remembered| remembered.get(&key).cloned());
        let from_dictionaries = match known {
            Some(known) => known,
            None if *budget == 0 => Vec::new(),
            None => {
                *budget -= 1;
                let new = dictionary_suggestions(&dictionaries, entry.language, &entry.word);
                let mut remembered = REMEMBERED.lock().unwrap_or_else(PoisonError::into_inner);
                let remembered = remembered.get_or_insert_default();
                if remembered.len() >= MAX_REMEMBERED {
                    remembered.clear();
                }
                remembered.insert(key, new.clone());
                new
            }
        };
        let mut suggestions = personal.suggest(&entry.word);
        for word in from_dictionaries {
            if !suggestions.contains(&word) {
                suggestions.push(word);
            }
        }
        suggestions.truncate(MAX_SUGGESTIONS);
        entry.suggestions = Some(suggestions);
    }
    Ok(())
}

/// Osobní slovník vaultu, jen když je to obyčejný soubor uvnitř vaultu (ne symlink): sdílený
/// vault nesmí podstrčit cestu ven. `None`, když slovník (ani `.samar`) zatím není.
pub(crate) fn personal_file(vault: &Path) -> Result<Option<PathBuf>, String> {
    let refused =
        || "Osobní slovník .samar/slovnik.txt je odkaz mimo vault, nepoužije se.".to_owned();
    let folder = vault.join(".samar");
    let file = vault.join(PERSONAL);
    for path in [&folder, &file] {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(refused()),
            Ok(_) => {}
            Err(_) => return Ok(None),
        }
    }
    let root = vault.canonicalize().map_err(samar_core::io_text)?;
    let real = file.canonicalize().map_err(samar_core::io_text)?;
    if !real.starts_with(&root) || !real.is_file() {
        return Err(refused());
    }
    Ok(Some(file))
}

/// Přidá slovo do osobního slovníku vaultu (vytvoří ho, chybí-li). Odkazy mimo vault odmítne
/// a do souboru jen připisuje.
pub(crate) fn add_to_personal(vault: &Path, word: &str) -> Result<(), String> {
    use std::fs::OpenOptions;
    let folder = vault.join(".samar");
    if std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("složka .samar je odkaz mimo vault".to_owned());
    }
    std::fs::create_dir_all(&folder).map_err(samar_core::io_text)?;
    let file = vault.join(PERSONAL);
    if std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("slovník je odkaz mimo vault".to_owned());
    }
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    if existing.lines().any(|line| line.trim() == word) {
        return Ok(());
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Odkaz podstrčený mezi kontrolou a zápisem se neotevře.
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut handle = options.open(&file).map_err(samar_core::io_text)?;
    let mut line = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        line.push('\n');
    }
    line.push_str(word);
    line.push('\n');
    handle
        .write_all(line.as_bytes())
        .map_err(samar_core::io_text)
}

impl Samar {
    /// Kořen otevřeného vaultu.
    fn vault_root(&self) -> Option<PathBuf> {
        self.workspace
            .as_ref()
            .map(|workspace| workspace.vault().root().to_owned())
    }

    /// Po otevření poznámky hned, po úpravě až po uložení (text se přestal měnit) spustí
    /// kontrolu, pokud se tahle verze textu ještě nekontrolovala.
    pub(super) fn sync_spelling(&mut self) -> Task<Message> {
        if !self.module_on(SPELLCHECK) {
            self.spell_checked = None;
            return self.spellcheck();
        }
        let Some(path) = self
            .workspace
            .as_ref()
            .and_then(|w| w.note())
            .map(|note| note.relative().to_owned())
        else {
            return Task::none();
        };
        let revision = self.editor.editor().revision();
        let opened = self.spell_checked.as_ref().is_none_or(|(p, _)| *p != path);
        let settled = !self.autosave.is_pending();
        let key = (path, revision);
        if self.spell_checked.as_ref() == Some(&key) || !(opened || settled) {
            return Task::none();
        }
        self.spell_checked = Some(key);
        self.spellcheck()
    }

    /// Spustí kontrolu otevřené poznámky na pozadí (je-li modul zapnutý).
    pub(super) fn spellcheck(&mut self) -> Task<Message> {
        if !self.module_on(SPELLCHECK) {
            if self.editor.has_misspellings() {
                self.editor.set_misspellings(Vec::new());
            }
            forget();
            return Task::none();
        }
        let Some(path) = self
            .workspace
            .as_ref()
            .and_then(|w| w.note())
            .map(|note| note.relative().to_owned())
        else {
            return Task::none();
        };
        let text = self.editor.editor().text();
        let languages = self
            .workspace
            .as_ref()
            .map(|workspace| {
                match workspace
                    .layers()
                    .value(&super::modules::spell_languages_setting())
                    .0
                {
                    samar_core::settings::Value::Text(text) => dictionaries(&text),
                    _ => String::new(),
                }
            })
            .unwrap_or_default();
        let personal = match self.vault_root().map(|root| personal_file(&root)) {
            Some(Ok(file)) => file,
            Some(Err(error)) => {
                self.notice = Some(error);
                None
            }
            None => None,
        };
        self.spell_run += 1;
        let run = self.spell_run;
        Task::perform(
            async move {
                let result = check(&text, &languages, personal.as_deref());
                SpellResult {
                    run,
                    path,
                    text,
                    result,
                    languages,
                    personal,
                    budget: MAX_SUGGESTED_WORDS,
                }
            },
            Message::Spelled,
        )
    }

    /// Výsledek kontroly: platí jen pro poznámku, která je pořád otevřená beze změny. Dokud
    /// některému slovu chybí návrhy, spustí jejich další dávku.
    pub(super) fn spelled(&mut self, mut spelled: SpellResult) -> Task<Message> {
        let current = self
            .workspace
            .as_ref()
            .and_then(|w| w.note())
            .map(|note| note.relative().to_owned());
        if spelled.run != self.spell_run
            || current.as_deref() != Some(spelled.path.as_str())
            || self.editor.editor().text() != spelled.text
            || !self.module_on(SPELLCHECK)
        {
            return Task::none();
        }
        match &spelled.result {
            Ok(found) => {
                self.spell_error = None;
                self.editor.set_misspellings(
                    found
                        .iter()
                        .map(|m| {
                            let suggestions = m.suggestions.clone().unwrap_or_default();
                            (m.line, m.range.clone(), m.word.clone(), suggestions)
                        })
                        .collect(),
                );
                if found.iter().all(|m| m.suggestions.is_some()) {
                    return Task::none();
                }
            }
            Err(error) => {
                // Chybějící slovník se ohlásí jednou, ne po každé úpravě.
                if self.spell_error.as_deref() != Some(error.as_str()) {
                    self.notice = Some(error.clone());
                }
                self.spell_error = Some(error.clone());
                self.editor.set_misspellings(Vec::new());
                return Task::none();
            }
        }
        Task::perform(
            async move {
                if let Ok(found) = &mut spelled.result
                    && let Err(error) = suggest(
                        found,
                        &spelled.languages,
                        spelled.personal.as_deref(),
                        &mut spelled.budget,
                        &folders(),
                        SUGGEST_BATCH,
                    )
                {
                    spelled.result = Err(error);
                }
                spelled
            },
            Message::Spelled,
        )
    }

    /// Nahradí neznámé slovo pod kurzorem návrhem.
    pub(super) fn replace_misspelling(&mut self, line: usize, range: Range<usize>, with: &str) {
        self.editor.replace_in_line(line, range, with);
    }

    /// Přidá slovo do osobního slovníku a zkontroluje poznámku znovu.
    pub(super) fn learn_word(&mut self, word: &str) -> Task<Message> {
        let Some(root) = self.vault_root() else {
            return Task::none();
        };
        if let Err(error) = add_to_personal(&root, word) {
            self.notice = Some(format!("Slovo se nepodařilo uložit do slovníku: {error}"));
            return Task::none();
        }
        self.spellcheck()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_links_tags_and_markup_are_masked_with_byte_positions_kept() {
        let text = "---\ntitle: xyz\n---\nslovo `kód` [[Odkaz]] #tag **tučně** a %%skryto%%\n\n    odsazený kód\n";
        let lines = masked_lines(text);
        assert_eq!(lines[0].trim(), "");
        assert_eq!(lines[1].trim(), "");
        let line = &lines[3];
        assert_eq!(line.len(), text.lines().nth(3).unwrap().len());
        assert!(line.starts_with("slovo "));
        assert!(line.contains("tučně"));
        assert!(!line.contains("kód") && !line.contains("Odkaz") && !line.contains("tag"));
        assert!(!line.contains("skryto") && !line.contains("**"));
        assert_eq!(lines[5].trim(), "");
    }

    #[test]
    fn fixture_hides_code_links_and_tags_but_keeps_prose() {
        let text = include_str!("../../../../fixtures/vault/Skládání a pravopis.md");
        let lines = masked_lines(text);
        let prose = lines
            .iter()
            .find(|line| line.contains("chiba"))
            .expect("věta s chybou");
        assert!(prose.contains("werd"));
        assert!(!prose.contains("nejaky_kod") && !prose.contains("Základy"));
        assert!(!prose.contains("pokus"));
        assert!(lines[1].trim().is_empty(), "frontmatter");
    }

    fn bundled() -> Vec<PathBuf> {
        vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dictionaries")]
    }

    /// Kontrola i s návrhy: `(řádek, slovo, návrhy)`.
    fn spell(
        text: &str,
        languages: &str,
        personal: Option<&Path>,
    ) -> Vec<(usize, String, Vec<String>)> {
        let mut found = check_in(text, languages, personal, &bundled()).unwrap();
        let time = Duration::from_secs(600);
        suggest(&mut found, languages, personal, &mut 100, &bundled(), time).unwrap();
        found
            .into_iter()
            .map(|m| {
                let line = text.lines().nth(m.line).unwrap();
                assert_eq!(&line[m.range.clone()], m.word);
                (m.line, m.word, m.suggestions.unwrap())
            })
            .collect()
    }

    fn unknown(text: &str, languages: &str) -> Vec<String> {
        check_in(text, languages, None, &bundled())
            .unwrap()
            .into_iter()
            .map(|m| m.word)
            .collect()
    }

    #[test]
    fn the_welcome_note_and_app_terms_are_not_misspelled() {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        let note = samar_core::onboarding::create_vault(&vault)
            .unwrap()
            .unwrap();
        let text = std::fs::read_to_string(vault.join(note)).unwrap();
        assert_eq!(unknown(&text, "cs_CZ,en_US"), Vec::<String>::new());
        assert_eq!(unknown(&text, "cs_CZ"), Vec::<String>::new());
        let terms = "Vault, vaultu, CTRL, Markdown, wikilink";
        assert_eq!(unknown(terms, "cs_CZ"), Vec::<String>::new());
        // Osobní slovník smí i vestavěné slovo zakázat.
        let personal = dir.path().join("slovnik.txt");
        std::fs::write(&personal, "*vault\n").unwrap();
        let found = check_in("vault wikilink", "cs_CZ", Some(&personal), &bundled()).unwrap();
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn czech_words_with_diacritics_are_known_and_a_typo_gets_a_suggestion() {
        let found = spell(
            "Příliš žluťoučký kůň úpěl ďábelské ódy.\nŽluťoučký kůň má chibu a nejaky text.",
            "cs_CZ",
            None,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].0, found[0].1.as_str()), (1, "chibu"));
        assert!(found[0].2.contains(&"chybu".to_owned()), "{found:?}");
        assert_eq!(found[1].1, "nejaky");
        assert_eq!(found[1].2[0], "nějaký");
    }

    #[test]
    fn a_word_is_correct_when_any_language_knows_it() {
        let text = "Tahle věta má weather a příspěvek.";
        assert_eq!(unknown(text, "cs_CZ"), ["weather"]);
        assert_eq!(unknown(text, "en_US"), ["Tahle", "věta", "má", "příspěvek"]);
        assert!(unknown(text, "cs_CZ,en_US").is_empty());
    }

    #[test]
    fn suggestions_come_from_the_language_of_the_surrounding_text() {
        let found = spell("The weather is wrnog", "cs_CZ,en_US", None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].2[0], "wrong", "{found:?}");
    }

    #[test]
    fn the_fixture_reports_its_two_typos() {
        let text = include_str!("../../../../fixtures/vault/Skládání a pravopis.md");
        let found = spell(text, "cs_CZ,en_US", None);
        // Zkratku klávesy slovníky neznají, Hunspell ji nad nimi hlásí stejně.
        let typos: Vec<_> = found.iter().filter(|(_, word, _)| word != "Ctrl").collect();
        assert_eq!(typos.len(), 2, "{found:?}");
        assert_eq!(
            (typos[0].1.as_str(), typos[1].1.as_str()),
            ("chiba", "werd")
        );
        assert_eq!(typos[0].2[0], "chyba");
    }

    #[test]
    fn apostrophes_digits_and_addresses_do_not_make_false_errors() {
        assert!(unknown("I don't, it isn’t 'fine' 2,5 and 2026", "en_US").is_empty());
        assert_eq!(unknown("It dosn't", "en_US"), ["dosn"]);
        assert!(
            unknown(
                "Piš na user@user.abc nebo https://exmpl.abc/xyzq (viz /usr/xyzq).",
                "cs_CZ"
            )
            .is_empty()
        );
        assert_eq!(unknown("dobře/spatne", "cs_CZ"), ["spatne"]);
    }

    #[test]
    fn personal_words_are_known_suggested_and_can_forbid_a_word() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("slovnik.txt");
        std::fs::write(&file, "Zblunkr\n*pes\n").unwrap();
        let found = spell("Zblunkr, ZBLUNKR, Zblunk a pes", "cs_CZ", Some(&file));
        let words: Vec<_> = found.iter().map(|(_, word, _)| word.as_str()).collect();
        assert_eq!(words, ["Zblunk", "pes"]);
        assert_eq!(found[0].2[0], "Zblunkr");
    }

    #[test]
    fn a_missing_language_is_reported_in_czech_without_hunspell() {
        let error = check_in("text", "cs_CZ,xx_XX", None, &bundled()).unwrap_err();
        assert!(error.starts_with("Slovník xx_XX chybí."), "{error}");
        assert!(!error.contains("hunspell"), "{error}");
        assert!(check_in("text", "", None, &bundled()).is_err());
    }

    #[test]
    fn a_dictionary_in_an_old_encoding_is_decoded() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("xx.aff"), "SET ISO8859-2\n").unwrap();
        // „žába“ v ISO 8859-2.
        std::fs::write(dir.path().join("xx.dic"), b"1\n\xbe\xe1ba\n").unwrap();
        let folders = [dir.path().to_owned()];
        let found = check_in("žába zaba", "xx", None, &folders).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].word, "zaba");

        std::fs::write(dir.path().join("yy.aff"), "SET NEZNAME\n").unwrap();
        std::fs::write(dir.path().join("yy.dic"), "1\nslovo\n").unwrap();
        let error = check_in("slovo", "yy", None, &folders).unwrap_err();
        assert!(
            error.starts_with("Slovník yy se nepodařilo načíst"),
            "{error}"
        );
    }

    #[test]
    fn suggestions_stop_at_the_time_and_word_limits() {
        let text = "chibaa chibaaa";
        let mut found = check_in(text, "cs_CZ", None, &bundled()).unwrap();
        assert_eq!(found.len(), 2);
        let mut budget = 1;
        let mut run = |found: &mut [Misspelling], time| {
            suggest(found, "cs_CZ", None, &mut budget, &bundled(), time).unwrap();
        };
        run(&mut found, Duration::ZERO);
        assert!(found.iter().all(|m| m.suggestions.is_none()));
        run(&mut found, Duration::from_secs(600));
        assert!(!found[0].suggestions.as_ref().unwrap().is_empty());
        assert_eq!(found[1].suggestions, Some(Vec::new()));
    }

    #[test]
    fn languages_are_safe_file_names() {
        assert_eq!(dictionaries("cs_CZ, en_US"), "cs_CZ,en_US");
        assert_eq!(dictionaries(" ; rm -rf, cs_CZ"), "rm,cs_CZ");
        assert_eq!(dictionaries("--help"), "");
        assert_eq!(dictionaries("../cs_CZ, /etc/x"), "");
        assert_eq!(dictionaries(""), "");
    }

    #[test]
    fn personal_dictionary_gets_each_word_once() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(personal_file(dir.path()), Ok(None));
        add_to_personal(dir.path(), "Samar").unwrap();
        add_to_personal(dir.path(), "Samar").unwrap();
        add_to_personal(dir.path(), "Obsidian").unwrap();
        let file = dir.path().join(PERSONAL);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Samar\nObsidian\n");
        assert_eq!(personal_file(dir.path()), Ok(Some(file)));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_dictionary_is_neither_read_nor_written() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("cizi.txt");
        std::fs::write(&target, "x\n").unwrap();
        std::fs::create_dir_all(dir.path().join(".samar")).unwrap();
        std::os::unix::fs::symlink(&target, dir.path().join(PERSONAL)).unwrap();
        assert!(personal_file(dir.path()).is_err());
        assert!(add_to_personal(dir.path(), "slovo").is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "x\n");

        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), other.path().join(".samar")).unwrap();
        assert!(personal_file(other.path()).is_err());
        assert!(add_to_personal(other.path(), "slovo").is_err());
    }
}
