//! Čtení `vault/.samar/config.toml`. Zatím jen volby, které potřebuje navigace; celé schéma
//! voleb a okno Nastavení přijdou podle ADR 0010 a tenhle soubor převezmou.

use std::collections::BTreeMap;
use std::fs;

use serde::Deserialize;

use crate::vault::Vault;

/// Režim editoru poznámky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    /// Čistý Markdown se zvýrazněním syntaxe.
    Source,
    /// Značky se skrývají mimo řádky s kurzorem, obrázky a bloky se vykreslují na místě.
    #[default]
    LivePreview,
    /// Plně vykreslený dokument jen pro čtení: nic se nerozbaluje do zdroje.
    Reading,
}

impl EditorMode {
    /// Přepnutí Zdroj ↔ Live Preview; z čtení vede do Live Preview.
    pub fn toggled(self) -> Self {
        match self {
            Self::Source | Self::Reading => Self::LivePreview,
            Self::LivePreview => Self::Source,
        }
    }

    /// Přepnutí do čtení a zpět: z čtení se vrací `back` (režim, ze kterého se do čtení přešlo).
    pub fn toggled_reading(self, back: Self) -> Self {
        match self {
            Self::Reading if back != Self::Reading => back,
            Self::Reading => Self::LivePreview,
            _ => Self::Reading,
        }
    }

    /// Lze v režimu psát?
    pub fn is_editable(self) -> bool {
        self != Self::Reading
    }

    /// Režim podle názvu v konfiguraci nebo ve frontmatteru (`source`, `live-preview`, `reading`).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "source" => Some(Self::Source),
            "live-preview" => Some(Self::LivePreview),
            "reading" => Some(Self::Reading),
            _ => None,
        }
    }
}

/// Klíč frontmatteru, který určí režim poznámky: `samar-mode: reading`.
pub const MODE_PROPERTY: &str = "samar-mode";

/// Pravidlo výchozího režimu (`[[editor.rule]]`): platí pro složku (`folder`, včetně podsložek)
/// nebo pro vzor cesty (`pattern`, viz `glob`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ModeRule {
    folder: Option<String>,
    pattern: Option<String>,
    mode: EditorMode,
}

impl ModeRule {
    /// Přečte jedno pravidlo; chybné (bez režimu, bez složky i vzoru) se přeskočí.
    fn parse(value: &toml::Value) -> Option<Self> {
        let table = value.as_table()?;
        let text = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .map(|text| text.trim().trim_matches('/').to_owned())
                .filter(|text| !text.is_empty())
        };
        let mode = EditorMode::parse(table.get("mode")?.as_str()?)?;
        let rule = Self {
            folder: text("folder"),
            pattern: text("pattern"),
            mode,
        };
        (rule.folder.is_some() || rule.pattern.is_some()).then_some(rule)
    }

    fn matches(&self, relative: &str) -> bool {
        path_matches(self.folder.as_deref(), self.pattern.as_deref(), relative)
    }
}

/// Sekce `[editor]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct EditorSection {
    #[serde(default)]
    mode: Option<String>,
    /// Tab vloží tolik mezer (0 = tabulátor).
    #[serde(default)]
    indent: Option<i64>,
    /// Nejširší řádek textu v pixelech (0 = celá šířka panelu).
    #[serde(default, rename = "line-width")]
    line_width: Option<i64>,
    /// Prodleva automatického uložení po poslední úpravě v milisekundách.
    #[serde(default, rename = "autosave-delay")]
    autosave_delay: Option<i64>,
    /// Zalamovat dlouhé řádky (výchozí ano); bez zalamování editor roluje i vodorovně.
    #[serde(default)]
    wrap: Option<bool>,
    /// Pravidla `[[editor.rule]]`; čtou se po jednom, takže chybné pravidlo nezahodí ostatní.
    #[serde(default)]
    rule: Vec<toml::Value>,
}

/// Výchozí složka šablon.
pub const TEMPLATES_FOLDER: &str = ".samar/templates";

/// Sekce `[templates]`: složka šablon, výchozí šablona a pravidla podle složky.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct TemplatesSection {
    #[serde(default)]
    folder: Option<String>,
    /// Šablona nové poznámky, na kterou neplatí žádné pravidlo (prázdné = žádná).
    #[serde(default)]
    default: Option<String>,
    /// Pravidla `[[templates.rule]]` (`folder` nebo `pattern` + `template`).
    #[serde(default)]
    rule: Vec<toml::Value>,
}

/// Sekce `[linter]`: `on-save`, `modified-property` a volby pravidel (klíče pravidel zná
/// `samar_md::RULES`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct LinterSection {
    #[serde(default, rename = "on-save")]
    on_save: Option<bool>,
    #[serde(default, rename = "modified-property")]
    modified_property: Option<String>,
    #[serde(flatten)]
    rules: BTreeMap<String, toml::Value>,
}

/// Hodnota volby pravidla linteru z `[linter]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinterValue {
    Bool(bool),
    Int(i64),
    Text(String),
}

/// Nastavení linteru (pravidla převádí `samar_md::LintRules::from_settings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinterSettings {
    /// Upravit poznámku při uložení (Ctrl+S).
    pub on_save: bool,
    /// Vlastnost frontmatteru s časem úpravy (`None` = nenastavovat).
    pub modified_property: Option<String>,
    /// Volby pravidel podle klíče (`trailing-spaces`, `list-marker`…); chybí = výchozí.
    pub rules: BTreeMap<String, LinterValue>,
}

impl LinterSettings {
    /// Hodnota volby pravidla `key` (bez předpony `linter.`).
    pub fn rule(&self, key: &str) -> Option<&LinterValue> {
        self.rules.get(key)
    }
}

/// Nastavení jednoho Wasm rozšíření (`[extensions.název]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ExtensionSettings {
    /// Načíst rozšíření (výchozí ano).
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Smí číst poznámky.
    #[serde(default)]
    pub read: bool,
    /// Smí zapisovat poznámky.
    #[serde(default)]
    pub write: bool,
    /// Smí na síť.
    #[serde(default)]
    pub network: bool,
}

/// Sekce `[history]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct HistorySection {
    #[serde(default)]
    interval: Option<i64>,
    #[serde(default, rename = "keep-days")]
    keep_days: Option<i64>,
    #[serde(default, rename = "max-mb")]
    max_mb: Option<i64>,
}

/// Období periodické poznámky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Period {
    Day,
    Week,
    Month,
}

impl Period {
    pub const ALL: [Self; 3] = [Self::Day, Self::Week, Self::Month];

    /// Sekce v `config.toml` (`daily-notes`, `weekly-notes`, `monthly-notes`).
    pub fn section(self) -> &'static str {
        match self {
            Self::Day => "daily-notes",
            Self::Week => "weekly-notes",
            Self::Month => "monthly-notes",
        }
    }

    /// Výchozí formát názvu (tokeny moment.js).
    pub fn default_format(self) -> &'static str {
        match self {
            Self::Day => "YYYY-MM-DD",
            Self::Week => "GGGG-[W]WW",
            Self::Month => "YYYY-MM",
        }
    }

    /// První den období, do kterého patří `date` (týden začíná pondělím).
    pub fn start(self, date: jiff::civil::Date) -> jiff::civil::Date {
        match self {
            Self::Day => date,
            Self::Week => crate::date::monday(date),
            Self::Month => date.first_of_month(),
        }
    }
}

/// Sekce `[daily-notes]`, `[weekly-notes]` a `[monthly-notes]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct PeriodicSection {
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    template: Option<String>,
}

/// Kde leží periodické poznámky a z jaké šablony vznikají.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodicNotes {
    /// Složka od kořene vaultu (`""` = kořen).
    pub folder: String,
    /// Formát názvu (tokeny moment.js); může obsahovat `/` pro podsložky.
    pub format: String,
    /// Název šablony, je-li nastavená.
    pub template: Option<String>,
}

/// Pravidlo automatické šablony (`[[templates.rule]]`): nová poznámka ve složce `folder`
/// (včetně podsložek) nebo s cestou podle vzoru `pattern` dostane šablonu `template`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateRule {
    pub folder: Option<String>,
    pub pattern: Option<String>,
    /// Název šablony: cesta ve složce šablon bez `.md`.
    pub template: String,
}

impl TemplateRule {
    fn parse(value: &toml::Value) -> Result<Self, String> {
        let table = value
            .as_table()
            .ok_or_else(|| "pravidlo musí být tabulka".to_owned())?;
        let text = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .map(|text| text.trim().trim_matches('/').to_owned())
                .filter(|text| !text.is_empty())
        };
        let template = text("template").ok_or_else(|| "pravidlo nemá „template“".to_owned())?;
        let rule = Self {
            folder: text("folder"),
            pattern: text("pattern"),
            template,
        };
        if rule.folder.is_none() && rule.pattern.is_none() {
            return Err(format!(
                "pravidlo šablony „{}“ nemá „folder“ ani „pattern“",
                rule.template
            ));
        }
        Ok(rule)
    }

    /// Platí pravidlo pro poznámku `relative` (cesta od kořene vaultu s `/`)?
    pub fn matches(&self, relative: &str) -> bool {
        path_matches(self.folder.as_deref(), self.pattern.as_deref(), relative)
    }
}

/// Je `relative` ve složce `folder` (včetně podsložek) nebo odpovídá vzoru `pattern`?
fn path_matches(folder: Option<&str>, pattern: Option<&str>, relative: &str) -> bool {
    let in_folder = folder.is_some_and(|folder| {
        relative
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
    });
    in_folder || pattern.is_some_and(|pattern| crate::glob::matches(pattern, relative))
}

/// Sekce `[links]`: náhled odkazu po najetí myší.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct LinksSection {
    /// Ukazovat náhled cíle po najetí na odkaz (výchozí ano).
    #[serde(default)]
    preview: Option<bool>,
    /// Prodleva před náhledem v milisekundách (výchozí 500).
    #[serde(default, rename = "preview-delay")]
    preview_delay: Option<u64>,
}

/// Sekce `[formatting]`: barvy tagů, výchozí zvýraznění a emoji.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct FormattingSection {
    /// Každý tag má vlastní barvu z názvu (výchozí ano).
    #[serde(default, rename = "colored-tags")]
    colored_tags: Option<bool>,
    /// Název barvy z `[highlight]` v `theme.toml` pro `==zvýraznění==` (výchozí `yellow`).
    #[serde(default, rename = "default-highlight")]
    default_highlight: Option<String>,
    /// Doplňování emoji po `:` (výchozí ano).
    #[serde(default, rename = "emoji-completion")]
    emoji_completion: Option<bool>,
}

/// Sekce `[toolbar]`: plovoucí lišta nad výběrem a položky lišty poznámky.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct ToolbarSection {
    /// Plovoucí formátovací lišta nad výběrem (výchozí ano).
    #[serde(default)]
    selection: Option<bool>,
    /// Položky lišty poznámky `[[toolbar.item]]`; čtou se po jedné, chybná nezahodí ostatní.
    #[serde(default)]
    item: Vec<toml::Value>,
}

/// Sekce `[folder-notes]`: poznámka složky (Folder Note).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct FolderNotesSection {
    /// Klik na složku otevře její poznámku (výchozí ano).
    #[serde(default)]
    enabled: Option<bool>,
    /// `inside` (`Složka/Složka.md`, výchozí) nebo `outside` (`Složka.md` vedle složky).
    #[serde(default)]
    location: Option<String>,
    /// Skrýt poznámku složky ve stromu (výchozí ano).
    #[serde(default)]
    hide: Option<bool>,
}

/// Kde leží poznámka složky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderNotes {
    /// `Složka/Složka.md` (jinak `Složka.md` vedle složky).
    pub inside: bool,
    /// Poznámka složky se ve stromu neukazuje.
    pub hide: bool,
}

impl FolderNotes {
    /// Cesta poznámky složky `folder` (relativní cesta složky).
    pub fn note_of(&self, folder: &str) -> String {
        let folder = folder.trim_end_matches('/');
        let name = folder.rsplit('/').next().unwrap_or(folder);
        if self.inside {
            format!("{folder}/{name}.md")
        } else {
            format!("{folder}.md")
        }
    }

    /// Je `path` poznámkou nějaké složky z `folders`? (Pro skrytí ve stromu.)
    pub fn is_folder_note(&self, path: &str, is_folder: impl Fn(&str) -> bool) -> bool {
        let Some(stem) = path.strip_suffix(".md") else {
            return false;
        };
        if self.inside {
            let (folder, name) = stem.rsplit_once('/').unwrap_or(("", stem));
            let folder_name = folder.rsplit('/').next().unwrap_or(folder);
            !folder.is_empty() && folder_name == name && is_folder(folder)
        } else {
            is_folder(stem)
        }
    }
}

/// Sekce `[status]`: stavový řádek.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct StatusSection {
    /// Počet slov a znaků (výchozí ano).
    #[serde(default, rename = "word-count")]
    word_count: Option<bool>,
}

/// Sekce `[tasks]`: dokončování úkolů a vlastní stavy.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct TasksSection {
    /// Doplnit `✅ datum` při dokončení (výchozí ano).
    #[serde(default, rename = "done-date")]
    done_date: Option<bool>,
    /// Doplnit `❌ datum` při zrušení (výchozí ano).
    #[serde(default, rename = "cancelled-date")]
    cancelled_date: Option<bool>,
    /// Kam vložit novou instanci opakovaného úkolu: `above` (výchozí) nebo `below`.
    #[serde(default, rename = "recurrence-position")]
    recurrence_position: Option<String>,
    /// Vlastní stavy `[[tasks.status]]`; čtou se po jednom, chybný nezahodí ostatní.
    #[serde(default)]
    status: Vec<toml::Value>,
}

/// Vlastní stav úkolu (`[[tasks.status]] symbol = "/", name = "Dělám", kind = "in-progress",
/// next = "x"`). Druh je `todo`, `in-progress`, `done`, `cancelled` nebo `non-task`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStatusDef {
    pub symbol: char,
    pub name: String,
    pub kind: String,
    /// Stav po kliknutí; výchozí `x` (u hotových a zrušených mezera).
    pub next: Option<char>,
}

const STATUS_KINDS: [&str; 5] = ["todo", "in-progress", "done", "cancelled", "non-task"];

impl TaskStatusDef {
    fn parse(value: &toml::Value) -> Result<Self, String> {
        let table = value
            .as_table()
            .ok_or_else(|| "stav musí být tabulka".to_owned())?;
        let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
        let single = |key: &str| -> Result<Option<char>, String> {
            let Some(value) = text(key) else {
                return Ok(None);
            };
            let mut chars = value.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c != ']' && c != '\n' => Ok(Some(c)),
                _ => Err(format!("„{key}“ musí být jeden znak, ne „{value}“")),
            }
        };
        let symbol = single("symbol")?.ok_or_else(|| "stav nemá „symbol“".to_owned())?;
        let kind = text("kind").unwrap_or("todo").trim().to_lowercase();
        if !STATUS_KINDS.contains(&kind.as_str()) {
            return Err(format!(
                "stav „{symbol}“ má neznámý druh „{kind}“ (todo, in-progress, done, cancelled, non-task)"
            ));
        }
        Ok(Self {
            symbol,
            name: text("name").map_or_else(|| symbol.to_string(), |n| n.trim().to_owned()),
            kind,
            next: single("next")?,
        })
    }
}

/// Volby úkolů z `[tasks]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOptions {
    pub done_date: bool,
    pub cancelled_date: bool,
    /// Nová instance opakovaného úkolu nad dokončeným (jinak pod ním).
    pub recurrence_above: bool,
    pub statuses: Vec<TaskStatusDef>,
}

/// Zapnutí modulů z `[modules]` jedné vrstvy nastavení; hodnoty, které nejsou `true`/`false`,
/// vynechá.
pub fn module_flags(table: &toml::Table) -> BTreeMap<String, bool> {
    table
        .get("modules")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .filter_map(|(id, value)| Some((id.clone(), value.as_bool()?)))
        .collect()
}

/// Zapíše `[modules] id = enabled` do souboru nastavení `path` (vaultu, nebo společného);
/// komentáře, pořadí a ostatní volby zůstanou (`toml_edit`). Soubor, který nejde rozebrat, se
/// nepřepíše.
///
/// Zapisují se jen odchylky od vrstvy pod souborem: `below` je společné nastavení, zapisuje-li
/// se do vaultu, jinak prázdná tabulka. Platí-li stav i bez zápisu (ze společného nastavení,
/// jinak výchozí), klíč se odstraní, aby se nastavení nezamrazilo na dnešních hodnotách. Modul
/// vypnutý ve společném nastavení tak jde ve vaultu zapnout: jeho `true` se zapíše.
pub fn write_module(
    path: &std::path::Path,
    id: &str,
    enabled: bool,
    below: &toml::Table,
) -> Result<(), String> {
    let inherited = module_flags(below)
        .get(id)
        .copied()
        .or_else(|| crate::module::builtin_manifest(id).map(|m| m.default_enabled));
    let is_default = inherited == Some(enabled);
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && is_default => {
            return Ok(());
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{}: {}", path.display(), crate::io_message(&error))),
    };
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| crate::settings::unwritable(path, &text, &e))?;
    if is_default && !document.contains_key("modules") {
        return Ok(());
    }
    let modules = document
        .entry("modules")
        .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))
        .as_table_mut()
        .ok_or_else(|| format!("{}: „modules“ není tabulka", path.display()))?;
    if is_default {
        let _ = modules.remove(id);
    } else {
        modules.insert(id, toml_edit::value(enabled));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| format!("{}: {}", dir.display(), crate::io_message(&e)))?;
    }
    crate::atomic::write_atomic(path, document.to_string().as_bytes())
        .map_err(|e| format!("{}: {}", path.display(), crate::io_message(&e)))
}

/// Sekce `[pomodoro]`: délky fází v minutách.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct PomodoroSection {
    #[serde(default)]
    work: Option<u32>,
    #[serde(default, rename = "short-break")]
    short_break: Option<u32>,
    #[serde(default, rename = "long-break")]
    long_break: Option<u32>,
    /// Po kolika pomodorech přijde dlouhá přestávka.
    #[serde(default, rename = "long-break-every")]
    long_break_every: Option<u32>,
}

/// Délky fází Pomodora (minuty) a počet pomodor do dlouhé přestávky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PomodoroSettings {
    pub work: u32,
    pub short_break: u32,
    pub long_break: u32,
    pub long_break_every: u32,
}

impl Default for PomodoroSettings {
    fn default() -> Self {
        Self {
            work: 25,
            short_break: 5,
            long_break: 15,
            long_break_every: 4,
        }
    }
}

/// Co položka lišty poznámky udělá.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolbarCommand {
    /// Akce se zkratkou nebo příkaz (`action = "table-insert"`, jména jako v `[keys]`).
    Action(String),
    /// Vloží text na místo kurzoru (`insert = "- [ ] "`).
    Insert(String),
    /// Otevře poznámku jako wikilink (`open = "Projekty/Plán#Termíny"`).
    Open(String),
}

/// Položka lišty poznámky (`[[toolbar.item]]`), jako plugin Note Toolbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarItem {
    pub label: String,
    pub command: ToolbarCommand,
    /// Položka je jen u poznámek v této složce (včetně podsložek).
    pub folder: Option<String>,
}

impl ToolbarItem {
    fn parse(value: &toml::Value) -> Result<Self, String> {
        let table = value
            .as_table()
            .ok_or_else(|| "položka lišty musí být tabulka".to_owned())?;
        let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
        let label = text("label")
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .ok_or_else(|| "položka lišty nemá „label“".to_owned())?
            .to_owned();
        let commands: Vec<ToolbarCommand> = [
            text("action").map(|a| ToolbarCommand::Action(a.trim().to_owned())),
            text("insert").map(|t| ToolbarCommand::Insert(t.to_owned())),
            text("open").map(|o| ToolbarCommand::Open(o.trim().to_owned())),
        ]
        .into_iter()
        .flatten()
        .collect();
        let [command] = <[ToolbarCommand; 1]>::try_from(commands).map_err(|_| {
            format!("položka lišty „{label}“ musí mít právě jedno z: action, insert, open")
        })?;
        let folder = text("folder")
            .map(|folder| folder.trim().trim_matches('/').to_owned())
            .filter(|folder| !folder.is_empty());
        Ok(Self {
            label,
            command,
            folder,
        })
    }

    /// Patří položka k poznámce `relative` (cesta od kořene vaultu s `/`)?
    pub fn applies_to(&self, relative: &str) -> bool {
        self.folder.as_deref().is_none_or(|folder| {
            relative
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct VaultConfig {
    /// Poznámka otevřená při startu (relativní cesta, `.md` lze vynechat).
    #[serde(default)]
    pub homepage: Option<String>,
    /// Přepsání klávesových zkratek: `[keys]` s dvojicemi `akce = "Ctrl+O"`.
    #[serde(default)]
    keys: BTreeMap<String, toml::Value>,
    /// Výchozí režim editoru: `[editor] mode = "live-preview"`, `"source"` nebo `"reading"`.
    #[serde(default)]
    editor: EditorSection,
    /// Náhled odkazů: `[links] preview = true`, `preview-delay = 500`.
    #[serde(default)]
    links: LinksSection,
    /// Formátování: `[formatting] colored-tags = true`, `default-highlight = "yellow"`,
    /// `emoji-completion = true`.
    #[serde(default)]
    formatting: FormattingSection,
    /// Lišty: `[toolbar] selection = true` a položky `[[toolbar.item]]`.
    #[serde(default)]
    toolbar: ToolbarSection,
    /// Stavový řádek: `[status] word-count = true`.
    #[serde(default)]
    status: StatusSection,
    /// Poznámky složek: `[folder-notes] enabled = true`, `location = "inside"`, `hide = true`.
    #[serde(default, rename = "folder-notes")]
    folder_notes: FolderNotesSection,
    /// Úkoly: `[tasks] done-date = true`, `recurrence-position = "above"`, `[[tasks.status]]`.
    #[serde(default)]
    tasks: TasksSection,
    /// Pomodoro: `[pomodoro] work = 25`, `short-break = 5`, `long-break = 15`,
    /// `long-break-every = 4`.
    #[serde(default)]
    pomodoro: PomodoroSection,
    /// Linter: `[linter] on-save`, pravidla.
    #[serde(default)]
    linter: LinterSection,
    /// Historie verzí: `[history] interval` (minuty), `keep-days`.
    #[serde(default)]
    history: HistorySection,
    /// Wasm rozšíření: `[extensions.název] read = true, write = false, network = false`.
    #[serde(default)]
    extensions: BTreeMap<String, toml::Value>,
    /// Denní, týdenní a měsíční poznámky: `folder`, `format`, `template`.
    #[serde(default, rename = "daily-notes")]
    daily_notes: PeriodicSection,
    #[serde(default, rename = "weekly-notes")]
    weekly_notes: PeriodicSection,
    #[serde(default, rename = "monthly-notes")]
    monthly_notes: PeriodicSection,
    /// Šablony: `[templates] folder`, `default` a `[[templates.rule]]`.
    #[serde(default)]
    templates: TemplatesSection,
    /// Zapnuté a vypnuté moduly: `[modules] tasks = false` (ADR 0009).
    #[serde(default)]
    modules: BTreeMap<String, toml::Value>,
    /// Kam se zakládají nové poznámky: `[new-notes] location = "root"`, `folder = "Inbox"`.
    #[serde(default, rename = "new-notes")]
    new_notes: NewNotesSection,
    /// Soubory: `[files] delete-to = "trash"`, `"vault"` nebo `"direct"`.
    #[serde(default)]
    files: FilesSection,
    /// Přílohy: `[attachments] folder = "Přílohy"` (tvar jako v Obsidianu, viz `attachments`).
    #[serde(default)]
    attachments: AttachmentsSection,
    /// Index: `[index] exclude = "Archiv/Staré, Export"` (složky oddělené čárkou; pole se přijme také).
    #[serde(default)]
    index: IndexSection,
}

/// Sekce `[index]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct IndexSection {
    #[serde(default)]
    exclude: Option<toml::Value>,
}

/// Sekce `[files]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct FilesSection {
    /// `trash` (koš systému, výchozí), `vault` (koš ve vaultu), `direct` (smazat přímo).
    #[serde(default, rename = "delete-to")]
    delete_to: Option<String>,
}

/// Sekce `[attachments]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct AttachmentsSection {
    #[serde(default)]
    folder: Option<String>,
}

/// Sekce `[new-notes]`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct NewNotesSection {
    /// `root` (kořen vaultu, výchozí), `current` (složka aktivní poznámky), `folder` (pevná).
    #[serde(default)]
    location: Option<String>,
    /// Složka pro `location = "folder"` (cesta od kořene vaultu).
    #[serde(default)]
    folder: Option<String>,
    /// Tvar odkazu, který Samar vkládá na novou poznámku: `wiki` (výchozí), `markdown`.
    #[serde(default, rename = "link-format")]
    link_format: Option<String>,
    /// Tvar cesty ve vkládaném odkazu: `shortest` (výchozí), `relative`, `absolute`.
    #[serde(default, rename = "link-path")]
    link_path: Option<String>,
}

/// Kam se zakládá nová poznámka mimo kontextové menu stromu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewNoteLocation {
    /// Kořen vaultu.
    Root,
    /// Složka aktivní poznámky.
    Current,
    /// Pevná složka (cesta od kořene vaultu, bez lomítek na krajích).
    Folder(String),
}

impl VaultConfig {
    /// Načte konfiguraci vaultu. Chybějící soubor nebo neplatná hodnota dá výchozí hodnoty,
    /// ostatní klíče se ignorují.
    pub fn load(vault: &Vault) -> Self {
        Self::load_layered(None, vault).0
    }

    /// Načte globální (`global`, je-li) a vaultovou konfiguraci a sloučí je (vault má přednost).
    /// Staré klíče v obou souborech převede (`settings::migrate`). Vrací konfiguraci, obě vrstvy
    /// a varování (rozbitý soubor, provedená migrace).
    pub fn load_layered(
        global: Option<&std::path::Path>,
        vault: &Vault,
    ) -> (Self, crate::settings::Layers, Vec<String>) {
        use crate::settings::{Layers, migrate, read_table};
        let mut warnings = Vec::new();
        let vault_file = vault.config_file();
        let mut read = |path: &std::path::Path, what: &str| {
            let migrated = migrate(path);
            let table = match read_table(path) {
                Ok(table) => table,
                // Tutéž chybu hlásí i převod, stačí jednou.
                Err(error) => {
                    warnings.push(format!("{what} se nepodařilo načíst: {error}"));
                    return toml::Table::new();
                }
            };
            match migrated {
                Ok(notes) if !notes.is_empty() => warnings.push(format!(
                    "Nastavení převedeno na novou verzi ({}): {}.",
                    path.display(),
                    notes.join(", ")
                )),
                Ok(_) => {}
                Err(error) => warnings.push(format!(
                    "{what} se nepodařilo převést na novou verzi: {error}"
                )),
            }
            table
        };
        let layers = Layers {
            global: global
                .map(|path| read(path, "Společné nastavení"))
                .unwrap_or_default(),
            vault: read(&vault_file, "Nastavení vaultu"),
        };
        let merged = layers.merged();
        let mut config: Self = toml::Value::Table(merged).try_into().unwrap_or_default();
        config.homepage = config
            .homepage
            .map(|page| page.trim().to_owned())
            .filter(|page| !page.is_empty());
        // Přímé mazání (bez koše) smí zapnout jen uživatel ve svém globálním nastavení. Vault
        // (cizí nebo synchronizovaný soubor) si může vybrat jen mezi koši; jeho „direct“ se
        // nepoužije a platí globální hodnota.
        let global_delete = layers
            .global
            .get("files")
            .and_then(|files| files.get("delete-to"))
            .and_then(toml::Value::as_str)
            .map(|value| value.trim().to_owned());
        if config.delete_mode() == crate::DeleteMode::Direct
            && global_delete.as_deref() != Some("direct")
        {
            config.files.delete_to = global_delete;
        }
        (config, layers, warnings)
    }

    /// Složka příloh pro poznámku `note` jako cesta od kořene vaultu: `[attachments] folder`,
    /// jinak `attachmentFolderPath` z Obsidianu, jinak `Přílohy`.
    pub fn attachment_folder(&self, vault: &Vault, note: Option<&str>) -> String {
        let setting = crate::attachments::folder_setting(self.attachments.folder.as_deref(), vault);
        crate::attachments::resolve_folder(&setting, note)
    }

    /// Výchozí režim editoru; chybějící nebo neznámá hodnota dá Live Preview.
    pub fn editor_mode(&self) -> EditorMode {
        self.editor
            .mode
            .as_deref()
            .and_then(EditorMode::parse)
            .unwrap_or_default()
    }

    /// Kolik mezer vloží Tab (`[editor] indent`, 0 = tabulátor, výchozí tabulátor).
    pub fn indent_spaces(&self) -> usize {
        self.editor
            .indent
            .and_then(|n| usize::try_from(n).ok())
            .map_or(0, |n| n.min(8))
    }

    /// Nejširší řádek textu v pixelech (`[editor] line-width`); `None` = celá šířka.
    pub fn line_width(&self) -> Option<f32> {
        self.editor
            .line_width
            .filter(|width| *width >= 200)
            .map(|width| width.min(4000) as f32)
    }

    /// Zalamují se dlouhé řádky (`[editor] wrap`, výchozí ano)?
    pub fn wrap_lines(&self) -> bool {
        self.editor.wrap.unwrap_or(true)
    }

    /// Prodleva automatického uložení (`[editor] autosave-delay`, výchozí 1000 ms).
    pub fn autosave_delay(&self) -> std::time::Duration {
        let ms = self
            .editor
            .autosave_delay
            .unwrap_or(1000)
            .clamp(200, 60_000);
        std::time::Duration::from_millis(u64::try_from(ms).unwrap_or(1000))
    }

    /// Prodleva před náhledem odkazu po najetí myší; `None`, když je náhled vypnutý
    /// (`[links] preview = false`). Prodleva je nejméně 100 ms a nejvýše 5 s.
    pub fn link_preview(&self) -> Option<std::time::Duration> {
        if self.links.preview == Some(false) || !self.module_flag("link-preview") {
            return None;
        }
        let millis = self.links.preview_delay.unwrap_or(500).clamp(100, 5000);
        Some(std::time::Duration::from_millis(millis))
    }

    /// Vkládá Samar odkazy na poznámky jako Markdown `[a](a.md)` místo `[[a]]`?
    pub fn markdown_links(&self) -> bool {
        self.new_notes.link_format.as_deref().map(str::trim) == Some("markdown")
    }

    /// Tvar vkládaných odkazů: `[new-notes] link-format` a `link-path`; co Samar nemá
    /// nastavené, převezme z `.obsidian/app.json` (`useMarkdownLinks`, `newLinkFormat`).
    pub fn link_style(&self, vault: &Vault) -> crate::obsidian::LinkStyle {
        let format = self.new_notes.link_format.as_deref().map(str::trim);
        let path = self
            .new_notes
            .link_path
            .as_deref()
            .and_then(crate::obsidian::LinkPath::parse);
        let obsidian = (format.is_none() || path.is_none()).then(|| crate::obsidian::read(vault));
        let markdown = match format {
            Some(format) => format == "markdown",
            None => obsidian
                .as_ref()
                .and_then(|o| o.markdown_links)
                .unwrap_or(false),
        };
        let path = path
            .or_else(|| obsidian.as_ref().and_then(|o| o.link_path))
            .unwrap_or_default();
        crate::obsidian::LinkStyle { markdown, path }
    }

    /// Kam se zakládá nová poznámka (`[new-notes] location`, `folder`). Pevná složka bez
    /// názvu nebo s `..` znamená kořen.
    pub fn new_note_location(&self) -> NewNoteLocation {
        location_from(
            self.new_notes.location.as_deref(),
            self.new_notes.folder.as_deref(),
        )
    }

    /// Jako [`Self::new_note_location`]; bez `[new-notes] location` platí `newFileLocation`
    /// a `newFileFolderPath` z `.obsidian/app.json`.
    pub fn new_note_location_in(&self, vault: &Vault) -> NewNoteLocation {
        if self.new_notes.location.is_some() {
            return self.new_note_location();
        }
        let obsidian = crate::obsidian::read(vault);
        location_from(
            obsidian.new_file_location.as_deref(),
            obsidian.new_file_folder.as_deref(),
        )
    }

    /// Kam se maže (`[files] delete-to`). Chybějící nebo neznámá hodnota = koš systému.
    pub fn delete_mode(&self) -> crate::DeleteMode {
        match self.files.delete_to.as_deref().map(str::trim) {
            Some("vault") => crate::DeleteMode::Vault,
            Some("direct") => crate::DeleteMode::Direct,
            _ => crate::DeleteMode::Trash,
        }
    }

    /// Mají tagy vlastní barvy podle názvu? (`[formatting] colored-tags`, výchozí ano.)
    pub fn colored_tags(&self) -> bool {
        self.formatting.colored_tags.unwrap_or(true)
    }

    /// Název barvy zvýraznění `==text==` (`[formatting] default-highlight`, výchozí `yellow`).
    pub fn default_highlight(&self) -> &str {
        self.formatting
            .default_highlight
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("yellow")
    }

    /// Nabízet emoji po napsání `:` a dvou znaků? (`[formatting] emoji-completion`, výchozí ano.)
    pub fn emoji_completion(&self) -> bool {
        self.formatting.emoji_completion.unwrap_or(true) && self.module_flag("emoji")
    }

    /// Je modul v `[modules]` zapnutý (chybí = výchozí zapnuto)? Staré volby (`[status]
    /// word-count`, `[toolbar] selection`…) převádí migrace nastavení sem.
    fn module_flag(&self, id: &str) -> bool {
        self.modules
            .get(id)
            .and_then(toml::Value::as_bool)
            .unwrap_or(true)
    }

    /// Poznámky složek, jsou-li zapnuté (`[folder-notes]`, výchozí zapnuté, uvnitř složky).
    pub fn folder_notes(&self) -> Option<FolderNotes> {
        if self.folder_notes.enabled == Some(false) || !self.module_flag("folder-notes") {
            return None;
        }
        Some(FolderNotes {
            inside: self.folder_notes.location.as_deref().map(str::trim) != Some("outside"),
            hide: self.folder_notes.hide.unwrap_or(true),
        })
    }

    /// Ukazovat plovoucí formátovací lištu nad výběrem? (`[toolbar] selection`, výchozí ano.)
    pub fn selection_toolbar(&self) -> bool {
        self.toolbar.selection.unwrap_or(true) && self.module_flag("selection-toolbar")
    }

    /// Ukazovat počet slov a znaků ve stavovém řádku? (`[status] word-count`, výchozí ano.)
    pub fn word_count(&self) -> bool {
        self.status.word_count.unwrap_or(true) && self.module_flag("word-count")
    }

    /// Zapnutí modulů z `[modules]` a varování k hodnotám, které nejsou `true`/`false`.
    pub fn modules(&self) -> (BTreeMap<String, bool>, Vec<String>) {
        let mut modules = BTreeMap::new();
        let mut warnings = Vec::new();
        for (id, value) in &self.modules {
            match value.as_bool() {
                Some(on) => {
                    modules.insert(id.clone(), on);
                }
                None => warnings.push(format!("Moduly: „{id}“ musí být true nebo false.")),
            }
        }
        (modules, warnings)
    }

    /// Délky fází Pomodora; chybějící nebo nesmyslná hodnota (0, víc než 4 hodiny) je výchozí.
    pub fn pomodoro(&self) -> PomodoroSettings {
        let defaults = PomodoroSettings::default();
        let pick = |value: Option<u32>, default: u32, max: u32| {
            value.filter(|v| (1..=max).contains(v)).unwrap_or(default)
        };
        let section = &self.pomodoro;
        PomodoroSettings {
            work: pick(section.work, defaults.work, 240),
            short_break: pick(section.short_break, defaults.short_break, 240),
            long_break: pick(section.long_break, defaults.long_break, 240),
            long_break_every: pick(section.long_break_every, defaults.long_break_every, 20),
        }
    }

    /// Volby úkolů a varování k chybným vlastním stavům (ty se přeskočí).
    pub fn task_options(&self) -> (TaskOptions, Vec<String>) {
        let mut statuses = Vec::new();
        let mut warnings = Vec::new();
        for value in &self.tasks.status {
            match TaskStatusDef::parse(value) {
                Ok(status) => statuses.push(status),
                Err(error) => warnings.push(format!("Úkoly: {error}.")),
            }
        }
        let position = self.tasks.recurrence_position.as_deref().map(str::trim);
        if let Some(other) = position.filter(|p| !matches!(*p, "above" | "below")) {
            warnings.push(format!(
                "Úkoly: recurrence-position „{other}“ neznám (above, below)."
            ));
        }
        let options = TaskOptions {
            done_date: self.tasks.done_date.unwrap_or(true),
            cancelled_date: self.tasks.cancelled_date.unwrap_or(true),
            recurrence_above: position != Some("below"),
            statuses,
        };
        (options, warnings)
    }

    /// Položky lišty poznámky a varování k chybným položkám (ty se přeskočí).
    pub fn toolbar_items(&self) -> (Vec<ToolbarItem>, Vec<String>) {
        let mut items = Vec::new();
        let mut warnings = Vec::new();
        for value in &self.toolbar.item {
            match ToolbarItem::parse(value) {
                Ok(item) => items.push(item),
                Err(error) => warnings.push(format!("Lišta poznámky: {error}.")),
            }
        }
        (items, warnings)
    }

    /// Režim podle prvního pravidla `[[editor.rule]]`, které platí pro poznámku `relative`
    /// (cesta od kořene vaultu s `/`).
    pub fn rule_mode(&self, relative: &str) -> Option<EditorMode> {
        self.editor
            .rule
            .iter()
            .filter_map(ModeRule::parse)
            .find(|rule| rule.matches(relative))
            .map(|rule| rule.mode)
    }

    /// Nastavení linteru (`[linter]`); chybějící hodnoty jsou výchozí.
    pub fn linter(&self) -> LinterSettings {
        let l = &self.linter;
        LinterSettings {
            on_save: l.on_save.unwrap_or(false),
            modified_property: l
                .modified_property
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(ToOwned::to_owned),
            rules: l
                .rules
                .iter()
                .filter_map(|(key, value)| {
                    let value = match value {
                        toml::Value::Boolean(b) => LinterValue::Bool(*b),
                        toml::Value::Integer(n) => LinterValue::Int(*n),
                        toml::Value::String(t) => LinterValue::Text(t.clone()),
                        _ => return None,
                    };
                    Some((key.clone(), value))
                })
                .collect(),
        }
    }

    /// Nastavení rozšíření `name` (chybí = výchozí: zapnuté, bez oprávnění) a varování,
    /// je-li sekce chybná.
    pub fn extension(&self, name: &str) -> (ExtensionSettings, Option<String>) {
        match self.extensions.get(name) {
            None => (ExtensionSettings::default(), None),
            Some(value) => match value.clone().try_into::<ExtensionSettings>() {
                Ok(settings) => (settings, None),
                Err(error) => (
                    ExtensionSettings::default(),
                    Some(format!("Rozšíření {name}: chybné nastavení ({error}).")),
                ),
            },
        }
    }

    /// Nastavení historie verzí (`[history] interval` v minutách 1–1440, `keep-days` 1–365,
    /// `max-mb` strop velikosti, 0 = bez stropu).
    pub fn history(&self) -> crate::history::HistorySettings {
        let minutes = self.history.interval.unwrap_or(5).clamp(1, 1440);
        crate::history::HistorySettings {
            interval: std::time::Duration::from_secs(u64::try_from(minutes).unwrap_or(5) * 60),
            keep_days: u32::try_from(self.history.keep_days.unwrap_or(7).clamp(1, 365))
                .unwrap_or(7),
            max_mb: u32::try_from(self.history.max_mb.unwrap_or(200).clamp(0, 100_000))
                .unwrap_or(200),
        }
    }

    /// Nastavení periodických poznámek daného období (prázdné hodnoty = výchozí).
    pub fn periodic(&self, period: Period) -> PeriodicNotes {
        let section = match period {
            Period::Day => &self.daily_notes,
            Period::Week => &self.weekly_notes,
            Period::Month => &self.monthly_notes,
        };
        let text = |value: &Option<String>| {
            value
                .as_deref()
                .map(|text| text.trim().trim_matches('/').to_owned())
                .filter(|text| !text.is_empty())
        };
        PeriodicNotes {
            folder: text(&section.folder).unwrap_or_default(),
            format: text(&section.format).unwrap_or_else(|| period.default_format().to_owned()),
            template: text(&section.template),
        }
    }

    /// Složka šablon od kořene vaultu (`[templates] folder`, výchozí `.samar/templates`).
    /// Složky, které index vynechává: vlastní složka šablon (jejich `{{title}}` a úkoly nemají
    /// být v grafu ani v Úkolech) a `[index] exclude`. `node_modules` vynechává index vždy.
    pub fn index_excluded(&self) -> Vec<String> {
        let mut folders = vec![self.templates_folder()];
        let listed: Vec<String> = match &self.index.exclude {
            Some(toml::Value::String(text)) => text.split(',').map(str::to_owned).collect(),
            Some(toml::Value::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        for folder in listed {
            let folder = folder.trim().trim_matches('/').to_owned();
            if !folder.is_empty() && !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        folders
    }

    pub fn templates_folder(&self) -> String {
        self.templates
            .folder
            .as_deref()
            .map(|folder| folder.trim().trim_matches('/'))
            .filter(|folder| !folder.is_empty())
            .unwrap_or(TEMPLATES_FOLDER)
            .to_owned()
    }

    /// Šablona nové poznámky `relative`: první platné pravidlo `[[templates.rule]]`, jinak
    /// `[templates] default`. Vrací i varování k chybným pravidlům (ta se přeskočí).
    pub fn template_for(&self, relative: &str) -> (Option<String>, Vec<String>) {
        let mut warnings = Vec::new();
        let mut found = None;
        for value in &self.templates.rule {
            match TemplateRule::parse(value) {
                Ok(rule) if found.is_none() && rule.matches(relative) => {
                    found = Some(rule.template);
                }
                Ok(_) => {}
                Err(error) => warnings.push(format!("Šablony: {error}.")),
            }
        }
        let default = self
            .templates
            .default
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(ToOwned::to_owned);
        (found.or(default), warnings)
    }

    /// Přepsání zkratek z `[keys]` a varování k hodnotám, které nejsou text.
    pub fn key_overrides(&self) -> (BTreeMap<String, String>, Vec<String>) {
        let mut overrides = BTreeMap::new();
        let mut warnings = Vec::new();
        for (action, value) in &self.keys {
            match value.as_str() {
                Some(text) => {
                    overrides.insert(action.clone(), text.to_owned());
                }
                None => warnings.push(format!("Zkratky: hodnota u akce „{action}“ musí být text.")),
            }
        }
        (overrides, warnings)
    }

    /// Cesta homepage jako poznámky vaultu (doplní `.md`), je-li nastavená a existuje.
    pub fn homepage_note(&self, vault: &Vault) -> Option<String> {
        let page = self.homepage.as_deref()?;
        let relative = if page.to_lowercase().ends_with(".md") {
            page.to_owned()
        } else {
            format!("{page}.md")
        };
        vault
            .resolve_note(&relative)
            .ok()
            .filter(|path| path.is_file())
            .map(|_| relative)
    }
}

/// Umístění nové poznámky z hodnot `location` a `folder` (Samar i Obsidian je mají stejné).
fn location_from(location: Option<&str>, folder: Option<&str>) -> NewNoteLocation {
    match location.map(str::trim) {
        Some("current") => NewNoteLocation::Current,
        Some("folder") => {
            let folder = folder.unwrap_or_default().trim().trim_matches('/');
            if folder.is_empty() || folder.split('/').any(|part| part == "..") {
                NewNoteLocation::Root
            } else {
                NewNoteLocation::Folder(folder.to_owned())
            }
        }
        _ => NewNoteLocation::Root,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_with(config: &str) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        fs::write(vault.config_file(), config).unwrap();
        (dir, vault)
    }

    #[test]
    fn reads_homepage_and_ignores_other_keys() {
        let (_dir, vault) =
            vault_with("theme = \"x\"\nhomepage = \" Domov \"\n[editor]\nsize = 3\n");
        assert_eq!(VaultConfig::load(&vault).homepage.as_deref(), Some("Domov"));
    }

    #[test]
    fn editor_mode_defaults_to_live_preview_and_reads_the_config() {
        let (_dir, vault) = vault_with("");
        assert_eq!(
            VaultConfig::load(&vault).editor_mode(),
            EditorMode::LivePreview
        );
        let (_dir, vault) = vault_with("[editor]\nmode = \"source\"\n");
        assert_eq!(VaultConfig::load(&vault).editor_mode(), EditorMode::Source);
        let (_dir, vault) = vault_with("[editor]\nmode = \"nesmysl\"\n");
        assert_eq!(
            VaultConfig::load(&vault).editor_mode(),
            EditorMode::LivePreview
        );
        assert_eq!(EditorMode::Source.toggled(), EditorMode::LivePreview);
        assert_eq!(EditorMode::Reading.toggled(), EditorMode::LivePreview);
        let (_dir, vault) = vault_with("[editor]\nmode = \"Reading\"\n");
        assert_eq!(VaultConfig::load(&vault).editor_mode(), EditorMode::Reading);
    }

    #[test]
    fn reading_toggle_returns_to_the_previous_mode() {
        let source = EditorMode::Source;
        assert_eq!(source.toggled_reading(source), EditorMode::Reading);
        assert_eq!(EditorMode::Reading.toggled_reading(source), source);
        assert_eq!(
            EditorMode::Reading.toggled_reading(EditorMode::Reading),
            EditorMode::LivePreview
        );
        assert!(source.is_editable());
        assert!(!EditorMode::Reading.is_editable());
    }

    #[test]
    fn rules_match_folders_and_patterns_and_the_first_one_wins() {
        let (_dir, vault) = vault_with(
            "[[editor.rule]]\nfolder = \"Archiv/\"\nmode = \"reading\"\n\
             [[editor.rule]]\npattern = \"*.log.md\"\nmode = \"source\"\n\
             [[editor.rule]]\nfolder = \"Archiv/Nove\"\nmode = \"live-preview\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert_eq!(config.rule_mode("Archiv/a.md"), Some(EditorMode::Reading));
        assert_eq!(
            config.rule_mode("Archiv/Nove/a.md"),
            Some(EditorMode::Reading)
        );
        assert_eq!(config.rule_mode("X/y.log.md"), Some(EditorMode::Source));
        assert_eq!(config.rule_mode("Archiv.md"), None);
        assert_eq!(config.rule_mode("Jine/a.md"), None);
    }

    #[test]
    fn toolbar_items_status_and_selection_toolbar() {
        let (_dir, vault) = vault_with(
            "[toolbar]\nselection = false\n[status]\nword-count = false\n\
             [[toolbar.item]]\nlabel = \"Tabulka\"\naction = \"table-insert\"\n\
             [[toolbar.item]]\nlabel = \"Úkol\"\ninsert = \"- [ ] \"\nfolder = \"Projekty/\"\n\
             [[toolbar.item]]\nlabel = \"Plán\"\nopen = \"Plán#Termíny\"\n\
             [[toolbar.item]]\nlabel = \"Dvě\"\naction = \"a\"\ninsert = \"b\"\n\
             [[toolbar.item]]\naction = \"find\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert!(!config.selection_toolbar());
        assert!(!config.word_count());
        let (items, warnings) = config.toolbar_items();
        assert_eq!(items.len(), 3);
        assert_eq!(warnings.len(), 2);
        assert_eq!(
            items[0].command,
            ToolbarCommand::Action("table-insert".into())
        );
        assert!(items[1].applies_to("Projekty/a.md"));
        assert!(!items[1].applies_to("Jiné/a.md"));
        assert!(items[2].applies_to("cokoli.md"));
        assert_eq!(
            items[2].command,
            ToolbarCommand::Open("Plán#Termíny".into())
        );

        let (_dir, vault) = vault_with("");
        let config = VaultConfig::load(&vault);
        assert!(config.selection_toolbar() && config.word_count());
        assert!(config.toolbar_items().0.is_empty());
    }

    #[test]
    fn extension_permissions_default_to_none() {
        let (_dir, vault) = vault_with(
            "[extensions.slova]\nread = true\n[extensions.vypnute]\nenabled = false\n[extensions.rozbite]\nread = \"ano\"\n",
        );
        let config = VaultConfig::load(&vault);
        let (slova, warning) = config.extension("slova");
        assert!(slova.read && !slova.write && !slova.network && warning.is_none());
        assert_eq!(config.extension("vypnute").0.enabled, Some(false));
        assert_eq!(
            config.extension("jiné"),
            (ExtensionSettings::default(), None)
        );
        let (broken, warning) = config.extension("rozbite");
        assert!(!broken.read && warning.is_some());
    }

    #[test]
    fn linter_and_history_settings() {
        let (_dir, vault) = vault_with("");
        let config = VaultConfig::load(&vault);
        let linter = config.linter();
        assert!(!linter.on_save && linter.rules.is_empty());
        assert_eq!(linter.modified_property, None);
        assert_eq!(config.history(), crate::history::HistorySettings::default());
        let (_dir, vault) = vault_with(
            "[linter]\non-save = true\nmax-blank-lines = 0\nlist-marker = \"*\"\n\
             trailing-spaces = false\nmodified-property = \" upraveno \"\n\
             [history]\ninterval = 0\nkeep-days = 30\n",
        );
        let config = VaultConfig::load(&vault);
        let linter = config.linter();
        assert!(linter.on_save);
        assert_eq!(linter.rule("max-blank-lines"), Some(&LinterValue::Int(0)));
        assert_eq!(
            linter.rule("list-marker"),
            Some(&LinterValue::Text("*".into()))
        );
        assert_eq!(
            linter.rule("trailing-spaces"),
            Some(&LinterValue::Bool(false))
        );
        assert_eq!(linter.rule("modified-property"), None);
        assert_eq!(linter.modified_property.as_deref(), Some("upraveno"));
        assert_eq!(
            config.history().interval,
            std::time::Duration::from_secs(60)
        );
        assert_eq!(config.history().keep_days, 30);
    }

    #[test]
    fn periodic_notes_defaults_and_overrides() {
        let (_dir, vault) = vault_with("");
        let config = VaultConfig::load(&vault);
        assert_eq!(
            config.periodic(Period::Week),
            PeriodicNotes {
                folder: String::new(),
                format: "GGGG-[W]WW".into(),
                template: None
            }
        );
        let (_dir, vault) = vault_with(
            "[daily-notes]\nfolder = \"/Denní/\"\nformat = \"YYYY/MM/YYYY-MM-DD\"\ntemplate = \"denní\"\n\
             [monthly-notes]\nformat = \" \"\ntemplate = \"\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert_eq!(
            config.periodic(Period::Day),
            PeriodicNotes {
                folder: "Denní".into(),
                format: "YYYY/MM/YYYY-MM-DD".into(),
                template: Some("denní".into())
            }
        );
        assert_eq!(config.periodic(Period::Month).format, "YYYY-MM");
        assert_eq!(config.periodic(Period::Month).template, None);
    }

    #[test]
    fn periods_start_on_the_day_monday_and_first_of_the_month() {
        let date = |y, m, d| jiff::civil::Date::new(y, m, d).unwrap();
        let day = date(2026, 11, 12);
        assert_eq!(Period::Day.start(day), day);
        assert_eq!(Period::Week.start(day), date(2026, 11, 9));
        assert_eq!(Period::Month.start(day), date(2026, 11, 1));
        // Týden přes přelom roku začíná pondělím v předchozím roce.
        assert_eq!(Period::Week.start(date(2027, 1, 3)), date(2026, 12, 28));
    }

    #[test]
    fn templates_folder_rules_and_default() {
        let (_dir, vault) = vault_with("");
        let config = VaultConfig::load(&vault);
        assert_eq!(config.templates_folder(), ".samar/templates");
        assert_eq!(config.template_for("a.md"), (None, vec![]));

        let (_dir, vault) = vault_with(
            "[templates]\nfolder = \"/Šablony/\"\ndefault = \"poznámka\"\n\
             [[templates.rule]]\nfolder = \"Projekty\"\ntemplate = \"projekt\"\n\
             [[templates.rule]]\ntemplate = \"bez-slozky\"\n\
             [[templates.rule]]\npattern = \"**/*.log.md\"\ntemplate = \"log\"\n\
             [[templates.rule]]\nfolder = \"Projekty/Web\"\ntemplate = \"web\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert_eq!(config.templates_folder(), "Šablony");
        let (found, warnings) = config.template_for("Projekty/Web/a.md");
        // Platí první pravidlo; chybné se ohlásí.
        assert_eq!(found.as_deref(), Some("projekt"));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("bez-slozky"));
        assert_eq!(
            config.template_for("x/den.log.md").0.as_deref(),
            Some("log")
        );
        assert_eq!(
            config.template_for("Jinde/a.md").0.as_deref(),
            Some("poznámka")
        );
        assert_eq!(
            config.template_for("Projekty.md").0.as_deref(),
            Some("poznámka")
        );
    }

    #[test]
    fn folder_notes_inside_outside_and_off() {
        let (_dir, vault) = vault_with("");
        let notes = VaultConfig::load(&vault)
            .folder_notes()
            .expect("výchozí zapnuto");
        assert_eq!(notes.note_of("Projekty/Samar"), "Projekty/Samar/Samar.md");
        let folders = ["Projekty", "Projekty/Samar"];
        let is_folder = |p: &str| folders.contains(&p);
        assert!(notes.is_folder_note("Projekty/Samar/Samar.md", is_folder));
        assert!(!notes.is_folder_note("Projekty/Samar/Jiná.md", is_folder));
        assert!(!notes.is_folder_note("Samar.md", is_folder));

        let (_dir, vault) = vault_with("[folder-notes]\nlocation = \"outside\"\nhide = false\n");
        let notes = VaultConfig::load(&vault).folder_notes().expect("zapnuto");
        assert_eq!(notes.note_of("Projekty/Samar"), "Projekty/Samar.md");
        assert!(notes.is_folder_note("Projekty.md", is_folder));
        assert!(!notes.hide);

        let (_dir, vault) = vault_with("[folder-notes]\nenabled = false\n");
        assert_eq!(VaultConfig::load(&vault).folder_notes(), None);
    }

    #[test]
    fn broken_rules_are_skipped_without_losing_the_others() {
        let (_dir, vault) = vault_with(
            "homepage = \"D\"\n[[editor.rule]]\nmode = \"reading\"\n\
             [[editor.rule]]\nfolder = \"A\"\nmode = \"nesmysl\"\n\
             [[editor.rule]]\nfolder = 5\nmode = \"reading\"\n\
             [[editor.rule]]\nfolder = \"B\"\nmode = \"reading\"\n",
        );
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage.as_deref(), Some("D"));
        assert_eq!(config.rule_mode("A/a.md"), None);
        assert_eq!(config.rule_mode("B/a.md"), Some(EditorMode::Reading));
    }

    #[test]
    fn broken_or_missing_config_gives_defaults() {
        let (_dir, vault) = vault_with("homepage = [");
        assert_eq!(VaultConfig::load(&vault), VaultConfig::default());
        let (_dir, vault) = vault_with("homepage = 5");
        assert_eq!(VaultConfig::load(&vault), VaultConfig::default());
        let (_dir, vault) = vault_with("homepage = \"  \"");
        assert_eq!(VaultConfig::load(&vault).homepage, None);
    }

    #[test]
    fn reads_key_overrides_and_reports_non_text_values() {
        let (_dir, vault) =
            vault_with("homepage = \"D\"\n[keys]\nquick-switcher = \"Alt+O\"\nbad = 5\n");
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage.as_deref(), Some("D"));
        let (overrides, warnings) = config.key_overrides();
        assert_eq!(
            overrides.get("quick-switcher").map(String::as_str),
            Some("Alt+O")
        );
        assert_eq!(overrides.len(), 1);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn index_excludes_templates_and_listed_folders() {
        let parse = |text: &str| -> VaultConfig { toml::from_str(text).expect("platné TOML") };
        assert_eq!(VaultConfig::default().index_excluded(), [TEMPLATES_FOLDER]);
        let config =
            parse("[templates]\nfolder = \"Šablony\"\n[index]\nexclude = [\"Export/\", \" \"]");
        assert_eq!(config.index_excluded(), ["Šablony", "Export"]);
        let config = parse("[index]\nexclude = \"A, B/C\"");
        assert_eq!(config.index_excluded(), [TEMPLATES_FOLDER, "A", "B/C"]);
    }

    #[test]
    fn obsidian_settings_fill_in_what_samar_does_not_set() {
        let parse = |text: &str| -> VaultConfig { toml::from_str(text).expect("platné TOML") };
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
        fs::write(
            dir.path().join(".obsidian/app.json"),
            r#"{"newFileLocation":"folder","newFileFolderPath":"Inbox/","useMarkdownLinks":true,"newLinkFormat":"relative"}"#,
        )
        .unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let style = parse("").link_style(&vault);
        assert!(style.markdown);
        assert_eq!(style.path, crate::obsidian::LinkPath::Relative);
        assert_eq!(
            parse("").new_note_location_in(&vault),
            NewNoteLocation::Folder("Inbox".into())
        );
        // Vlastní volby Samaru mají přednost.
        let own = parse(
            "[new-notes]\nlocation = \"root\"\nlink-format = \"wiki\"\nlink-path = \"absolute\"",
        );
        assert_eq!(own.new_note_location_in(&vault), NewNoteLocation::Root);
        let style = own.link_style(&vault);
        assert!(!style.markdown);
        assert_eq!(style.path, crate::obsidian::LinkPath::Absolute);
        assert!(!dir.path().join(".obsidian/workspace.json").exists());
    }

    #[test]
    fn new_note_location_defaults_to_the_root() {
        let parse = |text: &str| -> VaultConfig { toml::from_str(text).expect("platné TOML") };
        assert_eq!(parse("").new_note_location(), NewNoteLocation::Root);
        assert_eq!(
            parse("[new-notes]\nlocation = \"current\"").new_note_location(),
            NewNoteLocation::Current
        );
        assert_eq!(
            parse("[new-notes]\nlocation = \"folder\"\nfolder = \"/Inbox/\"").new_note_location(),
            NewNoteLocation::Folder("Inbox".into())
        );
        assert_eq!(
            parse("[new-notes]\nlocation = \"folder\"\nfolder = \"../ven\"").new_note_location(),
            NewNoteLocation::Root
        );
    }

    #[test]
    fn files_are_deleted_where_the_setting_says() {
        use crate::DeleteMode;
        let parse = |text: &str| -> VaultConfig { toml::from_str(text).expect("platné TOML") };
        for (text, mode) in [
            ("", DeleteMode::Trash),
            ("[files]\ndelete-to = \"trash\"", DeleteMode::Trash),
            ("[files]\ndelete-to = \"jinam\"", DeleteMode::Trash),
            ("[files]\ndelete-to = \"vault\"", DeleteMode::Vault),
            ("[files]\ndelete-to = \"direct\"", DeleteMode::Direct),
        ] {
            assert_eq!(parse(text).delete_mode(), mode, "{text}");
        }
    }

    #[test]
    fn only_the_global_settings_can_turn_on_direct_deleting() {
        use crate::DeleteMode;
        let load = |global: &str, local: &str| {
            let (dir, vault) = vault_with(local);
            let file = dir.path().join("global.toml");
            fs::write(&file, global).expect("globální nastavení");
            VaultConfig::load_layered(Some(&file), &vault)
                .0
                .delete_mode()
        };
        let direct = "[files]\ndelete-to = \"direct\"";
        let local_trash = "[files]\ndelete-to = \"vault\"";
        // Samotný vault přímé mazání nezapne, platí globální hodnota (nebo výchozí koš).
        assert_eq!(load("", direct), DeleteMode::Trash);
        assert_eq!(load(local_trash, direct), DeleteMode::Vault);
        // Globální „direct“ platí a vault si smí vybrat bezpečnější koš.
        assert_eq!(load(direct, ""), DeleteMode::Direct);
        assert_eq!(load(direct, direct), DeleteMode::Direct);
        assert_eq!(load(direct, local_trash), DeleteMode::Vault);
    }

    #[test]
    fn homepage_note_needs_an_existing_file() {
        let (_dir, vault) = vault_with("homepage = \"Domov\"");
        let config = VaultConfig::load(&vault);
        assert_eq!(config.homepage_note(&vault), None);
        fs::write(vault.root().join("Domov.md"), "x").unwrap();
        assert_eq!(config.homepage_note(&vault).as_deref(), Some("Domov.md"));

        let (_dir, vault) = vault_with("homepage = \"../ven.md\"");
        assert_eq!(VaultConfig::load(&vault).homepage_note(&vault), None);
    }

    #[test]
    fn link_preview_is_on_by_default_and_configurable() {
        use std::time::Duration;
        let (_dir, vault) = vault_with("");
        assert_eq!(
            VaultConfig::load(&vault).link_preview(),
            Some(Duration::from_millis(500))
        );
        let (_dir, vault) = vault_with("[links]\npreview-delay = 20\n");
        assert_eq!(
            VaultConfig::load(&vault).link_preview(),
            Some(Duration::from_millis(100))
        );
        let (_dir, vault) = vault_with("[links]\npreview = false\n");
        assert_eq!(VaultConfig::load(&vault).link_preview(), None);
    }

    #[test]
    fn formatting_defaults_and_overrides() {
        let (_dir, vault) = vault_with("");
        let config = VaultConfig::load(&vault);
        assert!(config.colored_tags());
        assert!(config.emoji_completion());
        assert_eq!(config.default_highlight(), "yellow");

        let (_dir, vault) = vault_with(
            "[formatting]\ncolored-tags = false\ndefault-highlight = \" green \"\nemoji-completion = false\n",
        );
        let config = VaultConfig::load(&vault);
        assert!(!config.colored_tags());
        assert!(!config.emoji_completion());
        assert_eq!(config.default_highlight(), "green");

        let (_dir, vault) = vault_with("[formatting]\ndefault-highlight = \"\"\n");
        assert_eq!(VaultConfig::load(&vault).default_highlight(), "yellow");
    }

    #[test]
    fn a_broken_config_is_reported_once_in_czech() {
        let (_dir, vault) = vault_with("[editor]\nindent = = 2\n");
        let (_, _, warnings) = VaultConfig::load_layered(None, &vault);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(
            warnings[0].lines().next(),
            Some("Nastavení vaultu se nepodařilo načíst: chyba v config.toml na řádku 2.")
        );
    }

    #[test]
    fn switching_off_emoji_completion_keeps_the_emoji_module_and_the_option() {
        let (_dir, vault) = vault_with("[formatting]\nemoji-completion = false\n");
        let (config, layers, warnings) = VaultConfig::load_layered(None, &vault);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!config.emoji_completion());
        assert!(config.module_flag("emoji"));
        assert_eq!(config.modules().0.get("emoji"), None);
        assert_eq!(
            crate::settings::lookup(&layers.vault, "formatting.emoji-completion"),
            Some(&toml::Value::Boolean(false))
        );
        let text = fs::read_to_string(vault.config_file()).unwrap();
        assert_eq!(text, "[formatting]\nemoji-completion = false\n");

        // Starší verze už volbu přepsala na vypnutý modul: tak to zůstane.
        let (_dir, vault) = vault_with("[modules]\nemoji = false\n");
        let config = VaultConfig::load(&vault);
        assert!(!config.module_flag("emoji"));
        assert!(!config.emoji_completion());
    }

    #[test]
    fn task_options_defaults_custom_statuses_and_warnings() {
        let (_dir, vault) = vault_with("");
        let (options, warnings) = VaultConfig::load(&vault).task_options();
        assert!(options.done_date && options.cancelled_date && options.recurrence_above);
        assert!(options.statuses.is_empty() && warnings.is_empty());

        let (_dir, vault) = vault_with(
            "[tasks]\ndone-date = false\nrecurrence-position = \"below\"\n\
             [[tasks.status]]\nsymbol = \"b\"\nname = \"Blokováno\"\nnext = \"/\"\n\
             [[tasks.status]]\nsymbol = \"ab\"\n\
             [[tasks.status]]\nsymbol = \"d\"\nkind = \"hotovo\"\n",
        );
        let (options, warnings) = VaultConfig::load(&vault).task_options();
        assert!(!options.done_date && !options.recurrence_above);
        assert_eq!(
            options.statuses,
            [TaskStatusDef {
                symbol: 'b',
                name: "Blokováno".into(),
                kind: "todo".into(),
                next: Some('/'),
            }]
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
    }

    #[test]
    fn pomodoro_defaults_and_overrides() {
        let (_dir, vault) = vault_with("");
        assert_eq!(
            VaultConfig::load(&vault).pomodoro(),
            PomodoroSettings::default()
        );
        let (_dir, vault) =
            vault_with("[pomodoro]\nwork = 50\nshort-break = 0\nlong-break-every = 2\n");
        let settings = VaultConfig::load(&vault).pomodoro();
        assert_eq!(settings.work, 50);
        assert_eq!(settings.short_break, 5);
        assert_eq!(settings.long_break_every, 2);
    }

    #[test]
    fn modules_are_read_and_written_with_comments_kept() {
        let (_dir, vault) =
            vault_with("# můj komentář\n[modules]\ntasks = false\nkanban = \"ne\"\n");
        let (modules, warnings) = VaultConfig::load(&vault).modules();
        assert_eq!(modules, BTreeMap::from([("tasks".to_owned(), false)]));
        assert_eq!(warnings.len(), 1);
        write_module(&vault.config_file(), "tasks", true, &toml::Table::new()).expect("zápis");
        write_module(&vault.config_file(), "toc", false, &toml::Table::new()).expect("zápis");
        let text = fs::read_to_string(vault.config_file()).expect("soubor");
        assert!(text.starts_with("# můj komentář\n"), "{text}");
        // Výchozí stav (zapnuté úkoly) se nezapisuje, klíč zmizí.
        assert!(!text.contains("tasks"), "{text}");
        let (modules, _) = VaultConfig::load(&vault).modules();
        assert_eq!(modules.get("tasks"), None);
        assert_eq!(modules.get("toc"), Some(&false));
        write_module(&vault.config_file(), "toc", true, &toml::Table::new()).expect("zápis");
        assert_eq!(VaultConfig::load(&vault).modules().0.get("toc"), None);

        let (_dir, vault) = vault_with("");
        fs::remove_file(vault.config_file()).ok();
        write_module(&vault.config_file(), "x", false, &toml::Table::new()).expect("nový soubor");
        assert_eq!(VaultConfig::load(&vault).modules().0.get("x"), Some(&false));
        let (_dir, vault) = vault_with("rozbité = [");
        assert!(write_module(&vault.config_file(), "x", false, &toml::Table::new()).is_err());
    }

    #[test]
    fn a_vault_turns_on_a_module_that_is_off_for_all_vaults() {
        let (dir, vault) = vault_with("");
        let global = dir.path().join("global.toml");
        let none = toml::Table::new();
        write_module(&global, "toc", false, &none).expect("společné");
        let modules = || VaultConfig::load_layered(Some(&global), &vault);
        assert_eq!(modules().0.modules().0.get("toc"), Some(&false));
        // Výchozí hodnota modulu je zapnuto, přesto se do vaultu zapíše: přebíjí společné vypnutí.
        let shared = modules().1.global;
        write_module(&vault.config_file(), "toc", true, &shared).expect("vault");
        assert_eq!(modules().0.modules().0.get("toc"), Some(&true));
        // Zpět na společný stav: ve vaultu zápis nezůstane.
        write_module(&vault.config_file(), "toc", false, &shared).expect("vault");
        assert!(module_flags(&modules().1.vault).is_empty());
        write_module(&global, "toc", true, &none).expect("společné");
        assert!(module_flags(&modules().1.global).is_empty());
    }
}
