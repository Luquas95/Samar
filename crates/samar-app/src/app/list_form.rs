//! Seznamové volby Nastavení jako formuláře (issue #352): pravidla editoru a šablon, stavy úkolů,
//! tlačítka lišty poznámky a oprávnění rozšíření.
//!
//! - **Popis polí** každého seznamu je v [`fields`]; odpovídá parserům ve `VaultConfig`. Klíč,
//!   který formulář nezná, v položce zůstane.
//! - **Rozbalená položka** ([`ItemForm`]) se ukládá sama, při opuštění pole nebo hned po výběru,
//!   jakmile je celá platná. Neplatná zůstane rozepsaná a zavření Nastavení se na ni zeptá.
//! - **Zápis** jde přes `samar_core::settings::list` do souboru zvoleného rozsahu. Seznam, který
//!   vault dědí ze společného nastavení, se při první změně zkopíruje do vaultu.
//! - Pod formulářem je seznam i jako text TOML (`Samar::settings_blocks`). Měnit jde vždy jen
//!   jedno: rozepsaný text zamkne formulář a rozepsaná položka text.
//!
//! Vykreslení je v `list_view`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use iced::widget::text_editor;
use samar_core::settings::Value;
use samar_core::settings::list::{self, Entry, Place};
use samar_script::FileProblem;

use super::focus_ring::stop_id;
use super::settings::{BLOCKS, Scope, ScrollTarget, SettingsMessage, SettingsWindow, field_id};
use super::{Message, Prompt, Samar, keys};

/// Pole, které v souboru není: co udělá tlačítko lišty (podle toho, který klíč položka má).
pub(super) const WHAT: &str = "what";
/// Pole s názvem položky v tabulce tabulek (`[extensions.název]`).
pub(super) const TITLE: &str = "title";
pub(super) const HASH: &str = "sha256";
/// Seznam rozšíření.
const EXTENSIONS_BLOCK: &str = "extensions";
/// Oprávnění rozšíření; platí jen ze společného nastavení a jen se shodným otiskem.
const PERMISSIONS: [&str; 3] = ["read", "write", "network"];

/// Názvy oprávnění v pořadí [`PERMISSIONS`], stejné ve formuláři i v dotazu na schválení.
const RIGHT_NAMES: [&str; 3] = ["Čtení poznámek", "Změna poznámek", "Přístup k síti"];

/// Čím se pole vyplňuje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldKind {
    /// Řádek textu bez krajních mezer.
    Text,
    /// Právě jeden znak, i mezera.
    Symbol,
    /// Víc řádků textu přesně tak, jak je napsaný.
    Long,
    /// Jedna z hodnot; druhá položka je výchozí, prázdná = výběr je povinný.
    Choice(&'static [(&'static str, &'static str)], &'static str),
    /// Přepínač s výchozím stavem.
    Switch(bool),
    Folder,
    Note,
    Template,
    Command,
    Extension,
}

/// Pole formuláře položky.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    /// Vysvětlení do bubliny.
    pub(super) hint: &'static str,
    pub(super) kind: FieldKind,
    pub(super) required: bool,
}

const fn field(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    kind: FieldKind,
    required: bool,
) -> Field {
    Field {
        key,
        label,
        hint,
        kind,
        required,
    }
}

const MODES: &[(&str, &str)] = &[
    ("live-preview", "Live Preview"),
    ("source", "Zdroj"),
    ("reading", "Čtení"),
];

const STATUS_KINDS: &[(&str, &str)] = &[
    ("todo", "Nesplněný"),
    ("in-progress", "Rozpracovaný"),
    ("done", "Hotový"),
    ("cancelled", "Zrušený"),
    ("non-task", "Není úkol"),
];

const BUTTON_ACTIONS: &[(&str, &str)] = &[
    ("action", "Příkaz"),
    ("insert", "Vložit text"),
    ("open", "Otevřít"),
];

const FOLDER_HINT: &str = "Platí pro poznámky ve složce i v jejích podsložkách";
const PATTERN_HINT: &str =
    "Cesta poznámky od kořene vaultu, * nahradí část názvu a ** i složky, např. Projekty/**/*.md";

const MODE_RULE: &[Field] = &[
    field("folder", "Složka", FOLDER_HINT, FieldKind::Folder, false),
    field(
        "pattern",
        "Vzor cesty",
        PATTERN_HINT,
        FieldKind::Text,
        false,
    ),
    field(
        "mode",
        "Režim",
        "V jakém režimu se poznámka otevře",
        FieldKind::Choice(MODES, ""),
        true,
    ),
];

const TEMPLATE_RULE: &[Field] = &[
    field("folder", "Složka", FOLDER_HINT, FieldKind::Folder, false),
    field(
        "pattern",
        "Vzor cesty",
        PATTERN_HINT,
        FieldKind::Text,
        false,
    ),
    field(
        "template",
        "Šablona",
        "Šablona, ze které nová poznámka vznikne",
        FieldKind::Template,
        true,
    ),
];

const TASK_STATUS: &[Field] = &[
    field(
        "symbol",
        "Znak",
        "Jeden znak mezi závorkami úkolu, např. / pro - [/]; může to být i mezera",
        FieldKind::Symbol,
        true,
    ),
    field(
        "name",
        "Název",
        "Jak se stav jmenuje; prázdné = samotný znak",
        FieldKind::Text,
        false,
    ),
    field(
        "kind",
        "Druh",
        "Jak se s úkolem počítá v pohledech a dotazech",
        FieldKind::Choice(STATUS_KINDS, "todo"),
        false,
    ),
    field(
        "next",
        "Po odškrtnutí změnit na",
        "Na jaký znak se stav změní po kliknutí na zaškrtávátko; prázdné = x, u hotových a zrušených mezera",
        FieldKind::Symbol,
        false,
    ),
];

const TOOLBAR_ITEM: &[Field] = &[
    field(
        "label",
        "Název tlačítka",
        "Text na tlačítku",
        FieldKind::Text,
        true,
    ),
    field(
        WHAT,
        "Po kliknutí",
        "Co tlačítko udělá",
        FieldKind::Choice(BUTTON_ACTIONS, ""),
        true,
    ),
    field(
        "action",
        "Příkaz",
        "Příkaz aplikace, stejný jako v paletě a ve zkratkách",
        FieldKind::Command,
        true,
    ),
    field(
        "insert",
        "Vložený text",
        "Text se vloží na místo kurzoru přesně tak, jak je tady, i s mezerami a řádky",
        FieldKind::Long,
        true,
    ),
    field(
        "open",
        "Poznámka",
        "Poznámka k otevření; za # jde připsat nadpis, např. Plán#Termíny",
        FieldKind::Note,
        true,
    ),
    field(
        "folder",
        "Jen ve složce",
        "Tlačítko se ukáže jen u poznámek v této složce a jejích podsložkách",
        FieldKind::Folder,
        false,
    ),
];

const EXTENSION: &[Field] = &[
    field(
        TITLE,
        "Rozšíření",
        "Název souboru ve složce .samar/extensions bez přípony .wasm",
        FieldKind::Extension,
        true,
    ),
    field(
        "enabled",
        "Zapnuté",
        "Vypnuté rozšíření se nenačte",
        FieldKind::Switch(true),
        false,
    ),
    field(
        "read",
        RIGHT_NAMES[0],
        "Rozšíření smí číst poznámky vaultu",
        FieldKind::Switch(false),
        false,
    ),
    field(
        "write",
        RIGHT_NAMES[1],
        "Rozšíření smí poznámky vaultu měnit a zakládat",
        FieldKind::Switch(false),
        false,
    ),
    field(
        "network",
        RIGHT_NAMES[2],
        "Rozšíření smí stahovat z internetu",
        FieldKind::Switch(false),
        false,
    ),
    field(
        HASH,
        "Otisk souboru",
        "SHA-256 schváleného souboru; po změně souboru oprávnění přestanou platit",
        FieldKind::Text,
        false,
    ),
];

/// Pole položky seznamu `block`.
pub(super) fn fields(block: &str) -> &'static [Field] {
    match block {
        "editor.rule" => MODE_RULE,
        "templates.rule" => TEMPLATE_RULE,
        "tasks.status" => TASK_STATUS,
        "toolbar.item" => TOOLBAR_ITEM,
        "extensions" => EXTENSION,
        _ => &[],
    }
}

/// Je seznam tabulka tabulek (`[extensions.název]`)? Pořadí v ní nic neznamená a vrstvy se slučují.
pub(super) fn is_named(block: &str) -> bool {
    fields(block).iter().any(|field| field.key == TITLE)
}

/// Názvy polí a jejich hodnot pro hledání v Nastavení.
pub(super) fn search_words(block: &str) -> String {
    let mut words = Vec::new();
    for field in fields(block) {
        words.push(field.label);
        if let FieldKind::Choice(choices, _) = field.kind {
            words.extend(choices.iter().map(|(_, label)| *label));
        }
    }
    words.join(" · ")
}

/// Hodnoty polí jako text; přepínač je `true` nebo `false`, nevyplněné pole je prázdné.
pub(super) type Values = BTreeMap<&'static str, String>;

/// Položka ze souboru převedená do polí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Loaded {
    pub(super) values: Values,
    /// Klíče, které formulář nezná.
    pub(super) unknown: Vec<String>,
    /// Položku formulář ukázat neumí (jiný typ hodnoty, víc akcí tlačítka).
    pub(super) broken: bool,
}

/// Hodnoty nevyplněné položky.
fn blank(block: &str) -> Values {
    let default = |kind: FieldKind| match kind {
        FieldKind::Choice(_, default) => default.to_owned(),
        FieldKind::Switch(on) => on.to_string(),
        _ => String::new(),
    };
    fields(block)
        .iter()
        .map(|field| (field.key, default(field.kind)))
        .collect()
}

/// Předvyplněné hodnoty nové položky.
fn preset(block: &str) -> Values {
    let mut values = blank(block);
    match block {
        "editor.rule" => values.insert("mode", "reading".to_owned()),
        "toolbar.item" => values.insert(WHAT, "action".to_owned()),
        _ => None,
    };
    values
}

/// Rozloží položku do polí.
pub(super) fn load(block: &str, entry: &Entry) -> Loaded {
    let mut loaded = Loaded {
        values: blank(block),
        unknown: Vec::new(),
        broken: false,
    };
    let Some(table) = entry.value.as_table() else {
        loaded.broken = true;
        return loaded;
    };
    for (key, value) in table {
        let known = fields(block)
            .iter()
            .find(|field| field.key == key && ![WHAT, TITLE].contains(&field.key));
        let Some(field) = known else {
            loaded.unknown.push(key.clone());
            continue;
        };
        let text = match field.kind {
            FieldKind::Switch(_) => value.as_bool().map(|on| on.to_string()),
            FieldKind::Choice(..) => value.as_str().map(|text| text.trim().to_lowercase()),
            _ => value.as_str().map(str::to_owned),
        };
        match text {
            Some(text) => {
                loaded.values.insert(field.key, text);
            }
            None => loaded.broken = true,
        }
    }
    if let Place::Name(name) = &entry.place {
        loaded.values.insert(TITLE, name.clone());
    }
    if block == "toolbar.item" {
        let mut present = BUTTON_ACTIONS
            .iter()
            .map(|(action, _)| *action)
            .filter(|action| table.contains_key(*action));
        let what = present.next().unwrap_or("action");
        loaded.broken |= present.next().is_some();
        loaded.values.insert(WHAT, what.to_owned());
    }
    loaded.values = effective(block, &loaded.values);
    loaded
}

fn value<'a>(values: &'a Values, key: &str) -> &'a str {
    values.get(key).map_or("", String::as_str)
}

pub(super) fn is_on(values: &Values, key: &str) -> bool {
    value(values, key) == "true"
}

/// Použije se pole při zvolené akci tlačítka?
fn chosen(key: &str, values: &Values) -> bool {
    let action = BUTTON_ACTIONS.iter().any(|(action, _)| *action == key);
    !action || !values.contains_key(WHAT) || value(values, WHAT) == key
}

/// Ukazuje se pole? Oprávnění rozšíření a otisk jen u společného nastavení (`shared`), ve vaultu
/// neplatí a nahrazuje je řádek s tím, co je v něm zapsané ([`written_rights`]).
pub(super) fn visible(field: &Field, form: &ItemForm, shared: bool) -> bool {
    let grant = PERMISSIONS.contains(&field.key) || field.key == HASH;
    chosen(field.key, &form.values) && (shared || !grant)
}

/// Zapnutá oprávnění jejich názvy, jak stojí uvnitř věty; prázdné = žádné.
pub(super) fn written_rights(values: &Values) -> String {
    let on = RIGHT_NAMES.iter().zip(rights(values)).filter(|(_, on)| *on);
    let hash = (!value(values, HASH).trim().is_empty()).then(|| "otisk souboru".to_owned());
    on.map(|(name, _)| name.to_lowercase())
        .chain(hash)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Hodnoty tak, jak se zapíšou: bez krajních mezer a bez polí nezvolené akce.
fn effective(block: &str, values: &Values) -> Values {
    fields(block)
        .iter()
        .map(|field| {
            let text = value(values, field.key);
            let text = match field.kind {
                _ if !chosen(field.key, values) => "",
                FieldKind::Symbol | FieldKind::Long => text,
                FieldKind::Folder => text.trim().trim_matches('/'),
                _ => text.trim(),
            };
            (field.key, text.to_owned())
        })
        .collect()
}

/// Rozbalená položka.
#[derive(Debug)]
pub(super) struct ItemForm {
    /// Uložená položka; `None` = nová.
    pub(super) entry: Option<Entry>,
    pub(super) values: Values,
    /// Hodnoty při rozbalení nebo posledním uložení.
    initial: Values,
    /// Pole, která uživatel měnil; u ostatních se chyba ukáže, až když chce položku opustit.
    touched: BTreeSet<&'static str>,
    left: bool,
    errors: BTreeMap<&'static str, String>,
    /// Textové pole, do kterého se píše.
    typing: Option<&'static str>,
    /// Víceřádkový text (`insert`).
    pub(super) long: text_editor::Content,
}

impl ItemForm {
    fn new(entry: Option<Entry>, values: Values) -> Self {
        Self {
            entry,
            long: text_editor::Content::with_text(value(&values, "insert")),
            initial: values.clone(),
            values,
            touched: BTreeSet::new(),
            left: false,
            errors: BTreeMap::new(),
            typing: None,
        }
    }

    fn dirty(&self, block: &str) -> bool {
        effective(block, &self.values) != effective(block, &self.initial)
    }

    /// Chyba, kterou má pole ukázat.
    pub(super) fn error(&self, key: &str) -> Option<&str> {
        let error = self.errors.get(key)?;
        (self.left || self.touched.contains(key)).then_some(error.as_str())
    }

    /// Názvy polí, která do uložení chybí a chybu ještě neukazují.
    pub(super) fn missing(&self, block: &str) -> Vec<&'static str> {
        fields(block)
            .iter()
            .filter(|field| self.errors.contains_key(field.key) && self.error(field.key).is_none())
            .map(|field| field.label)
            .collect()
    }

    /// První pole s chybou v pořadí formuláře.
    fn first_error(&self, block: &str) -> Option<&'static str> {
        let mut keys = fields(block).iter().map(|field| field.key);
        keys.find(|key| self.errors.contains_key(key))
    }
}

/// Stav jednoho seznamu v okně.
#[derive(Debug, Default)]
pub(super) struct ListState {
    /// Položky zvolené vrstvy; `None` = vrstva seznam nemá.
    pub(super) own: Option<Vec<Entry>>,
    /// Položky společného nastavení, je-li zvolený vault.
    pub(super) shared: Vec<Entry>,
    pub(super) form: Option<ItemForm>,
    /// Otisky souborů rozšíření ve zvoleném vaultu (jen seznam rozšíření).
    /// `None` = žádný vault, kde by se hledaly.
    hashes: Option<BTreeMap<String, String>>,
    /// Rozšíření, jehož soubor se naposled neschválil, a proč.
    pub(super) refused: Option<(String, String)>,
    /// Je rozbalená úprava jako TOML?
    pub(super) advanced: bool,
}

/// Platí oprávnění rozšíření ze společného nastavení pro soubor, který je ve vaultu?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Approval {
    /// Platí, žádná nejsou, nebo není otevřený vault, kde by se soubor hledal.
    Fine,
    /// Soubor se od schválení změnil.
    Changed,
    /// Otisk chybí, soubor nikdo neschválil.
    Missing,
    /// Soubor ve vaultu není.
    NoFile,
    /// Soubor nejde načíst, rozšíření neběží a schválit ho nejde.
    Broken(FileProblem),
}

impl Approval {
    /// Není co řešit: společná položka pro soubor, který má jiný vault, je v pořádku.
    pub(super) fn settled(self) -> bool {
        matches!(self, Self::Fine | Self::NoFile)
    }
}

/// Soubor rozšíření už není ten, který stránka nebo dotaz ukázaly.
const FILE_CHANGED: &str = "Soubor se mezitím změnil, zkontroluj ho a schval znovu.";
/// Oprávnění už nejsou ta, která dotaz ukázal.
const RIGHTS_CHANGED: &str = "Oprávnění se mezitím změnila, zkontroluj je a schval soubor znovu.";

/// Text odkazu, který otevře dotaz na schválení; `changed` = schválený byl jiný soubor.
pub(super) fn approve_label(changed: bool) -> &'static str {
    if changed {
        "Schválit novou verzi"
    } else {
        "Schválit soubor"
    }
}

/// Text chyby s velkým písmenem, když stojí sám, ne za názvem pole.
fn sentence(error: &str) -> String {
    let mut chars = error.chars();
    let first = chars.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(chars).collect()
}

/// Zapnutá oprávnění v pořadí [`PERMISSIONS`].
type Rights = [bool; 3];

fn rights(values: &Values) -> Rights {
    PERMISSIONS.map(|key| is_on(values, key))
}

fn any(rights: Rights) -> bool {
    rights.contains(&true)
}

/// Co rozšíření s oprávněními dělá.
fn done_by(rights: Rights) -> String {
    let names = ["čte poznámky", "mění poznámky", "smí na síť"];
    let on = names.into_iter().zip(rights).filter(|(_, on)| *on);
    on.map(|(name, _)| name).collect::<Vec<_>>().join(", ")
}

/// Kde ve vaultu soubor rozšíření `name` je.
fn file_line(name: &str) -> String {
    let folder = super::extensions::EXTENSIONS_FOLDER;
    format!("Soubor ve vaultu: {folder}/{name}.wasm")
}

/// Co se má schválit; přesně to, co ukazuje dotaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApproveRequest {
    name: String,
    /// Otisk souboru, který dotaz ukazuje. Žádný jiný se nezapíše.
    hash: String,
    /// Dosavadní otisk ve společném nastavení; prázdný = žádný.
    old: String,
    rights: Rights,
    enabled: bool,
    /// Otisk se doplní do rozbalené položky a uloží s ní.
    fill: bool,
    /// Ukázat otisky celé?
    full: bool,
}

impl ApproveRequest {
    pub(crate) fn title(&self) -> String {
        format!("Schválit soubor rozšíření „{}“?", self.name)
    }

    /// Co schválením začne platit: uvozující řádek a pod ním jednotlivá oprávnění.
    pub(crate) fn grants(&self) -> Vec<String> {
        if !any(self.rights) {
            return vec!["Žádné oprávnění nezačne platit, uloží se jen otisk.".to_owned()];
        }
        let head = if self.enabled {
            "Začne platit:"
        } else {
            "Začne platit, až rozšíření zapneš:"
        };
        let on = RIGHT_NAMES.iter().zip(self.rights).filter(|(_, on)| *on);
        std::iter::once(head.to_owned())
            .chain(on.map(|(name, _)| format!("• {name}")))
            .collect()
    }

    /// Který soubor se schvaluje.
    pub(crate) fn details(&self) -> Vec<String> {
        let old = if self.old.is_empty() {
            "žádný, soubor ještě nikdo neschválil".to_owned()
        } else {
            self.shown_hash(&self.old)
        };
        vec![
            file_line(&self.name),
            format!("Dosavadní otisk: {old}"),
            format!("Nový otisk: {}", self.shown_hash(&self.hash)),
        ]
    }

    pub(crate) fn warning(&self) -> &'static str {
        "Schvaluj jen soubor, kterému věříš. Otisk se zapíše do společného nastavení a platí ve všech vaultech."
    }

    pub(super) fn full(&self) -> bool {
        self.full
    }

    /// Otisk zkráceně, nebo celý po osmi znacích, aby se zalomil.
    fn shown_hash(&self, hash: &str) -> String {
        let chars: Vec<char> = hash.chars().collect();
        if self.full {
            let groups = chars.chunks(8).map(|part| part.iter().collect::<String>());
            return groups.collect::<Vec<_>>().join(" ");
        }
        if chars.len() <= 24 {
            return hash.to_owned();
        }
        let start: String = chars[..12].iter().collect();
        let end: String = chars[chars.len() - 8..].iter().collect();
        format!("{start}…{end}")
    }
}

impl ListState {
    /// Platí ve vaultu společný seznam celý, protože vlastní nemá?
    pub(super) fn inherited(&self, block: &str) -> bool {
        !is_named(block) && self.own.is_none() && !self.shared.is_empty()
    }

    /// Položky, které stránka ukazuje.
    pub(super) fn shown(&self, block: &str) -> &[Entry] {
        match &self.own {
            Some(own) => own,
            None if is_named(block) => &[],
            None => &self.shared,
        }
    }

    /// Společné položky tabulky tabulek, které vault nepřepsal; platí vedle jeho vlastních.
    pub(super) fn beside(&self, block: &str) -> Vec<&Entry> {
        if !is_named(block) {
            return Vec::new();
        }
        let own = self.shown(block);
        self.shared
            .iter()
            .filter(|entry| !own.iter().any(|own| own.place == entry.place))
            .collect()
    }

    /// Pořadí rozbalené položky; `None` = žádná, nebo nová.
    pub(super) fn open_index(&self, block: &str) -> Option<usize> {
        let place = &self.form.as_ref()?.entry.as_ref()?.place;
        self.shown(block)
            .iter()
            .position(|entry| entry.place == *place)
    }

    /// Posune místo rozbalené položky po změně pořadí.
    fn renumber(&mut self, new: impl Fn(usize) -> usize) {
        if let Some(Entry {
            place: Place::Index(index),
            ..
        }) = self.form.as_mut().and_then(|form| form.entry.as_mut())
        {
            *index = new(*index);
        }
    }
}

/// Úprava seznamu ve formuláři.
#[derive(Debug, Clone)]
pub(crate) enum ListMessage {
    /// Rozbalí nebo sbalí položku podle pořadí.
    Toggle(usize),
    /// Nová položka.
    Add,
    /// Nová položka vaultu, která přepíše společnou téhož názvu.
    Override(String),
    /// Psaní do textového pole.
    Type(&'static str, String),
    /// Úprava víceřádkového textu.
    Long(text_editor::Action),
    /// Výběr nebo přepínač; uloží se hned.
    Pick(&'static str, String),
    /// Enter v poli, nebo pole ztratilo klávesnici.
    Commit,
    /// Sbalí rozbalenou položku.
    Done,
    /// Zahodí rozepsané změny položky (novou celou).
    Discard,
    Remove(usize),
    /// Odebere z rozbalené položky vaultu oprávnění a otisk, které v něm neplatí.
    DropRights,
    /// Posune položku o místo nahoru (`true`), nebo dolů.
    Move(usize, bool),
    /// Zeptá se na odebrání celého seznamu ze zvolené vrstvy.
    Reset,
    /// Rozbalí nebo sbalí úpravu jako TOML.
    Advanced,
    /// Zeptá se na doplnění otisku souboru rozšíření z otevřeného vaultu.
    FillHash,
    /// Zeptá se na schválení souboru rozšíření z otevřeného vaultu. `hash` je otisk, který
    /// stránka znala, když odkaz ukázala; jiný soubor se neschválí.
    Approve {
        name: String,
        hash: String,
    },
    /// Ukáže v dotazu na schválení otisky celé, nebo zkráceně.
    FullHash,
    /// Přepne „Platí pro“ na Všechny vaulty a rozbalí tam rozšíření toho názvu, nebo ho založí.
    ShowShared(String),
}

/// Naposled odebraná položka pro „Zpět“ v hlášce.
#[derive(Debug, Clone)]
pub(crate) struct RemovedItem {
    file: PathBuf,
    block: &'static str,
    /// Patří jinému vaultu, než je otevřený.
    other: bool,
    taken: Taken,
}

/// Co se odebralo.
#[derive(Debug, Clone)]
enum Taken {
    Item(list::Removed),
    /// Jen klíče položky, která v seznamu zůstala, a jejich hodnoty.
    Keys(Place, Vec<(&'static str, Option<Value>)>),
}

/// Id řádku položky.
pub(super) fn row_id(block: &str, index: usize) -> iced::widget::Id {
    stop_id("item", format!("{block}-{index}"))
}

/// Id pole rozbalené položky.
pub(super) fn item_field_id(block: &str, key: &str) -> iced::widget::Id {
    field_id(&format!("{block}.{key}"))
}

/// Id textu TOML.
pub(super) fn text_id(block: &str) -> iced::widget::Id {
    field_id(&format!("{block}.toml"))
}

/// Znak stavu, je-li to právě jeden znak.
fn status_symbol(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(symbol), None) if !matches!(symbol, ']' | '\n') => Some(symbol),
        _ => None,
    }
}

/// Název vestavěného stavu, který vlastní stav se znakem `text` nahradí.
pub(super) fn replaced_status(text: &str) -> Option<String> {
    let symbol = status_symbol(text)?;
    samar_md::TaskStatuses::default()
        .all()
        .iter()
        .find(|status| status.symbol == symbol)
        .map(|status| status.name.clone())
}

/// Jak se jmenuje jiný vlastní stav se znakem `text`.
fn status_taken(text: &str, own: Option<&Place>, others: &[Entry]) -> Option<String> {
    let taken = others
        .iter()
        .filter(|entry| Some(&entry.place) != own)
        .map(|entry| load("tasks.status", entry).values)
        .find(|values| value(values, "symbol") == text)?;
    let name = value(&taken, "name").trim();
    Some(if name.is_empty() {
        format!("„{text}“")
    } else {
        name.to_owned()
    })
}

/// Chyby polí: název pole a co s ním je.
fn validate(
    block: &str,
    form: &ItemForm,
    others: &[Entry],
    shared: bool,
) -> Vec<(&'static str, String)> {
    let values = effective(block, &form.values);
    let own = form.entry.as_ref().map(|entry| &entry.place);
    let check = |field: &Field| -> Option<String> {
        let text = value(&values, field.key);
        if text.is_empty() {
            if field.required {
                return Some("pole je povinné.".to_owned());
            }
            if field.key == "folder"
                && values.contains_key("pattern")
                && value(&values, "pattern").is_empty()
            {
                return Some("vyber složku, nebo vyplň vzor cesty.".to_owned());
            }
            if field.key == HASH && PERMISSIONS.iter().any(|key| is_on(&values, key)) {
                return Some(
                    "oprávnění platí jen pro schválený soubor, doplň jeho otisk.".to_owned(),
                );
            }
            return None;
        }
        match field.kind {
            FieldKind::Symbol if status_symbol(text).is_none() => {
                Some("musí to být právě jeden znak, a ne ].".to_owned())
            }
            FieldKind::Symbol if field.key == "symbol" => {
                let shown = if text == " " { "mezera" } else { text };
                status_taken(text, own, others)
                    .map(|name| format!("Znak {shown} už má stav {name}."))
            }
            FieldKind::Symbol => None,
            FieldKind::Choice(choices, _) => (!choices.iter().any(|(choice, _)| *choice == text))
                .then(|| format!("neznámá hodnota „{text}“, vyber jednu z nabídky.")),
            FieldKind::Command => keys::message(text)
                .is_none()
                .then(|| format!("příkaz „{text}“ neexistuje, vyber ho z nabídky.")),
            FieldKind::Extension => {
                let place = Place::Name(text.to_owned());
                if text.contains(['/', '\\']) {
                    Some("stačí název souboru bez složky.".to_owned())
                } else if own != Some(&place) && others.iter().any(|entry| entry.place == place) {
                    Some(format!("„{text}“ už v seznamu je."))
                } else {
                    None
                }
            }
            _ if field.key == HASH => {
                let valid = text.len() == 64 && text.chars().all(|c| c.is_ascii_hexdigit());
                (!valid).then(|| "SHA-256 má 64 znaků 0–9 a a–f.".to_owned())
            }
            _ => None,
        }
    };
    fields(block)
        .iter()
        .filter(|field| visible(field, form, shared))
        .filter_map(|field| {
            let error = check(field)?;
            // „Znak ? už má stav Otázka.“ pole jmenuje samo.
            Some(if error.starts_with(field.label) {
                (field.key, error)
            } else {
                (field.key, format!("{}: {error}", field.label))
            })
        })
        .collect()
}

/// Vrátí položce `place` odebrané klíče; co se v ní mezitím změnilo jinak, zůstane.
fn restore_keys(
    file: &Path,
    block: &str,
    place: &Place,
    values: &[(&'static str, Option<Value>)],
) -> Result<(), String> {
    let table = samar_core::settings::read_table(file)?;
    let entry = list::entries(&table, block)?
        .unwrap_or_default()
        .into_iter()
        .find(|entry| entry.place == *place)
        .ok_or("Položka už v seznamu není, oprávnění se nevrátila.")?;
    list::update(file, block, &entry, None, values)
}

/// Co se v položce zapíše; `None` = klíč odebrat. Nezměněné pole v zápisu není.
fn changes(block: &str, form: &ItemForm) -> Vec<(&'static str, Option<Value>)> {
    let values = effective(block, &form.values);
    let before = if form.entry.is_some() {
        effective(block, &form.initial)
    } else {
        blank(block)
    };
    fields(block)
        .iter()
        .filter(|field| ![WHAT, TITLE].contains(&field.key))
        .filter(|field| value(&values, field.key) != value(&before, field.key))
        .map(|field| {
            let text = value(&values, field.key);
            let new = match field.kind {
                FieldKind::Switch(_) => Some(Value::Bool(text == "true")),
                _ if text.is_empty() => None,
                _ => Some(Value::Text(text.to_owned())),
            };
            (field.key, new)
        })
        .collect()
}

impl Samar {
    fn list(&self, block: &str) -> Option<&ListState> {
        self.settings.as_ref()?.lists.get(block)
    }

    fn list_mut(&mut self, block: &str) -> Option<&mut ListState> {
        self.settings.as_mut()?.lists.get_mut(block)
    }

    /// Rozsah, do kterého se seznam zapisuje: zvolený, u volby platné jen globálně společný.
    pub(super) fn list_scope(&self, window: &SettingsWindow, block: &str) -> Scope {
        if super::modules::global_only(block) {
            Scope::Global
        } else {
            window.scope.clone()
        }
    }

    /// Má seznam rozepsanou položku, která se neuložila?
    pub(super) fn item_changed(&self, block: &str) -> bool {
        self.list(block)
            .and_then(|list| list.form.as_ref())
            .is_some_and(|form| form.dirty(block))
    }

    /// Vault, jehož soubory rozšíření stránka ukazuje: zvolený, jinak otevřený.
    fn extension_vault(&self) -> Option<&samar_core::Vault> {
        let window = self.settings.as_ref()?;
        match &window.scope {
            Scope::Other(_) => window.other.as_ref().map(|other| &other.vault),
            Scope::Vault | Scope::Global => {
                let workspace = self.workspace.as_ref();
                workspace.map(crate::workspace::Workspace::vault)
            }
        }
    }

    fn read_hashes(&mut self) -> Option<BTreeMap<String, String>> {
        let vault = self.extension_vault()?.clone();
        Some(self.check_extension_files(&vault))
    }

    /// Proč soubor rozšíření `name`, jak ho stránka zná, nejde načíst.
    fn file_problem(&self, name: &str) -> Option<FileProblem> {
        let hashes = self.list(EXTENSIONS_BLOCK)?.hashes.as_ref()?;
        self.extensions.problem(hashes.get(name)?)
    }

    /// Chyby souborů, které nejdou načíst a v seznamu žádnou položku nemají.
    pub(super) fn unlisted_problems(&self, block: &str) -> Vec<String> {
        let Some(list) = self.list(block).filter(|_| block == EXTENSIONS_BLOCK) else {
            return Vec::new();
        };
        let listed: Vec<&Entry> = list.shown(block).iter().chain(list.beside(block)).collect();
        let files = list.hashes.iter().flatten().map(|(name, _)| name);
        files
            .filter(|name| {
                !listed
                    .iter()
                    .any(|entry| matches!(&entry.place, Place::Name(own) if own == *name))
            })
            .filter_map(|name| Some(self.file_problem(name)?.message(name)))
            .collect()
    }

    /// Kolik souborů rozšíření nejde načíst; `None` = žádný.
    pub(super) fn broken_extensions(&self) -> Option<String> {
        let list = self.list(EXTENSIONS_BLOCK)?;
        let names = list.hashes.iter().flatten().map(|(name, _)| name);
        let count = names
            .filter(|name| self.file_problem(name).is_some())
            .count();
        (count > 0).then(|| {
            samar_core::plural(
                count,
                "soubor rozšíření nejde spustit",
                "soubory rozšíření nejdou spustit",
                "souborů rozšíření nejde spustit",
            )
        })
    }

    /// Přepočítá otisky souborů rozšíření v otevřeném Nastavení. `true` = některý se změnil.
    pub(super) fn refresh_hashes(&mut self) -> bool {
        if self.list(EXTENSIONS_BLOCK).is_none() {
            return false;
        }
        let hashes = self.read_hashes();
        self.list_mut(EXTENSIONS_BLOCK).is_some_and(|list| {
            let changed = list.hashes != hashes;
            list.hashes = hashes;
            changed
        })
    }

    /// Soubory rozšíření, jejichž stav otevřené Nastavení ukazuje; hlídají se s `config.toml`.
    pub(super) fn shown_extension_files(&self) -> Vec<PathBuf> {
        let list = self.list(EXTENSIONS_BLOCK);
        let (Some(list), Some(vault)) = (list, self.extension_vault()) else {
            return Vec::new();
        };
        let entries = list.own.iter().flatten().chain(&list.shared);
        let named = entries.filter_map(|entry| match &entry.place {
            // Název je z nastavení, cestou ven ze složky být nesmí.
            Place::Name(name) if !name.contains(['/', '\\']) => Some(name.as_str()),
            _ => None,
        });
        let found = list.hashes.iter().flatten().map(|(name, _)| name.as_str());
        let names: BTreeSet<&str> = named.chain(found).collect();
        super::extensions::expected_files(vault, names.into_iter())
    }

    /// Kolik rozšíření čeká na schválení souboru; `None` = žádné.
    pub(super) fn waiting_extensions(&self) -> Option<String> {
        let block = EXTENSIONS_BLOCK;
        let list = self.list(block)?;
        let count = list
            .shown(block)
            .iter()
            .chain(list.beside(block))
            .filter(|entry| {
                let approval = self.approval(block, entry);
                matches!(approval, Approval::Changed | Approval::Missing)
            })
            .count();
        (count > 0).then(|| {
            samar_core::plural(
                count,
                "rozšíření čeká na schválení",
                "rozšíření čekají na schválení",
                "rozšíření čeká na schválení",
            )
        })
    }

    /// Je rozšíření rozbalené položky vypnuté ve společném nastavení, takže ho vault nezapne?
    pub(super) fn off_for_all(&self, block: &str, form: &ItemForm) -> bool {
        block == EXTENSIONS_BLOCK
            && self.shared_scope(block).is_err()
            && self.off_in_shared(value(&form.values, TITLE).trim())
    }

    fn off_in_shared(&self, name: &str) -> bool {
        self.global_extension(name)
            .is_some_and(|global| !is_on(&load(EXTENSIONS_BLOCK, global).values, "enabled"))
    }

    /// Otisk souboru rozšíření z rozbalené položky, jak ho stránka zná.
    fn form_hash(&self, block: &str, form: &ItemForm) -> Option<&String> {
        let hashes = self.list(block)?.hashes.as_ref()?;
        hashes.get(value(&form.values, TITLE).trim())
    }

    /// Kde je soubor rozbalené položky; `None` = ve vaultu není.
    pub(super) fn form_file(&self, block: &str, form: &ItemForm) -> Option<String> {
        self.form_hash(block, form)?;
        Some(file_line(value(&form.values, TITLE).trim()))
    }

    /// Proč soubor rozbalené položky nejde načíst.
    pub(super) fn form_problem(&self, block: &str, form: &ItemForm) -> Option<String> {
        if block != EXTENSIONS_BLOCK {
            return None;
        }
        let name = value(&form.values, TITLE).trim();
        Some(self.file_problem(name)?.message(name))
    }

    /// Text odkazu na schválení u pole Otisk, stejný jako v hlavičce položky. `None` = soubor
    /// ve vaultu není nebo nejde načíst, nebo pole jeho otisk už má.
    pub(super) fn fill_label(&self, block: &str, form: &ItemForm) -> Option<&'static str> {
        let file = self.form_hash(block, form)?;
        if self.extensions.problem(file).is_some() {
            return None;
        }
        let is_file = |values: &Values| value(values, HASH).trim().eq_ignore_ascii_case(file);
        if is_file(&form.values) {
            return None;
        }
        let approved = !value(&form.initial, HASH).trim().is_empty();
        Some(approve_label(approved && !is_file(&form.initial)))
    }

    /// Znovu přečte položky seznamu. Rozepsanou položku nechá, uloženou obnoví ze souboru.
    pub(super) fn load_list(&mut self, block: &'static str) {
        let Some(window) = &self.settings else {
            return;
        };
        let scope = self.list_scope(window, block);
        let own = self
            .settings_target(&scope)
            .and_then(|file| samar_core::settings::read_table(&file))
            .and_then(|table| list::entries(&table, block));
        let shared = match scope {
            Scope::Global => None,
            Scope::Vault | Scope::Other(_) => self
                .layers_for(&scope)
                .and_then(|layers| list::entries(&layers.global, block).ok().flatten()),
        };
        let hashes = (block == EXTENSIONS_BLOCK)
            .then(|| self.read_hashes())
            .flatten();
        let Some(window) = &mut self.settings else {
            return;
        };
        let list = window.lists.entry(block).or_default();
        list.hashes = hashes;
        list.shared = shared.unwrap_or_default();
        match own {
            Ok(own) => list.own = own,
            // Chybu souboru hlásí varování k nastavení i text TOML.
            Err(_) => list.own = None,
        }
        if list.form.as_ref().is_none_or(|form| form.dirty(block)) {
            return;
        }
        let entry = list
            .open_index(block)
            .and_then(|index| list.shown(block).get(index).cloned());
        let Some(form) = &mut list.form else {
            return;
        };
        if form.entry.is_none() {
            return;
        }
        let loaded = entry.as_ref().map(|entry| load(block, entry));
        match loaded {
            Some(loaded) if !loaded.broken => {
                if form.long.text() != value(&loaded.values, "insert") {
                    form.long = text_editor::Content::with_text(value(&loaded.values, "insert"));
                }
                form.entry = entry;
                form.initial = loaded.values.clone();
                form.values = loaded.values;
            }
            _ => list.form = None,
        }
    }

    /// Uloží rozepsané položky, které jsou platné.
    pub(super) fn flush_items(&mut self) {
        for block in BLOCKS {
            self.commit_item(block.key);
        }
    }

    /// Uloží rozepsanou položku. `false` = zůstala rozepsaná, protože je neplatná nebo zapsat
    /// nejde.
    pub(super) fn commit_item(&mut self, block: &'static str) -> bool {
        let Some(window) = &self.settings else {
            return true;
        };
        let scope = self.list_scope(window, block);
        let Some(state) = self.list(block) else {
            return true;
        };
        let Some(form) = state.form.as_ref().filter(|form| form.dirty(block)) else {
            if let Some(form) = self.list_mut(block).and_then(|list| list.form.as_mut()) {
                form.errors.clear();
            }
            return true;
        };
        let shown = state.shown(block);
        let errors = validate(block, form, shown, scope == Scope::Global);
        let valid = errors.is_empty();
        let (entry, changes, count) = (form.entry.clone(), changes(block, form), shown.len());
        let title = effective(block, &form.values).remove(TITLE);
        if let Some(form) = self.list_mut(block).and_then(|list| list.form.as_mut()) {
            form.errors = errors.into_iter().collect();
        }
        if !valid {
            return false;
        }
        let result = self.own_list_file(block).and_then(|file| match &entry {
            Some(entry) => list::update(&file, block, entry, title.as_deref(), &changes),
            None => list::add(&file, block, title.as_deref(), &changes),
        });
        if !self.list_result(block, result) {
            return false;
        }
        if let Some(form) = self.list_mut(block).and_then(|list| list.form.as_mut()) {
            // Zbytek doplní přečtení souboru.
            let place = match (title, entry) {
                (Some(title), _) => Place::Name(title),
                (None, Some(entry)) => entry.place,
                (None, None) => Place::Index(count),
            };
            form.entry = Some(Entry {
                place,
                value: toml::Value::Boolean(false),
            });
            form.initial = form.values.clone();
            form.touched.clear();
            form.left = false;
        }
        self.list_written(&scope);
        true
    }

    /// Soubor zvoleného rozsahu, do kterého se seznam zapisuje. Vault, jehož složka `.samar` vede
    /// odkazem do společného nastavení, by v něm změnil oprávnění rozšíření: to se odmítne.
    pub(super) fn list_target(&self, block: &str) -> Result<PathBuf, String> {
        let window = self.settings.as_ref().ok_or("Nastavení je zavřené.")?;
        let scope = self.list_scope(window, block);
        let file = self.settings_target(&scope)?;
        if block == EXTENSIONS_BLOCK && scope != Scope::Global {
            let real =
                |file: &Path| Some(file.parent()?.canonicalize().ok()?.join(file.file_name()?));
            let shared = self.settings_target(&Scope::Global).ok();
            let shared = shared.and_then(|shared| real(&shared));
            if shared.is_some() && real(&file) == shared {
                return Err(
                    "Nastavení vaultu vede odkazem do společného nastavení, oprávnění rozšíření v něm změnit nejde."
                        .to_owned(),
                );
            }
        }
        Ok(file)
    }

    /// Soubor, do kterého se seznam zapisuje. Dědí-li ho vault, nejdřív ho do vaultu zkopíruje.
    fn own_list_file(&self, block: &'static str) -> Result<PathBuf, String> {
        let file = self.list_target(block)?;
        if self.list(block).is_some_and(|list| list.inherited(block)) {
            let shared = self.settings_target(&Scope::Global)?;
            let text = samar_core::settings::read_block(&shared, block)?;
            samar_core::settings::write_block(&file, block, &text)?;
        }
        Ok(file)
    }

    /// Chybu zápisu ukáže u seznamu; `true` = zápis se povedl.
    fn list_result(&mut self, block: &'static str, result: Result<(), String>) -> bool {
        let Some(window) = &mut self.settings else {
            return result.is_ok();
        };
        match result {
            Ok(()) => {
                window.errors.remove(block);
                true
            }
            Err(error) => {
                window.errors.insert(block, error);
                // Vault si mohl společný seznam zkopírovat, nebo soubor změnil někdo jiný.
                self.load_blocks();
                false
            }
        }
    }

    /// Po zápisu seznamu: přenačte nastavení, položky i text TOML.
    fn list_written(&mut self, scope: &Scope) {
        if matches!(scope, Scope::Other(_)) {
            self.refresh_settings_layers();
        } else {
            self.reload_config();
        }
        self.load_blocks();
    }

    /// Sbalí rozbalenou položku. `false` = nejde, je rozepsaná a neplatná; ukáže proč.
    fn close_item(&mut self, block: &'static str) -> bool {
        if self.commit_item(block) {
            if let Some(list) = self.list_mut(block) {
                list.form = None;
            }
            return true;
        }
        self.show_item_errors(block);
        false
    }

    /// Ukáže chyby všech polí rozepsané položky a klávesnici dá prvnímu z nich.
    pub(super) fn show_item_errors(&mut self, block: &'static str) {
        let Some(window) = &mut self.settings else {
            return;
        };
        if let Some(form) = window.lists.get_mut(block).and_then(|l| l.form.as_mut()) {
            form.left = true;
            window.ring.next = form.first_error(block).map(|key| item_field_id(block, key));
        }
    }

    /// Zahodí rozepsanou položku.
    pub(super) fn drop_item(&mut self, block: &'static str) {
        // Chyba zápisu patřila zahozené položce.
        if let Some(window) = &mut self.settings {
            window.errors.remove(block);
        }
        if let Some(list) = self.list_mut(block) {
            list.form = None;
        }
    }

    /// Kam dát klávesnici po skoku na seznam: na rozepsané, jinak na „Přidat“.
    pub(super) fn list_stop(&self, block: &str) -> iced::widget::Id {
        if self.block_changed(block) {
            return text_id(block);
        }
        let error = self
            .list(block)
            .and_then(|list| list.form.as_ref())
            .and_then(|form| form.first_error(block));
        match error {
            Some(key) => item_field_id(block, key),
            None => field_id(block),
        }
    }

    /// Pole položky, do kterého uživatel naposled psal.
    pub(super) fn typed_item_field(&self) -> Option<iced::widget::Id> {
        let window = self.settings.as_ref()?;
        window.lists.iter().find_map(|(block, list)| {
            let form = list.form.as_ref().filter(|form| form.dirty(block))?;
            Some(item_field_id(block, form.typing?))
        })
    }

    /// Po kliku mimo rozepsané textové pole položky ho uloží (viz `settings_pointer_released`).
    pub(super) fn item_pointer_released(&self) -> Vec<iced::Task<Message>> {
        let Some(window) = &self.settings else {
            return Vec::new();
        };
        window
            .lists
            .iter()
            .filter_map(|(block, list)| {
                let (block, form) = (*block, list.form.as_ref()?);
                let key = form.typing.filter(|_| form.dirty(block))?;
                let focused = iced::widget::operation::is_focused(item_field_id(block, key));
                Some(focused.map(move |focused| {
                    if focused {
                        Message::Noop
                    } else {
                        Message::Settings(SettingsMessage::List(block, ListMessage::Commit))
                    }
                }))
            })
            .collect()
    }

    pub(super) fn list_message(&mut self, block: &'static str, message: ListMessage) {
        // Rozepsaný text TOML by se s úpravou položek rozešel.
        if self.block_changed(block) && !matches!(message, ListMessage::Advanced) {
            return;
        }
        if !matches!(message, ListMessage::FullHash)
            && let Some(list) = self.list_mut(block)
        {
            list.refused = None;
        }
        match message {
            ListMessage::Toggle(index) => {
                if block == EXTENSIONS_BLOCK {
                    self.refresh_hashes();
                }
                let open = self.list(block).and_then(|list| list.open_index(block));
                if self.close_item(block) && open != Some(index) {
                    self.open_item(block, index);
                }
            }
            ListMessage::Add => self.start_item(block, preset(block)),
            ListMessage::Override(name) => {
                let mut values = preset(block);
                values.insert(TITLE, name);
                self.start_item(block, values);
            }
            ListMessage::Type(key, text) => {
                let typing = self.type_into(block, key);
                if let Some(form) = typing {
                    form.values.insert(key, text);
                }
            }
            ListMessage::Long(action) => {
                if !action.is_edit() {
                    if let Some(form) = self.list_mut(block).and_then(|l| l.form.as_mut()) {
                        form.long.perform(action);
                    }
                } else if let Some(form) = self.type_into(block, "insert") {
                    form.long.perform(action);
                    form.values.insert("insert", form.long.text());
                }
            }
            ListMessage::Pick("enabled", _)
                if self
                    .list(block)
                    .and_then(|list| list.form.as_ref())
                    .is_some_and(|form| self.off_for_all(block, form)) => {}
            ListMessage::Pick(key, text) => {
                if let Some(window) = &mut self.settings {
                    // Výběr ze seznamu ho zavřel, vlastní zprávu o tom seznam neposílá.
                    window.menu_open = false;
                }
                if let Some(form) = self.list_mut(block).and_then(|l| l.form.as_mut()) {
                    form.typing = None;
                    form.touched.insert(key);
                    form.values.insert(key, text);
                }
                let new = |app: &Self| {
                    let form = app.list(block).and_then(|list| list.form.as_ref());
                    form.is_some_and(|form| form.entry.is_none())
                };
                let started = new(self);
                self.commit_item(block);
                // Z nové položky se stala uložená, na jiném místě seznamu: fokus zůstane na poli.
                if started
                    && !new(self)
                    && let Some(window) = &mut self.settings
                {
                    window.ring.next = Some(item_field_id(block, key));
                }
            }
            ListMessage::Commit => {
                self.commit_item(block);
            }
            ListMessage::Done => {
                let index = self.list(block).and_then(|list| list.open_index(block));
                if self.close_item(block) {
                    self.follow_row(block, index);
                }
            }
            ListMessage::Discard => {
                let index = self.list(block).and_then(|list| list.open_index(block));
                self.drop_item(block);
                self.follow_row(block, index);
            }
            ListMessage::Remove(index) => self.remove_item(block, index),
            ListMessage::DropRights => self.drop_vault_rights(block),
            ListMessage::Move(index, up) => self.move_item(block, index, up),
            ListMessage::Reset => {
                if self.list(block).is_some_and(|list| list.own.is_some()) {
                    self.ask_over_settings(Prompt::ConfirmResetList { key: block });
                }
            }
            ListMessage::Advanced => {
                if let Some(list) = self.list_mut(block) {
                    list.advanced = !list.advanced;
                }
            }
            ListMessage::FillHash => self.fill_hash(block),
            ListMessage::Approve { name, hash } => self.ask_approval(block, name, hash),
            ListMessage::FullHash => {
                if let Some(Prompt::ApproveExtension(request)) = &mut self.prompt {
                    request.full = !request.full;
                }
            }
            ListMessage::ShowShared(name) => self.show_shared(block, name),
        }
    }

    /// Přepne na společné nastavení a rozbalí v něm rozšíření `name`; když tam není, předvyplní
    /// novou položku bez oprávnění.
    fn show_shared(&mut self, block: &'static str, name: String) {
        self.settings_message(SettingsMessage::Scope(Scope::Global));
        // Přepnutí mohl zastavit dotaz na neuložené údaje.
        if self.shared_scope(block).is_err() {
            return;
        }
        let place = Place::Name(name.clone());
        let index = self.list(block).and_then(|list| {
            let mut shown = list.shown(block).iter();
            shown.position(|entry| entry.place == place)
        });
        if let Some(index) = index {
            self.follow_row(block, Some(index));
            self.open_item(block, index);
            if let Some(window) = &mut self.settings {
                window.scroll = Some(ScrollTarget::Item);
            }
        } else {
            let mut values = preset(block);
            values.insert(TITLE, name);
            self.start_item(block, values);
        }
    }

    /// Formulář, do jehož pole `key` se píše; pole, které uživatel právě opustil, se uloží.
    fn type_into(&mut self, block: &'static str, key: &'static str) -> Option<&mut ItemForm> {
        let typing = self.list(block)?.form.as_ref()?.typing;
        if typing.is_some_and(|typing| typing != key) {
            self.commit_item(block);
        }
        let form = self.list_mut(block)?.form.as_mut()?;
        form.typing = Some(key);
        form.touched.insert(key);
        form.errors.remove(key);
        Some(form)
    }

    /// Klávesnice na řádek položky `index`, bez něj na „Přidat“.
    fn follow_row(&mut self, block: &str, index: Option<usize>) {
        let count = self.list(block).map_or(0, |list| list.shown(block).len());
        let id = match index {
            Some(index) if count > 0 => row_id(block, index.min(count - 1)),
            _ => field_id(block),
        };
        if let Some(window) = &mut self.settings {
            window.ring.follow(id);
        }
    }

    fn open_item(&mut self, block: &'static str, index: usize) {
        let Some(list) = self.list_mut(block) else {
            return;
        };
        let Some(entry) = list.shown(block).get(index).cloned() else {
            return;
        };
        let loaded = load(block, &entry);
        if loaded.broken {
            list.advanced = true;
            if let Some(window) = &mut self.settings {
                window.ring.next = Some(text_id(block));
            }
        } else {
            list.form = Some(ItemForm::new(Some(entry), loaded.values));
        }
    }

    /// Rozbalí novou položku a klávesnici dá do jejího prvního pole.
    fn start_item(&mut self, block: &'static str, values: Values) {
        if !self.close_item(block) {
            return;
        }
        let Some(window) = &mut self.settings else {
            return;
        };
        if let Some(list) = window.lists.get_mut(block) {
            list.form = Some(ItemForm::new(None, values));
            let first = fields(block).first();
            window.ring.next = first.map(|field| item_field_id(block, field.key));
            // Formulář je vidět celý a s rámečkem na prvním poli, i když „Přidat“ zmáčkla myš.
            window.ring.quiet = false;
            window.scroll = Some(ScrollTarget::Item);
        }
    }

    fn remove_item(&mut self, block: &'static str, index: usize) {
        let Some(window) = &self.settings else {
            return;
        };
        let scope = self.list_scope(window, block);
        let Some(state) = self.list(block) else {
            return;
        };
        let Some(entry) = state.shown(block).get(index).cloned() else {
            return;
        };
        // Bez vlastního seznamu by ve vaultu začal platit společný.
        let keep_empty = !is_named(block) && !state.shared.is_empty();
        let open = state.open_index(block);
        let name = self.item_summary(block, &entry);
        let file = self.own_list_file(block);
        let removed = file.and_then(|file| {
            list::remove(&file, block, &entry, keep_empty).map(|removed| (file, removed))
        });
        let (file, removed) = match removed {
            Ok(done) => done,
            Err(error) => {
                self.list_result(block, Err(error));
                return;
            }
        };
        self.list_result(block, Ok(()));
        if let Some(list) = self.list_mut(block) {
            if open == Some(index) {
                list.form = None;
            }
            list.renumber(|at| if at > index { at - 1 } else { at });
        }
        self.list_written(&scope);
        self.removed_item = Some(RemovedItem {
            file,
            block,
            other: matches!(scope, Scope::Other(_)),
            taken: Taken::Item(removed),
        });
        self.inform_removed_item(format!("Odebráno: {name}"));
        self.follow_row(block, Some(index));
    }

    /// Odebere z rozbalené položky vaultu zapsaná oprávnění a otisk. Položku, které nic dalšího
    /// nezbude, odebere celou.
    fn drop_vault_rights(&mut self, block: &'static str) {
        if block != EXTENSIONS_BLOCK || self.shared_scope(block).is_ok() {
            return;
        }
        if !self.commit_item(block) {
            self.show_item_errors(block);
            return;
        }
        let Some(window) = &self.settings else {
            return;
        };
        let scope = self.list_scope(window, block);
        let Some((index, entry)) = self.list(block).and_then(|list| {
            let index = list.open_index(block)?;
            Some((index, list.shown(block).get(index)?.clone()))
        }) else {
            return;
        };
        let Some(table) = entry.value.as_table() else {
            return;
        };
        let taken: Vec<(&'static str, Option<Value>)> = PERMISSIONS
            .into_iter()
            .chain([HASH])
            .filter_map(|key| {
                let value = match table.get(key)? {
                    toml::Value::Boolean(on) => Value::Bool(*on),
                    toml::Value::String(text) => Value::Text(text.clone()),
                    _ => return None,
                };
                Some((key, Some(value)))
            })
            .collect();
        if taken.is_empty() {
            return;
        }
        if taken.len() == table.len() {
            self.remove_item(block, index);
            return;
        }
        let changes: Vec<_> = taken.iter().map(|(key, _)| (*key, None)).collect();
        let file = self.own_list_file(block).and_then(|file| {
            list::update(&file, block, &entry, None, &changes)?;
            Ok(file)
        });
        let file = match file {
            Ok(file) => file,
            Err(error) => {
                self.list_result(block, Err(error));
                return;
            }
        };
        self.list_result(block, Ok(()));
        self.list_written(&scope);
        if let Place::Name(name) = &entry.place {
            self.inform_removed_item(format!("Oprávnění rozšíření {name} odebraná z vaultu"));
        }
        self.removed_item = Some(RemovedItem {
            file,
            block,
            other: matches!(scope, Scope::Other(_)),
            taken: Taken::Keys(entry.place, taken),
        });
        self.follow_row(block, Some(index));
    }

    /// Vrátí naposled odebranou položku seznamu („Zpět“ v hlášce).
    pub(super) fn undo_removed_item(&mut self) {
        let Some(item) = self.removed_item.take() else {
            return;
        };
        // Vrácená položka by oprávnění zapsala do společného nastavení, i když stránka ukazuje vault.
        if item.block == EXTENSIONS_BLOCK
            && self.settings.is_some()
            && self.shared_scope(item.block).is_err()
            && self.settings_target(&Scope::Global).as_ref() == Ok(&item.file)
        {
            self.removed_item = Some(item);
            self.inform_removed_item(
                "Vrátit oprávnění rozšíření jde jen s „Platí pro: Všechny vaulty“.".to_owned(),
            );
            return;
        }
        self.info = None;
        let restored = match &item.taken {
            Taken::Item(removed) => list::restore(&item.file, item.block, removed),
            Taken::Keys(place, values) => restore_keys(&item.file, item.block, place, values),
        };
        if let Err(error) = restored {
            self.notice = Some(error);
            return;
        }
        let shown = self.settings.as_ref().is_some_and(|window| {
            self.settings_target(&self.list_scope(window, item.block))
                .is_ok_and(|file| file == item.file)
        });
        let index = match &item.taken {
            Taken::Item(removed) => match removed.place() {
                Place::Index(index) => Some(*index),
                Place::Name(_) => None,
            },
            Taken::Keys(..) => None,
        };
        if let (true, Some(index), Some(list)) = (shown, index, self.list_mut(item.block)) {
            list.renumber(|at| if at >= index { at + 1 } else { at });
        }
        if item.other {
            self.refresh_settings_layers();
        } else {
            self.reload_config();
        }
        self.load_blocks();
        if shown {
            self.follow_row(item.block, index);
        }
        self.inform(match item.taken {
            Taken::Item(_) => "Položka je zpátky.",
            Taken::Keys(..) => "Oprávnění jsou zpátky.",
        });
    }

    fn move_item(&mut self, block: &'static str, index: usize, up: bool) {
        let Some(window) = &self.settings else {
            return;
        };
        let scope = self.list_scope(window, block);
        let Some(state) = self.list(block) else {
            return;
        };
        let count = state.shown(block).len();
        let Some(entry) = state.shown(block).get(index).cloned() else {
            return;
        };
        let target = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1).filter(|next| *next < count)
        };
        let Some(target) = target else {
            return;
        };
        let result = self
            .own_list_file(block)
            .and_then(|file| list::shift(&file, block, &entry, up));
        if !self.list_result(block, result) {
            return;
        }
        if let Some(list) = self.list_mut(block) {
            list.renumber(|at| match at {
                at if at == index => target,
                at if at == target => index,
                at => at,
            });
        }
        self.list_written(&scope);
        let Some(window) = &mut self.settings else {
            return;
        };
        // Klávesnice jde s položkou, i když ji posunulo tlačítko nebo pole uvnitř ní.
        let button = |index: usize| move_id(block, index, up);
        let last = if up { 0 } else { count - 1 };
        let at = window.ring.at.clone();
        if at == Some(button(index)) && target != last {
            window.ring.next = Some(button(target));
        } else if at.is_some() {
            window.ring.next = Some(row_id(block, target));
        } else if let Some(list) = window.lists.get(block)
            && list.open_index(block) == Some(target)
        {
            let typing = list.form.as_ref().and_then(|form| form.typing);
            window.ring.next = typing.map(|key| item_field_id(block, key));
        }
    }

    /// Otázka, vysvětlení a tlačítko dotazu na odebrání celého seznamu.
    pub(crate) fn reset_list_question(
        &self,
        block: &'static str,
    ) -> (String, String, &'static str) {
        let label = BLOCKS
            .iter()
            .find(|own| own.key == block)
            .map_or(block, |own| own.label);
        let count = self
            .list(block)
            .and_then(|list| list.own.as_ref())
            .map_or(0, Vec::len);
        let items = samar_core::plural(count, "položka", "položky", "položek");
        let shared = self.list(block).is_some_and(|list| !list.shared.is_empty());
        if shared {
            (
                format!("Použít u seznamu „{label}“ společné nastavení?"),
                format!(
                    "Z nastavení vaultu se odebere celý seznam ({items}) a bude platit společný. Vrátit to nejde."
                ),
                "Použít společné",
            )
        } else {
            (
                format!("Vrátit výchozí u seznamu „{label}“?"),
                format!(
                    "Z nastavení se odebere celý seznam ({items}), výchozí je prázdný. Vrátit to nejde."
                ),
                "Vrátit výchozí",
            )
        }
    }

    /// Potvrzené odebrání celého seznamu ze zvolené vrstvy.
    pub(super) fn reset_list(&mut self, block: &'static str) {
        let Some(window) = &self.settings else {
            return;
        };
        let scope = self.list_scope(window, block);
        let result = self
            .list_target(block)
            .and_then(|file| samar_core::settings::write_block(&file, block, ""));
        if self.list_result(block, result) {
            self.drop_item(block);
            self.list_written(&scope);
            self.follow_row(block, None);
        }
    }

    /// Položka rozšíření `name` ve společném nastavení. Jen z ní platí oprávnění a otisk.
    fn global_extension(&self, name: &str) -> Option<&Entry> {
        let window = self.settings.as_ref()?;
        let list = window.lists.get(EXTENSIONS_BLOCK)?;
        let entries = match self.list_scope(window, EXTENSIONS_BLOCK) {
            Scope::Global => list.own.as_deref().unwrap_or_default(),
            Scope::Vault | Scope::Other(_) => &list.shared,
        };
        entries
            .iter()
            .find(|entry| matches!(&entry.place, Place::Name(own) if own == name))
    }

    /// Má položka oprávnění zapsaná ve vaultu? Ta nikdy neplatí. Společné položky, které stránka
    /// vaultu ukazuje vedle jeho vlastních, k nim nepatří.
    pub(super) fn asks_in_vault(&self, block: &str, entry: &Entry) -> bool {
        let own = self.list(block).and_then(|list| list.own.as_ref());
        block == EXTENSIONS_BLOCK
            && self.shared_scope(block).is_err()
            && own.is_some_and(|own| own.iter().any(|own| own.place == entry.place))
            && any(rights(&load(block, entry).values))
    }

    /// Platí oprávnění rozšíření pro soubor ve zvoleném vaultu? Rozhoduje jen společná položka
    /// téhož názvu, ať je `entry` odkudkoli.
    pub(super) fn approval(&self, block: &str, entry: &Entry) -> Approval {
        let (EXTENSIONS_BLOCK, Place::Name(name)) = (block, &entry.place) else {
            return Approval::Fine;
        };
        if let Some(problem) = self.file_problem(name) {
            return Approval::Broken(problem);
        }
        let global = self
            .global_extension(name)
            .map(|global| load(block, global).values)
            .filter(|values| any(rights(values)));
        let Some(global) = global else {
            return Approval::Fine;
        };
        let pinned = value(&global, HASH).trim();
        let hashes = self.list(block).and_then(|list| list.hashes.as_ref());
        match hashes.map(|hashes| hashes.get(name)) {
            Some(None) => Approval::NoFile,
            _ if pinned.is_empty() => Approval::Missing,
            Some(Some(file)) if !file.eq_ignore_ascii_case(pinned) => Approval::Changed,
            _ => Approval::Fine,
        }
    }

    /// Zpráva, která soubor položky schválí, s otiskem, který stránka právě zná. `None` = není co
    /// schvalovat: soubor platí, chybí nebo nejde načíst, oprávnění jsou jen ve vaultu, nebo je
    /// zvolený jiný vault, než je otevřený.
    pub(super) fn approve_message(&self, block: &str, entry: &Entry) -> Option<ListMessage> {
        let Place::Name(name) = &entry.place else {
            return None;
        };
        let window = self.settings.as_ref()?;
        if matches!(window.scope, Scope::Other(_))
            || !matches!(
                self.approval(block, entry),
                Approval::Changed | Approval::Missing
            )
        {
            return None;
        }
        let hash = self.list(block)?.hashes.as_ref()?.get(name)?;
        Some(ListMessage::Approve {
            name: name.clone(),
            hash: hash.clone(),
        })
    }

    /// Je soubor rozšíření `name` v otevřeném vaultu pořád ten s otiskem `hash`?
    fn same_extension_file(&self, name: &str, hash: &str) -> Result<(), String> {
        if self.extension_hash(name)? == hash {
            Ok(())
        } else {
            Err(FILE_CHANGED.to_owned())
        }
    }

    /// Otisk souboru rozšíření `name` v otevřeném vaultu, čtený teď z disku. Soubor, o kterém se
    /// ví, že načíst nejde, schválit nejde.
    fn extension_hash(&self, name: &str) -> Result<String, String> {
        let window = self.settings.as_ref().ok_or("Nastavení je zavřené.")?;
        if matches!(window.scope, Scope::Other(_)) {
            return Err("schválit jde jen soubor otevřeného vaultu.".to_owned());
        }
        let workspace = self
            .workspace
            .as_ref()
            .ok_or("není otevřený žádný vault.")?;
        let hash = super::extensions::file_hash(workspace.vault(), name)?;
        match self.extensions.problem(&hash) {
            Some(problem) => Err(problem.message(name)),
            None => Ok(hash),
        }
    }

    /// Společné nastavení a položka rozšíření `name` v něm, čtené teď z disku.
    fn stored_extension(&self, name: &str) -> Result<(PathBuf, Entry), String> {
        let file = self.settings_target(&Scope::Global)?;
        let table = samar_core::settings::read_table(&file)?;
        let entry = list::entries(&table, EXTENSIONS_BLOCK)?
            .unwrap_or_default()
            .into_iter()
            .find(|entry| matches!(&entry.place, Place::Name(own) if own == name))
            .ok_or_else(|| format!("„{name}“ ve společném nastavení není."))?;
        Ok((file, entry))
    }

    /// Zeptá se na schválení souboru rozšíření `name`, jehož otisk stránka ukazovala jako `hash`.
    fn ask_approval(&mut self, block: &'static str, name: String, hash: String) {
        if block != EXTENSIONS_BLOCK {
            return;
        }
        if !self.commit_item(block) {
            self.show_item_errors(block);
            return;
        }
        let request = self.same_extension_file(&name, &hash).and_then(|()| {
            let name = name.clone();
            let (_, entry) = self.stored_extension(&name)?;
            let values = load(block, &entry).values;
            let rights = rights(&values);
            if !any(rights) {
                return Err(format!(
                    "„{name}“ ve společném nastavení žádná oprávnění nemá."
                ));
            }
            Ok(ApproveRequest {
                name,
                hash,
                old: value(&values, HASH).trim().to_owned(),
                rights,
                enabled: is_on(&values, "enabled"),
                fill: false,
                full: false,
            })
        });
        match request {
            Ok(request) => self.show_approval(block, request),
            Err(error) => self.refuse_approval(block, &name, &error),
        }
    }

    /// Otevře dotaz na schválení.
    fn show_approval(&mut self, block: &'static str, request: ApproveRequest) {
        self.list_result(block, Ok(()));
        self.refresh_hashes();
        self.ask_over_settings(Prompt::ApproveExtension(request));
    }

    /// Ukáže u položky `name`, proč se její soubor neschválil, a stav načte znovu.
    fn refuse_approval(&mut self, block: &'static str, name: &str, error: &str) {
        self.load_blocks();
        if let Some(list) = self.list_mut(block) {
            list.refused = Some((name.to_owned(), sentence(error)));
        }
    }

    /// Ukáže u pole Otisk rozbalené položky, proč se soubor neschválil.
    fn refuse_fill(&mut self, block: &'static str, name: &str, error: String) {
        self.refresh_hashes();
        match self.list_mut(block).and_then(|list| list.form.as_mut()) {
            Some(form) => {
                form.touched.insert(HASH);
                form.errors.insert(HASH, error);
            }
            None => self.refuse_approval(block, name, &error),
        }
    }

    /// Po schválení: přepočítá otisky a potvrdí ho.
    fn approved(&mut self, name: &str) {
        self.refresh_hashes();
        self.inform(format!("Soubor rozšíření {name} je schválený."));
    }

    /// Potvrzené schválení. Zapíše jen otisk, který dotaz ukázal, a jen když soubor i oprávnění
    /// jsou pořád ty z dotazu.
    pub(super) fn approve_confirmed(&mut self, request: &ApproveRequest) {
        let block = EXTENSIONS_BLOCK;
        let same = self.same_extension_file(&request.name, &request.hash);
        if request.fill {
            let form = self.list(block).and_then(|list| list.form.as_ref());
            let asked = form.is_some_and(|form| {
                value(&form.values, TITLE).trim() == request.name
                    && rights(&form.values) == request.rights
            });
            let same = same.and_then(|()| self.shared_scope(block));
            let same = same.and_then(|()| asked.then_some(()).ok_or(RIGHTS_CHANGED.to_owned()));
            if let Err(error) = same {
                self.refuse_fill(block, &request.name, sentence(&error));
                return;
            }
            self.list_message(block, ListMessage::Pick(HASH, request.hash.clone()));
            if !self.item_changed(block) {
                self.approved(&request.name);
            }
            return;
        }
        let result = same.and_then(|()| {
            let (file, entry) = self.stored_extension(&request.name)?;
            let values = load(block, &entry).values;
            if rights(&values) != request.rights
                || value(&values, HASH).trim() != request.old
                || is_on(&values, "enabled") != request.enabled
            {
                return Err(RIGHTS_CHANGED.to_owned());
            }
            let change = (HASH, Some(Value::Text(request.hash.clone())));
            list::update(&file, block, &entry, None, &[change])
        });
        match result {
            Ok(()) => {
                self.list_result(block, Ok(()));
                self.list_written(&Scope::Global);
                self.approved(&request.name);
            }
            Err(error) => self.refuse_approval(block, &request.name, &error),
        }
    }

    /// Chyba, když stránka neukazuje společné nastavení.
    fn shared_scope(&self, block: &str) -> Result<(), String> {
        let shared = self
            .settings
            .as_ref()
            .is_some_and(|window| self.list_scope(window, block) == Scope::Global);
        if shared {
            Ok(())
        } else {
            Err("oprávnění rozšíření se nastavují ve společném nastavení.".to_owned())
        }
    }

    /// Zeptá se na doplnění otisku souboru do rozbalené položky společného nastavení.
    fn fill_hash(&mut self, block: &'static str) {
        self.refresh_hashes();
        let Some(form) = self.list(block).and_then(|list| list.form.as_ref()) else {
            return;
        };
        let name = value(&form.values, TITLE).trim().to_owned();
        let (old, rights) = (
            value(&form.initial, HASH).trim().to_owned(),
            rights(&form.values),
        );
        let enabled = is_on(&form.values, "enabled");
        let hash = self
            .shared_scope(block)
            .and_then(|()| self.extension_hash(&name));
        match hash {
            Ok(hash) => self.show_approval(
                block,
                ApproveRequest {
                    name,
                    hash,
                    old,
                    rights,
                    enabled,
                    fill: true,
                    full: false,
                },
            ),
            Err(error) => {
                self.refuse_fill(block, &name, format!("Otisk souboru: {error}"));
            }
        }
    }

    /// Rozšíření jedním řádkem: co z oprávnění platí a co chybí, aby platila. O oprávněních
    /// zapsaných ve vaultu mluví poznámka pod řádkem ([`Self::asks_in_vault`]).
    fn extension_summary(&self, block: &str, name: &str, entry: &Entry) -> String {
        let own = load(block, entry).values;
        let global = self
            .global_extension(name)
            .map_or_else(|| blank(block), |global| load(block, global).values);
        let granted = done_by(rights(&global));
        let mut state = Vec::new();
        // Vypnout ho smí společné nastavení i vault.
        let shared_off = self.shared_scope(block).is_err() && self.off_in_shared(name);
        let off = shared_off || !is_on(&own, "enabled");
        if shared_off {
            state.push("vypnuté ve společném nastavení".to_owned());
        } else if off {
            state.push("vypnuté".to_owned());
        }
        let approval = self.approval(block, entry);
        let invalid = format!("oprávnění teď neplatí ({granted})");
        let waiting = if off {
            format!("po schválení a zapnutí: {granted}")
        } else {
            invalid.clone()
        };
        state.push(match approval {
            Approval::Fine => {
                let granted = if granted.is_empty() {
                    "bez oprávnění"
                } else {
                    granted.as_str()
                };
                if off {
                    format!("po zapnutí: {granted}")
                } else {
                    granted.to_owned()
                }
            }
            Approval::Changed => format!("otisk nesouhlasí, {waiting}"),
            Approval::Missing => format!("neschválený soubor, {waiting}"),
            Approval::NoFile => format!("soubor chybí, {invalid}"),
            Approval::Broken(problem) => {
                let file = match problem {
                    FileProblem::Damaged => "poškozený soubor",
                    FileProblem::Incompatible => "soubor pro jinou verzi Samaru",
                };
                if off {
                    file.to_owned()
                } else {
                    format!("{file}, rozšíření neběží")
                }
            }
        });
        format!("{name} – {}", state.join(", "))
    }

    /// Položka jedním řádkem.
    pub(super) fn item_summary(&self, block: &str, entry: &Entry) -> String {
        if let (EXTENSIONS_BLOCK, Place::Name(name)) = (block, &entry.place) {
            return self.extension_summary(block, name, entry);
        }
        let loaded = load(block, entry);
        if loaded.broken {
            return match &entry.place {
                Place::Index(index) => format!("Položka {}", index + 1),
                Place::Name(name) => name.clone(),
            };
        }
        self.values_summary(block, &loaded.values)
    }

    fn values_summary(&self, block: &str, values: &Values) -> String {
        let text = |key: &str| value(values, key);
        let named = |key: &str| {
            let field = fields(block).iter().find(|field| field.key == key);
            match field.map(|field| field.kind) {
                Some(FieldKind::Choice(choices, _)) => choices
                    .iter()
                    .find(|(choice, _)| *choice == text(key))
                    .map_or(text(key), |(_, label)| *label),
                _ => text(key),
            }
        };
        let or_blank = |text: &str| {
            if text.is_empty() {
                "nevyplněno".to_owned()
            } else {
                text.to_owned()
            }
        };
        let place = || {
            let folder = Some(text("folder"))
                .filter(|folder| !folder.is_empty())
                .map(|folder| format!("Složka {folder}"));
            let pattern = Some(text("pattern"))
                .filter(|pattern| !pattern.is_empty())
                .map(|pattern| format!("vzor {pattern}"));
            let parts: Vec<String> = folder.into_iter().chain(pattern).collect();
            or_blank(&parts.join(" nebo "))
        };
        match block {
            "editor.rule" => format!("{} → {}", place(), or_blank(named("mode"))),
            "templates.rule" => format!("{} → {}", place(), or_blank(text("template"))),
            "tasks.status" => {
                let name = Some(text("name")).filter(|name| !name.is_empty());
                let kind = named("kind");
                match name {
                    Some(name) => format!("[{}] {name} – {kind}", text("symbol")),
                    None => format!("[{}] {kind}", text("symbol")),
                }
            }
            "toolbar.item" => {
                let what = match text(WHAT) {
                    "insert" => {
                        let line = text("insert").replace('\n', " ⏎ ");
                        format!("vloží „{}“", super::notice::shorten(&line, 30))
                    }
                    "open" => format!("otevře {}", or_blank(text("open"))),
                    _ if text("action").is_empty() => "bez příkazu".to_owned(),
                    _ => format!("příkaz {}", self.action_label(text("action"))),
                };
                let folder = match text("folder") {
                    "" => String::new(),
                    folder => format!(", jen ve složce {folder}"),
                };
                format!("{} – {what}{folder}", or_blank(text("label")))
            }
            // Rozšíření popisuje `extension_summary`.
            _ => String::new(),
        }
    }
}

/// Id tlačítka „Nahoru“ (`up`) nebo „Dolů“ položky.
pub(super) fn move_id(block: &str, index: usize, up: bool) -> iced::widget::Id {
    stop_id(if up { "up" } else { "down" }, format!("{block}-{index}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::extensions::example_with;
    use crate::app::settings::{After, Unsaved};
    use crate::app::tests::{app, vault_dir};
    use std::fs;

    /// Otevřený vault s vlastním a společným `config.toml` a Nastavení nad ním.
    struct Page {
        dir: tempfile::TempDir,
        global: PathBuf,
        app: Samar,
    }

    impl Page {
        fn new(global: &str, vault: &str) -> Self {
            let dir = vault_dir(&[
                ("Deník/a.md", "x"),
                ("Projekty/Plán.md", "x"),
                (".samar/templates/Projekt.md", "x"),
                (".samar/config.toml", vault),
            ]);
            let folder = dir.path().join(".samar/extensions");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("slova.wasm"), example_with("soubor")).unwrap();
            let shared = dir.path().join("global.toml");
            fs::write(&shared, global).unwrap();
            let mut app = app();
            app.global_config = Some(shared.clone());
            let _ = app.update(Message::OpenVault(dir.path().to_owned()));
            let _ = app.update(Message::OpenSettings);
            Self {
                dir,
                global: shared,
                app,
            }
        }

        fn send(&mut self, block: &'static str, message: ListMessage) {
            self.setting(SettingsMessage::List(block, message));
        }

        fn setting(&mut self, message: SettingsMessage) {
            let _ = self.app.update(Message::Settings(message));
        }

        fn kind(&mut self, block: &'static str, key: &'static str, text: &str) {
            self.send(block, ListMessage::Type(key, text.to_owned()));
        }

        fn pick(&mut self, block: &'static str, key: &'static str, text: &str) {
            self.send(block, ListMessage::Pick(key, text.to_owned()));
        }

        fn vault(&self) -> String {
            fs::read_to_string(self.dir.path().join(".samar/config.toml")).unwrap()
        }

        fn shared(&self) -> String {
            fs::read_to_string(&self.global).unwrap()
        }

        fn state(&self, block: &str) -> &ListState {
            self.app.list(block).unwrap()
        }

        fn form(&self, block: &str) -> &ItemForm {
            self.state(block).form.as_ref().unwrap()
        }

        fn rows(&self, block: &str) -> Vec<String> {
            let shown = self.state(block).shown(block);
            shown
                .iter()
                .map(|entry| self.app.item_summary(block, entry))
                .collect()
        }

        /// Řádky otevřeného dotazu na schválení rozšíření.
        fn asked(&self) -> Vec<String> {
            match &self.app.prompt {
                Some(Prompt::ApproveExtension(request)) => {
                    [request.grants(), request.details()].concat()
                }
                other => panic!("dotaz na schválení není otevřený: {other:?}"),
            }
        }

        /// Řádek společné položky rozšíření ve vaultu, nebo vlastní položky zvolené vrstvy.
        fn extension(&self) -> Entry {
            let state = self.state(WASM);
            let beside = state.beside(WASM).into_iter().next();
            beside.or(state.shown(WASM).first()).unwrap().clone()
        }

        /// Zmáčkne „Schválit…“ tak, jak ho stránka ukazuje.
        fn approve(&mut self) {
            let entry = self.extension();
            let message = self.app.approve_message(WASM, &entry).unwrap();
            self.send(WASM, message);
        }

        /// Vymění soubor za jiný platný.
        fn change_file(&self, text: &str) {
            self.write_file("slova", &example_with(text));
        }

        fn write_file(&self, name: &str, bytes: &[u8]) {
            let folder = self.dir.path().join(".samar/extensions");
            fs::write(folder.join(format!("{name}.wasm")), bytes).unwrap();
        }

        fn error(&self) -> Option<&str> {
            let list = self.state(WASM);
            let field = list.form.as_ref().and_then(|form| form.error(HASH));
            field.or(list.refused.as_ref().map(|(_, error)| error.as_str()))
        }

        fn text(&self, block: &str) -> String {
            self.app.settings_blocks[block].text()
        }
    }

    const RULE: &str = "editor.rule";
    const STATUS: &str = "tasks.status";
    const TEMPLATE: &str = "templates.rule";
    const BUTTON: &str = "toolbar.item";
    const WASM: &str = "extensions";

    #[test]
    fn an_editor_rule_is_added_edited_removed_and_returned() {
        let mut page = Page::new("", "[editor]\nwrap = true\n");
        page.send(RULE, ListMessage::Add);
        // Bez složky i vzoru se nic nezapíše a výchozí režim je předvyplněný.
        page.pick(RULE, "mode", "source");
        assert!(!page.vault().contains("rule"));
        assert_eq!(page.form(RULE).missing(RULE), ["Složka"]);
        page.pick(RULE, "folder", "Deník");
        let first = "\n[[editor.rule]]\nfolder = \"Deník\"\nmode = \"source\"\n";
        assert_eq!(page.vault(), format!("[editor]\nwrap = true\n{first}"));
        assert_eq!(page.rows(RULE), ["Složka Deník → Zdroj"]);
        assert!(page.text(RULE).contains("Deník"), "text se obnovil");
        // Běžící aplikace pravidlo hned použije.
        let workspace = page.app.workspace.as_ref().unwrap();
        assert_eq!(
            workspace.layers().vault["editor"]["rule"][0]["mode"].as_str(),
            Some("source")
        );

        // Textové pole se uloží až při opuštění.
        page.kind(RULE, "pattern", " Archiv/** ");
        assert!(!page.vault().contains("Archiv"));
        page.send(RULE, ListMessage::Commit);
        assert!(page.vault().contains("pattern = \"Archiv/**\"\n"));
        // Vyprázdněná složka klíč odebere, vzor stačí.
        page.pick(RULE, "folder", "");
        assert!(!page.vault().contains("folder"));

        page.send(RULE, ListMessage::Done);
        assert!(page.state(RULE).form.is_none());
        let before = page.vault();
        page.send(RULE, ListMessage::Remove(0));
        assert_eq!(page.vault(), "[editor]\nwrap = true\n");
        assert!(page.app.info.as_ref().is_some_and(|info| info.undo_item));
        let _ = page.app.update(Message::UndoListItem);
        assert_eq!(page.vault(), before);
        assert_eq!(page.rows(RULE), ["vzor Archiv/** → Zdroj"]);
    }

    #[test]
    fn a_status_keeps_comments_and_unknown_keys() {
        let source = "# moje stavy\n[[tasks.status]]\nsymbol = \" \" # mezera\nbarva = 3\n\n[[tasks.status]]\nsymbol = \"/\"\nkind = \"in-progress\"\n";
        let mut page = Page::new("", source);
        assert_eq!(page.rows(STATUS), ["[ ] Nesplněný", "[/] Rozpracovaný"]);
        page.send(STATUS, ListMessage::Toggle(0));
        page.kind(STATUS, "name", "Čeká");
        page.pick(STATUS, "kind", "non-task");
        page.kind(STATUS, "next", "/");
        page.send(STATUS, ListMessage::Commit);
        let expected = source.replace(
            "barva = 3\n",
            "barva = 3\nname = \"Čeká\"\nkind = \"non-task\"\nnext = \"/\"\n",
        );
        assert_eq!(page.vault(), expected);
        let options = page.app.workspace.as_ref().unwrap().layers().merged();
        let config: samar_core::VaultConfig = options.try_into().unwrap();
        let (options, warnings) = config.task_options();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(options.statuses[0].name, "Čeká");
        assert_eq!(options.statuses[0].next, Some('/'));

        // Dva znaky ani ] neprojdou, hodnota zůstane v poli a v souboru původní.
        for wrong in ["xy", "]"] {
            page.kind(STATUS, "symbol", wrong);
            page.send(STATUS, ListMessage::Commit);
            let error = page.form(STATUS).error("symbol").unwrap();
            assert!(error.starts_with("Znak: "), "{error}");
            assert_eq!(page.form(STATUS).values["symbol"], wrong);
            assert_eq!(page.vault(), expected);
        }
        // Jinou položku teď rozbalit nejde, rozepsaná by se ztratila.
        page.send(STATUS, ListMessage::Toggle(1));
        assert_eq!(page.state(STATUS).open_index(STATUS), Some(0));
        page.send(STATUS, ListMessage::Discard);
        page.send(STATUS, ListMessage::Toggle(1));
        assert_eq!(page.state(STATUS).open_index(STATUS), Some(1));
    }

    #[test]
    fn template_rules_change_their_order_with_the_open_one() {
        let source = "# první\n[[templates.rule]]\nfolder = \"A\"\ntemplate = \"Projekt\"\n\n# druhé\n[[templates.rule]]\npattern = \"*.md\"\ntemplate = \"Jiná\"\n";
        let mut page = Page::new("", source);
        page.send(TEMPLATE, ListMessage::Toggle(1));
        page.send(TEMPLATE, ListMessage::Move(1, true));
        assert_eq!(
            page.rows(TEMPLATE),
            ["vzor *.md → Jiná", "Složka A → Projekt"]
        );
        assert_eq!(page.state(TEMPLATE).open_index(TEMPLATE), Some(0));
        assert!(
            page.vault()
                .starts_with("# druhé\n[[templates.rule]]\npattern")
        );
        page.pick(TEMPLATE, "template", "Projekt");
        assert_eq!(
            page.rows(TEMPLATE),
            ["vzor *.md → Projekt", "Složka A → Projekt"]
        );
        // Krajní položka dál nejde.
        let before = page.vault();
        page.send(TEMPLATE, ListMessage::Move(0, true));
        page.send(TEMPLATE, ListMessage::Move(1, false));
        assert_eq!(page.vault(), before);
        page.send(TEMPLATE, ListMessage::Move(0, false));
        assert_eq!(page.vault(), source.replace("Jiná", "Projekt"));
        // Šablona je povinná.
        page.pick(TEMPLATE, "template", "");
        let error = page.form(TEMPLATE).error("template");
        assert_eq!(error, Some("Šablona: pole je povinné."));
        // Přidání, odebrání a „Zpět“ s rozbalenou položkou pod ní.
        page.send(TEMPLATE, ListMessage::Discard);
        page.send(TEMPLATE, ListMessage::Toggle(1));
        page.send(TEMPLATE, ListMessage::Remove(0));
        assert_eq!(page.state(TEMPLATE).open_index(TEMPLATE), Some(0));
        let _ = page.app.update(Message::UndoListItem);
        assert_eq!(page.state(TEMPLATE).open_index(TEMPLATE), Some(1));
        assert_eq!(page.vault(), source.replace("Jiná", "Projekt"));
    }

    #[test]
    fn a_toolbar_button_does_exactly_one_thing() {
        let mut page = Page::new("", "");
        page.send(BUTTON, ListMessage::Add);
        page.kind(BUTTON, "label", "Úkol");
        page.pick(BUTTON, "action", "neznámý");
        let error = page.form(BUTTON).error("action").unwrap();
        assert!(error.contains("neznámý"), "{error}");
        page.pick(BUTTON, "action", "save");
        assert!(
            page.vault()
                .contains("label = \"Úkol\"\naction = \"save\"\n")
        );
        // Jiná akce: dokud nemá hodnotu, platí uložená.
        page.pick(BUTTON, WHAT, "insert");
        assert!(page.vault().contains("action = \"save\""));
        let paste = text_editor::Edit::Paste(std::sync::Arc::new("- [ ] \n  ".to_owned()));
        page.send(BUTTON, ListMessage::Long(text_editor::Action::Edit(paste)));
        page.send(BUTTON, ListMessage::Commit);
        assert!(!page.vault().contains("action"), "{}", page.vault());
        let items = &page.app.bars.items;
        let inserted = samar_core::ToolbarCommand::Insert("- [ ] \n  ".into());
        assert_eq!(items[0].command, inserted);
        page.pick(BUTTON, WHAT, "open");
        page.pick(BUTTON, "open", "Projekty/Plán#Termíny");
        page.pick(BUTTON, "folder", "/Projekty/");
        assert_eq!(
            page.rows(BUTTON),
            ["Úkol – otevře Projekty/Plán#Termíny, jen ve složce Projekty"]
        );
        assert!(page.vault().contains("folder = \"Projekty\""));
        assert!(!page.vault().contains("insert"));

        // Dvě akce najednou formulář neukáže, otevře text TOML.
        let mut page = Page::new(
            "",
            "[[toolbar.item]]\nlabel = \"x\"\naction = \"save\"\nopen = \"a\"\n",
        );
        page.send(BUTTON, ListMessage::Toggle(0));
        assert!(page.state(BUTTON).form.is_none() && page.state(BUTTON).advanced);
        assert_eq!(page.rows(BUTTON), ["Položka 1"]);
        // Odebrat ji jde i tak.
        page.send(BUTTON, ListMessage::Remove(0));
        assert!(page.rows(BUTTON).is_empty());
    }

    #[test]
    fn extension_permissions_need_the_hash_and_the_shared_settings() {
        let mut page = Page::new("", "");
        page.setting(SettingsMessage::Scope(Scope::Global));
        page.send(WASM, ListMessage::Add);
        page.pick(WASM, TITLE, "slova");
        page.pick(WASM, "read", "true");
        // Uložené je jen to bez oprávnění; to čeká na otisk.
        assert_eq!(page.shared(), "[extensions.slova]\n");
        assert_eq!(page.form(WASM).missing(WASM), ["Otisk souboru"]);
        page.send(WASM, ListMessage::FillHash);
        // Otisk se nezapíše bez dotazu, který oprávnění vyjmenuje.
        assert_eq!(page.shared(), "[extensions.slova]\n");
        assert!(
            page.asked()
                .starts_with(&["Začne platit:".to_owned(), "• Čtení poznámek".to_owned()])
        );
        let _ = page.app.update(Message::PromptSubmit);
        let file = page.dir.path().join(".samar/extensions/slova.wasm");
        assert!(file.is_file());
        let hash = page.form(WASM).values[HASH].clone();
        assert_eq!(hash.len(), 64);
        assert_eq!(
            page.shared(),
            format!("[extensions.slova]\nread = true\nsha256 = \"{hash}\"\n")
        );
        let workspace = page.app.workspace.as_ref().unwrap();
        let (_, permissions, warnings) = workspace.extension("slova", &hash);
        assert!(permissions.read && !permissions.write && warnings.is_empty());

        // Ve vaultu je vidět i společná položka; vlastní ji jen vypne a oprávnění nenabízí.
        page.send(WASM, ListMessage::Done);
        page.setting(SettingsMessage::Scope(Scope::Vault));
        assert!(page.rows(WASM).is_empty());
        assert_eq!(page.state(WASM).beside(WASM).len(), 1);
        page.send(WASM, ListMessage::Override("slova".into()));
        let read = fields(WASM).iter().find(|f| f.key == "read").unwrap();
        assert!(!visible(read, page.form(WASM), false));
        page.pick(WASM, "enabled", "false");
        assert_eq!(page.vault(), "[extensions.slova]\nenabled = false\n");
        assert!(page.state(WASM).beside(WASM).is_empty());
        let workspace = page.app.workspace.as_ref().unwrap();
        assert!(!workspace.extension("slova", &hash).0);
        // Přejmenování a dvojí název.
        page.pick(WASM, TITLE, "mapy");
        assert_eq!(page.vault(), "[extensions.mapy]\nenabled = false\n");
        page.send(WASM, ListMessage::Add);
        page.pick(WASM, TITLE, "mapy");
        let error = page.form(WASM).error(TITLE).unwrap();
        assert!(error.contains("už v seznamu je"), "{error}");
        page.send(WASM, ListMessage::Discard);
        page.send(WASM, ListMessage::Remove(0));
        assert_eq!(page.vault(), "");
        let _ = page.app.update(Message::UndoListItem);
        assert_eq!(page.vault(), "[extensions.mapy]\nenabled = false\n");
    }

    #[test]
    fn a_changed_extension_file_is_approved_only_after_a_question() {
        let old = "0".repeat(64);
        let shared = format!("[extensions.slova]\nread = true\nwrite = true\nsha256 = \"{old}\"\n");
        let mut page = Page::new(&shared, "");
        // Ve vaultu je vidět společná položka i to, která oprávnění teď neplatí.
        let summary =
            "slova – otisk nesouhlasí, oprávnění teď neplatí (čte poznámky, mění poznámky)";
        assert_eq!(page.app.item_summary(WASM, &page.extension()), summary);
        page.approve();
        assert_eq!(page.shared(), shared, "samotný klik nic nezapíše");
        let new = page.state(WASM).hashes.as_ref().unwrap()["slova"].clone();
        let short = |hash: &str| format!("{}…{}", &hash[..12], &hash[56..]);
        assert_eq!(
            page.asked(),
            [
                "Začne platit:".to_owned(),
                "• Čtení poznámek".to_owned(),
                "• Změna poznámek".to_owned(),
                "Soubor ve vaultu: .samar/extensions/slova.wasm".to_owned(),
                format!("Dosavadní otisk: {}", short(&old)),
                format!("Nový otisk: {}", short(&new)),
            ]
        );
        page.send(WASM, ListMessage::FullHash);
        assert!(page.asked()[5].replace(' ', "").ends_with(&new));
        // Výchozí je Zrušit.
        assert_eq!(
            page.app.prompt_enter(),
            Some(crate::app::PromptEnter::Cancel)
        );
        let _ = page.app.update(Message::PromptCancel);
        assert_eq!(page.shared(), shared);

        page.setting(SettingsMessage::Scope(Scope::Global));
        assert_eq!(page.rows(WASM), [summary]);
        page.approve();
        let _ = page.app.update(Message::PromptSubmit);
        assert_eq!(page.rows(WASM), ["slova – čte poznámky, mění poznámky"]);
        assert_eq!(page.shared(), shared.replace(&old, &new));
        let entry = page.extension();
        assert!(page.app.approve_message(WASM, &entry).is_none());

        // Nikdy neschválený soubor; vypnuté rozšíření to v dotazu řekne.
        let mut page = Page::new("[extensions.slova]\nnetwork = true\nenabled = false\n", "");
        assert_eq!(
            page.app.item_summary(WASM, &page.extension()),
            "slova – vypnuté ve společném nastavení, neschválený soubor, po schválení a zapnutí: smí na síť"
        );
        page.approve();
        let lines = page.asked();
        assert_eq!(
            lines[..2],
            ["Začne platit, až rozšíření zapneš:", "• Přístup k síti"]
        );
        assert!(lines[3].contains("žádný"), "{lines:?}");
        let _ = page.app.update(Message::PromptSubmit);
        assert!(page.shared().contains("sha256 = "), "{}", page.shared());
        assert_eq!(page.vault(), "");
    }

    #[test]
    fn a_file_or_permissions_changed_meanwhile_are_not_approved() {
        let shared = "[extensions.slova]\nread = true\n";
        let changed = Some("Soubor se mezitím změnil, zkontroluj ho a schval znovu.");
        // Mezi zobrazením a klikem.
        let mut page = Page::new(shared, "");
        page.change_file("jiný");
        page.approve();
        assert!(page.app.prompt.is_none());
        assert_eq!((page.error(), page.shared().as_str()), (changed, shared));
        // Stav se načetl znovu, další klik se ptá na nový soubor. Změna mezi dotazem a potvrzením.
        page.approve();
        assert_eq!(page.error(), None);
        page.change_file("ještě jiný");
        let _ = page.app.update(Message::PromptSubmit);
        assert_eq!((page.error(), page.shared().as_str()), (changed, shared));
        // Oprávnění přidaná, nebo položka odebraná, když dotaz čekal.
        for (now, error) in [
            (
                "[extensions.slova]\nread = true\nnetwork = true\n",
                "Oprávnění se mezitím změnila",
            ),
            ("", "ve společném nastavení není"),
        ] {
            let mut page = Page::new(shared, "");
            page.approve();
            fs::write(&page.global, now).unwrap();
            let _ = page.app.update(Message::PromptSubmit);
            assert!(page.error().unwrap().contains(error), "{:?}", page.error());
            assert_eq!(page.shared(), now);
        }

        // Doplnění otisku ve formuláři má stejnou pojistku.
        let mut page = Page::new("", "");
        page.setting(SettingsMessage::Scope(Scope::Global));
        page.send(WASM, ListMessage::Add);
        page.pick(WASM, TITLE, "slova");
        page.pick(WASM, "write", "true");
        page.send(WASM, ListMessage::FillHash);
        assert_eq!(page.asked()[1], "• Změna poznámek");
        page.change_file("jiný");
        let _ = page.app.update(Message::PromptSubmit);
        assert_eq!(page.error(), changed);
        assert_eq!(page.shared(), "[extensions.slova]\n");
    }

    #[test]
    fn permissions_in_the_vault_are_never_approved() {
        let hash = "0".repeat(64);
        let vault = format!("[extensions.slova]\nread = true\nsha256 = \"{hash}\"\n");
        let mut page = Page::new("", &vault);
        let entry = page.extension();
        assert_eq!(page.app.approval(WASM, &entry), Approval::Fine);
        assert!(page.app.asks_in_vault(WASM, &entry));
        assert!(page.app.approve_message(WASM, &entry).is_none());
        assert_eq!(page.rows(WASM), ["slova – bez oprávnění"]);
        // Ani podvržená zpráva ani doplnění otisku z pohledu vaultu nic nezapíšou.
        let new = page.state(WASM).hashes.as_ref().unwrap()["slova"].clone();
        page.send(
            WASM,
            ListMessage::Approve {
                name: "slova".into(),
                hash: new.clone(),
            },
        );
        assert!(page.app.prompt.is_none() && page.error().is_some());
        page.send(WASM, ListMessage::Toggle(0));
        page.send(WASM, ListMessage::FillHash);
        assert!(page.app.prompt.is_none());
        page.pick(WASM, "write", "true");
        assert_eq!(page.shared(), "");
        let workspace = page.app.workspace.as_ref().unwrap();
        let (_, permissions, _) = workspace.extension("slova", &new);
        assert!(!permissions.read && !permissions.write && !permissions.network);
        // Odkaz vede do společného nastavení.
        assert!(page.app.asks_in_vault(WASM, &entry));
        page.send(WASM, ListMessage::ShowShared("slova".into()));
        assert_eq!(page.app.settings.as_ref().unwrap().scope, Scope::Global);
        // Ve společném nastavení slova nejsou: předvyplní se bez oprávnění a nic se nezapíše.
        let form = page.form(WASM);
        assert!(form.entry.is_none() && !any(rights(&form.values)));
        assert_eq!(form.values[TITLE], "slova");
        assert_eq!(
            page.app.form_file(WASM, form).as_deref(),
            Some("Soubor ve vaultu: .samar/extensions/slova.wasm")
        );
        assert_eq!(page.shared(), "");

        // Vault, který tvrdí víc: stav i dotaz se řídí společnou položkou, ne jeho.
        let all = "[extensions.slova]\nread = true\nwrite = true\nnetwork = true\n";
        let mut page = Page::new("[extensions.slova]\nread = true\n", all);
        assert_eq!(
            page.rows(WASM),
            ["slova – neschválený soubor, oprávnění teď neplatí (čte poznámky)"]
        );
        page.approve();
        assert_eq!(page.asked()[1], "• Čtení poznámek");
        let _ = page.app.update(Message::PromptSubmit);
        assert_eq!(
            page.shared(),
            format!("[extensions.slova]\nread = true\nsha256 = \"{new}\"\n")
        );
        assert_eq!(page.vault(), all);
        // Společná bez oprávnění: není co schvalovat, ať vault tvrdí cokoli.
        let page = Page::new("[extensions.slova]\n", all);
        let entry = page.extension();
        assert!(page.app.approve_message(WASM, &entry).is_none());
    }

    #[test]
    fn the_link_to_the_shared_settings_opens_the_same_extension() {
        let shared = "[extensions.mapy]\nread = true\n[extensions.slova]\nread = true\n";
        let mut page = Page::new(shared, "[extensions.slova]\nwrite = true\n");
        page.send(WASM, ListMessage::ShowShared("slova".into()));
        let form = page.form(WASM);
        assert_eq!(
            form.entry.as_ref().map(|entry| &entry.place),
            Some(&Place::Name("slova".into()))
        );
        assert!(is_on(&form.values, "read") && !is_on(&form.values, "write"));
        assert_eq!(page.shared(), shared);
    }

    #[test]
    fn the_state_follows_the_file_on_the_disk() {
        let mut page = Page::new("[extensions.slova]\nread = true\n", "");
        page.setting(SettingsMessage::Scope(Scope::Global));
        page.approve();
        let _ = page.app.update(Message::PromptSubmit);
        let approved = ["slova – čte poznámky"];
        let changed = ["slova – otisk nesouhlasí, oprávnění teď neplatí (čte poznámky)"];
        assert_eq!(page.rows(WASM), approved);
        assert_eq!(page.app.waiting_extensions(), None);
        let file = page.dir.path().join(".samar/extensions/slova.wasm");
        let file = file.canonicalize().unwrap();
        assert_eq!(page.app.shown_extension_files(), [file]);
        // Návrat do okna, změna hlášená sledováním a rozbalení položky.
        for message in [
            Message::FocusGained,
            Message::ConfigChanged,
            Message::Settings(SettingsMessage::List(WASM, ListMessage::Toggle(0))),
        ] {
            page.change_file("jiný");
            assert_eq!(page.rows(WASM), approved);
            let _ = page.app.update(message);
            assert_eq!(page.rows(WASM), changed);
            page.change_file("soubor");
            let _ = page.app.update(Message::FocusGained);
            assert_eq!(page.rows(WASM), approved);
        }
        // Zrušený dotaz; formulář je rozbalený.
        page.change_file("jiný");
        let _ = page.app.update(Message::FocusGained);
        let label = |page: &Page| page.app.fill_label(WASM, page.form(WASM));
        assert_eq!(label(&page), Some("Schválit novou verzi"));
        page.send(WASM, ListMessage::FillHash);
        page.change_file("soubor");
        let _ = page.app.update(Message::PromptCancel);
        assert_eq!(page.rows(WASM), approved);
        assert_eq!(label(&page), None);
    }

    #[test]
    fn an_approval_is_confirmed_and_warnings_stay_at_the_items() {
        let vault = "[extensions.slova]\nwrite = true\n";
        let mut page = Page::new("[extensions.slova]\nread = true\n", vault);
        let toggle = crate::app::modules::ModuleToggle {
            id: crate::app::modules::EXTENSIONS,
            enable: true,
        };
        let _ = page.app.update(Message::ToggleModule(toggle));
        let waits = Some("1 rozšíření čeká na schválení".to_owned());
        assert_eq!(page.app.waiting_extensions(), waits);
        page.approve();
        let _ = page.app.update(Message::PromptSubmit);
        let info = page.app.info.as_ref().map(|info| info.text.as_str());
        assert_eq!(info, Some("Soubor rozšíření slova je schválený."));
        let notice = page.app.notice.clone().unwrap_or_default();
        assert!(!notice.contains("vaultu se nepoužijí"), "{notice}");
        assert_eq!(page.app.waiting_extensions(), None);

        let many = Page::new("[extensions.slova]\nread = true\n", "");
        for name in ["a", "b"] {
            many.write_file(name, &example_with(name));
        }
        let text = "[extensions.a]\nread = true\n[extensions.b]\nread = true\n";
        fs::write(&many.global, format!("{}{text}", many.shared())).unwrap();
        let mut many = many;
        let _ = many.app.update(Message::ConfigChanged);
        let waits = Some("3 rozšíření čekají na schválení".to_owned());
        assert_eq!(many.app.waiting_extensions(), waits);
    }

    #[test]
    fn a_vault_cannot_switch_on_what_is_off_for_all() {
        let vault = "[extensions.slova]\nenabled = true\nwrite = true\n";
        let mut page = Page::new("[extensions.slova]\nenabled = false\n", vault);
        page.send(WASM, ListMessage::Toggle(0));
        assert!(page.app.off_for_all(WASM, page.form(WASM)));
        page.pick(WASM, "enabled", "false");
        assert_eq!(page.vault(), vault);
        page.setting(SettingsMessage::Scope(Scope::Global));
        assert_eq!(
            page.rows(WASM),
            ["slova – vypnuté, po zapnutí: bez oprávnění"]
        );
        page.send(WASM, ListMessage::Toggle(0));
        assert!(!page.app.off_for_all(WASM, page.form(WASM)));

        // Schválený soubor: souhrn řekne, co začne platit po zapnutí.
        let mut page = Page::new("[extensions.slova]\nenabled = false\nread = true\n", vault);
        page.approve();
        let _ = page.app.update(Message::PromptSubmit);
        assert_eq!(
            page.rows(WASM),
            ["slova – vypnuté ve společném nastavení, po zapnutí: čte poznámky"]
        );
    }

    #[test]
    fn rights_written_in_the_vault_are_dropped_and_returned() {
        let hash = "0".repeat(64);
        let vault = format!(
            "[extensions.slova]\nenabled = false # jen tady\nread = true\nwrite = true\nnetwork = false\nsha256 = \"{hash}\"\n"
        );
        let shared = "[extensions.slova]\nread = true\n";
        let mut page = Page::new(shared, &vault);
        page.send(WASM, ListMessage::Toggle(0));
        // Pole, která ve vaultu neplatí, formulář nekreslí.
        let shown: Vec<&str> = fields(WASM)
            .iter()
            .filter(|field| visible(field, page.form(WASM), false))
            .map(|field| field.key)
            .collect();
        assert_eq!(shown, [TITLE, "enabled"]);
        let written = |page: &Page| written_rights(&page.form(WASM).values);
        assert_eq!(
            written(&page),
            "čtení poznámek, změna poznámek, otisk souboru"
        );

        page.send(WASM, ListMessage::DropRights);
        let rest = "[extensions.slova]\nenabled = false # jen tady\n";
        assert_eq!(page.vault(), rest);
        assert_eq!(page.shared(), shared);
        // Položka zůstala rozbalená a „Zpět“ oprávnění vrátí, i když se mezitím změnila.
        assert_eq!(written(&page), "");
        assert!(page.app.info.as_ref().is_some_and(|info| info.undo_item));
        page.pick(WASM, "enabled", "true");
        let _ = page.app.update(Message::UndoListItem);
        assert!(is_on(&page.form(WASM).values, "enabled"));
        assert_eq!(
            written(&page),
            "čtení poznámek, změna poznámek, otisk souboru"
        );
        assert!(page.vault().contains(&hash));

        // Nezbude nic: zmizí celá položka a vrátí se celá.
        let only = "[extensions.slova]\nwrite = true\n";
        let mut page = Page::new(shared, only);
        page.send(WASM, ListMessage::Toggle(0));
        page.send(WASM, ListMessage::DropRights);
        assert_eq!(page.vault(), "");
        assert!(page.state(WASM).form.is_none());
        let _ = page.app.update(Message::UndoListItem);
        assert_eq!(page.vault(), only);

        // Ve společném nastavení zpráva nic neudělá.
        page.setting(SettingsMessage::Scope(Scope::Global));
        page.send(WASM, ListMessage::Toggle(0));
        page.send(WASM, ListMessage::DropRights);
        assert_eq!(page.shared(), shared);
    }

    #[test]
    fn a_missing_extension_file_keeps_its_permissions_in_sight() {
        let hash = "0".repeat(64);
        let shared = format!("[extensions.mapy]\nnetwork = true\nsha256 = \"{hash}\"\n");
        let page = Page::new(&shared, "");
        let entry = page.extension();
        assert_eq!(
            page.app.item_summary(WASM, &entry),
            "mapy – soubor chybí, oprávnění teď neplatí (smí na síť)"
        );
        assert!(page.app.approve_message(WASM, &entry).is_none());
    }

    #[test]
    fn a_damaged_file_cannot_be_approved() {
        let shared = "[extensions.slova]\nread = true\n";
        let mut page = Page::new(shared, "");
        page.setting(SettingsMessage::Scope(Scope::Global));
        let approve = page.app.approve_message(WASM, &page.extension()).unwrap();
        page.write_file("slova", b"text");
        page.write_file("cizi", b"text");
        let _ = page.app.update(Message::FocusGained);
        let entry = page.extension();
        let broken = Approval::Broken(FileProblem::Damaged);
        assert_eq!(page.app.approval(WASM, &entry), broken);
        assert!(!broken.settled());
        assert!(page.app.approve_message(WASM, &entry).is_none());
        assert_eq!(page.app.waiting_extensions(), None);
        let count = Some("2 soubory rozšíření nejdou spustit".to_owned());
        assert_eq!(page.app.broken_extensions(), count);
        // Soubor bez položky má chybu pod seznamem.
        assert_eq!(
            page.app.unlisted_problems(WASM),
            ["Soubor cizi.wasm je poškozený nebo to není rozšíření."]
        );
        // Ani u pole Otisk, ani podvrženou zprávou.
        page.send(WASM, ListMessage::Toggle(0));
        assert_eq!(page.app.fill_label(WASM, page.form(WASM)), None);
        assert_eq!(
            page.app.form_problem(WASM, page.form(WASM)).as_deref(),
            Some("Soubor slova.wasm je poškozený nebo to není rozšíření.")
        );
        page.send(WASM, ListMessage::FillHash);
        assert!(page.app.prompt.is_none());
        page.send(WASM, approve);
        assert!(page.app.prompt.is_none());
        let hash = page.state(WASM).hashes.as_ref().unwrap()["slova"].clone();
        let name = "slova".to_owned();
        page.send(WASM, ListMessage::Approve { name, hash });
        assert!(page.app.prompt.is_none());
        assert!(page.error().unwrap().contains("je poškozený"));
        assert_eq!(page.shared(), shared);
        // Opravený soubor jde zase schválit.
        page.change_file("nový");
        let _ = page.app.update(Message::FocusGained);
        assert!(page.app.approve_message(WASM, &entry).is_some());
    }

    /// Souhrn položky ve všech kombinacích: říká jen to, co platí, a nic dvakrát.
    #[test]
    fn the_summary_never_repeats_or_contradicts_itself() {
        #[derive(Debug, Clone, Copy)]
        enum File {
            Approved,
            Unapproved,
            Changed,
            Gone,
            Damaged,
            Incompatible,
        }
        use File::{Approved, Changed, Damaged, Gone, Incompatible, Unapproved};
        let file = example_with("soubor");
        let page = Page::new("", "");
        let hash = page.state(WASM).hashes.as_ref().unwrap()["slova"].clone();
        let old = "0".repeat(64);
        // Společné nastavení: `None` = položka v něm není, jinak je-li zapnutá.
        let table = [
            (Approved, Some(true), "čte poznámky"),
            (
                Approved,
                Some(false),
                "vypnuté ve společném nastavení, po zapnutí: čte poznámky",
            ),
            (Approved, None, "bez oprávnění"),
            (
                Unapproved,
                Some(true),
                "neschválený soubor, oprávnění teď neplatí (čte poznámky)",
            ),
            (
                Unapproved,
                Some(false),
                "vypnuté ve společném nastavení, neschválený soubor, po schválení a zapnutí: čte poznámky",
            ),
            (
                Changed,
                Some(true),
                "otisk nesouhlasí, oprávnění teď neplatí (čte poznámky)",
            ),
            (
                Changed,
                Some(false),
                "vypnuté ve společném nastavení, otisk nesouhlasí, po schválení a zapnutí: čte poznámky",
            ),
            (
                Gone,
                Some(true),
                "soubor chybí, oprávnění teď neplatí (čte poznámky)",
            ),
            (
                Gone,
                Some(false),
                "vypnuté ve společném nastavení, soubor chybí, oprávnění teď neplatí (čte poznámky)",
            ),
            (Damaged, Some(true), "poškozený soubor, rozšíření neběží"),
            (
                Damaged,
                Some(false),
                "vypnuté ve společném nastavení, poškozený soubor",
            ),
            (Damaged, None, "poškozený soubor, rozšíření neběží"),
            (
                Incompatible,
                Some(true),
                "soubor pro jinou verzi Samaru, rozšíření neběží",
            ),
        ];
        for (state, global, expected) in table {
            let pinned = match state {
                Unapproved => String::new(),
                Changed => format!("sha256 = \"{old}\"\n"),
                _ => format!("sha256 = \"{hash}\"\n"),
            };
            let shared = global.map_or(String::new(), |on| {
                format!("[extensions.slova]\nenabled = {on}\nread = true\n{pinned}")
            });
            // S oprávněními ve vaultu je souhrn stejný, mluví o nich poznámka pod ním.
            for vault in ["[extensions.slova]\n", "[extensions.slova]\nwrite = true\n"] {
                let mut page = Page::new(&shared, vault);
                match state {
                    Gone => fs::remove_file(page.dir.path().join(".samar/extensions/slova.wasm"))
                        .unwrap(),
                    Damaged => page.write_file("slova", b"text"),
                    Incompatible => page.write_file("slova", b"\0asm\x0d\0\x01\0"),
                    _ => page.write_file("slova", &file),
                }
                let _ = page.app.update(Message::ConfigChanged);
                let case = format!("{state:?} {global:?} {vault}");
                let summary = page.rows(WASM).remove(0);
                assert_eq!(summary, format!("slova – {expected}"), "{case}");
                for word in ["neplatí", "vypnuté", "soubor", "oprávnění", "neběží"] {
                    assert!(summary.matches(word).count() <= 1, "{case}: {summary}");
                }
                let asks = page.app.asks_in_vault(WASM, &page.extension());
                assert_eq!(asks, vault.contains("write"), "{case}");
            }
        }
        // Vypnuté jen ve vaultu.
        let shared = format!("[extensions.slova]\nread = true\nsha256 = \"{hash}\"\n");
        let page = Page::new(&shared, "[extensions.slova]\nenabled = false\n");
        assert_eq!(
            page.rows(WASM),
            ["slova – vypnuté, po zapnutí: čte poznámky"]
        );
    }

    #[test]
    fn the_vault_page_never_writes_permissions_into_the_shared_settings() {
        let hash = "0".repeat(64);
        let shared = format!("[extensions.slova]\nread = true\nsha256 = \"{hash}\"\n");
        let mut page = Page::new(&shared, "");
        // „Zpět“ po odebrání ve společném nastavení počká, až ho stránka zase ukazuje.
        page.setting(SettingsMessage::Scope(Scope::Global));
        page.send(WASM, ListMessage::Remove(0));
        page.setting(SettingsMessage::Scope(Scope::Vault));
        let _ = page.app.update(Message::UndoListItem);
        assert_eq!(page.shared(), "");
        page.setting(SettingsMessage::Scope(Scope::Global));
        let _ = page.app.update(Message::UndoListItem);
        assert_eq!(page.shared(), shared);
        // Text TOML ve vaultu píše jen do vaultu.
        page.setting(SettingsMessage::Scope(Scope::Vault));
        let text = "[extensions.slova]\nwrite = true\n";
        let edit = text_editor::Edit::Paste(std::sync::Arc::new(text.to_owned()));
        page.setting(SettingsMessage::BlockEdit(
            WASM,
            text_editor::Action::Edit(edit),
        ));
        page.setting(SettingsMessage::BlockSave(WASM));
        assert_eq!(page.shared(), shared);
        assert!(page.vault().contains("write = true"));
    }

    #[cfg(unix)]
    #[test]
    fn a_vault_linked_to_the_shared_settings_cannot_change_permissions() {
        let shared = "[extensions.slova]\nread = true\n";
        let user = tempfile::tempdir().unwrap();
        let global = user.path().join("config.toml");
        fs::write(&global, shared).unwrap();
        let dir = vault_dir(&[("a.md", "x")]);
        let _ = fs::remove_dir_all(dir.path().join(".samar"));
        std::os::unix::fs::symlink(user.path(), dir.path().join(".samar")).unwrap();
        let mut app = app();
        app.global_config = Some(global.clone());
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenSettings);
        let mut page = Page { dir, global, app };
        page.send(WASM, ListMessage::Toggle(0));
        page.pick(WASM, "write", "true");
        page.send(WASM, ListMessage::Discard);
        page.send(WASM, ListMessage::Remove(0));
        assert_eq!(page.shared(), shared);
    }

    #[test]
    fn the_first_change_copies_the_shared_list_into_the_vault() {
        let shared = "[[editor.rule]]\nfolder = \"A\"\nmode = \"reading\"\n\n[[editor.rule]]\nfolder = \"B\"\nmode = \"source\"\n";
        let mut page = Page::new(shared, "");
        assert!(page.state(RULE).inherited(RULE));
        page.send(RULE, ListMessage::Toggle(1));
        page.pick(RULE, "mode", "live-preview");
        assert_eq!(page.shared(), shared);
        assert_eq!(page.vault(), shared.replace("source", "live-preview"));
        assert!(!page.state(RULE).inherited(RULE));
        // Odebrané poslední nechá ve vaultu prázdný seznam, společný se nevrátí.
        page.send(RULE, ListMessage::Remove(1));
        page.send(RULE, ListMessage::Remove(0));
        assert!(page.rows(RULE).is_empty());
        assert!(page.vault().contains("rule = []"), "{}", page.vault());
        // Společný vrátí až potvrzený dotaz; Enter ho zruší.
        page.send(RULE, ListMessage::Reset);
        assert_eq!(
            page.app.prompt_enter(),
            Some(crate::app::PromptEnter::Cancel)
        );
        assert!(page.app.reset_list_question(RULE).0.contains("společné"));
        let _ = page.app.update(Message::PromptSubmit);
        assert!(page.app.prompt.is_none() && page.state(RULE).inherited(RULE));
        assert_eq!(page.rows(RULE).len(), 2);
        // Společný seznam se mění jen s „Všechny vaulty“.
        page.setting(SettingsMessage::Scope(Scope::Global));
        page.send(RULE, ListMessage::Remove(0));
        assert_eq!(page.rows(RULE), ["Složka B → Zdroj"]);
        assert!(!page.shared().contains("\"A\""));
        assert!(!page.vault().contains("rule"), "{}", page.vault());
    }

    #[test]
    fn another_vault_gets_its_own_items() {
        let mut page = Page::new("", "");
        let other = vault_dir(&[("x.md", "x")]);
        page.setting(SettingsMessage::Scope(Scope::Other(
            other.path().to_owned(),
        )));
        page.send(RULE, ListMessage::Add);
        page.pick(RULE, "folder", "Deník");
        let file = other.path().join(".samar/config.toml");
        assert!(fs::read_to_string(&file).unwrap().contains("Deník"));
        assert!(page.vault().is_empty());
        // „Zpět“ patří souboru, ze kterého se odebíralo, i po změně rozsahu.
        page.send(RULE, ListMessage::Remove(0));
        page.setting(SettingsMessage::Scope(Scope::Vault));
        let _ = page.app.update(Message::UndoListItem);
        assert!(fs::read_to_string(&file).unwrap().contains("Deník"));
        assert!(page.vault().is_empty() && page.rows(RULE).is_empty());
    }

    #[test]
    fn an_invalid_item_is_asked_about_when_settings_close() {
        let mut page = Page::new("", "");
        page.setting(SettingsMessage::Section("editor"));
        page.send(RULE, ListMessage::Add);
        page.pick(RULE, "mode", "source");
        // Na jinou stránku odejít jde, položka počká.
        page.setting(SettingsMessage::Section("files"));
        page.setting(SettingsMessage::Close);
        let asked = |app: &Samar, after: &After| {
            matches!(&app.prompt, Some(Prompt::UnsavedSettings { what: Unsaved::Item(RULE), next })
                if next == after)
        };
        assert!(asked(&page.app, &After::Close));
        // Uložit ji nejde: Nastavení zůstane a řekne, co chybí.
        let _ = page.app.update(Message::PromptSubmit);
        assert_eq!(page.app.settings.as_ref().unwrap().section, "editor");
        assert_eq!(
            page.form(RULE).error("folder"),
            Some("Složka: vyber složku, nebo vyplň vzor cesty.")
        );
        page.setting(SettingsMessage::Scope(Scope::Global));
        assert!(asked(&page.app, &After::Scope(Scope::Global)));
        let _ = page.app.update(Message::PromptCancel);
        // Platné rozepsané pole zavření uloží samo.
        page.kind(RULE, "pattern", "*.md");
        page.setting(SettingsMessage::Close);
        assert!(page.app.settings.is_none() && page.vault().contains("*.md"));

        let _ = page.app.update(Message::OpenSettings);
        page.send(RULE, ListMessage::Toggle(0));
        page.kind(RULE, "pattern", "");
        page.setting(SettingsMessage::Close);
        page.setting(SettingsMessage::DiscardUnsaved);
        assert!(page.app.settings.is_none() && page.vault().contains("*.md"));
    }

    #[test]
    fn the_text_and_the_form_never_change_at_once() {
        let mut page = Page::new("", "[[editor.rule]]\nfolder = \"A\"\nmode = \"reading\"\n");
        let paste = |text: &str| {
            let edit = text_editor::Edit::Paste(std::sync::Arc::new(text.to_owned()));
            SettingsMessage::BlockEdit(RULE, text_editor::Action::Edit(edit))
        };
        page.send(RULE, ListMessage::Toggle(0));
        page.pick(RULE, "folder", "");
        let text = page.text(RULE);
        page.setting(paste("# x\n"));
        assert_eq!(page.text(RULE), text, "rozepsaná položka text zamkne");
        page.send(RULE, ListMessage::Discard);
        page.setting(paste("# x\n"));
        page.send(RULE, ListMessage::Remove(0));
        assert_eq!(page.rows(RULE).len(), 1, "rozepsaný text zamkne položky");
        page.setting(paste(
            "[[editor.rule]]\nfolder = \"B\"\nmode = \"source\"\n",
        ));
        page.setting(SettingsMessage::BlockSave(RULE));
        assert_eq!(page.rows(RULE), ["Složka B → Zdroj", "Složka A → Čtení"]);
        // A zpátky: změna ve formuláři je hned v textu, komentář zůstal.
        page.send(RULE, ListMessage::Toggle(0));
        page.pick(RULE, "mode", "reading");
        assert!(page.text(RULE).contains("# x") && !page.text(RULE).contains("source"));
        page.setting(paste("nesmysl"));
        page.setting(SettingsMessage::BlockDiscard(RULE));
        assert!(!page.text(RULE).contains("nesmysl"));
        // Ruční změna souboru se nepřepíše položkou, kterou okno drželo.
        let file = page.dir.path().join(".samar/config.toml");
        fs::write(
            &file,
            "[[editor.rule]]\nfolder = \"C\"\nmode = \"source\"\n",
        )
        .unwrap();
        page.pick(RULE, "mode", "live-preview");
        assert!(page.vault().contains("source"));
        let window = page.app.settings.as_ref().unwrap();
        assert!(window.errors[RULE].contains("změnil jinde"));
        page.send(RULE, ListMessage::Discard);
        assert!(
            !page
                .app
                .settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key(RULE)
        );
        assert_eq!(page.rows(RULE), ["Složka C → Zdroj"]);
    }

    #[test]
    fn lists_are_found_by_the_names_of_their_fields() {
        let page = Page::new("", "");
        for (query, block) in [
            ("vzor cesty", RULE),
            ("další znak", STATUS),
            ("vzor cesty", TEMPLATE),
            ("název tlačítka", BUTTON),
            ("otisk souboru", WASM),
        ] {
            let found = page.app.settings_hits(query).iter().any(|group| {
                group.items.iter().any(|(_, hit)| {
                    matches!(hit, crate::app::settings::Hit::Block(own) if own.key == block)
                })
            });
            assert!(found, "{query} → {block}");
        }
    }
}
