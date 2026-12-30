//! Nastavení (ADR 0010): schéma voleb, dvě vrstvy `config.toml` a zápis se zachováním
//! komentářů.
//!
//! - **Schéma:** každá volba má klíč (cesta v TOML, `tasks.done-date`), sekci, popisek, popis,
//!   typ a výchozí hodnotu. Jádro i moduly ho registrují (moduly přes `ModuleCtx::setting`);
//!   okno Nastavení se z něj generuje.
//! - **Vrstvy:** globální `~/.config/samar/config.toml` a `vault/.samar/config.toml`; vault má
//!   přednost (tabulky se slučují do hloubky).
//! - **Zápis** přes `toml_edit`: komentáře, pořadí a ostatní volby zůstanou.
//! - **Validace:** neplatná hodnota = varování a platí výchozí.
//! - **Migrace:** staré klíče se při načtení přepíšou na nové ([`migrate`]).

pub mod list;

use std::fmt::Display;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Typ volby.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    /// Celé číslo v rozsahu (včetně).
    Int {
        min: i64,
        max: i64,
    },
    /// Nula znamená „automaticky“, jinak celé číslo v rozsahu (včetně).
    AutoInt {
        min: i64,
        max: i64,
    },
    Text,
    /// Jedna z hodnot (`hodnota`, `popisek`).
    Choice(&'static [(&'static str, &'static str)]),
}

impl Kind {
    /// Číslo o krok `delta` od `value`, vždy platné; `None` = volba není číslo. Z automatiky (0)
    /// vede krok nahoru na nejmenší hodnotu a z ní krok dolů zpět na automatiku.
    pub fn step(self, value: i64, delta: i64) -> Option<i64> {
        let next = value.saturating_add(delta);
        match self {
            Self::Int { min, max } => Some(next.clamp(min, max)),
            Self::AutoInt { .. } if delta < 0 && value == 0 => Some(0),
            Self::AutoInt { min, .. } if delta < 0 && value <= min => Some(0),
            Self::AutoInt { min, max } => Some(next.clamp(min, max)),
            Self::Bool | Self::Text | Self::Choice(_) => None,
        }
    }
}

/// Hodnota volby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Text(String),
}

impl Value {
    /// Text pro pole v okně Nastavení.
    pub fn as_text(&self) -> String {
        match self {
            Self::Bool(b) => b.to_string(),
            Self::Int(n) => n.to_string(),
            Self::Text(t) => t.clone(),
        }
    }

    fn to_toml(&self) -> toml_edit::Value {
        match self {
            Self::Bool(b) => (*b).into(),
            Self::Int(n) => (*n).into(),
            Self::Text(t) => t.as_str().into(),
        }
    }
}

/// Volba ve schématu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    /// Cesta v TOML s tečkami (`tasks.done-date`).
    pub key: &'static str,
    /// Sekce okna Nastavení (`general`, `editor`… nebo id modulu).
    pub section: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    pub default: Value,
}

impl Setting {
    /// Převede hodnotu z TOML; `Err` = neplatná hodnota (s popisem).
    pub fn parse(&self, value: &toml::Value) -> Result<Value, String> {
        let invalid = || format!("„{}“ má neplatnou hodnotu {value}", self.key);
        match self.kind {
            Kind::Bool => value.as_bool().map(Value::Bool).ok_or_else(invalid),
            Kind::Int { min, max } => value
                .as_integer()
                .filter(|n| (min..=max).contains(n))
                .map(Value::Int)
                .ok_or_else(|| format!("{} (čekám číslo {min}–{max})", invalid())),
            Kind::AutoInt { min, max } => value
                .as_integer()
                .filter(|n| *n == 0 || (min..=max).contains(n))
                .map(Value::Int)
                .ok_or_else(|| format!("{} (čekám 0, nebo číslo {min}–{max})", invalid())),
            Kind::Text => value
                .as_str()
                .map(|s| Value::Text(s.to_owned()))
                .ok_or_else(invalid),
            Kind::Choice(choices) => value
                .as_str()
                .filter(|s| choices.iter().any(|(v, _)| v == s))
                .map(|s| Value::Text(s.to_owned()))
                .ok_or_else(|| {
                    let options: Vec<&str> = choices.iter().map(|(v, _)| *v).collect();
                    format!("{} (možnosti: {})", invalid(), options.join(", "))
                }),
        }
    }

    /// Převede text z pole v okně Nastavení; `Err` = neplatný vstup.
    pub fn parse_input(&self, text: &str) -> Result<Value, String> {
        let text = text.trim();
        let value = match self.kind {
            Kind::Bool => toml::Value::Boolean(text == "true"),
            Kind::Int { .. } | Kind::AutoInt { .. } => toml::Value::Integer(
                text.parse()
                    .map_err(|_| format!("„{text}“ není celé číslo"))?,
            ),
            Kind::Text | Kind::Choice(_) => toml::Value::String(text.to_owned()),
        };
        self.parse(&value)
    }
}

/// Odkud hodnota pochází.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    Global,
    Vault,
}

/// Hodnota v tabulce podle cesty s tečkami.
pub fn lookup<'a>(table: &'a toml::Table, key: &str) -> Option<&'a toml::Value> {
    let mut parts = key.split('.');
    let first = parts.next()?;
    let mut value = table.get(first)?;
    for part in parts {
        value = value.as_table()?.get(part)?;
    }
    Some(value)
}

/// Sloučí `top` do `base`: tabulky do hloubky, jinak vyhrává `top`.
pub fn merge(base: &mut toml::Table, top: &toml::Table) {
    for (key, value) in top {
        match (base.get_mut(key), value) {
            (Some(toml::Value::Table(existing)), toml::Value::Table(incoming)) => {
                merge(existing, incoming);
            }
            _ => {
                base.insert(key.clone(), value.clone());
            }
        }
    }
}

/// Chyba syntaxe v souboru `path` s textem `text`: na prvním řádku česká věta (`chyba
/// v config.toml na řádku 3.`), pod ní cesta a výpis parseru jako podrobnosti pro bublinu.
pub(crate) fn syntax_problem(
    path: &Path,
    text: &str,
    span: Option<Range<usize>>,
    error: &dyn Display,
) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    format!(
        "chyba v {}{}.\n{}\n{}",
        name.to_string_lossy(),
        at_line(text, span),
        path.display(),
        error.to_string().trim_end()
    )
}

/// ` na řádku 3` podle místa chyby v textu; prázdné, když ho parser nezná.
fn at_line(text: &str, span: Option<Range<usize>>) -> String {
    let Some(span) = span else {
        return String::new();
    };
    let before = text.bytes().take(span.start);
    let line = before.filter(|byte| *byte == b'\n').count() + 1;
    // Chyba na samém konci souboru patří k poslednímu řádku, ne za něj.
    format!(" na řádku {}", line.min(text.lines().count().max(1)))
}

/// Načte TOML tabulku ze souboru; chybějící soubor je prázdná tabulka, rozbitý chyba.
pub fn read_table(path: &Path) -> Result<toml::Table, String> {
    match fs::read_to_string(path) {
        Ok(text) => text
            .parse::<toml::Table>()
            .map_err(|e| syntax_problem(path, &text, e.span(), &e)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(error) => Err(format!("{}: {}", path.display(), crate::io_message(&error))),
    }
}

/// Dvě vrstvy nastavení.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layers {
    pub global: toml::Table,
    pub vault: toml::Table,
}

impl Layers {
    /// Sloučená konfigurace (vault přes globální).
    pub fn merged(&self) -> toml::Table {
        let mut merged = self.global.clone();
        merge(&mut merged, &self.vault);
        merged
    }

    /// Platná hodnota volby a odkud je; neplatná hodnota = výchozí.
    pub fn value(&self, setting: &Setting) -> (Value, Source) {
        for (table, source) in [(&self.vault, Source::Vault), (&self.global, Source::Global)] {
            if let Some(Ok(value)) = lookup(table, setting.key).map(|v| setting.parse(v)) {
                return (value, source);
            }
        }
        (setting.default.clone(), Source::Default)
    }

    /// Platná hodnota volby, která smí přijít jen z globálního nastavení uživatele. Hodnota
    /// v `config.toml` vaultu (cizí nebo synchronizovaný soubor) se úplně ignoruje: nepřepíše
    /// globální hodnotu ani ji nevrátí na výchozí (#143, #144).
    pub fn global_value(&self, setting: &Setting) -> (Value, Source) {
        match lookup(&self.global, setting.key).map(|v| setting.parse(v)) {
            Some(Ok(value)) => (value, Source::Global),
            _ => (setting.default.clone(), Source::Default),
        }
    }
}

/// Varování k neplatným hodnotám voleb ze schématu.
pub fn validate<'a>(
    schema: impl IntoIterator<Item = &'a Setting>,
    table: &toml::Table,
) -> Vec<String> {
    schema
        .into_iter()
        .filter_map(|setting| {
            let value = lookup(table, setting.key)?;
            setting
                .parse(value)
                .err()
                .map(|error| format!("Nastavení: {error}, platí výchozí."))
        })
        .collect()
}

/// Zapíše (`Some`) nebo odebere (`None`, návrat k výchozí) volbu `key` v souboru `path`;
/// komentáře, pořadí a ostatní volby zůstanou. Rozbitý soubor se nepřepíše.
pub fn write_value(path: &Path, key: &str, value: Option<&Value>) -> Result<(), String> {
    edit_document(path, |document| {
        let mut parts: Vec<&str> = key.split('.').collect();
        let last = parts.pop().ok_or("prázdný klíč")?;
        let mut table = document.as_table_mut();
        for part in parts {
            if value.is_none() && !table.contains_key(part) {
                return Ok(());
            }
            table = table
                .entry(part)
                .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))
                .as_table_mut()
                .ok_or_else(|| format!("„{part}“ není tabulka"))?;
        }
        match value {
            Some(value) => {
                table.insert(last, toml_edit::Item::Value(value.to_toml()));
            }
            None => {
                table.remove(last);
            }
        }
        Ok(())
    })
}

/// Zapíše tajnou hodnotu volby `key` čitelně do souboru `path` a nejdřív souboru nastaví práva
/// jen pro uživatele (0600), i když už existuje. Když práva nastavit nejde, nezapíše nic.
pub fn write_secret_value(path: &Path, key: &str, value: &Value) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {}", path.display(), crate::io_message(&e));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    crate::sync_connections::private_file(path).map_err(failed)?;
    write_value(path, key, Some(value))
}

/// Text volby `key` (tabulka nebo pole tabulek, např. `toolbar.item`) ze souboru `path`
/// jako samostatný TOML (`[[toolbar.item]]` …); prázdný, když v souboru není.
pub fn read_block(path: &Path, key: &str) -> Result<String, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(format!("{}: {}", path.display(), crate::io_message(&error))),
    };
    let document: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
        let problem = syntax_problem(path, &text, e.span(), &e);
        format!("Soubor nejde přečíst: {problem}")
    })?;
    let mut item = document.as_item();
    for part in key.split('.') {
        match item.get(part) {
            Some(inner) => item = inner,
            None => return Ok(String::new()),
        }
    }
    let mut out = toml_edit::DocumentMut::new();
    insert_path(out.as_table_mut(), key, item.clone())?;
    Ok(out.to_string())
}

/// Nahradí volbu `key` v souboru `path` obsahem `block` (TOML, který smí obsahovat jen
/// `key`); prázdný `block` volbu odebere. Komentáře a ostatní volby souboru zůstanou.
pub fn write_block(path: &Path, key: &str, block: &str) -> Result<(), String> {
    let parsed: toml_edit::DocumentMut = block.parse().map_err(|e: toml_edit::TomlError| {
        let line = at_line(block, e.span());
        format!("Neplatné TOML: chyba{line}.\n{}", e.to_string().trim_end())
    })?;
    let mut item = parsed.as_item();
    let parts: Vec<&str> = key.split('.').collect();
    for (depth, part) in parts.iter().enumerate() {
        let table = item
            .as_table_like()
            .ok_or_else(|| format!("Čekám jen „{key}“."))?;
        if let Some(other) = table.iter().map(|(name, _)| name).find(|name| name != part) {
            let prefix = parts[..depth].join(".");
            let other = if prefix.is_empty() {
                other.to_owned()
            } else {
                format!("{prefix}.{other}")
            };
            return Err(format!("Sem patří jen „{key}“, ne „{other}“."));
        }
        match table.get(part) {
            Some(inner) => item = inner,
            None => {
                return edit_document(path, |document| remove_path(document.as_table_mut(), key));
            }
        }
    }
    let item = item.clone();
    edit_document(path, |document| {
        insert_path(document.as_table_mut(), key, item)
    })
}

fn insert_path(
    table: &mut toml_edit::Table,
    key: &str,
    item: toml_edit::Item,
) -> Result<(), String> {
    let mut parts: Vec<&str> = key.split('.').collect();
    let last = parts.pop().ok_or("prázdný klíč")?;
    let mut table = table;
    for part in parts {
        let entry = table.entry(part).or_insert_with(|| {
            let mut inner = toml_edit::Table::new();
            inner.set_implicit(true);
            toml_edit::Item::Table(inner)
        });
        table = entry
            .as_table_mut()
            .ok_or_else(|| format!("„{part}“ není tabulka"))?;
    }
    table.insert(last, item);
    Ok(())
}

fn remove_path(table: &mut toml_edit::Table, key: &str) -> Result<(), String> {
    let mut parts: Vec<&str> = key.split('.').collect();
    let last = parts.pop().ok_or("prázdný klíč")?;
    let mut table = table;
    for part in parts {
        match table.get_mut(part).and_then(toml_edit::Item::as_table_mut) {
            Some(inner) => table = inner,
            None => return Ok(()),
        }
    }
    table.remove(last);
    Ok(())
}

/// Soubor s chybou syntaxe se nepřepisuje: proč a kde chyba je.
pub(crate) fn unwritable(path: &Path, text: &str, error: &toml_edit::TomlError) -> String {
    let problem = syntax_problem(path, text, error.span(), error);
    format!("Soubor nejde upravit: {problem}")
}

/// Upraví TOML dokument v souboru (chybějící = prázdný) a zapíše ho atomicky.
fn edit_document(
    path: &Path,
    change: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<(), String>,
) -> Result<(), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{}: {}", path.display(), crate::io_message(&error))),
    };
    let mut document: toml_edit::DocumentMut =
        text.parse().map_err(|e| unwritable(path, &text, &e))?;
    change(&mut document).map_err(|e| format!("{}: {e}", path.display()))?;
    let new = document.to_string();
    if new == text {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| format!("{}: {}", dir.display(), crate::io_message(&e)))?;
    }
    crate::atomic::write_atomic(path, new.as_bytes())
        .map_err(|e| format!("{}: {}", path.display(), crate::io_message(&e)))
}

/// Přejmenované volby: starý klíč → nový. Při načtení se starý klíč přepíše na nový (pokud nový
/// ještě není nastavený) a odebere se.
///
/// Platná volba schématu sem nesmí: migrace běží při každém načtení, takže by ji uživateli
/// pokaždé smazala. Proto tu není `formatting.emoji-completion` („Doplňovat po dvojtečce“ v modulu
/// Emoji). Kdo ji dřív měl vypnutou, tomu ji starší verze přepsala na `modules.emoji = false`;
/// to zůstává, jak je.
const MIGRATIONS: [(&str, &str); 4] = [
    // Funkce se staly moduly (ADR 0024).
    ("status.word-count", "modules.word-count"),
    ("toolbar.selection", "modules.selection-toolbar"),
    ("links.preview", "modules.link-preview"),
    ("folder-notes.enabled", "modules.folder-notes"),
];

/// Převede staré klíče v souboru na nové (komentáře zůstanou). Vrací popis provedených změn;
/// prázdný = nebylo co měnit.
pub fn migrate(path: &Path) -> Result<Vec<String>, String> {
    let table = read_table(path)?;
    let pending: Vec<(&str, &str)> = MIGRATIONS
        .iter()
        .copied()
        .filter(|(old, _)| lookup(&table, old).is_some())
        .collect();
    if pending.is_empty() {
        return Ok(Vec::new());
    }
    let mut notes = Vec::new();
    for (old, new) in pending {
        let value = lookup(&table, old).cloned();
        if lookup(&table, new).is_none()
            && let Some(value) = value.as_ref().and_then(toml::Value::as_bool)
        {
            write_value(path, new, Some(&Value::Bool(value)))?;
        }
        write_value(path, old, None)?;
        notes.push(format!("{old} → {new}"));
    }
    // Prázdné tabulky po odebraných klíčích odeber; jejich komentáře přejdou na další tabulku
    // (nebo na konec souboru), aby se neztratily.
    edit_document(path, |document| {
        let keys: Vec<String> = document.iter().map(|(key, _)| key.to_owned()).collect();
        let mut carried = String::new();
        for key in keys {
            let Some(table) = document
                .get_mut(&key)
                .and_then(toml_edit::Item::as_table_mut)
            else {
                continue;
            };
            let prefix = table
                .decor()
                .prefix()
                .and_then(toml_edit::RawString::as_str)
                .unwrap_or_default()
                .to_owned();
            if table.is_empty() {
                carried.push_str(&prefix);
                document.remove(&key);
            } else if !carried.is_empty() {
                table.decor_mut().set_prefix(format!("{carried}{prefix}"));
                carried.clear();
            }
        }
        if !carried.is_empty() {
            let trailing = document.trailing().as_str().unwrap_or_default().to_owned();
            document.set_trailing(format!("{trailing}{carried}"));
        }
        Ok(())
    })?;
    Ok(notes)
}

/// Globální konfigurace: `$XDG_CONFIG_HOME/samar/config.toml` (jinak `~/.config/…`).
pub fn global_config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("samar").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_secret_value_makes_an_existing_file_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "[editor]\nindent = 2\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write_secret_value(&path, "jira.token", &Value::Text("tajné".to_owned())).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(fs::read_to_string(&path).unwrap().contains("tajné"));

        let new = dir.path().join("nový").join("config.toml");
        write_secret_value(&new, "jira.token", &Value::Text("tajné".to_owned())).unwrap();
        assert_eq!(
            fs::metadata(&new).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn a_syntax_error_is_one_czech_sentence_with_the_line_and_details_below() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        for (text, line) in [("[editor\n", 1), ("[editor]\nindent = 2\nwrap = = 1\n", 3)] {
            fs::write(&path, text).unwrap();
            let error = read_table(&path).unwrap_err();
            let (sentence, details) = error.split_once('\n').unwrap();
            assert_eq!(sentence, format!("chyba v config.toml na řádku {line}."));
            assert!(details.starts_with(&path.display().to_string()));
            assert!(details.contains("TOML"), "{details}");
            let error = write_value(&path, "editor.indent", None).unwrap_err();
            assert_eq!(
                error.lines().next().unwrap(),
                format!("Soubor nejde upravit: chyba v config.toml na řádku {line}.")
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        let error = write_block(&path, "toolbar.item", "[[toolbar.item]\n").unwrap_err();
        assert_eq!(
            error.lines().next(),
            Some("Neplatné TOML: chyba na řádku 1.")
        );
    }

    const CHOICES: &[(&str, &str)] = &[("above", "Nad"), ("below", "Pod")];

    fn setting(key: &'static str, kind: Kind, default: Value) -> Setting {
        Setting {
            key,
            section: "x",
            label: "",
            description: "",
            kind,
            default,
        }
    }

    #[test]
    fn blocks_are_read_and_replaced_without_touching_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        fs::write(
            &file,
            "# můj komentář\nhomepage = \"a\"\n\n[[toolbar.item]]\ncommand = \"save\"\n",
        )
        .unwrap();
        let block = read_block(&file, "toolbar.item").unwrap();
        assert!(
            block.contains("[[toolbar.item]]") && block.contains("save"),
            "{block}"
        );
        write_block(
            &file,
            "toolbar.item",
            "[[toolbar.item]]\ncommand = \"find\"\n[[toolbar.item]]\ncommand = \"save\"\n",
        )
        .unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("# můj komentář") && text.contains("homepage"));
        assert_eq!(text.matches("[[toolbar.item]]").count(), 2, "{text}");
        assert!(write_block(&file, "toolbar.item", "homepage = \"b\"").is_err());
        assert!(write_block(&file, "toolbar.item", "[[toolbar.item").is_err());
        write_block(&file, "toolbar.item", "").unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("toolbar.item"));
    }

    #[test]
    fn automatic_numbers_skip_from_zero_to_the_smallest_value() {
        let kind = Kind::AutoInt {
            min: 120,
            max: 1200,
        };
        let width = setting("panels.left-width", kind, Value::Int(0));
        for (text, ok) in [("0", true), ("120", true), ("119", false), ("1201", false)] {
            assert_eq!(width.parse_input(text).is_ok(), ok, "{text}");
        }
        assert_eq!(kind.step(0, 10), Some(120));
        assert_eq!(kind.step(0, -10), Some(0));
        assert_eq!(kind.step(120, -10), Some(0));
        assert_eq!(kind.step(125, -10), Some(120));
        assert_eq!(kind.step(1195, 10), Some(1200));
        assert_eq!(Kind::Int { min: 0, max: 8 }.step(0, 1), Some(1));
        assert_eq!(Kind::Bool.step(0, 1), None);
    }

    #[test]
    fn values_are_parsed_validated_and_layered() {
        let done = setting("tasks.done-date", Kind::Bool, Value::Bool(true));
        let work = setting(
            "pomodoro.work",
            Kind::Int { min: 1, max: 240 },
            Value::Int(25),
        );
        let position = setting(
            "tasks.position",
            Kind::Choice(CHOICES),
            Value::Text("above".into()),
        );
        let layers = Layers {
            global: "[tasks]\ndone-date = false\nposition = \"below\"\n[pomodoro]\nwork = 50\n"
                .parse()
                .unwrap(),
            vault: "[pomodoro]\nwork = 0\n[tasks]\nposition = \"nikam\"\n"
                .parse()
                .unwrap(),
        };
        assert_eq!(layers.value(&done), (Value::Bool(false), Source::Global));
        // Neplatná hodnota ve vaultu: platí globální.
        assert_eq!(layers.value(&work), (Value::Int(50), Source::Global));
        assert_eq!(
            layers.value(&position),
            (Value::Text("below".into()), Source::Global)
        );
        let merged = layers.merged();
        assert_eq!(
            lookup(&merged, "tasks.done-date"),
            Some(&toml::Value::Boolean(false))
        );
        let warnings = validate([&done, &work, &position], &merged);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(work.parse_input("30"), Ok(Value::Int(30)));
        assert!(work.parse_input("tři").is_err() && work.parse_input("999").is_err());
    }

    #[test]
    fn global_value_ignores_the_vault_layer() {
        let encrypt = setting("sync.encrypt", Kind::Bool, Value::Bool(false));
        let url = setting("sync.url", Kind::Text, Value::Text(String::new()));
        let layers = Layers {
            global: "[sync]\nencrypt = true\n".parse().unwrap(),
            vault: "[sync]\nencrypt = false\nurl = \"https://cizi.example\"\n"
                .parse()
                .unwrap(),
        };
        // Vault globální hodnotu nepřepíše ani nevypne.
        assert_eq!(layers.value(&encrypt), (Value::Bool(false), Source::Vault));
        assert_eq!(
            layers.global_value(&encrypt),
            (Value::Bool(true), Source::Global)
        );
        // Hodnota jen ve vaultu se nepoužije, platí výchozí.
        assert_eq!(
            layers.global_value(&url),
            (Value::Text(String::new()), Source::Default)
        );
    }

    #[test]
    fn writing_keeps_comments_and_removing_resets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c").join("config.toml");
        write_value(&path, "tasks.done-date", Some(&Value::Bool(false))).unwrap();
        fs::write(
            &path,
            format!("# komentář\n{}", fs::read_to_string(&path).unwrap()),
        )
        .unwrap();
        write_value(&path, "pomodoro.work", Some(&Value::Int(30))).unwrap();
        write_value(&path, "homepage", Some(&Value::Text("Domov".into()))).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        // Komentář zůstane u své tabulky (klíče nejvyšší úrovně jsou v TOML před tabulkami).
        assert!(text.contains("# komentář\n[tasks]"), "{text}");
        let table = read_table(&path).unwrap();
        assert_eq!(
            lookup(&table, "pomodoro.work"),
            Some(&toml::Value::Integer(30))
        );
        write_value(&path, "tasks.done-date", None).unwrap();
        write_value(&path, "nic.tady", None).unwrap();
        assert_eq!(lookup(&read_table(&path).unwrap(), "tasks.done-date"), None);
        fs::write(&path, "rozbité = [").unwrap();
        assert!(write_value(&path, "a", Some(&Value::Int(1))).is_err());
    }

    #[test]
    fn migration_moves_old_keys_to_modules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "# hlavička\n[status]\nword-count = false\n# moje\n[links]\npreview = false\npreview-delay = 300\n[modules]\nlink-preview = true\n",
        )
        .unwrap();
        let notes = migrate(&path).unwrap();
        assert_eq!(notes.len(), 2);
        let table = read_table(&path).unwrap();
        assert_eq!(
            lookup(&table, "modules.word-count"),
            Some(&toml::Value::Boolean(false))
        );
        // Nová hodnota už nastavená má přednost.
        assert_eq!(
            lookup(&table, "modules.link-preview"),
            Some(&toml::Value::Boolean(true))
        );
        assert_eq!(
            lookup(&table, "links.preview-delay"),
            Some(&toml::Value::Integer(300))
        );
        assert!(lookup(&table, "status").is_none());
        let text = fs::read_to_string(&path).unwrap();
        // Komentář vyprázdněné tabulky `[status]` přešel na další tabulku.
        assert!(text.starts_with("# hlavička\n# moje\n[links]"), "{text}");
        assert!(migrate(&path).unwrap().is_empty());
    }

    #[test]
    fn migration_keeps_the_emoji_completion_option() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let text = "[formatting]\nemoji-completion = false\n";
        fs::write(&path, text).unwrap();
        assert!(migrate(&path).unwrap().is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        let table = read_table(&path).unwrap();
        assert_eq!(
            lookup(&table, "formatting.emoji-completion"),
            Some(&toml::Value::Boolean(false))
        );
        assert_eq!(lookup(&table, "modules.emoji"), None);
    }
}
