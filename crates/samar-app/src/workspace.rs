//! Otevřený vault a poznámka v editoru: ukládání, reakce na změny z disku a konflikty.
//! Logika je tady bez UI, aby šla testovat na skutečných souborech.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use samar_core::{
    Conflict, EditorMode, EventKind, External, MODE_PROPERTY, NoteSession, PathList, SaveError,
    SortMode, TIMELOG_FILE, TimeLog, TreeEntry, TreeStyle, Vault, VaultConfig, VaultError,
    VaultEvent,
};
use samar_index::{BulkPlan, apply_plan, plan_rename, plan_rename_tag, revert_plan};

use crate::editor_view::{EditorState, ImageLoader, TabState};
use crate::tabs::{Tabs, moved_path};

/// Co brání uložení otevřené poznámky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Soubor se změnil nebo zmizel na disku a Samar ho nechce potichu přepsat.
    Conflict(Conflict),
    /// Zápis nebo čtení selhalo (text chyby pro stavový řádek).
    Failed(String),
}

/// Volba uživatele při konfliktu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Zahodit změny v editoru a načíst soubor z disku.
    LoadFromDisk,
    /// Přepsat disk obsahem editoru (nebo smazaný soubor znovu vytvořit).
    OverwriteDisk,
}

/// Výsledek pokusu o uložení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Yes,
    /// Nebylo co ukládat.
    Nothing,
    No,
}

/// „Cesta“ domovského tabu: žádná poznámka, jen přehled.
pub const HOME: &str = "";
/// Pseudo-cesta tabu s pohledy na úkoly (seznam, kanban, kalendář, agenda).
pub const TASKS_VIEW: &str = ":úkoly";
/// Pseudo-cesta tabu s grafem odkazů a radarem.
pub const GRAPH_VIEW: &str = ":graf";
pub const AGENT_VIEW: &str = ":agent";
pub const MEDIA_VIEW: &str = ":média";
/// Pseudo-cesta tabu „Koš“.
pub const DELETED_VIEW: &str = ":smazané";

/// Index znaku na začátku prvního řádku za frontmatterem (a za prázdným řádkem, který ho
/// odděluje); `None` bez frontmatteru.
fn after_frontmatter(text: &str) -> Option<usize> {
    let frontmatter = samar_md::frontmatter_of(text)?;
    let mut end = frontmatter.range.end.min(text.len());
    if text[end..].starts_with("\r\n") {
        end += 2;
    } else if text[end..].starts_with('\n') {
        end += 1;
    }
    Some(text.get(..end)?.chars().count())
}

/// Je cesta tabu pohled aplikace (domů, úkoly, graf, agent, média), ne soubor?
pub fn is_view(path: &str) -> bool {
    matches!(
        path,
        HOME | TASKS_VIEW | GRAPH_VIEW | AGENT_VIEW | MEDIA_VIEW | DELETED_VIEW
    )
}

const RECENT_FILE: &str = "recent.toml";
const BOOKMARKS_FILE: &str = "bookmarks.toml";

/// Kolik nedávno otevřených poznámek si Samar pamatuje.
const RECENT_LIMIT: usize = 30;

#[derive(Debug)]
pub struct OpenNote {
    session: NoteSession,
    saved_revision: u64,
    problem: Option<Problem>,
}

impl OpenNote {
    pub fn relative(&self) -> &str {
        self.session.relative()
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }
}

/// Jak je editor rozdělený na dva panely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDirection {
    /// Panely vedle sebe.
    Right,
    /// Panely pod sebou.
    Down,
}

/// Panel editoru, který není aktivní: poznámka, taby a vlastní editor. Při přepnutí panelu se
/// vymění za aktivní, takže všechny operace nad „otevřenou poznámkou“ platí pro aktivní panel.
/// Neaktivní panel je vždy uložený, proto ho netřeba ukládat automaticky.
#[derive(Debug)]
pub struct Group {
    note: Option<OpenNote>,
    tabs: Tabs,
    editor: EditorState,
}

impl Group {
    pub fn tabs(&self) -> &Tabs {
        &self.tabs
    }

    pub fn editor(&self) -> &EditorState {
        &self.editor
    }

    /// Ukazuje panel poznámku (ne domovský tab)?
    pub fn has_note(&self) -> bool {
        self.note.is_some()
    }
}

#[derive(Debug)]
pub struct Workspace {
    vault: Vault,
    note: Option<OpenNote>,
    /// Taby aktivního panelu; aktivní tab ukazuje na `note`, ostatní jsou uložené a načtou se
    /// při aktivaci.
    tabs: Tabs,
    /// Stav editoru tabů na pozadí (obou panelů) podle cesty poznámky: kurzor, rolování, undo.
    tab_states: HashMap<String, TabState>,
    /// Druhý panel, když je editor rozdělený.
    parked: Option<Group>,
    split: SplitDirection,
    /// Je aktivní panel ten druhý v pořadí (vpravo, dole)?
    active_second: bool,
    /// Nedávno otevřené poznámky, nejnovější první (jen cache, `recent.toml` v cache vaultu).
    recent: PathList,
    /// Záložky (`.samar/bookmarks.toml`).
    bookmarks: PathList,
    /// Měření času u úkolů (`.samar/timelog.toml`); `Err` = soubor nejde přečíst (nepřepíše se).
    time_log: Result<TimeLog, String>,
    config: VaultConfig,
    /// Ukládat verze do historie (modul `history`).
    history: bool,
    /// Globální `config.toml` (`None` = bez globální vrstvy, např. v testech).
    global_config: Option<std::path::PathBuf>,
    /// Obě vrstvy nastavení pro okno Nastavení.
    layers: samar_core::settings::Layers,
    /// Varování z načtení nastavení (rozbitý soubor, migrace).
    config_warnings: Vec<String>,
    /// Režim zvolený ručně (Ctrl+E, příkaz) u poznámky, dokud běží aplikace; má přednost před
    /// frontmatterem, pravidly i výchozím režimem.
    modes: BTreeMap<String, EditorMode>,
    /// Poslední režim pro psaní poznámky, kam se vrací přepnutí čtení.
    edit_modes: BTreeMap<String, EditorMode>,
    /// Rozbalené složky stromu (cesty relativní k vaultu).
    expanded: HashSet<String>,
    sort: SortMode,
    /// Řazení z nastavení (`tree.*`); tlačítko nad stromem mění jen `sort`.
    set_sort: (SortMode, bool),
    rows: Vec<TreeEntry>,
    /// Všechny poznámky vaultu z posledního přečtení stromu (filtr stromu, počty ve složkách).
    notes: Vec<String>,
    /// Počet poznámek ve složce včetně podsložek (cesta složky → počet).
    counts: HashMap<String, usize>,
    style: TreeStyle,
    /// Typy vlastností frontmatteru (`.samar/types.toml`).
    property_types: samar_core::PropertyTypes,
    /// Poslední hromadná operace pro „Vrátit poslední hromadnou operaci“.
    last_bulk: Option<BulkUndo>,
}

/// Provedená hromadná operace, kterou jde vrátit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkUndo {
    /// Popis pro oznámení („Přejmenování Samar.md“).
    pub label: String,
    pub plan: BulkPlan,
    /// Poznámky, které operace smazala (sloučení): cesta a obsah.
    pub removed: Vec<(String, String)>,
}

/// Rodičovská složka cesty; kořen vaultu je prázdný řetězec.
pub fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// Zkontroluje název nové položky; vrací název bez okolních mezer.
fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        return Err("Název nesmí být prázdný ani obsahovat lomítko.".into());
    }
    if name.chars().any(char::is_control) {
        return Err("Název nesmí obsahovat konec řádku ani jiné řídicí znaky.".into());
    }
    if name.starts_with('.') {
        return Err("Název nesmí začínat tečkou (skryté položky se nezobrazují).".into());
    }
    Ok(name)
}

/// Kam patří cache vaultů (index, nedávné poznámky): `$XDG_CACHE_HOME/samar`, jinak
/// `~/.cache/samar` (ADR 0050). Testy aplikace nechávají cache ve vaultu.
fn index_cache_base() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return None;
    }
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cache")))
        .map(|base| base.join("samar"))
}

/// Po přesunu cache mimo vault: převezme nedávné poznámky ze staré `.samar/cache` a smaže tam
/// index, aby ho synchronizace nenosila mezi zařízeními. Jen soubory Samaru, nic jiného.
fn move_legacy_cache(vault: &Vault) {
    let legacy = vault.legacy_cache_dir();
    let symlink =
        |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    // Jen skutečná složka uvnitř vaultu: `.samar` ani `cache` za symlinkem nikam jinam nevedou.
    let inside = std::fs::canonicalize(&legacy).is_ok_and(|real| real.starts_with(vault.root()));
    if symlink(&legacy) || !legacy.is_dir() || !inside {
        return;
    }
    let old_recent = legacy.join(RECENT_FILE);
    let new_recent = vault.cache_dir().join(RECENT_FILE);
    if old_recent.is_file() && !symlink(&old_recent) && !new_recent.exists() {
        let _ = std::fs::copy(&old_recent, &new_recent);
    }
    for name in [
        RECENT_FILE,
        "index.sqlite",
        "index.sqlite-wal",
        "index.sqlite-shm",
    ] {
        let file = legacy.join(name);
        if file.is_file() && !symlink(&file) {
            let _ = std::fs::remove_file(file);
        }
    }
    // Prázdná složka zmizí; cizí soubory v ní zůstanou.
    let _ = std::fs::remove_dir(&legacy);
}

/// Řazení stromu z nastavení a zda jsou složky první.
fn sort_setting(layers: &samar_core::settings::Layers) -> (SortMode, bool) {
    let [by, descending, folders_first] =
        samar_settings::tree_settings().map(|setting| layers.value(&setting).0);
    let on = samar_core::settings::Value::Bool(true);
    let sort = SortMode::from_setting(&by.as_text(), descending == on);
    (sort, folders_first == on)
}

impl Workspace {
    #[cfg(test)]
    pub fn open(path: &Path) -> Result<Self, VaultError> {
        Self::open_with(path, None)
    }

    /// Otevře vault s globální konfigurací `global` (vault má přednost).
    pub fn open_with(path: &Path, global: Option<std::path::PathBuf>) -> Result<Self, VaultError> {
        let mut vault = Vault::open(path)?;
        if let Some(base) = index_cache_base() {
            vault = vault.with_cache_base(&base)?;
            move_legacy_cache(&vault);
        }
        let (config, layers, config_warnings) =
            VaultConfig::load_layered(global.as_deref(), &vault);
        let style = TreeStyle::load(&vault);
        let property_types = samar_core::PropertyTypes::load(&vault);
        let set_sort = sort_setting(&layers);
        let mut workspace = Self {
            last_bulk: None,
            property_types,
            recent: PathList::load(&vault.cache_dir().join(RECENT_FILE)),
            bookmarks: PathList::load(&vault.samar_dir().join(BOOKMARKS_FILE)),
            time_log: TimeLog::load(&vault.samar_dir().join(TIMELOG_FILE))
                .map_err(|e| e.to_string()),
            config,
            history: false,
            global_config: global,
            layers,
            config_warnings,
            vault,
            note: None,
            tabs: Tabs::default(),
            parked: None,
            tab_states: HashMap::new(),
            split: SplitDirection::Right,
            active_second: false,
            expanded: HashSet::new(),
            modes: BTreeMap::new(),
            edit_modes: BTreeMap::new(),
            sort: set_sort.0,
            set_sort,
            rows: Vec::new(),
            notes: Vec::new(),
            counts: HashMap::new(),
            style,
        };
        workspace.refresh_tree();
        Ok(workspace)
    }

    pub fn rows(&self) -> &[TreeEntry] {
        &self.rows
    }

    pub fn style(&self) -> &TreeStyle {
        &self.style
    }

    pub fn sort(&self) -> SortMode {
        self.sort
    }

    pub fn is_expanded(&self, path: &str) -> bool {
        self.expanded.contains(path)
    }

    /// Přečte strom z disku znovu (po operaci nebo změně z jiného programu).
    pub fn refresh_tree(&mut self) {
        // Smazané složky nesmí zůstat v rozbalených, jinak by se po novém vytvoření samy otevřely.
        self.expanded
            .retain(|dir| self.vault.root().join(dir).is_dir());
        if let Ok(mut rows) = self
            .vault
            .tree_with(&self.expanded, self.sort, self.set_sort.1)
        {
            // Poznámka složky se ve stromu skryje, otevírá ji klik na složku.
            if let Some(notes) = self.config.folder_notes().filter(|notes| notes.hide) {
                let root = self.vault.root().to_owned();
                rows.retain(|row| {
                    row.is_dir || !notes.is_folder_note(&row.path, |dir| root.join(dir).is_dir())
                });
            }
            self.rows = rows;
        }
        // Seznam poznámek pro filtr stromu a počty ve složkách (issue #300).
        if let Ok(notes) = self.vault.list_notes() {
            self.counts = folder_counts(&notes);
            self.notes = notes;
        }
    }

    /// Všechny poznámky vaultu (relativní cesty) z posledního přečtení stromu.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// Počet poznámek ve složce `dir` včetně podsložek.
    pub fn note_count(&self, dir: &str) -> usize {
        self.counts.get(dir).copied().unwrap_or(0)
    }

    /// Typ vlastnosti z `types.toml`, je-li zapsaný.
    pub fn property_kind(&self, key: &str) -> Option<samar_md::PropertyKind> {
        self.property_types
            .get(key)
            .and_then(samar_md::PropertyKind::parse)
    }

    /// Uloží typ vlastnosti pro celý vault.
    pub fn set_property_kind(
        &mut self,
        key: &str,
        kind: samar_md::PropertyKind,
    ) -> Result<(), String> {
        self.property_types.set(key, Some(kind.as_str()));
        self.property_types
            .save(&self.vault)
            .map_err(|e| e.to_string())
    }

    /// Existující poznámka složky `dir` (`[folder-notes]`).
    pub fn folder_note(&self, dir: &str) -> Option<String> {
        let path = self.config.folder_notes()?.note_of(dir);
        self.vault
            .resolve(&path)
            .ok()
            .filter(|absolute| absolute.is_file())
            .map(|_| path)
    }

    /// Nastavení Wasm rozšíření `name` se souborem s otiskem `sha256`: zda se má načíst
    /// (vault ho smí vypnout) a oprávnění. Oprávnění platí jen z globálního `config.toml`
    /// uživatele a jen pro soubor se stejným `sha256`, aby si cizí vault nemohl povolit čtení,
    /// zápis ani síť sám. Vrací i varování k chybnému zápisu; co je s oprávněními, řekne
    /// [`Self::extension_rights_warnings`].
    pub fn extension(
        &self,
        name: &str,
        sha256: &str,
    ) -> (bool, samar_script::Permissions, Vec<String>) {
        let (_, warning) = self.config.extension(name);
        let warnings = warning.map(|detail| {
            eprintln!("{detail}");
            format!(
                "Rozšíření {name}: v config.toml má chybnou hodnotu. Oprav ji v Nastavení → Bloky a skripty → Rozšíření."
            )
        });
        let grant = |table: &toml::Table| -> Option<toml::Table> {
            table
                .get("extensions")?
                .as_table()?
                .get(name)?
                .as_table()
                .cloned()
        };
        // Vypnutí platí z obou vrstev: vault rozšíření vypnuté uživatelem znovu nezapne.
        let enabled = ![&self.layers.global, &self.layers.vault]
            .into_iter()
            .filter_map(grant)
            .any(|own| own.get("enabled").and_then(toml::Value::as_bool) == Some(false));
        let flag = |table: &toml::Table, key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_bool)
                .unwrap_or(false)
        };
        let asks = |table: &toml::Table| {
            ["read", "write", "network"]
                .iter()
                .any(|key| flag(table, key))
        };
        let mut permissions = samar_script::Permissions::default();
        if let Some(table) = grant(&self.layers.global).filter(asks) {
            let pinned = table.get("sha256").and_then(toml::Value::as_str);
            if pinned.is_some_and(|hash| hash.trim().eq_ignore_ascii_case(sha256)) {
                permissions = samar_script::Permissions {
                    read: flag(&table, "read"),
                    write: flag(&table, "write"),
                    network: flag(&table, "network"),
                    unapproved: None,
                };
            } else {
                let changed = pinned.is_some_and(|hash| !hash.trim().is_empty());
                permissions.unapproved = Some(samar_script::Unapproved {
                    read: flag(&table, "read"),
                    write: flag(&table, "write"),
                    changed,
                });
            }
        }
        (enabled, permissions, warnings.into_iter().collect())
    }

    /// Která oprávnění rozšíření `name` neplatí a proč: zapsaná ve vaultu, nebo čekající na
    /// schválení souboru (`permissions` z [`Self::extension`]).
    pub fn extension_rights_warnings(
        &self,
        name: &str,
        permissions: samar_script::Permissions,
    ) -> Vec<String> {
        let own = self.layers.vault.get("extensions");
        let own = own.and_then(|list| list.get(name));
        let asks = ["read", "write", "network"].iter().any(|key| {
            let flag = own.and_then(|own| own.get(*key));
            flag.and_then(toml::Value::as_bool) == Some(true)
        });
        let vault = asks.then(|| {
            format!(
                "Rozšíření {name}: oprávnění v config.toml vaultu se nepoužijí, nastavují se ve společném nastavení."
            )
        });
        let waiting = permissions.unapproved.map(|waiting| {
            let what = if waiting.changed {
                "soubor se od schválení změnil, oprávnění neplatí. Schval ho znovu"
            } else {
                "soubor ještě není schválený, oprávnění neplatí. Schval ho"
            };
            format!("Rozšíření {name}: {what} v Nastavení → Bloky a skripty → Rozšíření.")
        });
        vault.into_iter().chain(waiting).collect()
    }

    /// Nastavení linteru (`[linter]`).
    pub fn linter(&self) -> samar_core::LinterSettings {
        self.config.linter()
    }

    /// Zapne nebo vypne ukládání verzí do historie (modul `history`).
    pub fn set_history(&mut self, on: bool) {
        self.history = on;
    }

    /// Nastavení denních, týdenních nebo měsíčních poznámek.
    pub fn periodic(&self, period: samar_core::Period) -> samar_core::PeriodicNotes {
        self.config.periodic(period)
    }

    /// Existuje poznámka `path` (cesta od kořene vaultu)?
    pub fn note_exists(&self, path: &str) -> bool {
        self.vault
            .resolve(path)
            .is_ok_and(|absolute| absolute.is_file())
    }

    /// Založí prázdnou poznámku na cestě `path` (i s chybějícími složkami) a ukáže ji ve stromu.
    pub fn create_note_at(&mut self, path: &str) -> Result<(), String> {
        self.vault.create_note(path).map_err(|e| e.to_string())?;
        self.reveal(path);
        Ok(())
    }

    /// Šablona pro novou poznámku `note` (`[[templates.rule]]`, `[templates] default`)
    /// a varování k chybným pravidlům.
    pub fn template_for(&self, note: &str) -> (Option<String>, Vec<String>) {
        self.config.template_for(note)
    }

    /// Složka šablon z nastavení (od kořene vaultu).
    pub fn templates_folder(&self) -> String {
        self.config.templates_folder()
    }

    /// Složka vaultu, která podle názvu vypadá jako šablony (`Šablony`, `Templates`…) a má
    /// v sobě poznámky; nabídne se, když v nastavené složce žádné šablony nejsou (UX-25).
    pub fn template_folder_guess(&self) -> Option<String> {
        ["Šablony", "šablony", "Templates", "templates", "_templates"]
            .into_iter()
            .find(|name| !samar_core::template_names(&self.vault, name).is_empty())
            .map(str::to_owned)
    }

    /// Názvy šablon (cesty `.md` souborů ve složce šablon bez přípony), seřazené
    /// (`samar_core::template_names`).
    pub fn template_names(&self) -> Vec<String> {
        samar_core::template_names(&self.vault, &self.config.templates_folder())
    }

    /// Text šablony `name` (cesta ve složce šablon bez `.md`); nesmí vést mimo vault
    /// (`samar_core::read_template`).
    pub fn read_template(&self, name: &str) -> Result<String, String> {
        samar_core::read_template(&self.vault, &self.config.templates_folder(), name)
            .map_err(|e| e.to_string())
    }

    /// Zapíše text do poznámky (atomicky) a otevřenou poznámku s touto cestou načte znovu.
    pub fn write_note(
        &mut self,
        path: &str,
        text: &str,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        let absolute = self.vault.resolve(path).map_err(|e| e.to_string())?;
        samar_core::write_atomic(&absolute, text.as_bytes()).map_err(samar_core::io_text)?;
        let updated = [path.to_owned()];
        self.reload_updated(&updated, editor);
        self.with_parked(editor, |ws, ed| ws.reload_updated(&updated, ed));
        Ok(())
    }

    /// Poznámka složky `dir`: existující, nebo nově založená s nadpisem podle názvu složky.
    pub fn create_folder_note(&mut self, dir: &str) -> Result<String, String> {
        if let Some(path) = self.folder_note(dir) {
            return Ok(path);
        }
        let notes = self.config.folder_notes().ok_or_else(|| {
            "Poznámky složek jsou vypnuté ([folder-notes] enabled = false).".to_owned()
        })?;
        let path = notes.note_of(dir);
        self.vault.create_note(&path).map_err(|e| e.to_string())?;
        let name = dir.rsplit('/').next().unwrap_or(dir);
        let absolute = self.vault.resolve(&path).map_err(|e| e.to_string())?;
        samar_core::write_atomic(&absolute, format!("# {name}\n").as_bytes())
            .map_err(samar_core::io_text)?;
        self.refresh_tree();
        Ok(path)
    }

    /// Připraví přejmenování tagu `old` (i podtagy) na `new` ve všech poznámkách (při shodě
    /// tagy sloučí). Nic nezapíše; provede se přes [`Workspace::apply_bulk`].
    pub fn plan_rename_tag(
        &mut self,
        old: &str,
        new: &str,
        editor: &mut EditorState,
    ) -> Result<BulkPlan, String> {
        let new = new.trim().trim_start_matches('#').trim_matches('/');
        let valid = !new.is_empty()
            && new
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
            && !new.chars().all(|c| c.is_ascii_digit() || c == '/')
            && !new.contains("//");
        if !valid {
            return Err(format!(
                "„{new}“ není platný tag (písmena, číslice, _, -, / a ne jen číslice)."
            ));
        }
        self.save_before_bulk(editor)?;
        plan_rename_tag(&self.vault, old, new).map_err(|e| e.to_string())
    }

    /// Před hromadným zápisem do mnoha poznámek (nahrazení ve vaultu) uloží rozpracované
    /// poznámky obou panelů, aby zápis ani následné načtení z disku nepřišly o neuložený text.
    pub fn save_all_before_bulk(&mut self, editor: &mut EditorState) -> Result<(), String> {
        self.save_for_switch(editor)?;
        self.with_parked(editor, |ws, ed| ws.save_for_switch(ed))
            .unwrap_or(Ok(()))
    }

    /// Volná cesta pro novou poznámku `name` ve složce `parent`: je-li název obsazený na disku
    /// nebo v `taken` (cesty, které vzniknou ve stejné operaci), dostane číslo („Název 2“).
    pub fn free_note_path(&self, parent: &str, name: &str, taken: &[String]) -> String {
        let free = |path: &String| {
            !taken.iter().any(|t| t.eq_ignore_ascii_case(path))
                && !self.vault.resolve(path).is_ok_and(|p| p.exists())
        };
        let first = join(parent, &format!("{name}.md"));
        if free(&first) {
            return first;
        }
        (2..10_000)
            .map(|n| join(parent, &format!("{name} {n}.md")))
            .find(free)
            .unwrap_or(first)
    }

    /// Odkaz z aktivní poznámky na poznámku `path`, která teprve vznikne (rozdělení). Nejkratší
    /// zápis počítá s tím, že soubor zatím na disku není: stačí název, nemá-li ho žádný jiný.
    pub fn new_note_link(&self, path: &str) -> String {
        let style = self.link_style();
        let name = path.rsplit('/').next().unwrap_or(path);
        if !style.markdown
            && style.path == samar_core::obsidian::LinkPath::Shortest
            && self.vault.find_file(name).is_none()
        {
            return samar_md::note_link_to(name, false);
        }
        self.note_link(path)
    }

    /// Rozpracovaná poznámka se před hromadným zápisem uloží, jinak by ji zápis přepsal.
    pub fn save_before_bulk(&mut self, editor: &EditorState) -> Result<(), String> {
        if self.is_dirty(editor) && self.save(editor) == Saved::No {
            return Err(
                "Rozpracovanou poznámku nejde uložit, nejdřív vyřeš konflikt s diskem nebo chybu ukládání."
                    .into(),
            );
        }
        Ok(())
    }

    /// Provede připravený hromadný plán bez přesunu (tagy, vlastnosti, sloučení): zapíše
    /// poznámky, otevřené znovu načte, každou zapíše do historie verzí a zapamatuje si operaci
    /// pro vrácení. `removed` jsou poznámky, které operace potom smaže (jde je vrátit).
    /// Vrací počet zapsaných poznámek.
    pub fn apply_bulk(
        &mut self,
        label: &str,
        plan: BulkPlan,
        removed: Vec<(String, String)>,
        editor: &mut EditorState,
    ) -> Result<usize, String> {
        let report = apply_plan(&self.vault, &plan).map_err(|e| e.to_string())?;
        self.reload_updated(&report.updated, editor);
        self.with_parked(editor, |ws, ed| ws.reload_updated(&report.updated, ed));
        self.record_bulk(&plan);
        if !plan.created.is_empty() {
            self.refresh_all();
        }
        let count = plan.changes.len();
        self.last_bulk = Some(BulkUndo {
            label: label.to_owned(),
            plan,
            removed,
        });
        Ok(count)
    }

    /// Každá hromadně přepsaná poznámka dostane verzi v historii (stav před i po), bez ohledu
    /// na interval historie.
    fn record_bulk(&self, plan: &BulkPlan) {
        if !self.history {
            return;
        }
        let settings = samar_core::history::HistorySettings {
            interval: std::time::Duration::ZERO,
            ..self.config.history()
        };
        let now = crate::clock::now();
        for change in &plan.changes {
            let latest = samar_core::history::snapshots(&self.vault, &change.path);
            let has_before = latest
                .first()
                .is_some_and(|s| s.read().is_ok_and(|t| t == change.before));
            // Bez verze stavu před operací ji uloží o sekundu dřív, aby šla vrátit.
            if !latest.is_empty() && !has_before {
                let _ = samar_core::history::record(
                    &self.vault,
                    &change.path,
                    None,
                    &change.before,
                    now.saturating_sub(jiff::SignedDuration::from_secs(1)),
                    settings,
                );
            }
            if let Err(error) = samar_core::history::record(
                &self.vault,
                &change.path,
                Some(&change.before),
                &change.after,
                now,
                settings,
            ) {
                eprintln!("Historie verzí: {error}");
            }
        }
    }

    /// Popis poslední hromadné operace, kterou jde vrátit.
    #[cfg(test)]
    pub fn last_bulk(&self) -> Option<&BulkUndo> {
        self.last_bulk.as_ref()
    }

    /// Vrátí poslední hromadnou operaci: přesun obráceně, poznámky do stavu před ní a smazané
    /// poznámky znovu založí. Poznámku upravenou až po operaci nepřepíše. Vrací oznámení.
    pub fn undo_bulk(&mut self, editor: &mut EditorState) -> Result<String, String> {
        let Some(undo) = self.last_bulk.clone() else {
            return Err("Žádná hromadná operace k vrácení.".into());
        };
        self.save_before_bulk(editor)?;
        for (path, _) in &undo.removed {
            if self.vault.resolve(path).is_ok_and(|p| p.exists()) {
                return Err(format!("„{path}“ už zase existuje, operaci nejde vrátit."));
            }
        }
        let skipped = revert_plan(&self.vault, &undo.plan).map_err(|e| e.to_string())?;
        self.last_bulk = None;
        // Smazané založené poznámky (rozdělení) zmizí i z tabů, nedávných a záložek.
        for (path, _) in &undo.plan.created {
            if !skipped.contains(path) {
                self.forget_removed(path, editor)?;
            }
        }
        let restored: Vec<String> = undo
            .plan
            .changes
            .iter()
            .map(|c| c.path.clone())
            .filter(|p| !skipped.contains(p))
            .collect();
        if let Some((from, to)) = &undo.plan.rename {
            // Poznámky jsou zpět pod původními cestami.
            let restored: Vec<String> = restored
                .iter()
                .map(|p| moved_path(p, to, from).unwrap_or_else(|| p.clone()))
                .collect();
            self.moved_state(to, from, &restored, editor)?;
        } else {
            self.reload_updated(&restored, editor);
            self.with_parked(editor, |ws, ed| ws.reload_updated(&restored, ed));
        }
        for (path, text) in &undo.removed {
            self.vault.create_note(path).map_err(|e| e.to_string())?;
            let absolute = self.vault.resolve(path).map_err(|e| e.to_string())?;
            samar_core::write_atomic(&absolute, text.as_bytes()).map_err(samar_core::io_text)?;
        }
        self.refresh_all();
        let mut notice = format!("Vráceno: {}.", undo.label);
        if !skipped.is_empty() {
            notice.push_str(&format!(
                " Beze změny (upravené až potom): {}.",
                skipped.join(", ")
            ));
        }
        Ok(notice)
    }

    /// Přepne úkol na řádku `line` poznámky `relative` přímo v souboru (klik ve výsledku bloku
    /// `tasks` nebo v pohledu úkolů). Řádek musí pořád obsahovat úkol s textem `text` z indexu.
    pub fn toggle_task_in_file(
        &mut self,
        relative: &str,
        line: usize,
        text: &str,
        settings: &crate::editor_view::TaskSettings,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        let options = settings.toggle_options(crate::clock::today());
        self.edit_task_in_file(relative, line, text, editor, |body| {
            samar_md::toggle_task(body, &settings.statuses, &options)
        })
    }

    /// Upraví řádek úkolu `line` poznámky `relative` funkcí `change` (výsledek může mít víc
    /// řádků). Řádek musí pořád obsahovat úkol s textem `text` z indexu.
    pub fn edit_task_in_file(
        &mut self,
        relative: &str,
        line: usize,
        text: &str,
        editor: &mut EditorState,
        change: impl FnOnce(&str) -> Option<String>,
    ) -> Result<(), String> {
        let changed = "Úkol se v poznámce mezitím změnil; pohled se obnoví po přeindexování.";
        self.edit_file(relative, editor, |content| {
            let mut lines: Vec<String> = content.split_inclusive('\n').map(str::to_owned).collect();
            let raw = lines.get(line).ok_or(changed)?;
            let body = raw.trim_end_matches(['\n', '\r']);
            let ending = &raw[body.len()..];
            if samar_md::task_status_at(body).is_none() || !body.contains(text.trim()) {
                return Err(changed.to_owned());
            }
            let Some(new) = change(body) else {
                return Ok(None);
            };
            let separator = if ending.starts_with('\r') {
                "\r\n"
            } else {
                "\n"
            };
            lines[line] = format!("{}{ending}", new.replace('\n', separator));
            Ok(Some(lines.concat()))
        })
    }

    /// Přepíše poznámku `relative` na disku výsledkem `change` (`Ok(None)` = beze změny).
    /// Rozpracované poznámky se nejdřív uloží, otevřené se po zápisu znovu načtou.
    pub fn edit_file(
        &mut self,
        relative: &str,
        editor: &mut EditorState,
        change: impl FnOnce(&str) -> Result<Option<String>, String>,
    ) -> Result<(), String> {
        self.save_for_switch(editor)?;
        if let Some(Err(error)) = self.with_parked(editor, |ws, ed| ws.save_for_switch(ed)) {
            return Err(error);
        }
        let file = self
            .vault
            .resolve_note(relative)
            .map_err(|e| e.to_string())?;
        let raw = std::fs::read_to_string(&file).map_err(samar_core::io_text)?;
        // Úpravy vidí text jako editor (bez BOM, `\n`); soubor si podobu ponechá (#212).
        let (content, format) = samar_core::TextFormat::decode(&raw);
        let Some(new) = change(&content)? else {
            return Ok(());
        };
        if new == content {
            return Ok(());
        }
        let new = format.encode(&new);
        samar_core::write_atomic(&file, new.as_bytes()).map_err(samar_core::io_text)?;
        let updated = [relative.to_owned()];
        self.reload_updated(&updated, editor);
        self.with_parked(editor, |ws, ed| ws.reload_updated(&updated, ed));
        Ok(())
    }

    /// Znovu načte otevřenou poznámku, je-li mezi změněnými na disku.
    fn reload_updated(&mut self, updated: &[String], editor: &mut EditorState) {
        let Some(note) = self.note.as_mut() else {
            return;
        };
        if updated.iter().any(|p| p == note.relative()) {
            match note.session.reload() {
                Ok(text) => {
                    editor.replace_text(&text);
                    note.saved_revision = editor.editor().revision();
                }
                Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
            }
        }
    }

    pub fn toggle_dir(&mut self, path: &str) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
        }
        self.refresh_tree();
    }

    pub fn cycle_sort(&mut self) {
        self.sort = self.sort.next();
        self.refresh_tree();
    }

    /// Rozbalí všechny složky nad `path`, aby byla položka vidět.
    pub fn reveal(&mut self, path: &str) {
        let mut parent = parent_of(path);
        while !parent.is_empty() {
            self.expanded.insert(parent.to_owned());
            parent = parent_of(parent);
        }
        self.refresh_tree();
    }

    /// Založí poznámku `název.md` ve složce `parent` a vrátí její cestu.
    pub fn create_note(&mut self, parent: &str, name: &str) -> Result<String, String> {
        let name = valid_name(name)?;
        let file = if name.to_lowercase().ends_with(".md") {
            name.to_owned()
        } else {
            format!("{name}.md")
        };
        let path = join(parent, &file);
        self.vault.create_note(&path).map_err(|e| e.to_string())?;
        self.reveal(&path);
        Ok(path)
    }

    pub fn create_folder(&mut self, parent: &str, name: &str) -> Result<String, String> {
        let path = join(parent, valid_name(name)?);
        self.vault.create_folder(&path).map_err(|e| e.to_string())?;
        self.expanded.insert(parent.to_owned());
        self.reveal(&path);
        Ok(path)
    }

    /// Cesta po přejmenování `path` na `name` (u poznámky se doplní `.md`).
    pub fn rename_target(path: &str, name: &str) -> Result<String, String> {
        let name = valid_name(name)?;
        let is_note = path.to_lowercase().ends_with(".md");
        let file = if is_note && !name.to_lowercase().ends_with(".md") {
            format!("{name}.md")
        } else {
            name.to_owned()
        };
        Ok(join(parent_of(path), &file))
    }

    /// Cesta po přesunu `path` do složky `dir`.
    pub fn move_target(path: &str, dir: &str) -> String {
        join(dir, path.rsplit('/').next().unwrap_or(path))
    }

    /// Přejmenuje položku (název bez cesty; u poznámky se doplní `.md`). Vrací novou cestu.
    #[cfg(test)]
    pub fn rename_entry(
        &mut self,
        path: &str,
        name: &str,
        editor: &mut EditorState,
    ) -> Result<String, String> {
        let name = valid_name(name)?;
        let is_note = path.to_lowercase().ends_with(".md");
        let file = if is_note && !name.to_lowercase().ends_with(".md") {
            format!("{name}.md")
        } else {
            name.to_owned()
        };
        let target = join(parent_of(path), &file);
        if target != path {
            self.relocate(path, &target, editor)?;
        }
        Ok(target)
    }

    /// Přesune položku do složky `dir` (prázdný řetězec = kořen). Vrací novou cestu.
    #[cfg(test)]
    pub fn move_entry(
        &mut self,
        path: &str,
        dir: &str,
        editor: &mut EditorState,
    ) -> Result<String, String> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let target = join(dir, name);
        if target == path {
            return Ok(target);
        }
        self.relocate(path, &target, editor)?;
        self.reveal(&target);
        Ok(target)
    }

    /// Zkopíruje soubor vedle originálu jako „Název 1.md“ (první volné číslo). Vrací cestu kopie.
    pub fn duplicate(&mut self, path: &str) -> Result<String, String> {
        let parent = parent_of(path);
        let name = path.rsplit('/').next().unwrap_or(path);
        let (stem, extension) = match name.rsplit_once('.') {
            Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
            _ => (name, String::new()),
        };
        let copy = (1..1000)
            .map(|n| join(parent, &format!("{stem} {n}{extension}")))
            .find(|candidate| !self.vault.root().join(candidate).exists())
            .ok_or_else(|| format!("Pro kopii „{path}“ není volný název."))?;
        self.vault
            .copy_file(path, &copy)
            .map_err(|e| e.to_string())?;
        self.reveal(&copy);
        Ok(copy)
    }

    /// Maže se přímo, bez koše (`[files] delete-to = "direct"`)?
    pub fn deletes_directly(&self) -> bool {
        self.config.delete_mode() == samar_core::DeleteMode::Direct
    }

    /// Smaže položku podle `[files] delete-to` (do koše, nebo přímo). Je-li v ní otevřená
    /// poznámka, zavře se její tab.
    pub fn trash_entry(&mut self, path: &str, editor: &mut EditorState) -> Result<(), String> {
        let mode = self.config.delete_mode();
        self.trash_with(path, editor, |vault, path| vault.delete(path, mode))
    }

    /// [`Workspace::trash_entry`] s vyměnitelným „košem“, aby testy nesahaly do skutečného koše.
    fn trash_with(
        &mut self,
        path: &str,
        editor: &mut EditorState,
        trash: impl FnOnce(&Vault, &str) -> Result<(), VaultError>,
    ) -> Result<(), String> {
        let active_gone = self.detach(path, editor);
        let parked_gone = self.with_parked(editor, |ws, ed| ws.detach(path, ed));
        let trashed = trash(&self.vault, path).map_err(|e| e.to_string());
        if trashed.is_ok() {
            self.recent.remove_path(path);
            self.bookmarks.remove_path(path);
            self.save_lists();
        }
        let mut shown = self.show_after_removal(active_gone, editor);
        if parked_gone == Some(true) {
            let parked = self.with_parked(editor, |ws, ed| ws.show_after_removal(true, ed));
            shown = shown.and(parked.unwrap_or(Ok(())));
        }
        self.prune_empty_groups(editor);
        trashed?;
        self.style.remove_path(path);
        self.save_style()?;
        self.refresh_all();
        shown
    }

    /// Zavře taby poznámky `path`, která už na disku není (vrácené rozdělení), v obou panelech
    /// a zapomene ji v nedávných a záložkách.
    fn forget_removed(&mut self, path: &str, editor: &mut EditorState) -> Result<(), String> {
        let active_gone = self.detach(path, editor);
        let parked_gone = self.with_parked(editor, |ws, ed| ws.detach(path, ed));
        self.recent.remove_path(path);
        self.bookmarks.remove_path(path);
        self.save_lists();
        let mut shown = self.show_after_removal(active_gone, editor);
        if parked_gone == Some(true) {
            let parked = self.with_parked(editor, |ws, ed| ws.show_after_removal(true, ed));
            shown = shown.and(parked.unwrap_or(Ok(())));
        }
        self.prune_empty_groups(editor);
        shown
    }

    /// Zavře taby a poznámku aktivního panelu pod smazanou cestou `path`; vrací, zda zanikl
    /// aktivní tab.
    fn detach(&mut self, path: &str, editor: &mut EditorState) -> bool {
        let open_inside = self
            .note
            .as_ref()
            .is_some_and(|note| moved_path(note.relative(), path, "").is_some());
        let active_gone = self.tabs.remove(path);
        if open_inside {
            // Rozpracovaný text zmizí spolu se souborem, takže se ukládat nemá smysl.
            self.note = None;
            editor.load_text("");
        }
        active_gone
    }

    /// Po smazání ukáže nový aktivní tab, pokud zanikl ten předchozí.
    fn show_after_removal(
        &mut self,
        active_gone: bool,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        match self.tabs.active_path().map(str::to_owned) {
            Some(next) if active_gone => self.show(&next, editor),
            _ => Ok(()),
        }
    }

    pub fn set_icon(&mut self, path: &str, icon: Option<&str>) -> Result<(), String> {
        self.style.set_icon(path, icon);
        self.save_style()
    }

    pub fn set_color(&mut self, path: &str, color: Option<&str>) -> Result<(), String> {
        self.style.set_color(path, color);
        self.save_style()
    }

    fn save_style(&self) -> Result<(), String> {
        self.style.save(&self.vault).map_err(|e| e.to_string())
    }

    fn refresh_all(&mut self) {
        self.refresh_tree();
    }

    /// Připraví přejmenování nebo přesun `from` na `to` s přepisem odkazů (náhled). Rozpracovaná
    /// poznámka se nejdřív uloží, protože odkazy se přepisují na disku.
    pub fn plan_relocate(
        &mut self,
        from: &str,
        to: &str,
        editor: &EditorState,
    ) -> Result<BulkPlan, String> {
        self.save_before_bulk(editor)?;
        plan_rename(&self.vault, from, to).map_err(|e| e.to_string())
    }

    /// Provede připravený přesun ([`Workspace::plan_relocate`]): atomicky přesune a přepíše
    /// odkazy, přenese stav, zapíše historii a zapamatuje si operaci pro vrácení.
    pub fn apply_relocate(
        &mut self,
        plan: BulkPlan,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        let Some((from, to)) = plan.rename.clone() else {
            return Err("Plán neobsahuje přesun.".into());
        };
        let report = apply_plan(&self.vault, &plan).map_err(|e| e.to_string())?;
        self.record_bulk(&plan);
        if !plan.changes.is_empty() {
            self.last_bulk = Some(BulkUndo {
                label: format!("přesun „{from}“ na „{to}“"),
                plan,
                removed: Vec::new(),
            });
        }
        self.moved_state(&from, &to, &report.updated, editor)
    }

    /// Přejmenuje nebo přesune `from` na `to`, opraví odkazy v poznámkách a přenese stav
    /// (otevřená poznámka, rozbalené složky, ikony a barvy).
    #[cfg(test)]
    fn relocate(&mut self, from: &str, to: &str, editor: &mut EditorState) -> Result<(), String> {
        let plan = self.plan_relocate(from, to, editor)?;
        self.apply_relocate(plan, editor)
    }

    /// Stav aplikace po přesunu `from` na `to` (už proběhl na disku): seznamy, rozbalené
    /// složky, styl, taby a znovu načtené přepsané poznámky `updated`.
    fn moved_state(
        &mut self,
        from: &str,
        to: &str,
        updated: &[String],
        editor: &mut EditorState,
    ) -> Result<(), String> {
        self.recent.move_path(from, to);
        self.bookmarks.move_path(from, to);
        self.save_lists();
        if let Ok(log) = &mut self.time_log
            && log.move_note(from, to)
        {
            let _ = log.save(&self.vault.samar_dir().join(TIMELOG_FILE));
        }

        self.expanded = self
            .expanded
            .iter()
            .map(|dir| moved_path(dir, from, to).unwrap_or_else(|| dir.clone()))
            .collect();
        self.style.move_path(from, to);
        let styled = self.save_style();
        // Historie verzí jde s poznámkou (i s celou složkou), jinak by se po přejmenování ztratila.
        let history = samar_core::history::move_history(&self.vault, from, to);

        self.relocated_in_group(from, to, updated, editor);
        self.with_parked(editor, |ws, ed| {
            ws.relocated_in_group(from, to, updated, ed);
        });
        self.refresh_all();
        styled.and(history)
    }

    fn relocated_in_group(
        &mut self,
        from: &str,
        to: &str,
        updated: &[String],
        editor: &mut EditorState,
    ) {
        self.tabs.rename(from, to);
        let moved: Vec<(String, String)> = self
            .tab_states
            .keys()
            .filter_map(|path| Some((path.clone(), moved_path(path, from, to)?)))
            .collect();
        for (old, new) in moved {
            if let Some(state) = self.tab_states.remove(&old) {
                self.tab_states.insert(new, state);
            }
        }
        let Some(note) = self.note.as_mut() else {
            return;
        };
        if let Some(new) = moved_path(note.relative(), from, to)
            && note.session.moved_to(&self.vault, &new).is_err()
        {
            note.problem = Some(Problem::Failed(format!("Neplatná cesta {new}")));
        }
        if updated.iter().any(|p| p == note.relative()) {
            match note.session.reload() {
                Ok(text) => {
                    editor.replace_text(&text);
                    note.saved_revision = editor.editor().revision();
                }
                Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
            }
        }
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn note(&self) -> Option<&OpenNote> {
        self.note.as_ref()
    }

    /// Složka pro novou poznámku nebo složku mimo kontextové menu stromu (`[new-notes]`).
    pub fn new_entry_parent(&self) -> String {
        match self.config.new_note_location_in(&self.vault) {
            samar_core::NewNoteLocation::Root => String::new(),
            samar_core::NewNoteLocation::Current => self
                .note
                .as_ref()
                .map(|note| parent_of(note.relative()).to_owned())
                .unwrap_or_default(),
            samar_core::NewNoteLocation::Folder(folder) => folder,
        }
    }

    /// Má editor změny, které nejsou na disku?
    pub fn is_dirty(&self, editor: &EditorState) -> bool {
        self.note
            .as_ref()
            .is_some_and(|note| note.saved_revision != editor.editor().revision())
    }

    /// Má se plánovat automatické uložení? Ne, dokud je potřeba vyřešit konflikt nebo chybu.
    pub fn can_autosave(&self) -> bool {
        self.note
            .as_ref()
            .is_some_and(|note| note.problem.is_none())
    }

    pub fn recent(&self) -> &[String] {
        self.recent.paths()
    }

    pub fn bookmarks(&self) -> &[String] {
        self.bookmarks.paths()
    }

    /// Přepsání zkratek z `[keys]` v `config.toml` a varování k nim.
    /// Hledání obrázků poznámek ve vaultu (viz `Vault::find_file`).
    pub fn image_loader(&self) -> ImageLoader {
        let vault = self.vault.clone();
        ImageLoader::new(move |target| vault.find_file(target))
    }

    pub fn editor_mode(&self) -> EditorMode {
        self.config.editor_mode()
    }

    /// Složka příloh pro aktivní poznámku (cesta od kořene vaultu, `""` = kořen).
    pub fn attachment_folder(&self) -> String {
        let note = self.note().map(OpenNote::relative);
        self.config.attachment_folder(&self.vault, note)
    }

    /// Tvar vkládaných odkazů (`[new-notes] link-format`, `link-path`, jinak podle Obsidianu).
    /// Co index vynechává (složka šablon, `[index] exclude`).
    pub fn index_options(&self) -> samar_index::IndexOptions {
        samar_index::IndexOptions {
            excluded: self.config.index_excluded(),
        }
    }

    pub fn link_style(&self) -> samar_core::obsidian::LinkStyle {
        self.config.link_style(&self.vault)
    }

    /// Odkaz na poznámku `path` z aktivní poznámky ve tvaru podle [`Self::link_style`].
    pub fn note_link(&self, path: &str) -> String {
        let style = self.link_style();
        let from = self.note.as_ref().map(OpenNote::relative);
        let mode = match style.path {
            // Markdown odkaz nese cestu, aby fungoval i v jiných editorech.
            samar_core::obsidian::LinkPath::Shortest if style.markdown => {
                samar_core::obsidian::LinkPath::Absolute
            }
            mode => mode,
        };
        let target = samar_core::obsidian::link_target(&self.vault, from, path, mode);
        samar_md::note_link_to(&target, style.markdown)
    }

    /// Vložení přílohy `relative` do aktivní poznámky (viz `attachments::embed`).
    pub fn embed(&self, relative: &str) -> String {
        let from = self.note.as_ref().map(OpenNote::relative);
        samar_core::attachments::embed(&self.vault, relative, from, self.link_style())
    }

    /// Volby editoru z `[editor]`: mezery na Tab, šířka řádku, prodleva uložení.
    pub fn editor_options(&self) -> (usize, Option<f32>, std::time::Duration) {
        (
            self.config.indent_spaces(),
            self.config.line_width(),
            self.config.autosave_delay(),
        )
    }

    /// Zalamují se v editoru dlouhé řádky (`[editor] wrap`)?
    pub fn wrap_lines(&self) -> bool {
        self.config.wrap_lines()
    }

    /// Volby formátování z `[formatting]` v `config.toml`.
    pub fn formatting(&self) -> crate::app::Formatting {
        crate::app::Formatting {
            colored_tags: self.config.colored_tags(),
            highlight: self.config.default_highlight().to_owned(),
            emoji: self.config.emoji_completion(),
        }
    }

    /// Prodleva náhledu odkazu po najetí myší, `None` když je vypnutý.
    pub fn link_preview(&self) -> Option<std::time::Duration> {
        self.config.link_preview()
    }

    /// Výchozí režim poznámky: vlastnost `samar-mode` ve frontmatteru, jinak první pravidlo
    /// `[[editor.rule]]`, jinak `[editor] mode`.
    pub fn default_mode(&self, relative: &str, text: &str) -> EditorMode {
        samar_md::frontmatter_of(text)
            .and_then(|frontmatter| {
                let value = frontmatter.get(MODE_PROPERTY)?.values.first()?;
                EditorMode::parse(value)
            })
            .or_else(|| self.config.rule_mode(relative))
            .unwrap_or_else(|| self.config.editor_mode())
    }

    /// Režim, ve kterém se poznámka otevře: ruční volba, jinak výchozí.
    fn mode_for(&self, relative: &str, text: &str) -> EditorMode {
        self.modes
            .get(relative)
            .copied()
            .unwrap_or_else(|| self.default_mode(relative, text))
    }

    /// Ručně přepne režim otevřené poznámky (jen jí, ostatní zůstanou podle výchozího režimu).
    pub fn set_note_mode(&mut self, mode: EditorMode, editor: &mut EditorState) {
        if let Some(relative) = self.note.as_ref().map(|note| note.relative().to_owned()) {
            if editor.is_editable() {
                self.edit_modes.insert(relative.clone(), editor.mode());
            }
            self.modes.insert(relative, mode);
        }
        editor.set_mode(mode);
    }

    /// Režim, do kterého se vrátí přepnutí čtení: poslední režim pro psaní této poznámky.
    pub fn edit_mode_of_note(&self) -> EditorMode {
        self.note
            .as_ref()
            .and_then(|note| self.edit_modes.get(note.relative()))
            .copied()
            .unwrap_or(EditorMode::LivePreview)
    }

    /// Položky lišty poznámky z `[[toolbar.item]]` a varování k chybným.
    pub fn toolbar_items(&self) -> (Vec<samar_core::ToolbarItem>, Vec<String>) {
        self.config.toolbar_items()
    }

    /// Volby úkolů z `[tasks]` a varování k chybným stavům.
    pub fn task_options(&self) -> (samar_core::TaskOptions, Vec<String>) {
        self.config.task_options()
    }

    /// Plovoucí lišta nad výběrem (`[toolbar] selection`).
    pub fn selection_toolbar(&self) -> bool {
        self.config.selection_toolbar()
    }

    /// Počet slov a znaků ve stavovém řádku (`[status] word-count`).
    pub fn word_count(&self) -> bool {
        self.config.word_count()
    }

    pub fn key_overrides(&self) -> (BTreeMap<String, String>, Vec<String>) {
        self.config.key_overrides()
    }

    /// Poznámka otevřená při startu podle `homepage` v `config.toml`, existuje-li.
    pub fn homepage_note(&self) -> Option<String> {
        self.config.homepage_note(&self.vault)
    }

    /// Přidá poznámku do záložek, nebo ji z nich odebere. Vrací, zda je teď v záložkách.
    pub fn toggle_bookmark(&mut self, path: &str) -> Result<bool, String> {
        let added = self.bookmarks.toggle(path);
        self.bookmarks
            .save(&self.vault.samar_dir().join(BOOKMARKS_FILE))
            .map_err(|e| e.to_string())?;
        Ok(added)
    }

    /// Nedávné soubory jsou jen pomůcka (cache), selhání zápisu se proto neohlašuje; záložky
    /// se po změně uloží znovu a jejich chyba se ohlásí při změně z UI.
    fn save_lists(&self) {
        let dir = self.vault.cache_dir();
        if !dir.starts_with(self.vault.root()) || !dir.is_symlink() {
            let _ = std::fs::create_dir_all(&dir);
        }
        let _ = self.recent.save(&dir.join(RECENT_FILE));
        // Prázdné záložky nezakládají soubor ve vaultu.
        let bookmarks = self.vault.samar_dir().join(BOOKMARKS_FILE);
        if !self.bookmarks.paths().is_empty() || bookmarks.exists() {
            let _ = self.bookmarks.save(&bookmarks);
        }
    }

    /// Otevře domovský tab (nebo se na něj přepne).
    pub fn open_home(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(HOME) {
            return self.activate_tab(index, editor);
        }
        self.show(HOME, editor)?;
        self.tabs.open_new(HOME);
        Ok(())
    }

    /// Záznamy měření času, nebo důvod, proč je nejde přečíst.
    pub fn time_log(&self) -> Result<&TimeLog, &str> {
        self.time_log.as_ref().map_err(String::as_str)
    }

    /// Upraví záznamy měření času a uloží je. Rozbitý soubor se nepřepíše.
    pub fn edit_time_log(&mut self, change: impl FnOnce(&mut TimeLog)) -> Result<(), String> {
        let log = self
            .time_log
            .as_mut()
            .map_err(|e| format!("Záznam času (.samar/{TIMELOG_FILE}) nejde přečíst: {e}"))?;
        change(log);
        log.save(&self.vault.samar_dir().join(TIMELOG_FILE))
            .map_err(|e| e.to_string())
    }

    /// Znovu načte nastavení z obou souborů (po úpravě v okně Nastavení nebo ručně).
    pub fn reload_config(&mut self) {
        let (config, layers, warnings) =
            VaultConfig::load_layered(self.global_config.as_deref(), &self.vault);
        self.config = config;
        self.layers = layers;
        self.config_warnings = warnings;
        let set_sort = sort_setting(&self.layers);
        if set_sort != self.set_sort {
            self.set_sort = set_sort;
            self.sort = set_sort.0;
            self.refresh_tree();
        }
    }

    /// Znovu načte z disku nastavení vaultu a to, co se drží v paměti vedle něj (záložky, vzhled
    /// stromu, typy vlastností). Volá se po synchronizaci, která tyto soubory mohla stáhnout:
    /// bez toho by je další uložení přepsalo starým stavem z paměti.
    pub fn reload_synced_settings(&mut self) {
        self.reload_config();
        self.style = TreeStyle::load(&self.vault);
        self.property_types = samar_core::PropertyTypes::load(&self.vault);
        self.bookmarks = PathList::load(&self.vault.samar_dir().join(BOOKMARKS_FILE));
    }

    /// Vrstvy nastavení (globální a vaultu).
    pub fn layers(&self) -> &samar_core::settings::Layers {
        &self.layers
    }

    /// Varování z posledního načtení nastavení.
    pub fn config_warnings(&self) -> &[String] {
        &self.config_warnings
    }

    /// Soubory nastavení: globální (je-li) a vaultu.
    pub fn config_files(&self) -> (Option<&Path>, std::path::PathBuf) {
        (self.global_config.as_deref(), self.vault.config_file())
    }

    /// Zapnutí modulů z `[modules]` a varování k chybným hodnotám.
    pub fn modules(&self) -> (BTreeMap<String, bool>, Vec<String>) {
        self.config.modules()
    }

    /// Délky fází Pomodora z `[pomodoro]`.
    pub fn pomodoro_settings(&self) -> samar_core::PomodoroSettings {
        self.config.pomodoro()
    }

    /// Otevře tab s pohledy na úkoly (nebo se na něj přepne).
    pub fn open_tasks_view(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(TASKS_VIEW) {
            return self.activate_tab(index, editor);
        }
        self.show(TASKS_VIEW, editor)?;
        self.tabs.open_new(TASKS_VIEW);
        Ok(())
    }

    /// Otevře tab s grafem (nebo se na něj přepne).
    pub fn open_graph_view(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(GRAPH_VIEW) {
            return self.activate_tab(index, editor);
        }
        self.show(GRAPH_VIEW, editor)?;
        self.tabs.open_new(GRAPH_VIEW);
        Ok(())
    }

    /// Otevře tab s panelem AI agenta (nebo se na něj přepne).
    pub fn open_agent_view(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(AGENT_VIEW) {
            return self.activate_tab(index, editor);
        }
        self.show(AGENT_VIEW, editor)?;
        self.tabs.open_new(AGENT_VIEW);
        Ok(())
    }

    /// Otevře tab „Koš“ (nebo se na něj přepne).
    pub fn open_deleted_view(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(DELETED_VIEW) {
            return self.activate_tab(index, editor);
        }
        self.show(DELETED_VIEW, editor)?;
        self.tabs.open_new(DELETED_VIEW);
        Ok(())
    }

    /// Otevře tab s importem médií (nebo se na něj přepne).
    pub fn open_media_view(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(MEDIA_VIEW) {
            return self.activate_tab(index, editor);
        }
        self.show(MEDIA_VIEW, editor)?;
        self.tabs.open_new(MEDIA_VIEW);
        Ok(())
    }

    /// Druhý panel, je-li editor rozdělený.
    pub fn parked(&self) -> Option<&Group> {
        self.parked.as_ref()
    }

    pub fn parked_editor_mut(&mut self) -> Option<&mut EditorState> {
        self.parked.as_mut().map(|group| &mut group.editor)
    }

    pub fn split_direction(&self) -> Option<SplitDirection> {
        self.parked.as_ref().map(|_| self.split)
    }

    /// Je aktivní panel ten druhý v pořadí (vpravo, dole)?
    pub fn active_second(&self) -> bool {
        self.parked.is_some() && self.active_second
    }

    /// Vymění aktivní a druhý panel včetně editoru, bez ukládání.
    fn swap_groups(&mut self, editor: &mut EditorState) {
        let Some(parked) = self.parked.as_mut() else {
            return;
        };
        std::mem::swap(&mut self.note, &mut parked.note);
        std::mem::swap(&mut self.tabs, &mut parked.tabs);
        std::mem::swap(editor, &mut parked.editor);
        self.active_second = !self.active_second;
    }

    /// Provede `action` nad druhým panelem, jako by byl aktivní; bez rozdělení vrací `None`.
    fn with_parked<R>(
        &mut self,
        editor: &mut EditorState,
        action: impl FnOnce(&mut Self, &mut EditorState) -> R,
    ) -> Option<R> {
        self.parked.as_ref()?;
        self.swap_groups(editor);
        let result = action(self, editor);
        self.swap_groups(editor);
        Some(result)
    }

    /// Uloží rozpracovanou poznámku aktivního panelu; nejde-li to, vrátí důvod.
    fn save_for_switch(&mut self, editor: &EditorState) -> Result<(), String> {
        if self.is_dirty(editor) && self.save(editor) == Saved::No {
            return Err(
                "Rozpracovanou poznámku nejde uložit, nejdřív vyřeš konflikt s diskem nebo chybu ukládání."
                    .into(),
            );
        }
        Ok(())
    }

    /// Rozdělí editor: nový panel s domovským tabem se stane aktivním. `fresh` je prázdný
    /// editor pro nový panel. Je-li editor už rozdělený, jen změní směr.
    pub fn split(
        &mut self,
        direction: SplitDirection,
        fresh: EditorState,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        if self.parked.is_some() {
            self.split = direction;
            return Ok(());
        }
        self.save_for_switch(editor)?;
        self.parked = Some(Group {
            note: self.note.take(),
            tabs: std::mem::take(&mut self.tabs),
            editor: std::mem::replace(editor, fresh),
        });
        self.split = direction;
        // Nový panel je druhý v pořadí a hned aktivní.
        self.active_second = true;
        self.tabs.open_new(HOME);
        Ok(())
    }

    /// Přepne na druhý panel (uloží rozpracovanou poznámku toho aktivního).
    pub fn focus_other_group(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if self.parked.is_none() {
            return Ok(());
        }
        self.save_for_switch(editor)?;
        self.swap_groups(editor);
        Ok(())
    }

    /// Zavře aktivní panel (jeho poznámka se uloží), zůstane druhý.
    pub fn close_group(&mut self, editor: &mut EditorState) -> Result<(), String> {
        if self.parked.is_none() {
            return Ok(());
        }
        self.save_for_switch(editor)?;
        self.swap_groups(editor);
        self.parked = None;
        self.active_second = false;
        Ok(())
    }

    /// Taby a rozdělení editoru pro uložení do stavu okna (UX-01). První panel je ten první
    /// v pořadí (vlevo, nahoře), ne nutně aktivní.
    pub fn layout(&self) -> samar_core::VaultLayout {
        let own = (
            self.tabs.paths().map(str::to_owned).collect::<Vec<_>>(),
            self.tabs.active_index().unwrap_or(0),
        );
        let Some(parked) = &self.parked else {
            return samar_core::VaultLayout {
                tabs: own.0,
                active: own.1,
                ..samar_core::VaultLayout::default()
            };
        };
        let other = (
            parked.tabs.paths().map(str::to_owned).collect::<Vec<_>>(),
            parked.tabs.active_index().unwrap_or(0),
        );
        let (first, second) = if self.active_second {
            (other, own)
        } else {
            (own, other)
        };
        samar_core::VaultLayout {
            tabs: first.0,
            active: first.1,
            split: Some(
                match self.split {
                    SplitDirection::Right => "right",
                    SplitDirection::Down => "down",
                }
                .to_owned(),
            ),
            second_tabs: second.0,
            second_active: second.1,
            focus_second: self.active_second,
        }
    }

    /// Obnoví taby a rozdělení uložené při minulém ukončení (UX-01). Taby se soubory, které už
    /// neexistují, se vynechají; nezbude-li žádný, zůstane, co je otevřené. `fresh` je prázdný
    /// editor pro druhý panel.
    pub fn restore_layout(
        &mut self,
        layout: &samar_core::VaultLayout,
        fresh: EditorState,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        let first = self.existing_tabs(&layout.tabs);
        if first.is_empty() {
            return Ok(());
        }
        self.load_group(&first, layout.active, editor)?;
        let second = self.existing_tabs(&layout.second_tabs);
        let direction = match layout.split.as_deref() {
            Some("right") => SplitDirection::Right,
            Some("down") => SplitDirection::Down,
            _ => return Ok(()),
        };
        if second.is_empty() || self.parked.is_some() {
            return Ok(());
        }
        self.split(direction, fresh, editor)?;
        // Aktivní tab druhého panelu může být poznámka otevřená v prvním (soubor upravený
        // mimo Samar); pak zůstane druhý panel na domovském tabu.
        if self
            .load_group(&second, layout.second_active, editor)
            .is_err()
        {
            return Ok(());
        }
        if !layout.focus_second {
            self.focus_other_group(editor)?;
        }
        Ok(())
    }

    /// Cesty tabů, které jde otevřít: pohledy a existující soubory, bez opakování.
    fn existing_tabs(&self, paths: &[String]) -> Vec<String> {
        let mut seen = HashSet::new();
        paths
            .iter()
            .filter(|path| is_view(path) || self.note_exists(path))
            .filter(|path| seen.insert(path.as_str()))
            .cloned()
            .collect()
    }

    /// Nahradí taby aktivního panelu tabům `paths` a ukáže tab `active`.
    fn load_group(
        &mut self,
        paths: &[String],
        active: usize,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        let active = active.min(paths.len().saturating_sub(1));
        let Some(shown) = paths.get(active) else {
            return Ok(());
        };
        self.show(shown, editor)?;
        let mut tabs = Tabs::default();
        for path in paths {
            tabs.open_new(path);
        }
        tabs.activate(active);
        self.tabs = tabs;
        self.prune_tab_states();
        Ok(())
    }

    /// Panel bez tabů při rozdělení nedává smysl, zavře se.
    fn prune_empty_groups(&mut self, editor: &mut EditorState) {
        let Some(parked) = &self.parked else {
            return;
        };
        if parked.tabs.is_empty() {
            self.parked = None;
            self.active_second = false;
        } else if self.tabs.is_empty() {
            // Aktivní panel je prázdný a nemá co ukládat.
            self.swap_groups(editor);
            self.parked = None;
            self.active_second = false;
        }
    }

    /// Je `relative` otevřená v tabu druhého panelu? Pak se na ten panel přepne a vrátí se
    /// index tabu.
    fn focus_group_with(
        &mut self,
        relative: &str,
        editor: &mut EditorState,
    ) -> Result<Option<usize>, String> {
        let Some(index) = self
            .parked
            .as_ref()
            .filter(|_| !is_view(relative))
            .and_then(|group| group.tabs.index_of(relative))
        else {
            return Ok(None);
        };
        self.focus_other_group(editor)?;
        Ok(Some(index))
    }

    pub fn tabs(&self) -> &Tabs {
        &self.tabs
    }

    /// Načte poznámku do editoru bez změny tabů. Rozpracovanou poznámku nejdřív uloží; nejde-li
    /// to, zůstane otevřená a vrátí se důvod.
    fn show(&mut self, relative: &str, editor: &mut EditorState) -> Result<(), String> {
        let showing = match &self.note {
            Some(note) => note.relative() == relative,
            None => is_view(relative) || samar_core::DocumentKind::of(relative).is_some(),
        };
        if showing {
            return Ok(());
        }
        if self.is_dirty(editor) && self.save(editor) == Saved::No {
            return Err(
                "Rozpracovanou poznámku nejde uložit, nejdřív vyřeš konflikt s diskem nebo chybu ukládání."
                    .into(),
            );
        }
        let in_other_group = self
            .parked
            .as_ref()
            .and_then(|group| group.note.as_ref())
            .is_some_and(|note| note.relative() == relative);
        if in_other_group {
            return Err("Poznámka je otevřená v druhém panelu.".into());
        }
        if is_view(relative) || samar_core::DocumentKind::of(relative).is_some() {
            self.park_note(editor);
            editor.load_text("");
            editor.set_mode(self.config.editor_mode());
            self.prune_tab_states();
            return Ok(());
        }
        let (session, text) =
            NoteSession::open(&self.vault, relative).map_err(|e| e.to_string())?;
        self.park_note(editor);
        match self.tab_states.remove(relative) {
            Some(state) => {
                editor.restore(state);
                // Soubor se mohl mezitím změnit mimo Samar: změna je vratná úprava.
                if editor.editor().text() != text {
                    editor.replace_text(&text);
                }
            }
            None => {
                editor.load_text(&text);
                // Kurzor za frontmatter: v Live Preview pak zůstane sbalený do shrnutí
                // vlastností, místo aby byl vidět jako YAML (UX-13).
                if let Some(at) = after_frontmatter(&editor.editor().text()) {
                    editor.select_range(at..at);
                }
            }
        }
        editor.set_mode(self.mode_for(relative, &text));
        self.note = Some(OpenNote {
            session,
            saved_revision: editor.editor().revision(),
            problem: None,
        });
        self.reveal(relative);
        self.recent.touch(relative, RECENT_LIMIT);
        self.save_lists();
        self.prune_tab_states();
        Ok(())
    }

    /// Odloží stav editoru otevřené poznámky (je uložená) a zavře ji v aktivním panelu.
    fn park_note(&mut self, editor: &mut EditorState) {
        if let Some(note) = self.note.take() {
            self.tab_states
                .insert(note.relative().to_owned(), editor.park());
        }
    }

    /// Zapomene stav poznámek, které už nejsou v žádném tabu.
    fn prune_tab_states(&mut self) {
        let open: HashSet<&str> = self
            .tabs
            .paths()
            .chain(self.parked.iter().flat_map(|group| group.tabs.paths()))
            .collect();
        self.tab_states
            .retain(|path, _| open.contains(path.as_str()));
    }

    /// Otevře poznámku v aktivním tabu (kroky zpět se zapamatují). Je-li už otevřená v jiném
    /// tabu, přepne se na něj.
    pub fn open_note(&mut self, relative: &str, editor: &mut EditorState) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(relative) {
            return self.activate_tab(index, editor);
        }
        if let Some(index) = self.focus_group_with(relative, editor)? {
            return self.activate_tab(index, editor);
        }
        self.show(relative, editor)?;
        self.tabs.navigate(relative);
        Ok(())
    }

    /// Otevře poznámku v novém tabu (nebo se přepne na tab, kde už je).
    pub fn open_note_in_new_tab(
        &mut self,
        relative: &str,
        editor: &mut EditorState,
    ) -> Result<(), String> {
        if let Some(index) = self.tabs.index_of(relative) {
            return self.activate_tab(index, editor);
        }
        if let Some(index) = self.focus_group_with(relative, editor)? {
            return self.activate_tab(index, editor);
        }
        self.show(relative, editor)?;
        self.tabs.open_new(relative);
        Ok(())
    }

    pub fn activate_tab(&mut self, index: usize, editor: &mut EditorState) -> Result<(), String> {
        let Some(path) = self.tabs.path(index).map(str::to_owned) else {
            return Ok(());
        };
        self.show(&path, editor)?;
        self.tabs.activate(index);
        Ok(())
    }

    /// Přepne na tab o `delta` míst dál (dokola).
    pub fn cycle_tab(&mut self, delta: isize, editor: &mut EditorState) -> Result<(), String> {
        match self.tabs.neighbor(delta) {
            Some(index) => self.activate_tab(index, editor),
            None => Ok(()),
        }
    }

    /// Zavře tab. Zavření aktivního tabu uloží rozpracovanou poznámku a ukáže sousední tab;
    /// nejde-li uložit, tab zůstane.
    pub fn close_tab(&mut self, index: usize, editor: &mut EditorState) -> Result<(), String> {
        if index >= self.tabs.len() {
            return Ok(());
        }
        if Some(index) != self.tabs.active_index() {
            self.tabs.close(index);
            return Ok(());
        }
        let mut after = self.tabs.clone();
        after.close(index);
        match after.active_path().map(str::to_owned) {
            Some(next) => self.show(&next, editor)?,
            None => {
                if self.is_dirty(editor) && self.save(editor) == Saved::No {
                    return Err(
                        "Rozpracovanou poznámku nejde uložit, nejdřív vyřeš konflikt s diskem nebo chybu ukládání."
                            .into(),
                    );
                }
                self.note = None;
                editor.load_text("");
            }
        }
        self.tabs = after;
        self.prune_empty_groups(editor);
        self.prune_tab_states();
        Ok(())
    }

    /// Krok zpět v historii aktivního tabu.
    pub fn go_back(&mut self, editor: &mut EditorState) -> Result<(), String> {
        let Some(target) = self.tabs.back_target().map(str::to_owned) else {
            return Ok(());
        };
        self.show(&target, editor)?;
        self.tabs.commit_back();
        Ok(())
    }

    /// Krok vpřed v historii aktivního tabu.
    pub fn go_forward(&mut self, editor: &mut EditorState) -> Result<(), String> {
        let Some(target) = self.tabs.forward_target().map(str::to_owned) else {
            return Ok(());
        };
        self.show(&target, editor)?;
        self.tabs.commit_forward();
        Ok(())
    }

    /// Uloží otevřenou poznámku, pokud má neuložené změny.
    pub fn save(&mut self, editor: &EditorState) -> Saved {
        if !self.is_dirty(editor) {
            return Saved::Nothing;
        }
        let Some(note) = self.note.as_mut() else {
            return Saved::Nothing;
        };
        let revision = editor.editor().revision();
        let text = editor.editor().text();
        // Obsah na disku před uložením: první verze v historii má jít vrátit.
        let previous = self
            .history
            .then(|| self.vault.resolve(note.relative()).ok())
            .flatten()
            .and_then(|path| std::fs::read_to_string(path).ok());
        match note.session.save(&text) {
            Ok(()) => {
                note.saved_revision = revision;
                note.problem = None;
                // Uložený text už záchrannou kopii nepotřebuje.
                samar_core::rescue::clear(&self.vault, note.relative());
                if self.history {
                    let recorded = samar_core::history::record(
                        &self.vault,
                        note.relative(),
                        previous.as_deref(),
                        &text,
                        crate::clock::now(),
                        self.config.history(),
                    );
                    if let Err(error) = recorded {
                        eprintln!("Historie verzí: {error}");
                    }
                }
                Saved::Yes
            }
            Err(SaveError::Conflict(conflict)) => {
                note.problem = Some(Problem::Conflict(conflict));
                Saved::No
            }
            Err(SaveError::Vault(error)) => {
                note.problem = Some(Problem::Failed(error.to_string()));
                Saved::No
            }
        }
    }

    pub fn resolve(&mut self, resolution: Resolution, editor: &mut EditorState) {
        let Some(note) = self.note.as_mut() else {
            return;
        };
        // Verze, kterou druhá nahradí, jde do historie vždy, bez ohledu na odstup kopií.
        let settings = samar_core::history::HistorySettings {
            interval: std::time::Duration::ZERO,
            ..self.config.history()
        };
        let keep = |vault: &Vault, relative: &str, text: &str| {
            samar_core::history::record(vault, relative, None, text, crate::clock::now(), settings)
        };
        match resolution {
            Resolution::LoadFromDisk => {
                // Text z editoru, který verze z disku nahradí, zůstane v historii.
                let mine = editor.editor().text();
                if let Err(error) = keep(&self.vault, note.relative(), &mine) {
                    note.problem = Some(Problem::Failed(format!(
                        "Tvoji verzi nejde uložit do historie, z disku se nic nenačetlo: {error}"
                    )));
                    return;
                }
                match note.session.reload() {
                    Ok(text) => {
                        editor.replace_text(&text);
                        note.saved_revision = editor.editor().revision();
                        note.problem = None;
                    }
                    Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
                }
            }
            Resolution::OverwriteDisk => {
                // Cizí verze z disku se před přepsáním uloží do historie, ať jde vrátit.
                let disk = self
                    .vault
                    .resolve(note.relative())
                    .ok()
                    .and_then(|path| std::fs::read_to_string(path).ok());
                if let Some(disk) = disk
                    && let Err(error) = keep(&self.vault, note.relative(), &disk)
                {
                    note.problem = Some(Problem::Failed(format!(
                        "Verzi z disku nejde uložit do historie, disk se nepřepsal: {error}"
                    )));
                    return;
                }
                let revision = editor.editor().revision();
                match note.session.save_overwriting(&editor.editor().text()) {
                    Ok(()) => {
                        note.saved_revision = revision;
                        note.problem = None;
                        samar_core::rescue::clear(&self.vault, note.relative());
                    }
                    Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
                }
            }
        }
    }

    /// Nastavení historie verzí (`[history]`).
    pub fn history_settings(&self) -> samar_core::history::HistorySettings {
        self.config.history()
    }

    /// Soubor záchranné kopie otevřené poznámky (pro obsluhu pádu a signálů).
    pub fn rescue_file(&self) -> Option<std::path::PathBuf> {
        let note = self.note.as_ref()?;
        samar_core::rescue::file_of(&self.vault, note.relative()).ok()
    }

    /// Zapíše neuložený text otevřené poznámky do záchranné kopie. `false` = nebylo co zapsat.
    pub fn write_rescue(&self, editor: &EditorState) -> Result<bool, String> {
        let Some(note) = self.note.as_ref() else {
            return Ok(false);
        };
        if !self.is_dirty(editor) {
            return Ok(false);
        }
        samar_core::rescue::write(&self.vault, note.relative(), &editor.editor().text())?;
        Ok(true)
    }

    /// Zpracuje změny na disku: obnoví seznam poznámek a zkontroluje otevřenou poznámku.
    pub fn apply_events(&mut self, events: &[VaultEvent], editor: &mut EditorState) {
        let mut relist = false;
        let mut lists = false;
        for event in events {
            match &event.kind {
                EventKind::Created => relist = true,
                EventKind::Removed => {
                    relist = true;
                    self.recent.remove_path(&event.path);
                    self.bookmarks.remove_path(&event.path);
                    lists = true;
                }
                EventKind::Renamed { from } => {
                    relist = true;
                    self.recent.move_path(from, &event.path);
                    self.bookmarks.move_path(from, &event.path);
                    lists = true;
                }
                EventKind::Modified => {}
            }
        }
        if lists {
            self.save_lists();
        }
        if relist {
            self.refresh_all();
        }
        self.events_in_group(events, editor);
        self.with_parked(editor, |ws, ed| ws.events_in_group(events, ed));
    }

    /// Dopad změn z disku na taby a otevřenou poznámku aktivního panelu.
    fn events_in_group(&mut self, events: &[VaultEvent], editor: &mut EditorState) {
        let mut touched = false;
        for event in events {
            match &event.kind {
                EventKind::Removed => self.tabs.remove_inactive(&event.path),
                EventKind::Renamed { from } => {
                    self.tabs.rename(from, &event.path);
                    if let Some(note) = self.note.as_mut()
                        && note.relative() == from
                        && note.session.moved_to(&self.vault, &event.path).is_err()
                    {
                        note.problem =
                            Some(Problem::Failed(format!("Neplatná cesta {}", event.path)));
                    }
                }
                EventKind::Created | EventKind::Modified => {}
            }
            touched |= self
                .note
                .as_ref()
                .is_some_and(|note| note.relative() == event.path);
        }
        if touched {
            self.check_open_note(editor);
        }
    }

    fn check_open_note(&mut self, editor: &mut EditorState) {
        let dirty = self.is_dirty(editor);
        let Some(note) = self.note.as_mut() else {
            return;
        };
        match note.session.check_external() {
            External::Unchanged => {
                // Disk zase odpovídá tomu, co Samar zná, takže konflikt padl sám.
                if matches!(note.problem, Some(Problem::Conflict(_))) {
                    note.problem = None;
                }
            }
            External::Modified if dirty => {
                note.problem = Some(Problem::Conflict(Conflict::Modified))
            }
            External::Modified => match note.session.reload() {
                Ok(text) => {
                    editor.replace_text(&text);
                    note.saved_revision = editor.editor().revision();
                    note.problem = None;
                }
                Err(error) => note.problem = Some(Problem::Failed(error.to_string())),
            },
            External::Deleted => note.problem = Some(Problem::Conflict(Conflict::Deleted)),
        }
    }
}

/// Počty poznámek ve složkách včetně podsložek (`"a"` i `"a/b"` pro `a/b/c.md`).
fn folder_counts(notes: &[String]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for note in notes {
        let mut end = 0;
        while let Some(slash) = note[end..].find('/') {
            end += slash;
            *counts.entry(note[..end].to_owned()).or_insert(0) += 1;
            end += 1;
        }
    }
    counts
}

/// Poznámky, jejichž cesta obsahuje všechna slova filtru (bez ohledu na velikost písmen).
pub fn filter_notes<'a>(notes: &'a [String], filter: &str) -> Vec<&'a str> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    notes
        .iter()
        .filter(|note| {
            let lower = note.to_lowercase();
            words.iter().all(|word| lower.contains(word.as_str()))
        })
        .map(String::as_str)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn folders_count_notes_in_subfolders_and_the_filter_matches_all_words() {
        let notes: Vec<String> = ["a.md", "Projekty/x.md", "Projekty/Samar/y.md"]
            .map(String::from)
            .to_vec();
        let counts = folder_counts(&notes);
        assert_eq!(counts.get("Projekty"), Some(&2));
        assert_eq!(counts.get("Projekty/Samar"), Some(&1));
        assert_eq!(counts.get(""), None);
        assert_eq!(
            filter_notes(&notes, "proj SAM"),
            vec!["Projekty/Samar/y.md"]
        );
        assert!(filter_notes(&notes, "  ").is_empty());
    }

    use std::fs;

    use iced::Font;

    use super::*;
    use crate::editor_view::Action;

    fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace, EditorState) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let workspace = Workspace::open(dir.path()).unwrap();
        (dir, workspace, EditorState::new("", Font::MONOSPACE, 14.0))
    }

    fn type_text(editor: &mut EditorState, text: &str) {
        editor.apply(Action::Insert(text.into()));
    }

    /// Všechny poznámky ve stromu (rozbalí všechny složky), řazené podle cesty.
    fn notes(ws: &mut Workspace) -> Vec<String> {
        while let Some(dir) = ws
            .rows()
            .iter()
            .find(|row| row.is_dir && !ws.is_expanded(&row.path))
            .map(|row| row.path.clone())
        {
            ws.toggle_dir(&dir);
        }
        let mut notes: Vec<String> = ws
            .rows()
            .iter()
            .filter(|row| !row.is_dir)
            .map(|row| row.path.clone())
            .collect();
        notes.sort_by_key(|path| path.to_lowercase());
        notes
    }

    fn on_disk(workspace: &Workspace, name: &str) -> String {
        fs::read_to_string(workspace.vault().resolve(name).unwrap()).unwrap()
    }

    fn event(kind: EventKind, path: &str) -> VaultEvent {
        VaultEvent {
            kind,
            path: path.into(),
        }
    }

    #[test]
    fn the_cursor_starts_after_the_frontmatter() {
        assert_eq!(after_frontmatter("---\nčas: 1\n---\n\n# T"), Some(16));
        assert_eq!(after_frontmatter("---\na: 1\n---\ntext"), Some(13));
        assert_eq!(after_frontmatter("# Bez vlastností"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_samar_folder_is_not_cleaned_up() {
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(outside.path().join("cache")).unwrap();
        fs::write(outside.path().join("cache/index.sqlite"), "cizí").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join(".samar")).unwrap();
        let base = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path())
            .unwrap()
            .with_cache_base(base.path())
            .unwrap();
        move_legacy_cache(&vault);
        assert!(outside.path().join("cache/index.sqlite").exists());
    }

    #[test]
    fn the_old_in_vault_cache_is_moved_out_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let legacy = dir.path().join(".samar/cache");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join(RECENT_FILE), "paths = [\"a.md\"]\n").unwrap();
        fs::write(legacy.join("index.sqlite"), "x").unwrap();
        let vault = Vault::open(dir.path())
            .unwrap()
            .with_cache_base(base.path())
            .unwrap();
        move_legacy_cache(&vault);
        assert!(!legacy.exists());
        assert_eq!(
            fs::read_to_string(vault.cache_dir().join(RECENT_FILE)).unwrap(),
            "paths = [\"a.md\"]\n"
        );
    }

    #[test]
    fn lists_notes_and_opens_one_into_the_editor() {
        let (_dir, mut ws, mut editor) =
            setup(&[("b.md", "bé"), ("Projekty/a.md", "á"), ("x.txt", "")]);
        assert_eq!(notes(&mut ws), ["b.md", "Projekty/a.md"]);

        ws.open_note("Projekty/a.md", &mut editor).unwrap();
        assert_eq!(editor.editor().text(), "á");
        assert!(!ws.is_dirty(&editor));
        assert_eq!(ws.save(&editor), Saved::Nothing);
    }

    #[test]
    fn edits_make_the_note_dirty_and_save_writes_atomically() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "Příliš žluťoučký kůň");
        assert!(ws.is_dirty(&editor));

        assert_eq!(ws.save(&editor), Saved::Yes);
        assert_eq!(on_disk(&ws, "a.md"), "Příliš žluťoučký kůň");
        assert!(!ws.is_dirty(&editor));
        // Po vlastním zápisu watcher pošle událost a ta nesmí vyvolat konflikt.
        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn switching_notes_saves_the_previous_one() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", ""), ("b.md", "druhá")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "rozepsáno");
        ws.open_note("b.md", &mut editor).unwrap();
        assert_eq!(on_disk(&ws, "a.md"), "rozepsáno");
        assert_eq!(editor.editor().text(), "druhá");
    }

    #[test]
    fn external_change_of_clean_note_reloads_it() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::write(ws.vault().resolve("a.md").unwrap(), "z jiného programu").unwrap();

        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);
        assert_eq!(editor.editor().text(), "z jiného programu");
        assert_eq!(ws.note().unwrap().problem(), None);
        assert!(!ws.is_dirty(&editor));
    }

    #[test]
    fn external_change_of_dirty_note_is_a_conflict_and_blocks_saving() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "moje ");
        fs::write(ws.vault().resolve("a.md").unwrap(), "cizí").unwrap();

        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);
        assert_eq!(
            ws.note().unwrap().problem(),
            Some(&Problem::Conflict(Conflict::Modified))
        );
        assert!(!ws.can_autosave());
        assert_eq!(ws.save(&editor), Saved::No);
        assert_eq!(on_disk(&ws, "a.md"), "cizí");
        assert_eq!(editor.editor().text(), "moje 1");

        // Přepnout poznámku se nedá, dokud se konflikt nevyřeší.
        fs::write(ws.vault().resolve("b.md").unwrap(), "b").unwrap();
        assert!(ws.open_note("b.md", &mut editor).is_err());
    }

    #[test]
    fn conflict_resolved_by_loading_from_disk() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "moje ");
        fs::write(ws.vault().resolve("a.md").unwrap(), "cizí").unwrap();
        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);

        ws.resolve(Resolution::LoadFromDisk, &mut editor);
        assert_eq!(editor.editor().text(), "cizí");
        assert_eq!(ws.note().unwrap().problem(), None);
        assert!(!ws.is_dirty(&editor));
        assert!(ws.can_autosave());
    }

    #[test]
    fn conflict_resolved_by_overwriting_disk() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "moje ");
        fs::write(ws.vault().resolve("a.md").unwrap(), "cizí").unwrap();
        ws.apply_events(&[event(EventKind::Modified, "a.md")], &mut editor);

        ws.resolve(Resolution::OverwriteDisk, &mut editor);
        assert_eq!(on_disk(&ws, "a.md"), "moje 1");
        assert_eq!(ws.note().unwrap().problem(), None);
        assert!(!ws.is_dirty(&editor));
    }

    #[test]
    fn deleted_note_keeps_text_and_can_be_recreated() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "obsah")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::remove_file(ws.vault().resolve("a.md").unwrap()).unwrap();

        ws.apply_events(&[event(EventKind::Removed, "a.md")], &mut editor);
        assert!(notes(&mut ws).is_empty());
        assert_eq!(
            ws.note().unwrap().problem(),
            Some(&Problem::Conflict(Conflict::Deleted))
        );
        assert_eq!(editor.editor().text(), "obsah");

        ws.resolve(Resolution::OverwriteDisk, &mut editor);
        assert_eq!(on_disk(&ws, "a.md"), "obsah");
        // Seznam poznámek se obnoví z události watcheru o znovu vytvořeném souboru.
        ws.apply_events(&[event(EventKind::Created, "a.md")], &mut editor);
        assert_eq!(notes(&mut ws), ["a.md"]);
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn history_follows_renamed_and_moved_notes() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1"), ("P/b.md", "2")]);
        let now = crate::clock::now();
        let settings = samar_core::history::HistorySettings::default();
        for (path, text) in [("a.md", "1"), ("P/b.md", "2")] {
            samar_core::history::record(ws.vault(), path, None, text, now, settings).unwrap();
        }
        let renamed = ws.rename_entry("a.md", "Nová", &mut editor).unwrap();
        assert_eq!(renamed, "Nová.md");
        assert!(samar_core::history::snapshots(ws.vault(), "a.md").is_empty());
        assert_eq!(
            samar_core::history::snapshots(ws.vault(), "Nová.md").len(),
            1
        );
        // Přesun celé složky vezme historii jejích poznámek.
        ws.move_entry("P", "Archiv", &mut editor).unwrap();
        assert_eq!(
            samar_core::history::snapshots(ws.vault(), "Archiv/P/b.md")[0]
                .read()
                .unwrap(),
            "2"
        );
    }

    #[test]
    fn renamed_open_note_keeps_saving_to_the_new_path() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "1")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::rename(
            ws.vault().resolve("a.md").unwrap(),
            ws.vault().resolve("Přejmenovaná.md").unwrap(),
        )
        .unwrap();

        ws.apply_events(
            &[event(
                EventKind::Renamed {
                    from: "a.md".into(),
                },
                "Přejmenovaná.md",
            )],
            &mut editor,
        );
        assert_eq!(ws.note().unwrap().relative(), "Přejmenovaná.md");
        assert_eq!(notes(&mut ws), ["Přejmenovaná.md"]);
        assert_eq!(ws.note().unwrap().problem(), None);

        type_text(&mut editor, "nový ");
        assert_eq!(ws.save(&editor), Saved::Yes);
        assert_eq!(on_disk(&ws, "Přejmenovaná.md"), "nový 1");
        assert!(!ws.vault().resolve("a.md").unwrap().exists());
    }

    #[test]
    fn new_notes_from_other_programs_appear_in_the_list() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "")]);
        fs::write(ws.vault().resolve("nová.md").unwrap(), "x").unwrap();
        ws.apply_events(&[event(EventKind::Created, "nová.md")], &mut editor);
        assert_eq!(notes(&mut ws), ["a.md", "nová.md"]);
    }

    #[test]
    fn reappearing_file_clears_the_deleted_conflict_when_content_matches() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "obsah")]);
        ws.open_note("a.md", &mut editor).unwrap();
        let path = ws.vault().resolve("a.md").unwrap();
        fs::remove_file(&path).unwrap();
        ws.apply_events(&[event(EventKind::Removed, "a.md")], &mut editor);
        fs::write(&path, "obsah").unwrap();
        ws.apply_events(&[event(EventKind::Created, "a.md")], &mut editor);
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn opening_non_markdown_or_outside_paths_fails_with_a_message() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "")]);
        assert!(ws.open_note("../venku.md", &mut editor).is_err());
        assert!(ws.open_note("neexistuje.md", &mut editor).is_err());
        assert!(ws.note().is_none());
    }

    #[test]
    fn renaming_the_open_note_keeps_saving_and_fixes_links_in_others() {
        let (_dir, mut ws, mut editor) = setup(&[("Samar.md", "text"), ("a.md", "viz [[Samar]]")]);
        ws.open_note("Samar.md", &mut editor).unwrap();
        type_text(&mut editor, "!");
        let path = ws.rename_entry("Samar.md", "Projekt", &mut editor).unwrap();
        assert_eq!(path, "Projekt.md");
        assert_eq!(ws.note().unwrap().relative(), "Projekt.md");
        assert_eq!(on_disk(&ws, "Projekt.md"), "!text");
        assert_eq!(on_disk(&ws, "a.md"), "viz [[Projekt]]");
        assert!(!ws.vault().root().join("Samar.md").exists());
        type_text(&mut editor, "?");
        assert_eq!(ws.save(&editor), Saved::Yes);
        assert_eq!(on_disk(&ws, "Projekt.md"), "!?text");
    }

    #[test]
    fn open_note_with_a_link_to_a_moved_file_is_reloaded_with_the_new_link() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "viz [[b]]"), ("b.md", "")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.move_entry("b.md", "Archiv", &mut editor).unwrap();
        // Krátký název stále vede na stejný soubor, takže se nic nepřepisuje.
        assert_eq!(editor.editor().text(), "viz [[b]]");
        ws.rename_entry("Archiv/b.md", "c", &mut editor).unwrap();
        assert_eq!(editor.editor().text(), "viz [[c]]");
        assert!(!ws.is_dirty(&editor));
        assert_eq!(ws.note().unwrap().problem(), None);
    }

    #[test]
    fn moving_a_folder_carries_the_open_note_expansion_and_style() {
        let (_dir, mut ws, mut editor) = setup(&[("P/a.md", "x"), ("Q/b.md", "y")]);
        ws.open_note("P/a.md", &mut editor).unwrap();
        ws.set_icon("P", Some("★")).unwrap();
        ws.set_color("P/a.md", Some("#00aa00")).unwrap();
        ws.move_entry("P", "Q", &mut editor).unwrap();
        assert_eq!(ws.note().unwrap().relative(), "Q/P/a.md");
        assert!(ws.is_expanded("Q/P"));
        assert_eq!(ws.style().icon("Q/P"), Some("★"));
        assert_eq!(ws.style().color("Q/P/a.md"), Some("#00aa00"));
        let paths: Vec<_> = ws.rows().iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["Q", "Q/P", "Q/P/a.md", "Q/b.md"]);
        // Styl přežije restart.
        assert_eq!(TreeStyle::load(ws.vault()).icon("Q/P"), Some("★"));
    }

    #[test]
    fn invalid_names_and_clashes_are_refused_without_touching_disk() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "x"), ("b.md", "y")]);
        for bad in ["", "  ", "a/b", "..", ".skryté"] {
            assert!(ws.create_note("", bad).is_err(), "{bad:?}");
        }
        assert!(ws.create_note("", "a").unwrap_err().contains("už existuje"));
        assert!(ws.rename_entry("a.md", "b", &mut editor).is_err());
        assert_eq!(on_disk(&ws, "a.md"), "x");
        assert_eq!(ws.create_folder("", "Nová").unwrap(), "Nová");
        assert_eq!(ws.create_note("Nová", "n.MD").unwrap(), "Nová/n.MD");
        assert!(ws.is_expanded("Nová"));
        assert!(
            ws.move_entry("Nová", "Nová/vnořená", &mut editor).is_err(),
            "složka do sebe sama"
        );
    }

    #[test]
    fn rows_follow_sort_and_expansion_and_reveal_opens_parents() {
        let (_dir, mut ws, mut editor) = setup(&[("A/B/c.md", "x"), ("z.md", ""), ("a.md", "")]);
        let paths =
            |ws: &Workspace| -> Vec<String> { ws.rows().iter().map(|r| r.path.clone()).collect() };
        assert_eq!(paths(&ws), ["A", "a.md", "z.md"]);
        ws.open_note("A/B/c.md", &mut editor).unwrap();
        assert_eq!(paths(&ws), ["A", "A/B", "A/B/c.md", "a.md", "z.md"]);
        ws.toggle_dir("A");
        assert_eq!(paths(&ws), ["A", "a.md", "z.md"]);
        ws.cycle_sort();
        assert_eq!(paths(&ws), ["A", "z.md", "a.md"]);
    }

    /// Smaže poznámku jako `trash_entry`, ale ze souborového systému, ne do koše uživatele.
    fn remove(ws: &mut Workspace, path: &str, editor: &mut EditorState) {
        ws.trash_with(path, editor, |vault, relative| {
            fs::remove_file(vault.resolve(relative)?).unwrap();
            Ok(())
        })
        .unwrap();
    }

    fn active(ws: &Workspace) -> Option<&str> {
        ws.note().map(OpenNote::relative)
    }

    #[test]
    fn tabs_keep_their_own_notes_and_save_on_switch() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "!");
        ws.open_note_in_new_tab("b.md", &mut editor).unwrap();

        assert_eq!(on_disk(&ws, "a.md"), "!A");
        assert_eq!(editor.editor().text(), "B");
        assert_eq!(ws.tabs().len(), 2);

        ws.activate_tab(0, &mut editor).unwrap();
        assert_eq!(active(&ws), Some("a.md"));
        assert_eq!(editor.editor().text(), "!A");
    }

    #[test]
    fn opening_open_note_switches_to_its_tab() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.open_note_in_new_tab("b.md", &mut editor).unwrap();
        ws.open_note("a.md", &mut editor).unwrap();
        assert_eq!(ws.tabs().len(), 2);
        assert_eq!(active(&ws), Some("a.md"));
    }

    #[test]
    fn history_goes_back_and_forward_in_active_tab() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.open_note("b.md", &mut editor).unwrap();
        assert_eq!(ws.tabs().len(), 1);

        ws.go_back(&mut editor).unwrap();
        assert_eq!(active(&ws), Some("a.md"));
        assert_eq!(ws.tabs().active_path(), Some("a.md"));
        ws.go_forward(&mut editor).unwrap();
        assert_eq!(active(&ws), Some("b.md"));
        ws.go_forward(&mut editor).unwrap();
        assert_eq!(active(&ws), Some("b.md"));
    }

    #[test]
    fn closing_active_tab_shows_neighbor_and_last_tab_empties_editor() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.open_note_in_new_tab("b.md", &mut editor).unwrap();
        type_text(&mut editor, "!");

        ws.close_tab(1, &mut editor).unwrap();
        assert_eq!(on_disk(&ws, "b.md"), "!B");
        assert_eq!(active(&ws), Some("a.md"));

        ws.close_tab(0, &mut editor).unwrap();
        assert!(ws.note().is_none());
        assert!(ws.tabs().is_empty());
        assert_eq!(editor.editor().text(), "");
    }

    #[test]
    fn closing_tab_keeps_it_when_note_cannot_be_saved() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A")]);
        ws.open_note("a.md", &mut editor).unwrap();
        fs::write(ws.vault().resolve("a.md").unwrap(), "z disku").unwrap();
        type_text(&mut editor, "!");

        assert!(ws.close_tab(0, &mut editor).is_err());
        assert_eq!(ws.tabs().len(), 1);
        assert_eq!(editor.editor().text(), "!A");
    }

    #[test]
    fn rename_and_trash_update_tabs() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.open_note_in_new_tab("b.md", &mut editor).unwrap();

        ws.rename_entry("a.md", "c", &mut editor).unwrap();
        assert_eq!(ws.tabs().paths().collect::<Vec<_>>(), ["c.md", "b.md"]);

        remove(&mut ws, "b.md", &mut editor);
        assert_eq!(ws.tabs().paths().collect::<Vec<_>>(), ["c.md"]);
        assert_eq!(active(&ws), Some("c.md"));
        assert_eq!(editor.editor().text(), "A");
    }

    #[test]
    fn external_removal_closes_only_inactive_tabs() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.open_note_in_new_tab("b.md", &mut editor).unwrap();

        ws.apply_events(&[event(EventKind::Removed, "a.md")], &mut editor);
        assert_eq!(ws.tabs().paths().collect::<Vec<_>>(), ["b.md"]);

        ws.apply_events(&[event(EventKind::Removed, "b.md")], &mut editor);
        assert_eq!(ws.tabs().paths().collect::<Vec<_>>(), ["b.md"]);
    }

    #[test]
    fn recent_notes_are_remembered_across_workspaces_and_follow_renames() {
        let (dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.open_note("b.md", &mut editor).unwrap();
        ws.open_note("a.md", &mut editor).unwrap();
        assert_eq!(ws.recent(), ["a.md", "b.md"]);

        ws.rename_entry("b.md", "c", &mut editor).unwrap();
        assert_eq!(ws.recent(), ["a.md", "c.md"]);
        remove(&mut ws, "a.md", &mut editor);
        assert_eq!(ws.recent(), ["c.md"]);

        let reopened = Workspace::open(dir.path()).unwrap();
        assert_eq!(reopened.recent(), ["c.md"]);
    }

    #[test]
    fn bookmarks_are_saved_in_the_vault_and_only_when_used() {
        let (dir, mut ws, mut editor) = setup(&[("a.md", "A")]);
        ws.open_note("a.md", &mut editor).unwrap();
        assert!(!dir.path().join(".samar/bookmarks.toml").exists());

        assert!(ws.toggle_bookmark("a.md").unwrap());
        assert_eq!(ws.bookmarks(), ["a.md"]);
        ws.rename_entry("a.md", "b", &mut editor).unwrap();
        assert_eq!(Workspace::open(dir.path()).unwrap().bookmarks(), ["b.md"]);
        assert!(!ws.toggle_bookmark("b.md").unwrap());
        assert!(ws.bookmarks().is_empty());
    }

    #[test]
    fn home_tab_shows_no_note_and_keeps_history() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A")]);
        ws.open_note("a.md", &mut editor).unwrap();
        type_text(&mut editor, "!");

        ws.open_home(&mut editor).unwrap();
        assert!(ws.note().is_none());
        assert_eq!(on_disk(&ws, "a.md"), "!A");
        assert_eq!(ws.tabs().len(), 2);
        // Opakované otevření domova jen přepne na existující tab.
        ws.open_home(&mut editor).unwrap();
        assert_eq!(ws.tabs().len(), 2);

        // Z domova se klikem na poznámku jde zpět na domov.
        ws.open_note("a.md", &mut editor).unwrap();
        assert_eq!(ws.tabs().len(), 2);
        ws.activate_tab(1, &mut editor).unwrap();
        ws.close_tab(1, &mut editor).unwrap();
        assert_eq!(active(&ws), Some("a.md"));
    }

    #[test]
    fn homepage_note_comes_from_config() {
        let (_dir, ws, _editor) = setup(&[
            ("Domov.md", "D"),
            (".samar/config.toml", "homepage = \"Domov\""),
        ]);
        assert_eq!(ws.homepage_note().as_deref(), Some("Domov.md"));
    }

    fn fresh() -> EditorState {
        EditorState::new("", Font::MONOSPACE, 14.0)
    }

    fn split(ws: &mut Workspace, editor: &mut EditorState) {
        ws.split(SplitDirection::Right, fresh(), editor).unwrap();
    }

    /// Cesty poznámek v tabech neaktivního panelu.
    fn parked_paths(ws: &Workspace) -> Vec<String> {
        ws.parked()
            .unwrap()
            .tabs()
            .paths()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn split_keeps_the_note_in_the_first_panel_and_activates_a_new_home() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);

        assert!(ws.active_second());
        assert!(ws.note().is_none());
        assert_eq!(ws.tabs().paths().collect::<Vec<_>>(), [""]);
        assert_eq!(parked_paths(&ws), ["a.md"]);
        assert_eq!(ws.parked().unwrap().editor().editor().text(), "A");

        ws.open_note("b.md", &mut editor).unwrap();
        assert_eq!(editor.editor().text(), "B");
        assert_eq!(ws.parked().unwrap().editor().editor().text(), "A");
    }

    #[test]
    fn focusing_the_other_panel_saves_and_swaps_notes() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();
        type_text(&mut editor, "!");

        ws.focus_other_group(&mut editor).unwrap();
        assert_eq!(on_disk(&ws, "b.md"), "!B");
        assert!(!ws.active_second());
        assert_eq!(active(&ws), Some("a.md"));
        assert_eq!(editor.editor().text(), "A");
        assert_eq!(ws.parked().unwrap().editor().editor().text(), "!B");
    }

    #[test]
    fn opening_a_note_shown_in_the_other_panel_focuses_that_panel() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();

        ws.open_note("a.md", &mut editor).unwrap();
        assert_eq!(active(&ws), Some("a.md"));
        assert!(!ws.active_second());
        ws.open_note_in_new_tab("b.md", &mut editor).unwrap();
        assert_eq!(active(&ws), Some("b.md"));
        assert!(ws.active_second());
    }

    #[test]
    fn the_same_note_is_never_loaded_in_both_panels() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B"), ("c.md", "C")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();
        // První panel odejde z a.md na c.md, druhý si a.md otevře.
        ws.focus_other_group(&mut editor).unwrap();
        ws.open_note("c.md", &mut editor).unwrap();
        ws.focus_other_group(&mut editor).unwrap();
        ws.open_note("a.md", &mut editor).unwrap();
        assert_eq!(editor.editor().text(), "A");

        // Krok zpět v prvním panelu by načetl a.md podruhé, to se odmítne.
        ws.focus_other_group(&mut editor).unwrap();
        assert!(ws.go_back(&mut editor).is_err());
        assert_eq!(active(&ws), Some("c.md"));
        assert_eq!(editor.editor().text(), "C");
    }

    #[test]
    fn rename_and_external_changes_reach_the_parked_panel() {
        let (dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();

        ws.rename_entry("a.md", "c", &mut editor).unwrap();
        assert_eq!(parked_paths(&ws), ["c.md"]);

        fs::write(dir.path().join("c.md"), "z disku").unwrap();
        ws.apply_events(&[event(EventKind::Modified, "c.md")], &mut editor);
        assert_eq!(ws.parked().unwrap().editor().editor().text(), "z disku");
        assert_eq!(editor.editor().text(), "B");
    }

    #[test]
    fn trashing_the_parked_note_closes_that_panel() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();

        remove(&mut ws, "a.md", &mut editor);
        assert!(ws.parked().is_none());
        assert_eq!(active(&ws), Some("b.md"));
        assert_eq!(editor.editor().text(), "B");
    }

    #[test]
    fn closing_the_last_tab_of_a_panel_closes_the_panel() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();
        type_text(&mut editor, "!");

        ws.close_tab(0, &mut editor).unwrap();
        assert!(ws.parked().is_none());
        assert_eq!(on_disk(&ws, "b.md"), "!B");
        assert_eq!(active(&ws), Some("a.md"));
        assert_eq!(editor.editor().text(), "A");
    }

    #[test]
    fn close_group_saves_and_keeps_the_other_panel() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A"), ("b.md", "B")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("b.md", &mut editor).unwrap();
        type_text(&mut editor, "!");

        ws.close_group(&mut editor).unwrap();
        assert!(ws.parked().is_none());
        assert_eq!(on_disk(&ws, "b.md"), "!B");
        assert_eq!(active(&ws), Some("a.md"));
        assert!(!ws.active_second());
    }

    #[test]
    fn resplitting_only_changes_direction() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A")]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.split(SplitDirection::Down, fresh(), &mut editor)
            .unwrap();
        assert_eq!(ws.split_direction(), Some(SplitDirection::Down));
        assert_eq!(parked_paths(&ws), ["a.md"]);
    }
    const RULES: &str = "[editor]\nmode = \"source\"\n\
        [[editor.rule]]\nfolder = \"Archiv\"\nmode = \"reading\"\n\
        [[editor.rule]]\npattern = \"*.log.md\"\nmode = \"live-preview\"\n";

    #[test]
    fn a_note_opens_in_the_mode_from_frontmatter_then_rule_then_default() {
        let (_dir, mut ws, mut editor) = setup(&[
            (".samar/config.toml", RULES),
            ("obycejna.md", "text"),
            ("Archiv/stara.md", "text"),
            (
                "Archiv/psana.md",
                "---\nsamar-mode: live-preview\n---\ntext",
            ),
            ("den.log.md", "text"),
            ("cteni.md", "---\nsamar-mode: Reading\n---\ntext"),
            ("rozbite.md", "---\nsamar-mode: nesmysl\n---\ntext"),
        ]);
        let mut mode_of = |note: &str| {
            ws.open_note(note, &mut editor).unwrap();
            editor.mode()
        };
        assert_eq!(mode_of("obycejna.md"), EditorMode::Source);
        assert_eq!(mode_of("Archiv/stara.md"), EditorMode::Reading);
        assert_eq!(mode_of("Archiv/psana.md"), EditorMode::LivePreview);
        assert_eq!(mode_of("den.log.md"), EditorMode::LivePreview);
        assert_eq!(mode_of("cteni.md"), EditorMode::Reading);
        assert_eq!(mode_of("rozbite.md"), EditorMode::Source);
    }

    #[test]
    fn a_manual_switch_applies_to_one_note_and_survives_switching_tabs() {
        let (_dir, mut ws, mut editor) = setup(&[
            (".samar/config.toml", RULES),
            ("a.md", "A"),
            ("Archiv/b.md", "B"),
        ]);
        ws.open_note("a.md", &mut editor).unwrap();
        ws.set_note_mode(EditorMode::LivePreview, &mut editor);
        assert_eq!(editor.mode(), EditorMode::LivePreview);
        ws.open_note_in_new_tab("Archiv/b.md", &mut editor).unwrap();
        assert_eq!(editor.mode(), EditorMode::Reading);
        ws.set_note_mode(EditorMode::Source, &mut editor);
        ws.activate_tab(0, &mut editor).unwrap();
        assert_eq!(editor.mode(), EditorMode::LivePreview);
        ws.activate_tab(1, &mut editor).unwrap();
        assert_eq!(editor.mode(), EditorMode::Source);
    }

    #[test]
    fn reading_returns_to_the_last_editing_mode_of_the_note() {
        let (_dir, mut ws, mut editor) = setup(&[("a.md", "A")]);
        ws.open_note("a.md", &mut editor).unwrap();
        assert_eq!(ws.edit_mode_of_note(), EditorMode::LivePreview);
        ws.set_note_mode(EditorMode::Source, &mut editor);
        ws.set_note_mode(EditorMode::Reading, &mut editor);
        assert_eq!(ws.edit_mode_of_note(), EditorMode::Source);
        assert!(!editor.is_editable());
    }

    #[test]
    fn the_second_panel_keeps_its_own_note_mode() {
        let (_dir, mut ws, mut editor) = setup(&[
            (".samar/config.toml", RULES),
            ("a.md", "A"),
            ("Archiv/b.md", "B"),
        ]);
        ws.open_note("a.md", &mut editor).unwrap();
        split(&mut ws, &mut editor);
        ws.open_note("Archiv/b.md", &mut editor).unwrap();
        assert_eq!(editor.mode(), EditorMode::Reading);
        assert_eq!(ws.parked().unwrap().editor().mode(), EditorMode::Source);
    }

    fn copy_dir(from: &Path, to: &Path) {
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                fs::create_dir_all(&target).unwrap();
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    #[test]
    fn the_fixture_vault_opens_notes_in_the_modes_of_its_example_config() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let dir = tempfile::tempdir().unwrap();
        copy_dir(&fixtures.join("vault"), dir.path());
        fs::create_dir_all(dir.path().join(".samar")).unwrap();
        fs::copy(
            fixtures.join("current-view-config.toml"),
            dir.path().join(".samar/config.toml"),
        )
        .unwrap();
        let mut ws = Workspace::open(dir.path()).unwrap();
        let mut editor = EditorState::new("", Font::MONOSPACE, 14.0);
        let mut mode_of = |note: &str| {
            ws.open_note(note, &mut editor).unwrap();
            editor.mode()
        };
        assert_eq!(mode_of("Režim čtení.md"), EditorMode::Reading);
        assert_eq!(mode_of("Archiv/Stará poznámka.md"), EditorMode::Reading);
        assert_eq!(mode_of("Deník.log.md"), EditorMode::Source);
        assert_eq!(mode_of("Základy.md"), EditorMode::LivePreview);

        // Ukázkové šablony: pravidlo pro Projekty a obě šablony jdou vyplnit bez chyb.
        assert_eq!(
            ws.template_for("Projekty/Nový.md").0.as_deref(),
            Some("projekt")
        );
        assert_eq!(
            ws.template_names(),
            ["denní", "kniha", "projekt", "schůzka"]
        );
        assert!(ws.linter().on_save);
        assert_eq!(
            ws.periodic(samar_core::Period::Day).template.as_deref(),
            Some("denní")
        );
        for name in ws.template_names() {
            let text = ws.read_template(&name).unwrap();
            let context = samar_template::Context {
                path: "Projekty/Nový.md".into(),
                now: crate::clock::now(),
            };
            let out = samar_template::render(&text, &context, &BTreeMap::new());
            assert!(out.errors.is_empty(), "{name}: {:?}", out.errors);
            assert!(!out.text.contains("{{"), "{name}: {}", out.text);
            // Šablona importu nemá kurzor, ostatní ano.
            assert_eq!(out.cursor.is_some(), name != "kniha", "{name}");
        }
    }
}
