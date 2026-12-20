//! Kontrola pravopisu (modul `spellcheck`, #218, ADR 0045). Slova kontroluje Hunspell
//! nainstalovaný v systému (`hunspell -a`, protokol Ispellu); Samar s ním nic nelinkuje
//! a slovníky nepřibaluje. Kontroluje se jen viditelný text: kód, odkazy, tagy, značky,
//! komentáře, frontmatter a bloky kódu se nahradí mezerami (bajtové pozice zůstanou).
//! Vlastní slova jsou v `.samar/slovnik.txt` (osobní slovník Hunspellu, slovo na řádek).

use std::io::{Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use iced::Task;
use samar_md::{Class, Highlighter, LineBlock, LineMarks};

use super::modules::SPELLCHECK;
use super::{Message, Samar};

/// Osobní slovník ve vaultu.
pub(crate) const PERSONAL: &str = ".samar/slovnik.txt";
/// Nejvýš tolik návrhů v menu.
const MAX_SUGGESTIONS: usize = 6;

/// Neznámé slovo: řádek, bajty v řádku, slovo a návrhy Hunspellu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Misspelling {
    pub line: usize,
    pub range: Range<usize>,
    pub word: String,
    pub suggestions: Vec<String>,
}

/// Výsledek kontroly poznámky; `text` je text, který se kontroloval.
#[derive(Debug, Clone)]
pub(crate) struct SpellResult {
    pub path: String,
    pub text: String,
    pub result: Result<Vec<Misspelling>, String>,
}

/// Řádky textu, jak je uvidí Hunspell: všechno kromě běžného textu je nahrazené mezerami.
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

/// Rozebere výstup `hunspell -a` pro `lines` vstupních řádků. Každý řádek vstupu končí ve
/// výstupu prázdným řádkem; `&` a `#` jsou neznámá slova, pozice je bajt v řádku + 1 (za `^`).
pub(crate) fn parse_output(output: &str, lines: &[String]) -> Vec<Misspelling> {
    let mut found = Vec::new();
    let mut line = 0;
    for row in output.lines().skip_while(|row| row.starts_with("@(#)")) {
        if row.is_empty() {
            line += 1;
            continue;
        }
        let (word, offset, suggestions) = if let Some(rest) = row.strip_prefix("& ") {
            let Some((head, list)) = rest.split_once(": ") else {
                continue;
            };
            let mut parts = head.split(' ');
            let (Some(word), Some(_), Some(offset)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let suggestions = list
                .split(", ")
                .take(MAX_SUGGESTIONS)
                .map(str::to_owned)
                .collect();
            (word, offset, suggestions)
        } else if let Some(rest) = row.strip_prefix("# ") {
            let Some((word, offset)) = rest.split_once(' ') else {
                continue;
            };
            (word, offset, Vec::new())
        } else {
            continue;
        };
        let Some(start) = offset
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|o| o.checked_sub(1))
        else {
            continue;
        };
        let end = start + word.len();
        let matches = lines
            .get(line)
            .and_then(|text| text.get(start..end))
            .is_some_and(|text| text == word);
        if matches {
            found.push(Misspelling {
                line,
                range: start..end,
                word: word.to_owned(),
                suggestions,
            });
        }
    }
    found
}

/// Jazyky z volby (`cs_CZ, en_US`) jako argument `-d` Hunspellu.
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

/// Zkontroluje text Hunspellem. Chyba je zpráva pro uživatele (chybí program nebo slovník).
pub(crate) fn check(
    text: &str,
    dictionaries: &str,
    personal: Option<&Path>,
) -> Result<Vec<Misspelling>, String> {
    if dictionaries.is_empty() {
        return Err("Kontrola pravopisu: v Nastavení není žádný jazyk.".to_owned());
    }
    let lines = masked_lines(text);
    let mut command = Command::new("hunspell");
    command.arg("-a").arg("-d").arg(dictionaries);
    if let Some(personal) = personal {
        command.arg("-p").arg(personal);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| {
            "Kontrola pravopisu potřebuje program hunspell se slovníky (např. balíčky \
             hunspell, hunspell-cs, hunspell-en_us)."
                .to_owned()
        })?;
    let mut input = String::with_capacity(text.len() + lines.len() * 2);
    for line in &lines {
        input.push('^');
        input.push_str(line);
        input.push('\n');
    }
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Kontrola pravopisu: hunspell nepřijímá vstup.".to_owned())?;
    // Vstup se píše v jiném vlákně, jinak by se při dlouhé poznámce oba konce zablokovaly.
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut output);
    }
    let mut errors = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut errors);
    }
    let _ = writer.join();
    let status = child
        .wait()
        .map_err(|error| format!("Kontrola pravopisu: {error}"))?;
    if !status.success() || !output.starts_with("@(#)") {
        return Err(hunspell_error(&errors, dictionaries));
    }
    Ok(parse_output(&output, &lines))
}

/// Česká hláška k chybě Hunspellu (UX-24): jeho vlastní texty jsou anglické a technické.
fn hunspell_error(errors: &str, dictionaries: &str) -> String {
    const MISSING: &str = "dictionary named \"";
    let missing = errors.lines().find_map(|line| {
        let rest = &line[line.find(MISSING)? + MISSING.len()..];
        rest.split('"').next().map(str::to_owned)
    });
    match missing {
        Some(name) => format!(
            "Slovník {name} není nainstalovaný. Nainstaluj balíček se slovníkem (např. \
             hunspell-cs, hunspell-en_us), nebo vypni kontrolu pravopisu v Nastavení → Moduly."
        ),
        None => format!(
            "Kontrola pravopisu: hunspell skončil chybou (slovníky: {dictionaries}). Vypnout ji \
             jde v Nastavení → Moduly."
        ),
    }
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
    let root = vault.canonicalize().map_err(|error| error.to_string())?;
    let real = file.canonicalize().map_err(|error| error.to_string())?;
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
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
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
    let mut handle = options.open(&file).map_err(|error| error.to_string())?;
    let mut line = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        line.push('\n');
    }
    line.push_str(word);
    line.push('\n');
    handle
        .write_all(line.as_bytes())
        .map_err(|error| error.to_string())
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
        Task::perform(
            async move {
                let result = check(&text, &languages, personal.as_deref());
                SpellResult { path, text, result }
            },
            Message::Spelled,
        )
    }

    /// Výsledek kontroly: platí jen pro poznámku, která je pořád otevřená beze změny.
    pub(super) fn spelled(&mut self, spelled: SpellResult) {
        let current = self
            .workspace
            .as_ref()
            .and_then(|w| w.note())
            .map(|note| note.relative().to_owned());
        if current.as_deref() != Some(spelled.path.as_str())
            || self.editor.editor().text() != spelled.text
        {
            return;
        }
        match spelled.result {
            Ok(found) => {
                self.spell_error = None;
                self.editor.set_misspellings(
                    found
                        .into_iter()
                        .map(|m| (m.line, m.range, m.word, m.suggestions))
                        .collect(),
                );
            }
            Err(error) => {
                // Chybějící Hunspell se ohlásí jednou, ne po každé úpravě.
                if self.spell_error.as_deref() != Some(error.as_str()) {
                    self.notice = Some(error.clone());
                }
                self.spell_error = Some(error);
                self.editor.set_misspellings(Vec::new());
            }
        }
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

    #[test]
    fn hunspell_output_maps_to_lines_and_bytes() {
        let lines = vec![
            "Toto je nejaky text".to_owned(),
            "žluťoučký kůň werd".to_owned(),
            "Samarr".to_owned(),
        ];
        let output = "@(#) International Ispell Version 3.2.06 (but really Hunspell 1.7.6)\n\
                      *\n*\n& nejaky 2 9: nějaký, nejaly\n*\n\n*\n*\n& werd 1 21: herd\n\n# Samarr 1\n\n";
        let found = parse_output(output, &lines);
        assert_eq!(
            found,
            vec![
                Misspelling {
                    line: 0,
                    range: 8..14,
                    word: "nejaky".into(),
                    suggestions: vec!["nějaký".into(), "nejaly".into()],
                },
                Misspelling {
                    line: 1,
                    range: 20..24,
                    word: "werd".into(),
                    suggestions: vec!["herd".into()],
                },
                Misspelling {
                    line: 2,
                    range: 0..6,
                    word: "Samarr".into(),
                    suggestions: vec![],
                },
            ]
        );
    }

    #[test]
    fn languages_are_sanitized_for_the_command_line() {
        assert_eq!(dictionaries("cs_CZ, en_US"), "cs_CZ,en_US");
        assert_eq!(dictionaries(" ; rm -rf, cs_CZ"), "rm,cs_CZ");
        assert_eq!(dictionaries("--help"), "");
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

    #[test]
    fn hunspell_errors_are_reported_in_czech() {
        let missing = hunspell_error(
            "Can't open affix or dictionary files for dictionary named \"cs_CZ\".",
            "cs_CZ,en_US",
        );
        assert!(
            missing.starts_with("Slovník cs_CZ není nainstalovaný."),
            "{missing}"
        );
        let other = hunspell_error("Segmentation fault", "cs_CZ");
        assert!(!other.contains("Segmentation"), "{other}");
        assert!(other.contains("cs_CZ"));
    }
}
