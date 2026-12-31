//! Nastavení (Ctrl+,, ADR 0010): generuje se ze schématu voleb jádra a modulů.
//!
//! Vykreslení je v `settings_view.rs`: dialog nad aplikací, vlevo navigace (oddíly aplikace
//! a skupiny modulů, `ModuleGroup`), vpravo stránka s kartami voleb a živý náhled. Tady je stav
//! okna a zprávy.
//!
//! - **Rozsah** („Platí pro“, [`Scope`]): stránka ukazuje hodnoty otevřeného vaultu, jiného
//!   známého vaultu, nebo všech vaultů a na stejné místo zapisuje. Volby jen globální mají vrstvu
//!   pevnou. Zápis do jiného vaultu běžící aplikaci nemění.
//! - **Karty:** volby stránek aplikace jsou rozdělené do pojmenovaných karet ([`CARDS`]).
//! - **Rozepsaná pole:** text a číslo se uloží Enterem, přechodem jinam i zavřením Nastavení.
//!   Neplatná hodnota odchod zastaví a ukáže se u ní chyba.
//! - **Hledání** nerozlišuje diakritiku, slova dotazu hledá zvlášť a prochází volby (i vypnutých
//!   modulů), moduly, oddíly a zkratky.
//!
//! Změna se hned zapíše do `config.toml` přes `toml_edit` a konfigurace se přenačte. Zkratky mají
//! vlastní editor s detekcí kolizí. Seznamové volby (`BLOCKS`) se upravují jako text TOML u voleb
//! oddílu nebo modulu, ke kterému patří.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Task};
use samar_core::settings::{
    Kind, Layers, Setting, Source, Value, lookup, read_table, validate, write_value,
};
use samar_core::{ModuleGroup, Registry, Shortcut, Toggle, Vault, VaultConfig, fold_text};

use super::focus_ring::{DialogFocus, FocusReport, Ring, nearest_offset, neighbours, stop_id};
use super::keyring::SecretState;
use super::list_form::{self, ListMessage, ListState, text_id};
use super::modules::{EXTENSIONS, ModuleToggle, NOTE_TOOLBAR, TASKS, TEMPLATES};
use super::notice::join_messages;
use super::vaults::{KEYWORDS, VaultsMessage, VaultsPage};
use super::{Message, Prompt, Samar, keys};
use crate::editor_view::{Action, EditorState};
use crate::icons::Icon;
use crate::style;

pub(super) use samar_settings::{ALL_MODULES, PREVIEW_NOTE, PREVIEW_SECTIONS, THEME_PREFIX};

/// Oddíly aplikace v navigaci (id, název, ikona). Id a názvy jsou stejné jako ve sdíleném
/// `samar_settings::SECTIONS` (hlídá to test), jen „Plocha Domů“ je tu součástí Obecného
/// ([`MERGED_SECTIONS`]) a [`VAULTS`] je jen na počítači.
pub(super) const SAMAR_SECTIONS: [(&str, &str, Icon); 7] = [
    ("general", "Obecné", Icon::Sliders),
    ("appearance", "Vzhled", Icon::Palette),
    ("editor", "Editor", Icon::PenLine),
    ("files", "Soubory a odkazy", Icon::FolderCog),
    (VAULTS, "Vaulty", Icon::FolderOpen),
    ("keys", "Zkratky", Icon::Keyboard),
    ("about", "O aplikaci", Icon::Info),
];

/// Stránka „O aplikaci“: v navigaci je až dole, za skupinami modulů.
pub(super) const ABOUT: &str = "about";

/// Stránka „Vaulty“: známé vaulty a jejich připojení (`vaults.rs`). Nemá volby ze schématu.
pub(super) const VAULTS: &str = "vaults";

/// Stránky bez „Platí pro“: nic na nich nezávisí na zvoleném rozsahu.
pub(super) const UNSCOPED: [&str; 2] = [ABOUT, VAULTS];

/// Volby dosavadního společného připojení. Čtou se dál (`sync_connections`), ale v Nastavení se
/// neukazují: připojení má každý vault vlastní, na stránce Vaulty.
const SHARED_CONNECTION: [&str; 8] = [
    "sync.url",
    "sync.user",
    "sync.password",
    "sync.allow-http",
    "sync.encrypt",
    "sync.passphrase",
    "sync.interval",
    "sync.settings",
];

/// Karta stránky aplikace: název a volby, které na ní jsou.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Card {
    pub(super) page: &'static str,
    pub(super) title: &'static str,
    /// Klíče voleb a seznamů ([`BLOCKS`]) v pořadí zobrazení; klíč zakončený tečkou je předpona.
    pub(super) keys: &'static [&'static str],
}

impl Card {
    /// Patří volba nebo seznam `key` na tuto kartu?
    pub(super) fn holds(&self, key: &str) -> bool {
        self.keys.iter().any(|own| covers(own, key))
    }
}

/// Odpovídá položka karty (`Card::keys`) klíči volby?
pub(super) fn covers(own: &str, key: &str) -> bool {
    own == key || (own.ends_with('.') && key.starts_with(own))
}

/// Karty stránek aplikace. Každá volba jádra patří právě do jedné (hlídá to test).
pub(super) const CARDS: &[Card] = &[
    Card {
        page: "general",
        title: "Spuštění",
        keys: &[
            samar_settings::RESTORE_KEY,
            samar_settings::STARTUP_KEY,
            "homepage",
        ],
    },
    Card {
        page: "general",
        title: "Okno",
        keys: &["window."],
    },
    Card {
        page: "general",
        title: "Kalendář",
        keys: &[samar_settings::FIRST_WEEKDAY_KEY],
    },
    Card {
        page: "appearance",
        title: "Motiv",
        keys: &["theme.preset"],
    },
    Card {
        page: "appearance",
        title: "Písmo",
        keys: &["theme.font."],
    },
    Card {
        page: "appearance",
        title: "Vlastní barvy",
        keys: &["theme.colors."],
    },
    Card {
        page: "appearance",
        title: "Tagy a zvýraznění textu",
        keys: &["formatting.", "theme.highlight."],
    },
    Card {
        page: "appearance",
        title: "Efekty a ikony motivu",
        keys: &["theme.effects.", "theme.skin."],
    },
    Card {
        page: "appearance",
        title: "Boční panely",
        keys: &["panels."],
    },
    Card {
        page: "appearance",
        title: "Pohyb a bubliny",
        keys: &[
            samar_settings::REDUCE_MOTION,
            samar_settings::TIP_DELAY,
            samar_settings::TIP_SHORTCUTS,
        ],
    },
    Card {
        page: "appearance",
        title: "Vykreslování",
        keys: &[samar_settings::ANTIALIASING_KEY],
    },
    Card {
        page: "editor",
        title: "Psaní",
        keys: &[
            "editor.mode",
            "editor.indent",
            "editor.wrap",
            "editor.line-numbers",
        ],
    },
    Card {
        page: "editor",
        title: "Šířka a ukládání",
        keys: &["editor.line-width", "editor.autosave-delay"],
    },
    Card {
        page: "editor",
        title: "Režim podle složky",
        keys: &["editor.rule"],
    },
    Card {
        page: "files",
        title: "Nové poznámky",
        keys: &["new-notes.location", "new-notes.folder"],
    },
    Card {
        page: "files",
        title: "Strom souborů",
        keys: &["tree."],
    },
    Card {
        page: "files",
        title: "Odkazy",
        keys: &["new-notes.link-format", "new-notes.link-path"],
    },
    Card {
        page: "files",
        title: "Přílohy a obrázky",
        keys: &["attachments.folder", "images.network"],
    },
    Card {
        page: "files",
        title: "Index a mazání",
        keys: &["index.exclude", "files.delete-to"],
    },
];

/// Čím se stránka hledá vedle svého názvu a názvů karet: fráze ze začátků slov bez diakritiky.
/// Dotaz musí trefit všechna slova fráze.
const SYNONYMS: [(&str, &[&str]); 2] = [
    (
        "appearance",
        &[
            "motiv",
            "tema",
            "tmav",
            "svetl",
            "barv",
            "dark",
            "light",
            "vzhled motiv",
            "tmav motiv",
            "svetl motiv",
            "tmav rezim",
            "svetl rezim",
            "tmav tema",
            "svetl tema",
        ],
    ),
    (
        VAULTS,
        &[
            "webdav",
            "synchroni",
            "odpoj",
            "pripoj",
            "smaz vault",
            "zrus vault",
            "odeb vault",
            "odstran vault",
            "odpoj vault",
            "pripoj vault",
            "pripoj webdav",
        ],
    ),
];

/// Jak se ještě říká volbám (začátek klíče, slova pro hledání).
const OPTION_SYNONYMS: &[(&str, &str)] = &[
    ("theme.colors.", "vlastní barvy barva color theme hex"),
    ("theme.colors.surface", "plocha pozadí panelu dialog"),
    ("theme.colors.bars", "tab stavový řádek toolbar"),
    ("theme.colors.border", "rámeček linka oddělovač"),
    (
        "theme.colors.accent",
        "barva zvýraznění odkazy akcent accent",
    ),
    ("theme.colors.on_accent", "text na zvýraznění"),
    (
        "theme.highlight.",
        "zvýraznění highlight zvýrazňovač paleta barva",
    ),
    ("theme.effects.", "efekt animace ufo skin"),
    ("theme.skin.", "skin ikona ufo obrázky"),
    ("window.", "okno rozměry velikost poloha window"),
    ("panels.", "postranní boční sidebar panel"),
    (
        samar_settings::ANTIALIASING_KEY,
        "msaa antialiasing grafika zubaté",
    ),
    (
        samar_settings::FIRST_WEEKDAY_KEY,
        "kalendář pondělí neděle sobota začátek týdne",
    ),
    ("tree.", "seřadit třídit abeceda datum strom složky sort"),
    (samar_settings::TASK_VIEW_KEY, "kanban seznam měsíc agenda"),
    (samar_settings::TASK_FILTER_KEY, "nehotové dnes po termínu"),
];

/// Slova, podle kterých se volba `key` najde vedle názvu a popisu.
fn option_synonyms(key: &str) -> String {
    OPTION_SYNONYMS
        .iter()
        .filter(|(own, _)| covers(own, key))
        .map(|(_, words)| *words)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Odpovídá dotaz některé frázi stránky ze [`SYNONYMS`]?
fn is_synonym(page: &str, words: &[String]) -> bool {
    // Po dvou písmenech by se nabízela stránka téměř ke všemu.
    let same = |word: &str, stem: &str| {
        word.starts_with(stem) || (word.chars().count() > 2 && stem.starts_with(word))
    };
    SYNONYMS
        .iter()
        .filter(|(own, _)| *own == page)
        .flat_map(|(_, phrases)| *phrases)
        .any(|phrase| {
            let stems: Vec<&str> = phrase.split(' ').collect();
            stems
                .iter()
                .all(|stem| words.iter().any(|word| same(word, stem)))
                && words
                    .iter()
                    .all(|word| stems.iter().any(|stem| same(word, stem)))
        })
}

/// Oddíly schématu, které jsou v navigaci na počítači součástí jiného: oddíl a kam patří.
const MERGED_SECTIONS: [(&str, &str); 1] = [("home", "general")];

/// Volby, u kterých nenastavená hodnota znamená něco jiného než výslovně zvolená výchozí
/// (řídí se Obsidianem nebo vybranou poznámkou): zápis jde odebrat, i když se rovná výchozí.
const UNSET_DIFFERS: [&str; 4] = [
    "startup",
    "new-notes.location",
    "new-notes.link-format",
    "new-notes.link-path",
];

/// Volba se seznamem položek: formulář (`list_form`) a pod ním text TOML.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub(super) key: &'static str,
    /// Oddíl aplikace nebo modul, u jehož voleb se blok ukazuje.
    pub(super) section: &'static str,
    pub(super) label: &'static str,
    pub(super) description: &'static str,
    /// Ukázka zápisu pro úpravu jako TOML.
    pub(super) example: &'static str,
}

/// Seznamové volby. Každá je u voleb, ke kterým věcně patří, za volbami ze schématu.
pub(super) const BLOCKS: &[Block] = &[
    Block {
        key: "editor.rule",
        section: "editor",
        label: "Režim editoru podle složky",
        description: "Ve kterém režimu se otevřou poznámky ve složce nebo podle vzoru cesty. Platí první pravidlo, které poznámce odpovídá.",
        example: "[[editor.rule]]\nfolder = \"Deník\"\nmode = \"reading\"",
    },
    Block {
        key: "tasks.status",
        section: TASKS,
        label: "Vlastní stavy úkolů",
        description: "Další znaky mezi závorkami úkolu, např. [/] pro rozpracovaný.",
        example: "[[tasks.status]]\nsymbol = \"/\"\nname = \"Rozpracováno\"\nkind = \"in-progress\"",
    },
    Block {
        key: "templates.rule",
        section: TEMPLATES,
        label: "Šablona podle složky",
        description: "Ze které šablony vznikne nová poznámka ve složce nebo podle vzoru cesty. Platí první pravidlo, které poznámce odpovídá.",
        example: "[[templates.rule]]\nfolder = \"Projekty\"\ntemplate = \"Projekt\"",
    },
    Block {
        key: "toolbar.item",
        section: NOTE_TOOLBAR,
        label: "Tlačítka lišty poznámky",
        description: "Tlačítka lišty nad poznámkou: spustí příkaz, vloží text, nebo otevře poznámku.",
        example: "[[toolbar.item]]\naction = \"save\"\nlabel = \"Uložit\"",
    },
    Block {
        key: "extensions",
        section: EXTENSIONS,
        label: "Oprávnění rozšíření",
        description: "Co smí rozšíření ze složky .samar/extensions. Oprávnění platí jen z nastavení pro všechny vaulty a jen pro schválený soubor; vault může rozšíření vypnout.",
        example: "[extensions.slova]\nread = true\nsha256 = \"otisk souboru\"",
    },
];

/// Popisky akcí jádra, které nemají příkaz v paletě.
const CORE_LABELS: [(&str, &str); 5] = [
    ("command-palette", "Paleta příkazů"),
    ("select-next", "Editor: vybrat další výskyt"),
    ("find-next", "Hledat další"),
    ("find-previous", "Hledat předchozí"),
    ("settings", "Nastavení…"),
];

/// Volby jádra jsou ve sdíleném schématu (`samar-settings`), stejné na Androidu.
pub(crate) use samar_settings::{core_schema, images_network_setting, line_numbers_setting};

/// Pro co nastavení platí: odkud se hodnoty čtou a kam se změny zapisují.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Scope {
    /// Otevřený vault; změny se hned projeví v aplikaci.
    #[default]
    Vault,
    /// Všechny vaulty (globální `config.toml`).
    Global,
    /// Jiný známý vault (jeho složka), aniž by se otevřel.
    Other(PathBuf),
}

/// Co chtěl uživatel udělat, když ho zastavil dotaz na neuložené údaje ([`Unsaved`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum After {
    /// Zavřít Nastavení.
    Close,
    /// Zavřít jen formulář připojení.
    CloseForm,
    /// Otevřít formulář připojení jiného vaultu.
    Connect(PathBuf),
    /// Otevřít formulář připojení kalendáře pro úkoly.
    ConnectCalendar(PathBuf),
    /// Přepnout „Platí pro“.
    Scope(Scope),
    /// Otevřít jiný vault.
    Open(PathBuf),
    /// Založit vault ve složce a otevřít ho.
    Create(PathBuf),
    /// Otevřít ukázkový vault.
    OpenSample,
    /// Zavřít celou aplikaci.
    Exit,
}

/// Rozepsané údaje, které se neukládají samy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unsaved {
    /// Formulář připojení (WebDAV nebo kalendář pro úkoly).
    Connection,
    /// Text TOML seznamové volby ([`BLOCKS`]).
    Block(&'static str),
    /// Položka seznamové volby rozepsaná ve formuláři.
    Item(&'static str),
}

impl Unsaved {
    /// Otázka dialogu a vysvětlení.
    pub(crate) fn question(self) -> (String, &'static str) {
        let label = |key: &'static str| {
            BLOCKS
                .iter()
                .find(|block| block.key == key)
                .map_or(key, |block| block.label)
        };
        match self {
            Self::Item(key) => (
                format!("Položka seznamu „{}“ není uložená", label(key)),
                "Rozepsaná položka ještě nemá správně vyplněná všechna pole.",
            ),
            Self::Connection => (
                "Připojení není uložené".to_owned(),
                "Údaje ve formuláři připojení se změnily a ještě se neuložily.",
            ),
            Self::Block(key) => (
                format!("Seznam „{}“ není uložený", label(key)),
                "Text seznamu se změnil a ještě se neuložil.",
            ),
        }
    }

    /// Zpráva tlačítka „Zahodit“.
    pub(crate) fn discard(self) -> Message {
        Message::Settings(SettingsMessage::DiscardUnsaved)
    }
}

/// Nejdelší název vaultu v nabídce „Platí pro“ (znaky); delší se zkrátí uprostřed.
const SCOPE_NAME_MAX: usize = 26;

/// Zkrátí dlouhý název výpustkou uprostřed: začátek i konec odlišují podobné názvy a cesty.
fn shorten(name: &str) -> String {
    let count = name.chars().count();
    if count <= SCOPE_NAME_MAX {
        return name.to_owned();
    }
    let tail = (SCOPE_NAME_MAX - 1) / 2;
    let head = SCOPE_NAME_MAX - 1 - tail;
    let start: String = name.chars().take(head).collect();
    let end: String = name.chars().skip(count - tail).collect();
    format!("{}…{}", start.trim_end(), end.trim_start())
}

/// Položka nabídky „Platí pro“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ScopeItem {
    pub(super) scope: Scope,
    pub(super) label: String,
}

impl std::fmt::Display for ScopeItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Nabídka „Platí pro“: otevřený vault, další známé vaulty a všechny vaulty. Stejně pojmenované
/// složky se rozliší nadřazenou složkou, a když ani ta nestačí, celou cestou.
fn scope_items(open: Option<&Path>, others: &[PathBuf]) -> Vec<ScopeItem> {
    let name = |path: &Path| {
        path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let with_parent = |path: &Path| match path.parent().and_then(Path::file_name) {
        Some(parent) => format!("{}/{}", parent.to_string_lossy(), name(path)),
        None => path.display().to_string(),
    };
    let all: Vec<&Path> = open
        .into_iter()
        .chain(others.iter().map(PathBuf::as_path))
        .collect();
    let label = |path: &Path| {
        let unique = |form: &dyn Fn(&Path) -> String| {
            let own = form(path);
            (all.iter().filter(|other| form(other) == own).count() == 1).then_some(own)
        };
        unique(&name)
            .or_else(|| unique(&with_parent))
            .unwrap_or_else(|| path.display().to_string())
    };
    let open = open.map(|path| ScopeItem {
        scope: Scope::Vault,
        label: format!("{} (otevřený)", shorten(&label(path))),
    });
    let others = others.iter().map(|path| ScopeItem {
        scope: Scope::Other(path.clone()),
        label: shorten(&label(path)),
    });
    open.into_iter()
        .chain(others)
        .chain([ScopeItem {
            scope: Scope::Global,
            label: "Všechny vaulty".to_owned(),
        }])
        .collect()
}

/// Nastavení jiného vaultu, než je otevřený ([`Scope::Other`]).
#[derive(Debug)]
pub(super) struct OtherVault {
    pub(super) vault: Vault,
    layers: Layers,
    /// Moduly podle `[modules]` tohoto vaultu; běžící aplikace se jimi neřídí.
    modules: Registry,
}

impl OtherVault {
    /// Načte nastavení vaultu stejnou cestou jako otevřený vault (`Workspace`).
    fn load(path: &Path, global: Option<&Path>) -> Result<Self, String> {
        let vault = Vault::open(path).map_err(|error| error.to_string())?;
        let (config, layers, _) = VaultConfig::load_layered(global, &vault);
        let mut modules = super::modules::registry();
        modules.configure(&config.modules().0);
        Ok(Self {
            vault,
            layers,
            modules,
        })
    }
}

/// Klíč, pod kterým je v `SettingsWindow::errors` chyba načtení zvoleného vaultu.
pub(super) const SCOPE_ERROR: &str = "scope";

/// Jak dlouho odkaz „Kopírovat cestu“ potvrzuje, že cesta je ve schránce.
pub(super) const COPIED_FOR: Duration = Duration::from_secs(2);

/// Zpráva okna Nastavení.
///
/// Zprávy, které opouštějí rozepsané pole, ho nejdřív uloží (`Samar::settings_message`).
#[derive(Debug, Clone)]
pub(crate) enum SettingsMessage {
    Close,
    /// Esc: zavře nabídku, vymaže hledání, zavře formulář připojení, v malém okně se vrátí na oddíly, nebo zavře Nastavení.
    Escape,
    /// Oddíl aplikace, skupina modulů, nebo modul (otevře jeho skupinu a rozbalí ho).
    Section(&'static str),
    Search(String),
    Scope(Scope),
    /// Rozepsaný text pole (text, číslo).
    Draft(&'static str, String),
    /// Potvrzení pole (Enter).
    Commit(&'static str),
    /// Pole ztratilo klávesnici: rozepsaná hodnota se uloží.
    Blur(&'static str),
    /// Zahodí rozepsanou (neplatnou) hodnotu pole.
    Discard(&'static str),
    /// Okamžitá změna (zaškrtávátko, výběr).
    Set(&'static str, Value),
    /// Návrat k výchozí hodnotě (odebrání ze souboru). U tajné volby se nejdřív zeptá.
    Reset(&'static str),
    /// Zjistí znovu, jestli je tajná volba uložená; zamčenou klíčenku nechá odemknout.
    SecretCheck(&'static str),
    /// Úprava textu seznamové volby (`BLOCKS`) a její uložení.
    BlockEdit(&'static str, iced::widget::text_editor::Action),
    BlockSave(&'static str),
    /// Zahodí rozepsaný text seznamové volby.
    BlockDiscard(&'static str),
    /// Formulář seznamové volby.
    List(&'static str, ListMessage),
    /// Tlačítko „Zahodit“ v dotazu na neuložené údaje.
    DiscardUnsaved,
    /// Vrátí zkratku akce o vrstvu níž (společná, nebo výchozí).
    KeyReset(&'static str),
    /// Text filtru stránky Zkratky.
    KeyFilter(String),
    /// Nahranou zkratku, kterou už má jiný příkaz, přesto použít, nebo zahodit.
    KeyForce,
    KeyCancel,
    /// Názvy písem v systému, přečtené na pozadí.
    Fonts(Vec<String>),
    /// Odebere zapnutí modulu ze zvolené vrstvy; pak platí společné, nebo výchozí.
    ModuleReset(&'static str),
    /// Nahrát zkratku akce stiskem (UX-06).
    KeyRecord(&'static str),
    Module(&'static str, bool),
    /// Rozbalí nebo sbalí volby modulu.
    Expand(&'static str),
    /// Rozbalovací seznam volby se otevřel (`true`) nebo zavřel.
    Menu(bool),
    /// Vymaže hledání a vrátí klávesnici do jeho pole.
    SearchClear,
    /// Enter v poli hledání: přejde na první výsledek.
    SearchSubmit,
    /// Přejde na oddíl volby `key` a zvýrazní ji (výsledek hledání).
    Goto(&'static str),
    /// Předchozí (`-1`) nebo další (`1`) oddíl navigace (šipky).
    MoveSection(i8),
    /// Krok číselné volby o `i64` (tlačítka − a +).
    Step(&'static str, i64),
    /// Akce widgetu živého náhledu (změna velikosti, posun); úpravy textu se ignorují.
    Preview(Action),
    /// Malé okno (telefon): ukázat seznam oddílů místo voleb.
    ShowNav,
    /// Stránka Vaulty.
    Vaults(VaultsMessage),
    /// Klik dal zastávce kruhu fokusu fokus (`true`), nebo jí ho vzal.
    RingPressed(iced::widget::Id, bool),
    /// Fokus se přesunul klávesnicí nebo programem.
    RingMoved(FocusReport),
    /// Klávesa po kliku ukázala rámeček fokusu.
    RingShown,
}

/// Kam se má po překreslení posunout obsah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScrollTarget {
    Top,
    /// Na řádek zvýrazněné volby nebo modulu, jen když není celý vidět, a co nejméně.
    Focus,
    /// Totéž na jiné stránce: počítá se od jejího začátku.
    Jump,
    /// Na celou rozbalenou položku seznamu ([`open_item_id`]).
    Item,
}

/// Poslední změna pole psaním: umí vrátit znak, který pole vložilo zároveň se zkratkou.
#[derive(Debug, Clone)]
struct Typed {
    key: &'static str,
    before: Option<String>,
}

/// Nahraná zkratka, kterou už mají jiné příkazy. Neuloží se, dokud ji uživatel nepotvrdí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct KeyClash {
    pub(super) action: &'static str,
    pub(super) shortcut: String,
    pub(super) others: Vec<&'static str>,
    /// Zkratka není nahraná, vrací se jí po odebrání vlastního zápisu.
    pub(super) reset: bool,
}

/// Stav otevřeného okna.
#[derive(Debug, Default)]
pub(crate) struct SettingsWindow {
    /// Id stránky: oddíl aplikace, nebo skupina modulů.
    pub(super) section: &'static str,
    pub(super) search: String,
    pub(super) scope: Scope,
    /// Nabídka „Platí pro“; sestaví se při otevření, ať se při kreslení nesahá na disk.
    pub(super) scopes: Vec<ScopeItem>,
    /// Načtený jiný vault, je-li zvolený ([`Scope::Other`]).
    pub(super) other: Option<OtherVault>,
    /// Globální vrstva, když není otevřený žádný vault.
    global: Layers,
    pub(super) drafts: HashMap<&'static str, String>,
    pub(super) errors: HashMap<&'static str, String>,
    typed: Option<Typed>,
    /// Akce, jejíž zkratka se právě nahrává stiskem.
    pub(super) recording: Option<&'static str>,
    /// Proč poslední stisk při nahrávání zkratkou být nemůže.
    pub(super) key_hint: Option<String>,
    /// Složky, poznámky, šablony a slovníky pro nabídky.
    pub(super) catalog: super::pickers::Catalog,
    /// Moduly podle společného nastavení („Platí pro: Všechny vaulty“).
    pub(super) shared_modules: Option<Registry>,
    /// Nahraná zkratka, která čeká na potvrzení.
    pub(super) key_clash: Option<KeyClash>,
    /// Filtr stránky Zkratky.
    pub(super) key_filter: String,
    /// Volba, modul nebo akce zvýrazněná po přechodu odjinud.
    pub(super) focus: Option<&'static str>,
    /// Pole s neplatnou hodnotou, které zastavilo odchod nebo zavření; do opravy to vysvětluje.
    pub(super) blocked: Option<&'static str>,
    /// Posun obsahu, provede se po překreslení.
    pub(super) scroll: Option<ScrollTarget>,
    /// Text seznamových voleb, jak je v souboru; jiný text v poli je rozepsaný.
    block_base: HashMap<&'static str, String>,
    /// Položky seznamových voleb a jejich formuláře.
    pub(super) lists: HashMap<&'static str, ListState>,
    /// Vrátit klávesnici do pole hledání.
    refocus: bool,
    /// Prvek ovládaný klávesnicí (`focus_ring`).
    pub(super) ring: Ring,
    /// Nad oknem se otevřel dialog: žádné pole nesmí dál brát klávesy.
    pub(super) blur: bool,
    /// Je otevřený rozbalovací seznam některé volby?
    pub(super) menu_open: bool,
    /// Roste, když má Esc nebo Tab zavřít rozbalovací seznam bez výběru.
    pub(super) menu_epoch: usize,
    /// Malé okno (telefon): místo voleb je vidět seznam oddílů.
    pub(super) nav_open: bool,
    /// Stránka Vaulty: známé vaulty a formulář připojení.
    pub(super) vaults: VaultsPage,
    /// Co o tajných volbách řekla klíčenka; čitelnou hodnotu v souboru přidá
    /// `Samar::option_secret`.
    pub(super) secrets: BTreeMap<&'static str, SecretState>,
    /// Právě zkopírovaná cesta a do kdy to její odkaz potvrzuje.
    pub(super) copied: Option<(String, Instant)>,
    /// Hlášky zavřené křížkem: totéž varování k nastavení se po dalším načtení znovu neukáže.
    pub(super) dismissed: BTreeSet<String>,
    /// Živý náhled: ukázková poznámka v editoru aplikace (režim čtení nebo zdroj).
    pub(super) preview: Option<EditorState>,
    /// Písmo a velikost, se kterými náhled vznikl (při změně se postaví znovu).
    preview_font: Option<(iced::Font, f32)>,
}

impl SettingsWindow {
    /// Pole `key` už nemá rozepsanou hodnotu ani chybu. Zastavilo-li odchod, přestane být
    /// zvýrazněné.
    fn settled(&mut self, key: &'static str) {
        self.errors.remove(key);
        self.drafts.remove(key);
        if self.blocked == Some(key) {
            self.blocked = None;
            self.focus.take_if(|focus| *focus == key);
        }
    }
}

/// Co si Nastavení pamatuje do konce běhu aplikace.
#[derive(Debug)]
pub(crate) struct SettingsMemory {
    pub(super) section: &'static str,
    /// Moduly s rozbalenými volbami.
    pub(super) expanded: BTreeSet<&'static str>,
    /// Písma v systému pro nabídku; `None` = ještě se čtou.
    pub(super) fonts: Option<Vec<super::pickers::PickItem>>,
}

impl Default for SettingsMemory {
    fn default() -> Self {
        Self {
            section: "general",
            expanded: BTreeSet::new(),
            fonts: None,
        }
    }
}

/// Hodnota volby v rozsahu, který stránka ukazuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OptionState {
    pub(super) value: Value,
    /// Zvolená vrstva má vlastní zápis volby.
    pub(super) own: bool,
    /// Hodnotu vault dědí ze společného nastavení.
    pub(super) inherited: bool,
    /// Pohled „Všechny vaulty“: hodnota, kterou si volbu přepsal tento vault.
    pub(super) vault_value: Option<Value>,
    pub(super) reset: Option<ResetKind>,
}

/// Co udělá odebrání zápisu volby ze zvolené vrstvy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResetKind {
    Default,
    /// Začne platit hodnota společná všem vaultům.
    Shared,
    /// Hodnota je výchozí, ale nenastavená volba znamená něco jiného ([`UNSET_DIFFERS`]).
    Unset,
    /// Začne platit, co určuje motiv.
    Theme,
}

/// Nalezená položka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Hit {
    Module(&'static str),
    Setting(Setting),
    /// Seznamová volba ([`BLOCKS`]).
    Block(&'static Block),
    /// Akce s klávesovou zkratkou.
    Key(&'static str),
}

/// Výsledky hledání na jedné stránce Nastavení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HitGroup {
    pub(super) page: &'static str,
    /// Shoda v názvu stránky, je-li.
    page_rank: Option<u8>,
    /// Položky od nejlepší shody.
    pub(super) items: Vec<(u8, Hit)>,
}

impl HitGroup {
    /// Jen klávesové zkratky, které dotaz našel podle akce. Patří až za stránky a volby.
    fn only_shortcuts(&self) -> bool {
        self.page == "keys" && self.page_rank.is_none()
    }

    fn best(&self) -> u8 {
        self.items
            .first()
            .map(|(rank, _)| *rank)
            .into_iter()
            .chain(self.page_rank)
            .min()
            .unwrap_or(u8::MAX)
    }
}

/// Jak dobře položka odpovídá slovům dotazu (bez diakritiky a velikosti písmen): 0 = přesně
/// název, 1 = všechna slova v názvu, 2 = jinde; `None` = některé slovo chybí. Okolí (`context`,
/// název modulu volby) slova doplní, ale samo položku nenajde.
fn match_rank(words: &[String], name: &str, texts: &[&str], context: &str) -> Option<u8> {
    let name = fold_text(name);
    if name == words.join(" ") {
        return Some(0);
    }
    if words.iter().all(|word| name.contains(word.as_str())) {
        return Some(1);
    }
    let texts: Vec<String> = texts.iter().map(|text| fold_text(text)).collect();
    let context = fold_text(context);
    let own = |word: &String| {
        name.contains(word.as_str()) || texts.iter().any(|text| text.contains(word.as_str()))
    };
    (words.iter().any(own)
        && words
            .iter()
            .all(|word| own(word) || context.contains(word.as_str())))
    .then_some(2)
}

/// Slova dotazu bez diakritiky a velikosti písmen.
fn query_words(query: &str) -> Vec<String> {
    query.split_whitespace().map(fold_text).collect()
}

/// Možnost rozbalovací nabídky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChoiceItem {
    pub(super) value: &'static str,
    pub(super) label: &'static str,
}

/// Od této šířky stránky jsou zkratky ve dvou sloupcích.
const KEY_COLUMNS_MIN: f32 = 700.0;

/// Popisek kapsle, dokud se čeká na stisk.
pub(super) const KEY_WAITS: &str = "Stiskni zkratku…";

impl std::fmt::Display for ChoiceItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

impl Samar {
    /// Celé schéma: jádro a všechny moduly, i vypnuté (jejich volby jde nastavit předem).
    pub(crate) fn schema(&self) -> Vec<Setting> {
        let mut schema = core_schema();
        schema.extend(self.modules.all_settings().cloned());
        schema
    }

    /// Schéma bez voleb, které v Nastavení nemají řádek ([`SHARED_CONNECTION`]).
    pub(super) fn shown_schema(&self) -> Vec<Setting> {
        let mut schema = self.schema();
        schema.retain(|setting| !SHARED_CONNECTION.contains(&setting.key));
        schema
    }

    pub(super) fn open_settings(&mut self) -> Task<Message> {
        self.overlay = None;
        self.task_dialog = None;
        // Otevřené Nastavení si nechá oddíl a rozepsané hodnoty.
        if self.settings.is_none() {
            let section = self.settings_memory.section;
            let scopes = self.scope_choices();
            self.settings = Some(SettingsWindow {
                section,
                scopes,
                scope: if self.workspace.is_some() {
                    Scope::Vault
                } else {
                    Scope::Global
                },
                nav_open: true,
                ..SettingsWindow::default()
            });
            self.refresh_settings_layers();
            self.refresh_catalog();
            self.reload_blocks();
            if section == VAULTS {
                self.refresh_vaults();
            }
        }
        self.check_secret_options();
        self.editor.set_suspended(true);
        Task::batch([
            iced::widget::operation::focus(search_id()),
            self.load_font_names(),
        ])
    }

    /// Tajné volby, které může zvolená stránka nebo hledání ukázat a jejichž stav se ještě
    /// nezjišťoval.
    pub(super) fn unknown_secret_options(&self) -> Vec<&'static str> {
        let Some(window) = &self.settings else {
            return Vec::new();
        };
        let mut keys = crate::secrets::SECRET_KEYS.to_vec();
        keys.retain(|key| !SHARED_CONNECTION.contains(key) && !window.secrets.contains_key(key));
        if keys.is_empty() || !window.search.trim().is_empty() {
            return keys;
        }
        let schema = self.schema();
        keys.retain(|key| {
            schema
                .iter()
                .any(|s| s.key == *key && self.page_of(s.section) == Some(window.section))
        });
        keys
    }

    /// Je řádek volby `key` na zvolené stránce nebo ve výsledcích hledání?
    pub(super) fn option_shown(&self, key: &str) -> bool {
        let Some(window) = &self.settings else {
            return false;
        };
        if !window.search.trim().is_empty() {
            return self.settings_hits(&window.search).iter().any(|group| {
                let mut hits = group.items.iter();
                hits.any(|(_, hit)| matches!(hit, Hit::Setting(s) if s.key == key))
            });
        }
        let schema = self.shown_schema();
        let Some(setting) = schema.iter().find(|s| s.key == key) else {
            return false;
        };
        let section = setting.section;
        self.page_of(section) == Some(window.section)
            && (self.modules.manifest(section).is_none()
                || self.module_open(window, section, &schema))
    }

    /// Nabídka „Platí pro“: otevřený vault, známé vaulty, které na disku jsou, a všechny vaulty.
    fn scope_choices(&self) -> Vec<ScopeItem> {
        let open = self.workspace.as_ref().map(|ws| ws.vault().root());
        let others: Vec<PathBuf> = self
            .recent
            .paths()
            .iter()
            .filter(|path| Some(path.as_path()) != open && path.is_dir())
            .cloned()
            .collect();
        scope_items(open, &others)
    }

    /// Globální `config.toml`: podle otevřeného vaultu, bez něj ten, se kterým se vaulty otevírají.
    fn global_file(&self) -> Option<PathBuf> {
        match &self.workspace {
            Some(workspace) => workspace.config_files().0.map(ToOwned::to_owned),
            None => self.global_config.clone(),
        }
    }

    /// Znovu načte vrstvy, které nedrží otevřený vault: jiný zvolený vault a bez vaultu globální
    /// soubor. Nejde-li jiný vault přečíst, okno se vrátí k výchozímu rozsahu a řekne proč.
    pub(super) fn refresh_settings_layers(&mut self) {
        let global = self.global_file();
        let opened = self.workspace.is_some();
        let shared = self
            .workspace
            .as_ref()
            .map(|workspace| samar_core::module_flags(&workspace.layers().global));
        let Some(window) = &mut self.settings else {
            return;
        };
        window.global = Layers {
            global: global
                .as_deref()
                .filter(|_| !opened)
                .and_then(|file| read_table(file).ok())
                .unwrap_or_default(),
            vault: toml::Table::new(),
        };
        let flags = shared.unwrap_or_else(|| samar_core::module_flags(&window.global.global));
        let mut modules = super::modules::registry();
        modules.configure(&flags);
        window.shared_modules = Some(modules);
        window.other = None;
        let Scope::Other(path) = &window.scope else {
            return;
        };
        match OtherVault::load(path, global.as_deref()) {
            Ok(other) => window.other = Some(other),
            Err(error) => {
                window.scope = if opened { Scope::Vault } else { Scope::Global };
                // Rozepsané hodnoty patřily jinému vaultu, do tohoto se zapsat nesmí.
                window.drafts.clear();
                window.errors.clear();
                window.errors.insert(SCOPE_ERROR, error);
                self.reload_blocks();
            }
        }
    }

    /// Pod otevřeným Nastavením se otevřel vault: okno ukáže jeho nastavení.
    pub(super) fn settings_vault_opened(&mut self) {
        let scopes = self.scope_choices();
        let Some(window) = &mut self.settings else {
            return;
        };
        window.scope = Scope::Vault;
        window.scopes = scopes;
        window.drafts.clear();
        window.errors.clear();
        let vaults = window.section == VAULTS;
        self.refresh_settings_layers();
        self.refresh_catalog();
        self.reload_blocks();
        if vaults {
            self.refresh_vaults();
        }
    }

    /// Vault zmizel ze seznamu známých: nabídka „Platí pro“ ho už nenabízí, a ukazovalo-li okno
    /// právě jeho nastavení, vrátí se k výchozímu rozsahu.
    pub(super) fn settings_vault_forgotten(&mut self, vault: &Path) {
        let scopes = self.scope_choices();
        let opened = self.workspace.is_some();
        let Some(window) = &mut self.settings else {
            return;
        };
        window.scopes = scopes;
        if matches!(&window.scope, Scope::Other(path) if path == vault) {
            let scope = if opened { Scope::Vault } else { Scope::Global };
            self.settings_message(SettingsMessage::Scope(scope));
        }
    }

    /// Vrstvy nastavení, ze kterých rozsah `scope` čte hodnoty.
    pub(super) fn layers_for(&self, scope: &Scope) -> Option<&Layers> {
        let window = self.settings.as_ref();
        match scope {
            Scope::Other(_) => window?.other.as_ref().map(|other| &other.layers),
            Scope::Vault | Scope::Global => self
                .workspace
                .as_ref()
                .map(crate::workspace::Workspace::layers)
                .or_else(|| window.map(|window| &window.global)),
        }
    }

    /// Moduly, které stránka ukazuje: jiného vaultu nebo společného nastavení, je-li zvolené,
    /// jinak běžící aplikace.
    pub(super) fn shown_modules(&self) -> &Registry {
        self.settings
            .as_ref()
            .and_then(|window| match window.scope {
                Scope::Vault => None,
                Scope::Global => window.shared_modules.as_ref(),
                Scope::Other(_) => window.other.as_ref().map(|other| &other.modules),
            })
            .unwrap_or(&self.modules)
    }

    /// Zapnutí modulu zapsané ve vaultu a ve společném nastavení (vrstvy zvoleného rozsahu).
    pub(super) fn module_layers(&self, id: &str) -> (Option<bool>, Option<bool>) {
        let scope = self.settings_scope();
        let flag = |table: &toml::Table| samar_core::module_flags(table).get(id).copied();
        self.layers_for(&scope).map_or((None, None), |layers| {
            (flag(&layers.vault), flag(&layers.global))
        })
    }

    /// Zkratka Nastavení (Ctrl+,) v otevřeném Nastavení ho zavře. `typed` = stisk zároveň
    /// zpracovalo textové pole, a vložilo si tedy znak zkratky; ten se do hodnoty nepočítá.
    pub(super) fn settings_shortcut(&mut self, typed: bool) -> Task<Message> {
        // Nad Nastavením je dialog, nabídka nebo paleta: ty se zavírají samy.
        if self.settings_covered() {
            return Task::none();
        }
        if let Some(window) = &mut self.settings
            && let Some(last) = window.typed.take().filter(|_| typed)
        {
            match last.before {
                Some(before) => window.drafts.insert(last.key, before),
                None => window.drafts.remove(last.key),
            };
        }
        self.settings_update(SettingsMessage::Close)
    }

    /// Zavře Nastavení, uloží rozepsaná pole a vrátí klávesnici editoru. `false` = Nastavení
    /// zůstalo otevřené: některé pole má neplatnou hodnotu, něco se neuložilo samo (zeptá se)
    /// nebo se připojení teprve ukládá (zavře se po uložení).
    pub(super) fn close_settings(&mut self) -> bool {
        if self.settings.is_none() {
            return true;
        }
        self.flush_items();
        if let Some(key) = self.flush_drafts(None) {
            self.refuse_leaving(key);
            return false;
        }
        if self.ask_unsaved(After::Close) || self.close_after_saving() {
            return false;
        }
        self.settings = None;
        self.editor.request_focus();
        true
    }

    /// Rozepsané údaje, které by akce `next` zahodila.
    fn unsaved_for(&self, next: &After) -> Option<Unsaved> {
        let form = !matches!(next, After::Scope(_));
        if form && self.vault_form_changed() {
            return Some(Unsaved::Connection);
        }
        if matches!(
            next,
            After::CloseForm | After::Connect(_) | After::ConnectCalendar(_)
        ) {
            return None;
        }
        BLOCKS.iter().find_map(|block| {
            if self.block_changed(block.key) {
                Some(Unsaved::Block(block.key))
            } else {
                self.item_changed(block.key)
                    .then_some(Unsaved::Item(block.key))
            }
        })
    }

    /// Ukáže rozepsané údaje, které by akce `next` zahodila, a zeptá se, co s nimi. `false` =
    /// nic takového není, akce může pokračovat.
    pub(super) fn ask_unsaved(&mut self, next: After) -> bool {
        if self.settings.is_none() {
            return false;
        }
        self.flush_items();
        let Some(what) = self.unsaved_for(&next) else {
            return false;
        };
        match what {
            // Formulář ovládaný klávesnicí je vidět a fokus se po dotazu vrátí, kde byl.
            Unsaved::Connection
                if self.vault_form_shown()
                    && self.settings.as_ref().is_some_and(|w| w.ring.at.is_some()) => {}
            Unsaved::Connection => self.show_vault_form(),
            Unsaved::Block(key) | Unsaved::Item(key) => self.reveal(key),
        }
        self.ask_over_settings(Prompt::UnsavedSettings { what, next });
        true
    }

    /// Dialog nad Nastavením.
    pub(super) fn ask_over_settings(&mut self, prompt: Prompt) {
        self.prompt = Some(prompt);
        // Stará stavová hláška do dialogu nepatří (stejně jako u ostatních dialogů).
        self.notice = None;
        self.editor.set_suspended(true);
        if let Some(window) = &mut self.settings {
            window.blur = true;
        }
    }

    /// „Uložit“ v dotazu na neuložené údaje: uloží je a dokončí `next`. Co uložit nejde, zůstane
    /// rozepsané i s chybou.
    pub(super) fn save_unsaved(&mut self, what: Unsaved, next: After) -> Task<Message> {
        let task = match what {
            // Připojení se ukládá na pozadí, `next` přijde po něm.
            Unsaved::Connection => {
                self.save_vault_form(Some(next));
                Task::none()
            }
            Unsaved::Block(key) if self.save_block(key) => self.continue_after(next),
            Unsaved::Block(key) => {
                self.reveal(key);
                Task::none()
            }
            Unsaved::Item(key) if self.commit_item(key) => self.continue_after(next),
            Unsaved::Item(key) => {
                self.reveal(key);
                self.show_item_errors(key);
                Task::none()
            }
        };
        Task::batch([task, self.settings_effects()])
    }

    /// „Zahodit“ v dotazu na neuložené údaje.
    fn discard_unsaved(&mut self) -> Task<Message> {
        let Some(Prompt::UnsavedSettings { what, next }) = self
            .prompt
            .take_if(|p| matches!(p, Prompt::UnsavedSettings { .. }))
        else {
            return Task::none();
        };
        match what {
            Unsaved::Connection => self.drop_vault_form(),
            Unsaved::Block(key) => {
                self.forget_block(key);
                self.load_blocks();
            }
            Unsaved::Item(key) => self.drop_item(key),
        }
        self.continue_after(next)
    }

    /// Dokončí akci, kterou zastavil dotaz na neuložené údaje (může se zeptat na další).
    pub(super) fn continue_after(&mut self, next: After) -> Task<Message> {
        match next {
            After::Close => {
                self.close_settings();
            }
            After::CloseForm => self.drop_vault_form(),
            After::Connect(vault) => self.vaults_message(VaultsMessage::Connect(vault)),
            After::ConnectCalendar(vault) => {
                self.vaults_message(VaultsMessage::ConnectCalendar(vault));
            }
            After::Scope(scope) => self.settings_message(SettingsMessage::Scope(scope)),
            After::Open(path) => return self.update(Message::OpenVault(path)),
            After::Create(path) => return self.update(Message::CreateVault(path)),
            After::OpenSample => return self.update(Message::OpenSampleVault),
            After::Exit => return self.close_requested(),
        }
        Task::none()
    }

    /// Je nad Nastavením dialog, nabídka nebo paleta?
    fn settings_covered(&self) -> bool {
        self.overlay_open()
    }

    /// Mají šipky přepínat oddíly Nastavení? Jen bez dialogu, nabídky a rozepsaného hledání.
    pub(super) fn settings_navigable(&self) -> bool {
        self.settings.as_ref().is_some_and(|window| {
            window.search.trim().is_empty() && window.recording.is_none() && !window.menu_open
        }) && !self.settings_covered()
            && !self.vault_form_shown()
    }

    /// Tab a Shift+Tab v Nastavení: fokus na další nebo předchozí ovládací prvek (`focus_ring`).
    /// Krouží jen v dialogu, do aplikace pod ním neuteče. Opuštěné pole se uloží, otevřená
    /// nabídka se zavře bez výběru. Bez otevřeného Nastavení, s dialogem nebo při záznamu zkratky nic
    /// nedělá.
    pub(super) fn settings_tab(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<Task<Message>> {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;
        let open = self
            .settings
            .as_ref()
            .is_some_and(|window| window.recording.is_none())
            && !self.settings_covered();
        if !open || !matches!(key, Key::Named(Named::Tab)) || modifiers.command() || modifiers.alt()
        {
            return None;
        }
        // Uložení může pole přestavět; Tab pak pokračuje od místa, kde uživatel psal.
        let from = self.focus_place();
        self.flush_items();
        self.flush_drafts(None);
        if let Some(window) = &mut self.settings {
            window.ring.quiet = false;
            if std::mem::take(&mut window.menu_open) {
                window.menu_epoch = window.menu_epoch.wrapping_add(1);
            }
        }
        Some(iced::advanced::widget::operate(
            DialogFocus::step(modifiers.shift()).from(from),
        ))
    }

    /// Prvek Nastavení, se kterým uživatel naposled pracoval klávesnicí: pole, do kterého píše,
    /// jinak zastávka s fokusem.
    fn focus_place(&self) -> Option<iced::widget::Id> {
        let window = self.settings.as_ref()?;
        self.typed_item_field()
            .or_else(|| window.typed.as_ref().map(|typed| field_id(typed.key)))
            .or_else(|| window.ring.at.clone())
    }

    /// Po kliku mimo rozepsané pole ho uloží: Iced 0.14 ztrátu klávesnice nehlásí, takže se
    /// po uvolnění tlačítka zjistí, jestli ji pole ještě má.
    pub(super) fn settings_pointer_released(&self) -> Task<Message> {
        let Some(window) = &self.settings else {
            return Task::none();
        };
        let items = Task::batch(self.item_pointer_released());
        let drafts = Task::batch(window.drafts.keys().map(|key: &&'static str| {
            let key = *key;
            iced::widget::operation::is_focused(field_id(key)).map(move |focused| {
                if focused {
                    Message::Noop
                } else {
                    Message::Settings(SettingsMessage::Blur(key))
                }
            })
        }));
        Task::batch([items, drafts])
    }

    /// Skupiny modulů, které mají v této binárce aspoň jeden modul.
    pub(super) fn module_groups(&self) -> impl Iterator<Item = ModuleGroup> + '_ {
        ModuleGroup::ALL
            .into_iter()
            .filter(|group| self.modules.manifests().any(|m| m.group == *group))
    }

    /// Stránky v pořadí navigace: oddíly aplikace, skupiny modulů a dole „O aplikaci“.
    pub(super) fn nav_order(&self) -> Vec<&'static str> {
        SAMAR_SECTIONS
            .iter()
            .map(|(id, _, _)| *id)
            .filter(|id| *id != ABOUT)
            .chain(self.module_groups().map(ModuleGroup::id))
            .chain([ABOUT])
            .collect()
    }

    /// Stránka, na které je oddíl schématu, skupina nebo modul `section`.
    pub(super) fn page_of(&self, section: &str) -> Option<&'static str> {
        if section == ALL_MODULES {
            return self.module_groups().next().map(ModuleGroup::id);
        }
        if let Some(manifest) = self.modules.manifest(section) {
            return Some(manifest.group.id());
        }
        let section = MERGED_SECTIONS
            .iter()
            .find(|(merged, _)| *merged == section)
            .map_or(section, |(_, page)| page);
        self.nav_order().into_iter().find(|id| *id == section)
    }

    /// Název stránky pro nadpis a výsledky hledání.
    pub(super) fn section_title(&self, page: &str) -> &'static str {
        SAMAR_SECTIONS
            .iter()
            .find(|(id, _, _)| *id == page)
            .map(|(_, name, _)| *name)
            .or_else(|| ModuleGroup::from_id(page).map(ModuleGroup::name))
            .unwrap_or_default()
    }

    /// Má modul vlastní volby (ze schématu, nebo seznamové)?
    pub(super) fn module_has_settings(&self, id: &str) -> bool {
        self.modules
            .all_settings()
            .any(|setting| setting.section == id)
            || BLOCKS.iter().any(|block| block.section == id)
    }

    /// Seznamové volby na stránce `page`.
    fn page_blocks(&self, page: &str) -> impl Iterator<Item = &'static Block> {
        BLOCKS
            .iter()
            .filter(move |block| self.page_of(block.section) == Some(page))
    }

    /// Má stránka `page` nabídku „Platí pro“? Jen když je z čeho vybírat a na stránce je něco,
    /// co se mezi vaulty liší (volby, zkratky, vzhled, zapnutí modulů).
    pub(super) fn has_scope_switch(&self, page: &str, schema: &[Setting]) -> bool {
        !UNSCOPED.contains(&page)
            && self
                .settings
                .as_ref()
                .is_some_and(|window| window.scopes.len() > 1)
            && (page == "keys"
                || ModuleGroup::from_id(page).is_some()
                || schema.iter().any(|s| {
                    !super::modules::global_only(s.key) && self.page_of(s.section) == Some(page)
                }))
    }

    /// Hodnota volby v rozsahu `scope`. Téma se čte z `theme.toml` vaultu a společného, volby jen globální
    /// vždy z globálního souboru (hodnota z vaultu se nepoužije, #136).
    pub(super) fn option_state(&self, setting: &Setting, scope: &Scope) -> OptionState {
        let key = setting.key;
        let unset_differs = UNSET_DIFFERS.contains(&key);
        // Prázdná volba vzhledu znamená „podle motivu“.
        let by_theme =
            key.starts_with(THEME_PREFIX) && setting.default == Value::Text(String::new());
        let state = |value: Value, own: bool| OptionState {
            reset: match own {
                true if by_theme && value != setting.default => Some(ResetKind::Theme),
                true if value != setting.default => Some(ResetKind::Default),
                true if unset_differs => Some(ResetKind::Unset),
                _ => None,
            },
            value,
            own,
            inherited: false,
            vault_value: None,
        };
        if let Some(theme_key) = key.strip_prefix(THEME_PREFIX) {
            let (own, shared) = self.theme_values(setting, theme_key, scope);
            let default = setting.default.clone();
            if *scope == Scope::Global {
                let set = shared.is_some();
                return OptionState {
                    vault_value: own,
                    ..state(shared.unwrap_or(default), set)
                };
            }
            let set = own.is_some();
            let inherited = !set && shared.is_some();
            let mut state = state(own.or(shared.clone()).unwrap_or(default), set);
            state.inherited = inherited;
            // Platilo by po odebrání společné? Vlastní motiv vaultu společné barvy nepřebírá.
            if set && self.theme_shared_below(setting, theme_key, scope) {
                state.reset = Some(ResetKind::Shared);
            }
            return state;
        }
        let Some(layers) = self.layers_for(scope) else {
            return state(setting.default.clone(), false);
        };
        let (global, global_source) = layers.global_value(setting);
        let global_set = global_source == Source::Global;
        if super::modules::global_only(key) {
            return state(global, global_set);
        }
        let (value, source) = layers.value(setting);
        let in_vault = source == Source::Vault;
        match scope {
            Scope::Global => OptionState {
                vault_value: in_vault.then_some(value),
                ..state(global, global_set)
            },
            Scope::Vault | Scope::Other(_) => {
                let inherited = source == Source::Global;
                let mut state = state(value, in_vault);
                state.inherited = inherited;
                if in_vault && global_set {
                    state.reset = Some(ResetKind::Shared);
                }
                state
            }
        }
    }

    /// Rozsah, který okno právě ukazuje.
    fn settings_scope(&self) -> Scope {
        self.settings
            .as_ref()
            .map_or(Scope::Vault, |window| window.scope.clone())
    }

    /// Výsledky hledání po stránkách, nejlepší shoda první (pak pořadí navigace).
    pub(super) fn settings_hits(&self, query: &str) -> Vec<HitGroup> {
        let words = query_words(query);
        if words.is_empty() {
            return Vec::new();
        }
        let schema = self.shown_schema();
        let shortcuts = self.effective_shortcuts().0;
        let mut groups: Vec<HitGroup> = Vec::new();
        let better = |a: Option<u8>, b: Option<u8>| a.into_iter().chain(b).min();
        let title_rank = |title: &str| match_rank(&words, title, &[], "").map(|rank| rank.max(1));
        for page in self.nav_order() {
            let mut items: Vec<(u8, Hit)> = Vec::new();
            let mut push = |rank: Option<u8>, hit: Hit| {
                if let Some(rank) = rank {
                    items.push((rank, hit));
                }
            };
            let setting_rank = |setting: &Setting, module: &str| {
                match_rank(
                    &words,
                    setting.label,
                    &[
                        setting.description,
                        setting.key,
                        &option_synonyms(setting.key),
                    ],
                    module,
                )
            };
            let block_rank = |block: &Block, module: &str| {
                match_rank(
                    &words,
                    block.label,
                    &[
                        block.description,
                        block.key,
                        &list_form::search_words(block.key),
                    ],
                    module,
                )
            };
            // Název karty najde stránku i všechno, co na kartě je.
            let card_rank = |key: &str| {
                CARDS
                    .iter()
                    .find(|card| card.page == page && card.holds(key))
                    .and_then(|card| title_rank(card.title))
            };
            if let Some(group) = ModuleGroup::from_id(page) {
                for manifest in self.modules.manifests().filter(|m| m.group == group) {
                    push(
                        match_rank(
                            &words,
                            manifest.name,
                            &[manifest.description, manifest.id],
                            "",
                        ),
                        Hit::Module(manifest.id),
                    );
                    for setting in schema.iter().filter(|s| s.section == manifest.id) {
                        push(
                            setting_rank(setting, manifest.name),
                            Hit::Setting(setting.clone()),
                        );
                    }
                    for block in BLOCKS.iter().filter(|b| b.section == manifest.id) {
                        push(block_rank(block, manifest.name), Hit::Block(block));
                    }
                }
            } else {
                for setting in schema.iter().filter(|s| {
                    self.modules.manifest(s.section).is_none()
                        && self.page_of(s.section) == Some(page)
                }) {
                    push(
                        better(setting_rank(setting, ""), card_rank(setting.key)),
                        Hit::Setting(setting.clone()),
                    );
                }
                for block in self.page_blocks(page) {
                    push(
                        better(block_rank(block, ""), card_rank(block.key)),
                        Hit::Block(block),
                    );
                }
            }
            if page == "keys" {
                for (action, _) in keys::DEFAULTS {
                    let Some(shortcut) = shortcuts.get(action) else {
                        continue;
                    };
                    push(
                        match_rank(
                            &words,
                            &self.action_label(action),
                            &[action, shortcut.as_str()],
                            "",
                        ),
                        Hit::Key(action),
                    );
                }
            }
            items.sort_by_key(|(rank, _)| *rank);
            let keywords: &[&str] = if page == VAULTS { &[KEYWORDS] } else { &[] };
            let page_rank = match_rank(&words, self.section_title(page), keywords, "")
                .into_iter()
                .chain(is_synonym(page, &words).then_some(1))
                .chain(
                    CARDS
                        .iter()
                        .filter(|card| card.page == page)
                        .filter_map(|card| title_rank(card.title)),
                )
                .min();
            if page_rank.is_some() || !items.is_empty() {
                groups.push(HitGroup {
                    page,
                    page_rank,
                    items,
                });
            }
        }
        // Při stejné shodě má přednost stránka, jejíž vlastní název dotazu odpovídá.
        groups.sort_by_key(|group| {
            (
                group.only_shortcuts(),
                group.best(),
                group.page_rank != Some(group.best()),
            )
        });
        groups
    }

    /// Zpráva Nastavení, posun obsahu (nová stránka začne nahoře, skok dojede na řádek)
    /// a klávesnice zpět do hledání.
    pub(super) fn settings_update(&mut self, message: SettingsMessage) -> Task<Message> {
        // Pohyb fokusu okno nemění a rozepsaná pole neukládá.
        let message = match (message, &mut self.settings) {
            (SettingsMessage::RingPressed(id, pressed), Some(window)) => {
                // Klik jinam (na jiný prvek nebo mimo zkratku) nahrávání zkratky ukončí.
                window
                    .recording
                    .take_if(|action| (field_id(action) == id) != pressed);
                if pressed {
                    window.ring.at = Some(id);
                    window.ring.quiet = true;
                } else if window.ring.at.as_ref() == Some(&id) {
                    window.ring.at = None;
                }
                return Task::none();
            }
            (SettingsMessage::RingMoved(report), Some(window)) => {
                window.ring.at = report.at;
                window.ring.order = report.order;
                return Task::none();
            }
            (SettingsMessage::RingShown, Some(window)) => {
                window.ring.quiet = false;
                return Task::none();
            }
            (message, _) => message,
        };
        // Náhled hlásí jen rozměry a posun, prvky okna se s ním nemění.
        if !matches!(message, SettingsMessage::Preview(_)) {
            self.check_ring();
        }
        if matches!(message, SettingsMessage::DiscardUnsaved) {
            let task = self.discard_unsaved();
            return Task::batch([task, self.settings_effects()]);
        }
        self.settings_message(message);
        self.settings_effects()
    }

    /// Okno se změnilo: `settings_effects` pak ověří, že prvek s fokusem nezmizel.
    pub(super) fn check_ring(&mut self) {
        if let Some(window) = &mut self.settings {
            window.ring.check = true;
        }
    }

    /// Posun obsahu a klávesnice, o které si řekla poslední změna okna.
    pub(super) fn settings_effects(&mut self) -> Task<Message> {
        self.check_secret_options();
        let Some(window) = &mut self.settings else {
            return Task::none();
        };
        let scroll = match window.scroll.take() {
            None => Task::none(),
            Some(ScrollTarget::Top) => iced::widget::operation::scroll_to(
                settings_body_id(),
                iced::widget::operation::AbsoluteOffset { x: 0.0, y: 0.0 },
            ),
            Some(target) => iced::advanced::widget::operate(ScrollToFocus::new(target)),
        };
        // Pod dialogem se psát nedá; prvek si klávesnici vezme, až se dialog zavře.
        let prompt = self.prompt.is_some();
        let covering = prompt && !window.ring.covered;
        if window.ring.covered && !prompt {
            window.ring.check = true;
        }
        window.ring.covered = prompt;
        if std::mem::take(&mut window.blur) || covering {
            return Task::batch([
                scroll,
                iced::advanced::widget::operate(
                    iced::advanced::widget::operation::focusable::unfocus(),
                ),
            ]);
        }
        if prompt {
            return scroll;
        }
        let target = if std::mem::take(&mut window.refocus) {
            Some(search_id())
        } else {
            window.vaults.take_focus()
        };
        let next = window.ring.next.take();
        let enter = std::mem::take(&mut window.ring.enter);
        let quiet = window.ring.quiet;
        let check = std::mem::take(&mut window.ring.check);
        let focus = match (target.or(next), &window.ring.at) {
            (id, _) if enter => {
                iced::advanced::widget::operate(DialogFocus::enter(id).quiet(quiet))
            }
            (Some(id), _) => iced::advanced::widget::operate(DialogFocus::go(id).quiet(quiet)),
            (None, Some(at)) if check => iced::advanced::widget::operate(
                DialogFocus::restore(at.clone(), window.ring.order.clone()).quiet(quiet),
            ),
            _ => Task::none(),
        };
        Task::batch([scroll, focus])
    }

    /// Živý náhled převezme téma, zvýraznění, písmo, velikost a režim editoru. Volá se po
    /// každé zprávě; nová sazba vzniká jen při změně písma, ostatní změny jsou levné.
    pub(super) fn sync_settings_preview(&mut self) {
        let Some(window) = &self.settings else {
            return;
        };
        let font = (self.editor_font.font, self.editor_size());
        let fresh = (window.preview.is_none() || window.preview_font != Some(font)).then(|| {
            let mut state = self.fresh_editor();
            state.load_text(PREVIEW_NOTE);
            // Náhled nebere klávesnici a nedá se upravovat.
            state.set_suspended(true);
            state
        });
        let syntax = self.syntax_colors();
        // Live Preview bez kurzoru v textu vypadá jako čtení; zdroj ukazuje značky.
        let mode = match self.editor_mode {
            samar_core::EditorMode::Source => samar_core::EditorMode::Source,
            _ => samar_core::EditorMode::Reading,
        };
        let wrap = self.editor.wraps();
        let Some(window) = &mut self.settings else {
            return;
        };
        if let Some(fresh) = fresh {
            window.preview = Some(fresh);
            window.preview_font = Some(font);
        }
        if let Some(preview) = &mut window.preview {
            preview.set_syntax(Some(syntax));
            preview.set_mode(mode);
            preview.set_wrap(wrap);
        }
    }

    /// Otevře stránku oddílu, skupiny nebo modulu `section` (modul rozbalí a zvýrazní): zruší
    /// hledání i zvýraznění a obsah začne nahoře.
    fn go_to_section(&mut self, section: &'static str) {
        let Some(page) = self.page_of(section) else {
            return;
        };
        let module = self.modules.manifest(section).map(|m| m.id);
        let Some(window) = &mut self.settings else {
            return;
        };
        let moved = window.section != page || !window.search.trim().is_empty();
        window.section = page;
        window.search.clear();
        window.focus = module;
        window.recording = None;
        window.key_clash = None;
        window.key_filter.clear();
        window.menu_open = false;
        window.nav_open = false;
        window.scroll = Some(match module {
            Some(_) if moved => ScrollTarget::Jump,
            Some(_) => ScrollTarget::Focus,
            None => ScrollTarget::Top,
        });
        self.settings_memory.section = page;
        if let Some(module) = module {
            self.settings_memory.expanded.insert(module);
        }
        // Rozepsaný text seznamů zůstane, dokud se Nastavení nezavře.
        if self.page_blocks(page).next().is_some() {
            self.load_blocks();
        }
        if page == VAULTS {
            self.refresh_vaults();
        }
    }

    /// Zastávka modulu: hlavička, když jde rozbalit, jinak jeho přepínač.
    fn module_stop(&self, id: &'static str) -> iced::widget::Id {
        let opens = self.shown_modules().is_enabled(id) && self.module_has_settings(id);
        stop_id(if opens { "module" } else { "switch" }, id)
    }

    /// Po otevření oddílu klávesnicí přejde fokus na jeho položku v navigaci, u modulu na jeho
    /// hlavičku.
    fn follow_section(&mut self, section: &'static str) {
        let module = self
            .modules
            .manifest(section)
            .map(|manifest| self.module_stop(manifest.id));
        if let Some(window) = &mut self.settings {
            let id = module.unwrap_or_else(|| stop_id("nav", window.section));
            window.ring.follow(id);
        }
    }

    /// Skok z pole hledání: fokus dostane nalezený prvek `id`, jinak první prvek stránky.
    fn enter_page(&mut self, id: Option<iced::widget::Id>) {
        if let Some(window) = &mut self.settings {
            window.ring.next = id;
            window.ring.enter = true;
            window.ring.quiet = false;
        }
    }

    /// Odejít od neplatné hodnoty pole `key` nejde: ukáže ho i s chybou a vysvětlením.
    fn refuse_leaving(&mut self, key: &'static str) {
        self.reveal(key);
        if let Some(window) = &mut self.settings {
            window.blocked = Some(key);
        }
    }

    /// Přejde na řádek volby (i seznamové) nebo akce se zkratkou `key`, zvýrazní ho a odroluje
    /// k němu (výsledek hledání, neplatná hodnota). Volbu modulu nejdřív rozbalí.
    fn reveal(&mut self, key: &'static str) {
        let section = self
            .schema()
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.section)
            .or_else(|| BLOCKS.iter().find(|b| b.key == key).map(|b| b.section))
            .or_else(|| {
                keys::DEFAULTS
                    .iter()
                    .any(|(action, _)| *action == key)
                    .then_some("keys")
            });
        let Some(section) = section else {
            return;
        };
        let page = self.page_of(section);
        let moved = self
            .settings
            .as_ref()
            .is_some_and(|w| Some(w.section) != page || !w.search.trim().is_empty());
        self.go_to_section(section);
        let target = if BLOCKS.iter().any(|block| block.key == key) {
            self.list_stop(key)
        } else {
            field_id(key)
        };
        if let Some(window) = &mut self.settings {
            window.focus = Some(key);
            window.scroll = Some(if moved {
                ScrollTarget::Jump
            } else {
                ScrollTarget::Focus
            });
            // I z textového pole (hledání, chybná hodnota), které si fokus drží samo.
            window.ring.next = Some(target);
        }
    }

    /// Uloží rozepsaná pole (kromě pole `except`, do kterého se právě píše). Vrací první pole,
    /// jehož hodnota uložit nejde; zůstane rozepsané a má u sebe chybu.
    pub(super) fn flush_drafts(&mut self, except: Option<&'static str>) -> Option<&'static str> {
        let window = self.settings.as_ref()?;
        if window.drafts.is_empty() {
            return None;
        }
        let mut invalid = None;
        for setting in self.schema() {
            if Some(setting.key) != except && !self.flush_option(&setting) {
                invalid = invalid.or(Some(setting.key));
            }
        }
        invalid
    }

    /// Uloží rozepsanou volbu; nezměněný text jen zahodí. `false` = uložit nejde.
    fn flush_option(&mut self, setting: &Setting) -> bool {
        let scope = self.settings_scope();
        let shown = self
            .settings
            .as_ref()
            .and_then(|window| window.drafts.get(setting.key))
            .map(|draft| {
                // Tajná volba má pole prázdné, ať je uložená, nebo ne.
                if crate::secrets::is_secret(setting.key) {
                    return draft.trim().is_empty();
                }
                let value = self.option_state(setting, &scope).value;
                draft.trim() == samar_settings::input_text(setting, &value).trim()
            });
        match shown {
            None => true,
            Some(true) => {
                self.discard(setting.key);
                true
            }
            Some(false) => self.commit_option(setting),
        }
    }

    /// Zahodí rozepsanou hodnotu pole i s chybou.
    fn discard(&mut self, key: &'static str) {
        if let Some(window) = &mut self.settings {
            window.settled(key);
        }
    }

    /// Zapíše rozepsanou hodnotu volby (bez ní nic nedělá). `false` = uložit nejde.
    fn commit_option(&mut self, setting: &Setting) -> bool {
        let key = setting.key;
        let Some(window) = &mut self.settings else {
            return true;
        };
        let Some(draft) = window.drafts.get(key) else {
            return true;
        };
        if draft.trim().is_empty() && crate::secrets::is_secret(key) {
            // Prázdné pole tajnou volbu nemění, maže se jen výslovně.
            window.settled(key);
        } else if draft.trim().is_empty() && setting.kind == Kind::Text {
            self.write_setting(key, None);
        } else {
            match samar_settings::parse_input(setting, draft) {
                Ok(value) => self.write_setting(key, Some(&value)),
                Err(error) => {
                    window.errors.insert(key, error);
                }
            }
        }
        // Úspěšný zápis rozepsanou hodnotu odebere.
        self.settings
            .as_ref()
            .is_none_or(|window| !window.drafts.contains_key(key))
    }

    /// Nahraná zkratka akce: uloží ji, nebo se zeptá, má-li ji už jiný příkaz. Prázdná akci
    /// odpojí.
    fn assign_shortcut(&mut self, action: &'static str, shortcut: String) {
        let others = self.shortcut_owners(action, &shortcut);
        let same = self.effective_shortcuts().0.get(action) == Some(&shortcut);
        let Some(window) = &mut self.settings else {
            return;
        };
        window.errors.remove(action);
        window.key_clash = (!others.is_empty()).then(|| KeyClash {
            action,
            shortcut: shortcut.clone(),
            others: others.clone(),
            reset: false,
        });
        if others.is_empty() && !same {
            self.write_shortcut(action, shortcut);
        }
    }

    /// Odebere vlastní zkratku akce. Má-li tu, která pak začne platit, mezitím jiný příkaz,
    /// nejdřív se zeptá.
    fn reset_shortcut(&mut self, action: &'static str) {
        let path = format!("keys.{action}");
        let scope = self.settings_scope();
        let shared = self
            .layers_for(&scope)
            .filter(|_| scope != Scope::Global)
            .and_then(|layers| lookup(&layers.global, &path))
            .and_then(toml::Value::as_str)
            .filter(|text| usable_shortcut(text));
        let shortcut = shared.unwrap_or(default_shortcut(action)).to_owned();
        let others = self.shortcut_owners(action, &shortcut);
        let Some(window) = &mut self.settings else {
            return;
        };
        window.errors.remove(action);
        if others.is_empty() {
            self.write_setting_at(action, &path, None);
        } else {
            window.key_clash = Some(KeyClash {
                action,
                shortcut,
                others,
                reset: true,
            });
        }
    }

    fn write_shortcut(&mut self, action: &'static str, shortcut: String) {
        let value = Value::Text(shortcut);
        self.write_setting_at(action, &format!("keys.{action}"), Some(&value));
    }

    /// Jiné akce se zkratkou `shortcut` ve zvoleném rozsahu. I akce vypnutých modulů: mapa kláves
    /// je zná a zkratku by jim nechala.
    fn shortcut_owners(&self, action: &str, shortcut: &str) -> Vec<&'static str> {
        let Some(shortcut) = Shortcut::parse(shortcut) else {
            return Vec::new();
        };
        let table = self.shown_table();
        keys::DEFAULTS
            .iter()
            .filter(|(own, _)| *own != action)
            .filter(|(own, default)| {
                Shortcut::parse(&shortcut_text(&table, own, default)).as_ref() == Some(&shortcut)
            })
            .map(|(own, _)| *own)
            .collect()
    }

    /// Varování k nastavení otevřeného vaultu: chyby souborů, migrace a neplatné hodnoty.
    pub(super) fn config_warnings(&self) -> Vec<String> {
        let Some(workspace) = &self.workspace else {
            return Vec::new();
        };
        let mut warnings: Vec<String> = workspace.config_warnings().to_vec();
        let merged = workspace.layers().merged();
        warnings.extend(validate(&self.schema(), &merged));
        warnings
    }

    /// Ukáže varování k nastavení; hlášky vzniklé při jeho načítání zůstanou za nimi.
    pub(super) fn report_config_warnings(&mut self) {
        let warnings = self.config_warnings();
        if warnings.is_empty() {
            return;
        }
        let other = self.notice.take();
        let all = warnings.iter().map(String::as_str).chain(other.as_deref());
        self.notice = Some(join_messages(all));
    }

    /// Přenačte nastavení z disku a promítne ho do celé aplikace (okno Nastavení, ruční úprava).
    pub(super) fn reload_config(&mut self) {
        self.reload_running_config();
        // Globální vrstva platí i pro jiný vault zvolený v Nastavení.
        self.refresh_settings_layers();
        // Seznamy ukazují i ruční úpravu souboru.
        self.load_blocks();
    }

    fn reload_running_config(&mut self) {
        self.forget_jira_token();
        let Some(workspace) = &mut self.workspace else {
            // Bez vaultu platí jen globální volby; vzhled v pohybu se převezme i tak.
            self.apply_look_settings();
            return;
        };
        workspace.reload_config();
        let options = workspace.index_options();
        if options != self.index_options {
            if let Some(indexer) = &self.indexer {
                indexer.configure(options.clone());
            }
            self.index_options = options;
        }
        self.notice = None;
        self.load_modules();
        self.apply_vault_editor_mode();
        self.apply_vault_formatting();
        self.apply_vault_images();
        self.load_doc_options();
        // Otevřený tab Graf převezme změněné volby hned (#139).
        self.load_graph_options();
        self.load_keymap();
        self.load_bars();
        self.load_tasks();
        self.apply_prefs();
        if let Some(workspace) = &self.workspace {
            self.time
                .pomodoro
                .set_settings(workspace.pomodoro_settings());
        }
        self.report_config_warnings();
        // Varování, které uživatel v otevřeném Nastavení zavřel, se vrátí, až když se změní.
        if let Some(window) = &mut self.settings {
            let notice = self.notice.as_ref();
            if notice.is_some_and(|notice| window.dismissed.contains(notice)) {
                self.notice = None;
            } else {
                window.dismissed.clear();
            }
        }
    }

    /// Soubor, do kterého okno zapisuje.
    pub(super) fn settings_target(&self, scope: &Scope) -> Result<PathBuf, String> {
        match scope {
            Scope::Vault => self
                .workspace
                .as_ref()
                .map(|workspace| workspace.config_files().1)
                .ok_or_else(|| "Není otevřený žádný vault.".to_owned()),
            Scope::Global => self
                .global_file()
                .ok_or_else(|| "Globální config.toml není k dispozici.".to_owned()),
            Scope::Other(path) => self
                .settings
                .as_ref()
                .and_then(|window| window.other.as_ref())
                .map(|other| other.vault.config_file())
                .ok_or_else(|| format!("Vault {} nejde načíst.", path.display())),
        }
    }

    /// Smí vault zvolit přímé mazání? Jen když ho zapíná společné nastavení, jinak by se hodnota
    /// ve vaultu nepoužila (`VaultConfig::load_layered`).
    fn direct_deleting_allowed(&self, scope: &Scope) -> bool {
        self.layers_for(scope)
            .and_then(|layers| lookup(&layers.global, "files.delete-to"))
            .and_then(toml::Value::as_str)
            .is_some_and(|value| value.trim() == "direct")
    }

    /// Zapíše volbu `path` (cesta v TOML); chyba se ukáže u položky `key`.
    fn write_setting(&mut self, key: &'static str, value: Option<&Value>) {
        self.write_setting_at(key, key, value);
    }

    /// Zapíše volbu do souboru zvoleného rozsahu.
    fn write_setting_at(&mut self, key: &'static str, path: &str, value: Option<&Value>) {
        let Some(window) = &self.settings else {
            return;
        };
        if let Some(theme_key) = key.strip_prefix(THEME_PREFIX) {
            self.write_theme_setting(key, theme_key, value);
            return;
        }
        // Heslo jde do systémové klíčenky; v config.toml pak nezůstane (ADR 0047).
        if crate::secrets::is_secret(key) {
            self.save_secret_option(key, value);
            return;
        }
        // Přímé mazání zapíná jen společné nastavení; ve vaultu by se hodnota nepoužila
        // (`VaultConfig::load_layered`), tak ji tam nezapisuj a řekni, kde se zapíná.
        if key == "files.delete-to"
            && window.scope != Scope::Global
            && matches!(value, Some(Value::Text(text)) if text == "direct")
            && !self.direct_deleting_allowed(&window.scope)
        {
            if let Some(window) = &mut self.settings {
                window.errors.insert(
                    key,
                    "Přímé mazání jde zapnout jen s volbou „Platí pro: Všechny vaulty“.".to_owned(),
                );
            }
            return;
        }
        // Volby platné jen globálně se zapisují vždy do globálního souboru, ať je zvolený
        // kterýkoli cíl (do vaultu by se zapsaly zbytečně, ignorují se).
        let scope = if super::modules::global_only(key) {
            Scope::Global
        } else {
            window.scope.clone()
        };
        let result = self
            .settings_target(&scope)
            .and_then(|file| write_value(&file, path, value));
        match result {
            Ok(()) => {
                if let Some(window) = &mut self.settings {
                    window.settled(key);
                }
                // Zápis do jiného vaultu běžící aplikaci nemění.
                if matches!(scope, Scope::Other(_)) {
                    self.refresh_settings_layers();
                } else {
                    self.reload_config();
                }
                if key == "templates.folder" {
                    self.refresh_catalog();
                }
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
            }
        }
    }

    /// Volba `theme.*` jde do `theme.toml` zvolené vrstvy, ne do `config.toml`; motiv běžící
    /// aplikace se hned přenačte.
    fn write_theme_setting(&mut self, key: &'static str, theme_key: &str, value: Option<&Value>) {
        let is_color = theme_key.starts_with("colors.") || theme_key.starts_with("highlight.");
        let checked = match value {
            Some(Value::Text(color)) if is_color => color
                .trim()
                .parse::<samar_theme::Rgba>()
                .map(|_| ())
                .map_err(|_| format!("„{color}“ není barva ve tvaru #rrggbb.")),
            _ => Ok(()),
        };
        // „Podle motivu“ je volba bez zápisu; zapnutí efektu je v souboru `true`/`false`.
        let value = match value {
            Some(Value::Text(text)) if text.is_empty() => None,
            Some(Value::Text(text)) if theme_key.starts_with("effects.") => {
                Some(Value::Bool(text == "true"))
            }
            other => other.cloned(),
        };
        let scope = self.settings_scope();
        let result = checked.and_then(|()| {
            self.theme_file(&scope)
                .ok_or_else(|| "Soubor theme.toml není k dispozici.".to_owned())
                .and_then(|file| {
                    // Rozbitý soubor: táž věta, jakou hlásí načtení motivu.
                    write_value(&file, theme_key, value.as_ref()).map_err(|error| {
                        samar_theme::Theme::load_or_default(&file)
                            .err()
                            .map_or(error, |e| e.to_string())
                    })
                })
        });
        match result {
            Ok(()) => {
                if let Some(window) = &mut self.settings {
                    window.settled(key);
                }
                if !matches!(scope, Scope::Other(_)) {
                    self.reload_theme_file();
                }
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
            }
        }
    }

    /// Společný motiv všech vaultů: `theme.toml` vedle globálního `config.toml`.
    pub(super) fn shared_theme_file(&self) -> Option<PathBuf> {
        Some(self.global_file()?.with_file_name("theme.toml"))
    }

    /// Soubor motivu, do kterého zvolený rozsah zapisuje: společný, jiného vaultu, nebo ten,
    /// který aplikace používá (`theme.toml` otevřeného vaultu, nebo z proměnné prostředí).
    fn theme_file(&self, scope: &Scope) -> Option<PathBuf> {
        match scope {
            Scope::Other(_) => self
                .settings
                .as_ref()
                .and_then(|window| window.other.as_ref())
                .map(|other| other.vault.theme_file()),
            Scope::Vault => self.theme_path.clone().filter(|_| self.workspace.is_some()),
            Scope::Global => self.shared_theme_file(),
        }
    }

    /// Hodnota volby `theme.*` z `theme.toml` vaultu a ze společného; s „Všechny vaulty“ je
    /// vaultem ten otevřený. Společná hodnota, kterou vault s vlastním motivem nepřebírá
    /// (`samar_theme::inherited`), se u něj nepočítá.
    fn theme_values(
        &self,
        setting: &Setting,
        theme_key: &str,
        scope: &Scope,
    ) -> (Option<Value>, Option<Value>) {
        let table = |file: Option<PathBuf>| {
            file.and_then(|file| read_table(&file).ok())
                .unwrap_or_default()
        };
        let own = table(match scope {
            Scope::Global => self.theme_file(&Scope::Vault),
            _ => self.theme_file(scope),
        });
        let mut shared = table(self.shared_theme_file().filter(|_| !self.theme_override));
        if *scope == Scope::Global {
            shared = table(self.shared_theme_file());
        } else {
            shared = samar_theme::inherited(&shared, &own);
        }
        let value = |table: &toml::Table| {
            let value = match lookup(table, theme_key)? {
                // Velikost písma bývá v souboru desetinné číslo (13.0).
                toml::Value::Float(size) => toml::Value::Integer(size.round() as i64),
                // Efekty mají v okně tři stavy: podle motivu, zapnuto, vypnuto.
                toml::Value::Boolean(on) => toml::Value::String(on.to_string()),
                other => other.clone(),
            };
            setting.parse(&value).ok()
        };
        (value(&own), value(&shared))
    }

    /// Začala by po odebrání vlastní hodnoty `theme.*` platit společná?
    fn theme_shared_below(&self, setting: &Setting, theme_key: &str, scope: &Scope) -> bool {
        let table = |file: Option<PathBuf>| {
            file.and_then(|file| read_table(&file).ok())
                .unwrap_or_default()
        };
        let mut own = table(self.theme_file(scope));
        if setting.key == "theme.preset" {
            own.remove("preset");
        }
        let shared = table(self.shared_theme_file().filter(|_| !self.theme_override));
        lookup(&samar_theme::inherited(&shared, &own), theme_key).is_some()
    }

    pub(super) fn settings_message(&mut self, message: SettingsMessage) {
        if self.settings.is_none() {
            return;
        }
        let message = match message {
            SettingsMessage::Escape => match self.escape_step() {
                Some(message) => message,
                None => return,
            },
            other => other,
        };
        if let SettingsMessage::Fonts(names) = message {
            self.fonts_loaded(names);
            return;
        }
        // Rozepsaná položka seznamu stejně jako pole; úpravy v ní si ukládání řídí samy.
        if !matches!(
            message,
            SettingsMessage::List(..) | SettingsMessage::Preview(_) | SettingsMessage::Menu(_)
        ) {
            self.flush_items();
        }
        // Rozepsané pole se uloží, jakmile ho uživatel opustí jinou akcí.
        let except = match &message {
            SettingsMessage::Preview(_)
            | SettingsMessage::Menu(_)
            | SettingsMessage::Commit(_)
            | SettingsMessage::Blur(_)
            | SettingsMessage::Discard(_) => None,
            SettingsMessage::Draft(key, _)
            | SettingsMessage::Set(key, _)
            | SettingsMessage::Reset(key)
            | SettingsMessage::SecretCheck(key)
            | SettingsMessage::KeyReset(key)
            | SettingsMessage::KeyRecord(key) => Some(Some(*key)),
            _ => Some(None),
        };
        if let Some(except) = except
            && let Some(invalid) = self.flush_drafts(except)
        {
            // Odejít od neplatné hodnoty nejde: ukáže se i s chybou.
            let leaving = matches!(
                message,
                SettingsMessage::Close
                    | SettingsMessage::Section(_)
                    | SettingsMessage::MoveSection(_)
                    | SettingsMessage::Goto(_)
                    | SettingsMessage::Scope(_)
                    | SettingsMessage::SearchSubmit
                    | SettingsMessage::ShowNav
                    | SettingsMessage::Vaults(VaultsMessage::Show(..))
            );
            if leaving {
                self.refuse_leaving(invalid);
                return;
            }
        }
        // Rozepsaná položka formuláře by se s textem seznamu rozešla.
        if let SettingsMessage::BlockEdit(key, action) = &message
            && action.is_edit()
            && self.item_changed(key)
        {
            self.show_item_errors(key);
            return;
        }
        let schema = self.schema();
        let Some(window) = &mut self.settings else {
            return;
        };
        if !matches!(message, SettingsMessage::Preview(_)) {
            window.typed = None;
        }
        // Jiná akce v okně nahrávání zkratky i čekající dotaz ukončí.
        if !matches!(
            message,
            SettingsMessage::Preview(_)
                | SettingsMessage::KeyRecord(_)
                | SettingsMessage::KeyForce
                | SettingsMessage::KeyCancel
        ) {
            window.recording = None;
            window.key_clash = None;
        }
        match message {
            SettingsMessage::Close | SettingsMessage::Escape => {
                self.close_settings();
            }
            // Vyřizuje `settings_update`.
            SettingsMessage::DiscardUnsaved
            | SettingsMessage::Fonts(_)
            | SettingsMessage::RingPressed(..)
            | SettingsMessage::RingMoved(_)
            | SettingsMessage::RingShown => {}
            SettingsMessage::Section(section) => {
                // Klíčenka mohla mezitím začít odpovídat.
                window
                    .secrets
                    .retain(|_, state| !matches!(state, SecretState::Unknown(_)));
                self.go_to_section(section);
                self.follow_section(section);
            }
            SettingsMessage::Search(query) => {
                window.search = query;
                window.focus = None;
                window.recording = None;
                window.scroll = Some(ScrollTarget::Top);
            }
            SettingsMessage::SearchClear => {
                window.search.clear();
                window.refocus = true;
                window.scroll = Some(ScrollTarget::Top);
            }
            SettingsMessage::SearchSubmit => {
                let query = window.search.clone();
                let hits = self.settings_hits(&query);
                let Some(group) = hits.first() else {
                    return;
                };
                match group.items.first() {
                    Some((rank, hit)) if group.page_rank.is_none_or(|page| *rank <= page) => {
                        let id = match hit {
                            Hit::Module(id) => {
                                self.go_to_section(id);
                                self.module_stop(id)
                            }
                            Hit::Setting(setting) => {
                                self.reveal(setting.key);
                                field_id(setting.key)
                            }
                            Hit::Block(block) => {
                                self.reveal(block.key);
                                self.list_stop(block.key)
                            }
                            Hit::Key(action) => {
                                self.reveal(action);
                                field_id(action)
                            }
                        };
                        self.enter_page(Some(id));
                    }
                    _ => {
                        self.go_to_section(group.page);
                        self.enter_page(None);
                    }
                }
            }
            SettingsMessage::Goto(key) => self.reveal(key),
            SettingsMessage::Expand(id) => {
                let expanded = &mut self.settings_memory.expanded;
                if !expanded.remove(id) {
                    expanded.insert(id);
                    if id == EXTENSIONS {
                        self.refresh_hashes();
                    }
                }
            }
            SettingsMessage::Menu(open) => window.menu_open = open,
            SettingsMessage::MoveSection(step) => {
                let current = window.section;
                let order = self.nav_order();
                let index = order.iter().position(|id| *id == current).unwrap_or(0);
                let next = index
                    .saturating_add_signed(isize::from(step))
                    .min(order.len().saturating_sub(1));
                if let Some(section) = order.get(next).copied().filter(|id| *id != current) {
                    self.go_to_section(section);
                    self.follow_section(section);
                }
            }
            SettingsMessage::ShowNav => {
                window.nav_open = true;
                window.ring.follow(stop_id("nav", window.section));
            }
            SettingsMessage::Vaults(message) => self.vaults_message(message),
            SettingsMessage::Preview(action) => {
                // Náhled se jen přizpůsobí místu a posouvá; text se v něm neupravuje.
                if matches!(
                    action,
                    Action::Resize(_)
                        | Action::Scroll(_)
                        | Action::ScrollHorizontal(_)
                        | Action::ScrollBlock { .. }
                        | Action::ScrollTo(_)
                ) && let Some(preview) = &mut window.preview
                {
                    preview.apply(action);
                }
            }
            SettingsMessage::Step(key, delta) => {
                let Some(setting) = schema.iter().find(|s| s.key == key) else {
                    return;
                };
                // Krok vychází z hodnoty, kterou stránka ukazuje (zvolená vrstva).
                let current = match self.option_state(setting, &self.settings_scope()).value {
                    Value::Int(value) => value,
                    _ => return,
                };
                let value = setting.kind.step(current, delta);
                if let Some(value) = value.filter(|value| *value != current) {
                    self.write_setting(key, Some(&Value::Int(value)));
                }
            }
            SettingsMessage::Scope(scope) => {
                // Výběr ze seznamu ho zavřel, vlastní zprávu o tom seznam neposílá.
                window.menu_open = false;
                // Rozepsaný seznam patří dosavadnímu rozsahu, do nového se zapsat nesmí.
                if window.scope != scope && self.ask_unsaved(After::Scope(scope.clone())) {
                    return;
                }
                let Some(window) = &mut self.settings else {
                    return;
                };
                window.scope = scope;
                window.errors.clear();
                self.refresh_settings_layers();
                self.refresh_catalog();
                self.reload_blocks();
            }
            SettingsMessage::List(key, message) => self.list_message(key, message),
            SettingsMessage::BlockEdit(key, action) => {
                if let Some(content) = self.settings_blocks.get_mut(key) {
                    content.perform(action);
                }
            }
            SettingsMessage::BlockSave(key) => {
                self.save_block(key);
            }
            SettingsMessage::BlockDiscard(key) => {
                window.ring.follow(text_id(key));
                self.forget_block(key);
                self.load_blocks();
            }
            SettingsMessage::Draft(key, value) => {
                window.errors.remove(key);
                window.typed = Some(Typed {
                    key,
                    before: window.drafts.insert(key, value),
                });
            }
            SettingsMessage::Commit(key) => {
                if let Some(setting) = schema.iter().find(|s| s.key == key) {
                    self.commit_option(setting);
                }
            }
            SettingsMessage::Blur(key) => {
                if let Some(setting) = schema.iter().find(|s| s.key == key) {
                    self.flush_option(setting);
                }
            }
            SettingsMessage::Discard(key) => {
                window.ring.follow(field_id(key));
                self.discard(key);
            }
            SettingsMessage::Set(key, value) => {
                // Výběr ze seznamu ho zavřel, vlastní zprávu o tom seznam neposílá. Nabídka
                // s víc položkami zůstává otevřená.
                window.menu_open &= super::pickers::stays_open(key);
                self.write_setting(key, Some(&value));
            }
            SettingsMessage::SecretCheck(key) => self.recheck_secret_options(key),
            SettingsMessage::Reset(key) if crate::secrets::is_secret(key) => {
                if self.option_saving(key).is_none() {
                    self.ask_over_settings(Prompt::ConfirmDeleteOption { key });
                }
            }
            // Zápis se odebere ze zvolené vrstvy; pak platí společná hodnota, nebo výchozí.
            SettingsMessage::Reset(key) => {
                // Prázdná položka nabídky je taky návrat o vrstvu níž.
                window.menu_open &= super::pickers::stays_open(key);
                window.ring.follow(field_id(key));
                self.write_setting(key, None);
            }
            SettingsMessage::KeyFilter(filter) => {
                window.key_filter = filter;
                window.focus = None;
            }
            SettingsMessage::KeyRecord(action) => {
                window.key_clash = None;
                window.key_hint = None;
                window.errors.remove(action);
                window.recording = (window.recording != Some(action)).then_some(action);
            }
            SettingsMessage::KeyCancel => {
                if let Some(clash) = window.key_clash.take() {
                    window.ring.follow(field_id(clash.action));
                }
            }
            SettingsMessage::KeyForce => {
                let Some(clash) = window.key_clash.take() else {
                    return;
                };
                window.ring.follow(field_id(clash.action));
                // Dvě akce jednu zkratku mít nemůžou (`Keymap::build`), dosavadní o ni přijde.
                for other in clash.others {
                    self.write_shortcut(other, String::new());
                }
                if clash.reset {
                    let path = format!("keys.{}", clash.action);
                    self.write_setting_at(clash.action, &path, None);
                } else {
                    self.write_shortcut(clash.action, clash.shortcut);
                }
            }
            SettingsMessage::KeyReset(action) => {
                window.ring.follow(field_id(action));
                self.reset_shortcut(action);
            }
            SettingsMessage::Module(id, enable) => {
                if window.scope == Scope::Vault {
                    self.toggle_module(&ModuleToggle { id, enable });
                } else {
                    self.toggle_shown_module(id, enable, false);
                }
            }
            SettingsMessage::ModuleReset(id) => {
                window.ring.follow(stop_id("switch", id));
                let was = self.module_on(TASKS);
                self.write_setting_at(id, &format!("modules.{id}"), None);
                self.module_tasks_changed(was);
            }
        }
    }

    /// Zapne nebo vypne modul v rozsahu, který okno ukazuje a který není otevřený vault: jen
    /// v jeho `config.toml`. Změna jiného vaultu běžící aplikaci nemění, společná se projeví,
    /// pokud ji otevřený vault nepřebíjí. Vypnutí modulu, na kterém závisí jiné, se potvrdí.
    fn toggle_shown_module(&mut self, id: &'static str, enable: bool, force: bool) {
        let scope = self.settings_scope();
        let file = self.settings_target(&scope);
        let Some(window) = &mut self.settings else {
            return;
        };
        let (modules, below) = match (&scope, &mut window.other, &mut window.shared_modules) {
            (Scope::Other(_), Some(other), _) => (&mut other.modules, other.layers.global.clone()),
            (Scope::Global, _, Some(shared)) => (shared, toml::Table::new()),
            _ => return,
        };
        match modules.set_enabled(id, enable, force) {
            Toggle::Done(changed) => {
                window.errors.remove(id);
                let written = file.and_then(|file| {
                    changed.iter().try_for_each(|module| {
                        samar_core::write_module(&file, module, modules.is_enabled(module), &below)
                    })
                });
                if let Err(error) = written {
                    window.errors.insert(id, error);
                }
                if scope == Scope::Global {
                    let was = self.module_on(TASKS);
                    self.reload_config();
                    self.module_tasks_changed(was);
                } else {
                    self.refresh_settings_layers();
                }
            }
            Toggle::NeedsConfirmation(dependents) => self.ask_module_off(id, dependents, scope),
            Toggle::Unknown => {}
        }
    }

    /// Zapnuté úkoly potřebují data z indexu; `was` = byly zapnuté už před změnou.
    fn module_tasks_changed(&mut self, was: bool) {
        if !was && self.module_on(TASKS) {
            self.refresh_tasks();
        }
    }

    /// Potvrzené vypnutí modulu `id` v rozsahu `scope`, dokud ho okno ukazuje.
    pub(super) fn confirm_shown_module_off(&mut self, id: &'static str, scope: &Scope) {
        if self.settings_scope() == *scope {
            self.toggle_shown_module(id, false, true);
        }
    }

    /// Co má Esc udělat: `None` = hotovo (zavřel se rozbalovací seznam).
    fn escape_step(&mut self) -> Option<SettingsMessage> {
        let compact = self.mobile.compact();
        let form = self.vault_form_shown();
        let window = self.settings.as_mut()?;
        if std::mem::take(&mut window.menu_open) {
            window.menu_epoch = window.menu_epoch.wrapping_add(1);
            return None;
        }
        if window.key_clash.is_some() {
            return Some(SettingsMessage::KeyCancel);
        }
        Some(if !window.search.is_empty() {
            SettingsMessage::SearchClear
        } else if !window.key_filter.is_empty() {
            SettingsMessage::KeyFilter(String::new())
        } else if form {
            if self.ask_unsaved(After::CloseForm) {
                return None;
            }
            SettingsMessage::Vaults(VaultsMessage::Cancel)
        } else if compact && !window.nav_open {
            SettingsMessage::ShowNav
        } else {
            SettingsMessage::Close
        })
    }

    /// Stisk při nahrávání zkratky (UX-06): Esc nahrávání zruší, Backspace nebo Delete akci
    /// odpojí, jiná klávesa s Ctrl nebo Alt a funkční klávesa se uloží. Samotné modifikátory
    /// čekají dál; klávesy, kterými se píše a ovládá okno (písmena, Enter, Tab, šipky),
    /// a vyhrazené zkratky taky, ale řeknou proč.
    /// `false` = nic se nenahrává, stisk patří dál.
    pub(super) fn record_key(
        &mut self,
        key: &iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> bool {
        use iced::keyboard::Key;
        use iced::keyboard::key::Named;
        let Some(window) = &mut self.settings else {
            return false;
        };
        let Some(action) = window.recording else {
            return false;
        };
        let text = match key {
            Key::Named(Named::Escape) => {
                window.recording = None;
                return true;
            }
            Key::Named(Named::Backspace | Named::Delete) if modifiers.is_empty() => String::new(),
            _ => match keys::shortcut_of(key, modifiers) {
                Some(shortcut)
                    if shortcut.ctrl || shortcut.alt || keys::is_function_key(&shortcut.key) =>
                {
                    if let Some(reason) = keys::reserved_reason(&shortcut) {
                        window.key_hint = Some(format!("{reason}."));
                        return true;
                    }
                    shortcut.to_string()
                }
                Some(shortcut) => {
                    let pressed = keys::readable(&shortcut.to_string());
                    window.key_hint = Some(format!("{pressed}: Přidej Ctrl nebo Alt"));
                    return true;
                }
                None => return true,
            },
        };
        window.recording = None;
        self.assign_shortcut(action, text);
        true
    }

    /// Nastavení, které platí ve zvoleném rozsahu: vault přes společné, nebo jen společné.
    fn shown_table(&self) -> toml::Table {
        let scope = self.settings_scope();
        self.layers_for(&scope)
            .map(|layers| match scope {
                Scope::Vault | Scope::Other(_) => layers.merged(),
                Scope::Global => layers.global.clone(),
            })
            .unwrap_or_default()
    }

    /// Zkratka každé akce ve zvoleném rozsahu (z `[keys]` nebo výchozí) a varování ke kolizím.
    pub(super) fn effective_shortcuts(
        &self,
    ) -> (
        BTreeMap<&'static str, String>,
        BTreeMap<&'static str, Vec<&'static str>>,
    ) {
        let merged = self.shown_table();
        let mut shortcuts = BTreeMap::new();
        for (action, default) in keys::DEFAULTS {
            if !self.shown_modules().action_enabled(action) {
                continue;
            }
            shortcuts.insert(*action, shortcut_text(&merged, action, default));
        }
        let mut owners: BTreeMap<Shortcut, Vec<&'static str>> = BTreeMap::new();
        for (action, text) in &shortcuts {
            if let Some(shortcut) = Shortcut::parse(text) {
                owners.entry(shortcut).or_default().push(action);
            }
        }
        let mut clashes: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
        for actions in owners.values().filter(|a| a.len() > 1) {
            for action in actions {
                clashes.insert(
                    action,
                    actions.iter().copied().filter(|a| a != action).collect(),
                );
            }
        }
        (shortcuts, clashes)
    }

    /// Popisek akce: z palety (registr modulů, příkazy jádra), jinak jméno akce.
    pub(super) fn action_label(&self, action: &str) -> String {
        self.modules
            .all_commands()
            .find(|c| c.action == action)
            .map(|c| c.label.to_owned())
            .or_else(|| super::palette::command_label(action))
            .or_else(|| {
                CORE_LABELS
                    .iter()
                    .find(|(a, _)| *a == action)
                    .map(|(_, label)| (*label).to_owned())
            })
            .unwrap_or_else(|| action.to_owned())
    }

    /// Má pole seznamové volby `key` jiný text než soubor?
    pub(super) fn block_changed(&self, key: &str) -> bool {
        let base = self
            .settings
            .as_ref()
            .and_then(|window| window.block_base.get(key));
        match (base, self.settings_blocks.get(key)) {
            (Some(base), Some(content)) => content.text() != *base,
            _ => false,
        }
    }

    /// Zapomene rozepsaný text seznamové volby; [`Self::load_blocks`] pak načte uložený.
    fn forget_block(&mut self, key: &str) {
        if let Some(window) = &mut self.settings {
            window.block_base.remove(key);
            window.errors.remove(key);
        }
    }

    /// Načte znovu všechny seznamové volby, i rozepsané (jiný rozsah, nové okno).
    fn reload_blocks(&mut self) {
        if let Some(window) = &mut self.settings {
            window.block_base.clear();
            for list in window.lists.values_mut() {
                list.form = None;
                list.refused = None;
            }
        }
        self.load_blocks();
    }

    /// Načte seznamové volby (položky i text) ze souboru zvoleného cíle (vault, nebo globální).
    /// Rozepsané nechá.
    pub(super) fn load_blocks(&mut self) {
        for Block { key, .. } in BLOCKS {
            self.load_list(key);
            if self.block_changed(key) {
                continue;
            }
            let Some(window) = &self.settings else {
                return;
            };
            let file = self.settings_target(&self.list_scope(window, key));
            let text = file
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|file| samar_core::settings::read_block(file, key))
                .unwrap_or_else(|error| format!("# {error}\n"));
            let content = iced::widget::text_editor::Content::with_text(&text);
            // Beze změny si pole nechá kurzor.
            if self
                .settings_blocks
                .get(key)
                .is_some_and(|old| old.text() == content.text())
                && self
                    .settings
                    .as_ref()
                    .is_some_and(|w| w.block_base.contains_key(key))
            {
                continue;
            }
            if let Some(window) = &mut self.settings {
                window.block_base.insert(key, content.text());
            }
            self.settings_blocks.insert(key, content);
        }
    }

    /// Zapíše seznamovou volbu `key`; nesmyslné položky ohlásí přenačtení konfigurace. `false` =
    /// zapsat nejde.
    fn save_block(&mut self, key: &'static str) -> bool {
        let Some(window) = &self.settings else {
            return false;
        };
        let scope = self.list_scope(window, key);
        let text = self
            .settings_blocks
            .get(key)
            .map(iced::widget::text_editor::Content::text)
            .unwrap_or_default();
        let result = self
            .list_target(key)
            .and_then(|file| samar_core::settings::write_block(&file, key, &text));
        match result {
            Ok(()) => {
                self.forget_block(key);
                // Pod pořadím rozbalené položky může být po úpravě textu jiná.
                if !self.item_changed(key) {
                    self.drop_item(key);
                }
                if matches!(scope, Scope::Other(_)) {
                    self.refresh_settings_layers();
                } else {
                    self.reload_config();
                }
                self.load_blocks();
                true
            }
            Err(error) => {
                if let Some(window) = &mut self.settings {
                    window.errors.insert(key, error);
                }
                false
            }
        }
    }

    /// Sekce O aplikaci: verze, licence a cesty ke konfiguraci.
    pub(super) fn about_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        let mut body = column![
            self.label(
                format!("Samar {}", env!("CARGO_PKG_VERSION")),
                colors.accent
            ),
            self.label(
                "Nativní poznámkový nástroj nad Markdownem. Licence MIT OR Apache-2.0.",
                colors.fg,
            ),
        ]
        .spacing(6);
        if let Some(workspace) = &self.workspace {
            let (global, vault) = workspace.config_files();
            body = body.push(self.about_path("Nastavení vaultu", &vault));
            if let Some(global) = global {
                body = body.push(self.about_path("Globální nastavení", global));
            }
        }
        if let Some(theme) = &self.theme_path {
            body = body.push(self.about_path("Motiv", theme));
        }
        body = body.push(self.stop_link(
            stop_id("help", ABOUT),
            "Uživatelská příručka (README)",
            false,
            Message::OpenHelp,
            keys::tip(&self.keymap, "Otevřít uživatelskou příručku", "user-guide"),
        ));
        body.into()
    }

    /// Řádek s cestou: ukazuje ji zkrácenou, celá je v bublině a zkopíruje se odkazem.
    fn about_path<'a>(&'a self, name: &'static str, path: &Path) -> Element<'a, Message> {
        let full = path.display().to_string();
        let shown = self.label(
            format!("{name}: {}", crate::view::tilde(path)),
            self.theme.colors.muted,
        );
        let copied = self
            .settings
            .as_ref()
            .and_then(|window| window.copied.as_ref())
            .is_some_and(|(path, _)| *path == full);
        row![
            self.with_bubble(shown, full.clone(), None),
            self.stop_link(
                stop_id("copy", name),
                if copied {
                    "Zkopírováno"
                } else {
                    "Kopírovat cestu"
                },
                true,
                Message::CopyPath(full),
                "Zkopírovat celou cestu do schránky".to_owned(),
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .wrap()
        .into()
    }

    /// Akce dostupné v editoru zkratek po pojmenovaných skupinách: nejdřív akce jádra
    /// ([`keys::CORE_GROUPS`]), pak akce modulů po skupinách, ve kterých jsou moduly v navigaci.
    /// Akce vypnutých modulů a prázdné skupiny chybí.
    fn shortcut_groups(&self) -> Vec<(&'static str, Vec<&'static str>)> {
        let actions = || {
            keys::DEFAULTS
                .iter()
                .map(|(action, _)| *action)
                .filter(|action| self.shown_modules().action_enabled(action))
        };
        let owner = |action: &str| {
            self.modules
                .owner_of_action(action)
                .and_then(|id| self.modules.manifest(id))
                .map(|manifest| manifest.group)
        };
        let core = keys::CORE_GROUPS.iter().map(|(name, members)| {
            let members = actions().filter(|action| members.contains(action));
            (*name, members.collect::<Vec<_>>())
        });
        let modules = self.module_groups().map(|group| {
            let members = actions().filter(|action| owner(action) == Some(group));
            (group.name(), members.collect())
        });
        // Akce modulu vynechaného při kompilaci nemá vlastníka ani skupinu jádra.
        let rest = actions()
            .filter(|action| owner(action).is_none() && keys::core_group(action).is_none())
            .collect();
        core.chain(modules)
            .chain([("Ostatní", rest)])
            .filter(|(_, members)| !members.is_empty())
            .collect()
    }

    /// Stránka Zkratky: filtr a karty příkazů po oblastech, v širším okně ve dvou sloupcích.
    pub(super) fn keys_editor<'a>(
        &'a self,
        window: &'a SettingsWindow,
        room: f32,
    ) -> Element<'a, Message> {
        let theme = self.theme.clone();
        let filter = text_input("Filtrovat příkazy a klávesy…", &window.key_filter)
            .id(keys_filter_id())
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([5, 8])
            .on_input(|filter| Message::Settings(SettingsMessage::KeyFilter(filter)))
            .style(move |_, status| style::field(&theme, status));
        let filter = self.with_tip(
            filter,
            "Ukázat jen příkazy podle názvu (zalomit) nebo kláves (Ctrl+K); Esc filtr vymaže"
                .to_owned(),
        );
        let mut list = column![
            filter,
            self.small(
                "Klikni na zkratku a stiskni novou. Esc nahrávání zruší, Backspace nebo Delete zkratku odebere."
                    .to_owned(),
                self.theme.colors.muted,
            ),
        ]
        .spacing(8);
        let state = self.shortcut_state();
        let wide = room >= KEY_COLUMNS_MIN;
        let mut empty = true;
        // Ve skupině je pořadí výchozí mapy kláves, ne abeceda identifikátorů (UX-06).
        for (name, mut actions) in self.shortcut_groups() {
            actions.retain(|action| {
                state.shortcuts.get(action).is_some_and(|shortcut| {
                    shortcut_matches(
                        &window.key_filter,
                        &[&self.action_label(action), name],
                        shortcut,
                    )
                })
            });
            if actions.is_empty() {
                continue;
            }
            empty = false;
            let half = if wide {
                actions.len().div_ceil(2)
            } else {
                actions.len()
            };
            let columns = actions.chunks(half).map(|part| {
                let rows = part
                    .iter()
                    .filter_map(|action| self.key_row(window, action, &state));
                column(rows).width(Length::Fill).into()
            });
            let mut columns: Vec<Element<'_, Message>> = columns.collect();
            // Jediný příkaz zůstane ve své polovině, ať jsou kapsle pod sebou.
            if wide && columns.len() == 1 {
                columns.push(Space::new().width(Length::Fill).into());
            }
            let body = row(columns).spacing(16);
            let card = self.settings_card(Some(name), vec![container(body).padding([6, 0]).into()]);
            list = list.push(container(card).padding(iced::Padding::ZERO.top(10)));
        }
        if empty {
            list = list.push(self.label("Žádný příkaz filtru neodpovídá.", self.theme.colors.fg));
        }
        list.into()
    }

    /// Zkratky, kolize a vrstvy nastavení pro řádky [`Self::key_row`].
    pub(super) fn shortcut_state(&self) -> ShortcutState {
        let (shortcuts, clashes) = self.effective_shortcuts();
        let layers = self
            .layers_for(&self.settings_scope())
            .cloned()
            .unwrap_or_default();
        ShortcutState {
            shortcuts,
            clashes,
            global: layers.global,
            vault: layers.vault,
        }
    }

    /// Řádek příkazu: název a vpravo jeho zkratka jako klávesy; klik nebo Enter na ni nahraje
    /// novou. Pod názvem je původ zkratky, návrat o vrstvu níž a kolize. Akce vypnutého modulu
    /// řádek nemá.
    pub(super) fn key_row<'a>(
        &'a self,
        window: &'a SettingsWindow,
        action: &'static str,
        state: &ShortcutState,
    ) -> Option<Element<'a, Message>> {
        let colors = &self.theme.colors;
        let msg = |m: SettingsMessage| Message::Settings(m);
        let current = state.shortcuts.get(action)?;
        let name = self.action_label(action);
        let clashes = state.clashes.get(action);
        let recording = window.recording == Some(action);
        let tip = if recording {
            "Stiskni novou zkratku; Esc nahrávání zruší, Backspace nebo Delete zkratku odebere"
                .to_owned()
        } else {
            format!("Změnit zkratku příkazu „{name}“: klikni a stiskni klávesy")
        };
        let face = button(self.key_caps(current, recording, clashes.is_some()))
            .padding(2)
            .on_press(msg(SettingsMessage::KeyRecord(action)))
            .style(|_, _| button::Style::default());
        // Při nahrávání patří každý stisk zkratce, ne tlačítku.
        let keys = self.stop(
            field_id(action),
            self.with_tip(face, tip),
            (!recording).then(|| msg(SettingsMessage::KeyRecord(action))),
        );
        let path = format!("keys.{action}");
        let in_vault = lookup(&state.vault, &path).and_then(toml::Value::as_str);
        let in_global = lookup(&state.global, &path).and_then(toml::Value::as_str);
        let (own, shared) = match window.scope {
            Scope::Vault | Scope::Other(_) => (in_vault, in_global),
            Scope::Global => (in_global, None),
        };
        let mut info = column![self.label(name, colors.fg)].spacing(2);
        if own.is_some() {
            let (label, back) = match shared {
                Some(shared) => ("Použít společnou", shared),
                None => ("Vrátit výchozí", default_shortcut(action)),
            };
            info = info.push(self.stop_link(
                stop_id("key-reset", action),
                label,
                false,
                msg(SettingsMessage::KeyReset(action)),
                format!(
                    "Odebrat vlastní zkratku; pak platí {}",
                    spoken_shortcut(back)
                ),
            ));
        } else if shared.is_some() {
            info = info.push(self.small("Ze společného nastavení".to_owned(), colors.muted));
        }
        let line = row![info.width(Length::Fill), keys]
            .spacing(10)
            .align_y(Alignment::Center);
        let mut item = column![line].spacing(4);
        if window.scope == Scope::Global
            && let Some(own) = in_vault
        {
            item = item.push(self.small(
                format!(
                    "Otevřený vault má vlastní zkratku: {}",
                    spoken_shortcut(own)
                ),
                colors.accent,
            ));
        }
        let names = |actions: &[&'static str]| {
            let names: Vec<String> = actions
                .iter()
                .map(|other| self.action_label(other))
                .collect();
            names.join(", ")
        };
        if let Some(clash) = window.key_clash.as_ref().filter(|c| c.action == action) {
            let others = names(&clash.others);
            let loss = if clash.others.len() == 1 {
                "ta o ni přijde"
            } else {
                "ty o ni přijdou"
            };
            let shortcut = spoken_shortcut(&clash.shortcut);
            item =
                item.push(self.outcome_line(format!("{shortcut} teď má {others}; {loss}"), true));
            item = item.push(
                row![
                    self.stop_link(
                        stop_id("key-force", action),
                        "Přesunout sem",
                        true,
                        msg(SettingsMessage::KeyForce),
                        format!("Nastavit zkratku tady a odebrat ji příkazu {others}"),
                    ),
                    self.stop_link(
                        stop_id("key-cancel", action),
                        "Zrušit",
                        false,
                        msg(SettingsMessage::KeyCancel),
                        "Nechat dosavadní zkratku (Esc)".to_owned(),
                    ),
                ]
                .spacing(12),
            );
        } else if let Some(others) = clashes {
            item = item.push(self.outcome_line(format!("Kolize s: {}", names(others)), true));
        }
        if let Some(hint) = window.key_hint.as_ref().filter(|_| recording) {
            item = item.push(self.outcome_line(hint.clone(), true));
        }
        let ignored = own
            .and_then(Shortcut::parse)
            .and_then(|shortcut| keys::reserved_reason(&shortcut));
        if let Some(reason) = ignored {
            item = item.push(self.outcome_line(
                format!("V souboru nastavení je zkratka, která neplatí: {reason}."),
                true,
            ));
        }
        if let Some(error) = window.errors.get(action) {
            item = item.push(self.field_error(window, action, error));
        }
        Some(self.card_line(item, window.focus == Some(action), 5.0))
    }

    /// Zkratka jako kapsle kláves. Při nahrávání je tu výzva ke stisku, bez zkratky tlumený text.
    fn key_caps<'a>(&self, shortcut: &str, recording: bool, clash: bool) -> Element<'a, Message> {
        let c = &self.theme.colors;
        let size = style::small_size(self.theme.font.size);
        let cap = |label: String, color: samar_theme::Rgba, filled: bool| -> Element<'a, Message> {
            let border = style::color(if recording || clash { color } else { c.border });
            let fill = style::color(if recording { c.selection } else { c.bg });
            container(
                text(label)
                    .font(self.ui_font.font)
                    .size(size)
                    .wrapping(text::Wrapping::None)
                    .color(style::color(color)),
            )
            .padding([2, 7])
            .style(move |_| container::Style {
                background: filled.then(|| fill.into()),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: style::RADIUS_ROW.into(),
                },
                ..container::Style::default()
            })
            .into()
        };
        if recording {
            return cap(KEY_WAITS.to_owned(), c.heading, true);
        }
        if shortcut.trim().is_empty() {
            return cap("bez zkratky".to_owned(), c.muted, false);
        }
        let color = if clash { c.error } else { c.heading };
        let parts = keys::readable(shortcut);
        row(parts
            .split('+')
            .map(|part| cap(part.trim().to_owned(), color, true)))
        .spacing(4)
        .into()
    }
}

/// Zkratka akce v tabulce nastavení, jinak výchozí.
fn shortcut_text(table: &toml::Table, action: &str, default: &str) -> String {
    lookup(table, &format!("keys.{action}"))
        .and_then(toml::Value::as_str)
        .filter(|text| usable_shortcut(text))
        .unwrap_or(default)
        .to_owned()
}

/// Vyhrazená zkratka z ručně upraveného souboru se nepoužije ([`keys::reserved`]).
fn usable_shortcut(text: &str) -> bool {
    Shortcut::parse(text).is_none_or(|shortcut| keys::reserved(&shortcut).is_none())
}

fn default_shortcut(action: &str) -> &'static str {
    keys::DEFAULTS
        .iter()
        .find(|(id, _)| *id == action)
        .map_or("", |(_, keys)| *keys)
}

/// Zkratka ve větě.
fn spoken_shortcut(shortcut: &str) -> String {
    if shortcut.trim().is_empty() {
        "bez zkratky".to_owned()
    } else {
        keys::readable(shortcut)
    }
}

/// Odpovídá příkaz filtru stránky Zkratky? Slova se hledají v názvech (bez diakritiky) i mezi
/// klávesami. Dotaz s „+“ jsou jen klávesy na pořadí nezávislé: „ctrl+k“ najde i Ctrl+Shift+K.
fn shortcut_matches(filter: &str, names: &[&str], shortcut: &str) -> bool {
    let filter = fold_text(filter);
    let caps: Vec<String> = shortcut
        .split('+')
        .chain(keys::readable(shortcut).split('+'))
        .map(|key| fold_text(key.trim()))
        .collect();
    // Jediný znak je celá klávesa, delší text i její začátek (`sh` = Shift).
    let pressed = |word: &str| {
        caps.iter()
            .any(|cap| cap == word || (word.chars().count() > 1 && cap.starts_with(word)))
    };
    let combo = filter.trim();
    if combo.len() > 1 && combo.contains('+') {
        return combo
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .all(pressed);
    }
    let names: Vec<String> = names.iter().map(|name| fold_text(name)).collect();
    filter
        .split_whitespace()
        .all(|word| pressed(word) || names.iter().any(|name| name.contains(word)))
}

/// Podklady řádků zkratek ve zvoleném rozsahu.
#[derive(Debug, Default)]
pub(super) struct ShortcutState {
    shortcuts: BTreeMap<&'static str, String>,
    clashes: BTreeMap<&'static str, Vec<&'static str>>,
    global: toml::Table,
    vault: toml::Table,
}

/// Volby, které jde zapsat do vaultu i pro všechny vaulty: ne vzhled (`theme.toml` vaultu) a ne
/// volby platné jen globálně.
pub(super) fn scoped(key: &str) -> bool {
    !key.starts_with(THEME_PREFIX) && !super::modules::global_only(key)
}

/// Id textového pole volby nebo zkratky (zjištění, jestli má klávesnici).
pub(super) fn field_id(key: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("settings-field-{key}"))
}

/// Id řádku zvýrazněné volby nebo modulu; na stránce je nejvýš jeden.
pub(super) fn focus_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-focus")
}

/// Id rozbalené položky seznamu s formulářem.
pub(super) fn open_item_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-open-item")
}

/// Odroluje obsah Nastavení tak, aby byl zvýrazněný řádek celý vidět: o co nejméně, a když už
/// vidět je, vůbec. Polohu řádku přečte ze skutečného rozložení, protože řádky mají různou výšku.
#[derive(Debug)]
pub(super) struct ScrollToFocus {
    /// Kam se roluje: zvýrazněný řádek, nebo rozbalená položka.
    target: iced::widget::Id,
    /// Stránka se právě otevřela: posun té předchozí neplatí.
    fresh: bool,
    /// Posuvná plocha, výška jejího obsahu a dosavadní posun.
    view: Option<(iced::Rectangle, f32, f32)>,
    /// Zvýrazněný řádek.
    row: Option<iced::Rectangle>,
}

impl ScrollToFocus {
    pub(super) fn new(target: ScrollTarget) -> Self {
        Self {
            target: if target == ScrollTarget::Item {
                open_item_id()
            } else {
                focus_id()
            },
            fresh: target == ScrollTarget::Jump,
            view: None,
            row: None,
        }
    }
}

impl<T: 'static> iced::advanced::widget::Operation<T> for ScrollToFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        if id == Some(&self.target) {
            self.row = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::widget::Id>,
        bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        translation: iced::Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if id == Some(&settings_body_id()) {
            self.view = Some((bounds, content_bounds.height, translation.y));
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<T> {
        use iced::advanced::widget::operation::{Outcome, scrollable};
        let (Some((view, content, offset)), Some(row)) = (self.view, self.row) else {
            return Outcome::None;
        };
        let start = if self.fresh { 0.0 } else { offset };
        let target = nearest_offset(view, content, start, row).unwrap_or(start);
        if (target - offset).abs() <= 0.5 {
            return Outcome::None;
        }
        Outcome::Chain(Box::new(scrollable::scroll_to(
            settings_body_id(),
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(target),
            },
        )))
    }
}

/// Id obsahu Nastavení: podle něj se pozná, která pole do dialogu patří.
pub(super) fn dialog_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-dialog")
}

/// Id filtru stránky Zkratky.
pub(super) fn keys_filter_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-keys-filter")
}

pub(crate) fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-search")
}

/// Id posuvné plochy s volbami oddílu (posun k volbě z výsledku hledání).
pub(crate) fn settings_body_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-body")
}

/// Id posuvného seznamu oddílů v navigaci (fokus ho odroluje k položce).
pub(super) fn settings_nav_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-nav")
}

/// Barvy náhledu tématu v nabídce: pozadí, plocha, text, nadpis a zvýraznění.
fn swatch_colors(name: &str) -> Vec<samar_theme::Rgba> {
    let pick = |name: &str| {
        samar_theme::preset_colors(name).map(|c| [c.bg, c.surface, c.fg, c.heading, c.accent])
    };
    match name {
        // Podle systému: půlka světlého a půlka tmavého tématu.
        "system" => pick("default")
            .into_iter()
            .flat_map(|c| c.into_iter().take(3))
            .chain(pick("dark").into_iter().flat_map(|c| c.into_iter().skip(2)))
            .collect(),
        _ => pick(name).map(Vec::from).unwrap_or_default(),
    }
}

impl Samar {
    /// Výběr motivu: dlaždice s náhledem barev, ne řada přepínacích tlačítek (issue #300).
    pub(super) fn theme_picker<'a>(
        &'a self,
        choices: &'static [(&'static str, &'static str)],
        value: &Value,
    ) -> Element<'a, Message> {
        let size = self.theme.font.size;
        let mut tiles = row![].spacing(8);
        for (name, label) in choices {
            let active = *value == Value::Text((*name).to_owned());
            let mut strip = row![].spacing(0);
            let colors = swatch_colors(name);
            let last = colors.len().saturating_sub(1);
            for (index, color) in colors.into_iter().enumerate() {
                // Krajní barvy jsou zaoblené, aby nepřekryly rohy obrysu.
                let inner = style::RADIUS_ROW - 1.0;
                let (left, right) = (
                    if index == 0 { inner } else { 0.0 },
                    if index == last { inner } else { 0.0 },
                );
                strip = strip.push(
                    container(Space::new())
                        .width(Length::Fixed(16.0))
                        .height(Length::Fixed(22.0))
                        .style(move |_| container::Style {
                            background: Some(style::color(color).into()),
                            border: iced::Border {
                                radius: iced::border::left(left).right(right),
                                ..iced::Border::default()
                            },
                            ..container::Style::default()
                        }),
                );
            }
            let border = style::color(style::swatch_outline(&self.theme.colors));
            // Obrys má kolem barev vlastní místo, jinak by ho zakryly.
            let swatch = container(strip)
                .padding(1)
                .style(move |_| container::Style {
                    border: iced::Border {
                        color: border,
                        width: 1.0,
                        radius: style::RADIUS_ROW.into(),
                    },
                    ..container::Style::default()
                });
            let theme = self.theme.clone();
            let tile = button(
                column![
                    swatch,
                    text(*label)
                        .font(self.ui_font.font)
                        .size(size - 1.0)
                        .color(style::color(if active {
                            self.theme.colors.heading
                        } else {
                            self.theme.colors.fg
                        })),
                ]
                .spacing(6),
            )
            .padding(6)
            .on_press(Message::Settings(SettingsMessage::Set(
                "theme.preset",
                Value::Text((*name).to_owned()),
            )))
            .style(move |_, status| {
                let c = &theme.colors;
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: (active || hovered).then(|| style::color(c.selection).into()),
                    border: iced::Border {
                        color: style::color(if active { c.accent } else { c.border }),
                        width: if active { 2.0 } else { 1.0 },
                        radius: style::RADIUS_TILE.into(),
                    },
                    shadow: if active {
                        style::glow(&theme, 0.8)
                    } else {
                        iced::Shadow::default()
                    },
                    ..button::Style::default()
                }
            });
            let tip = if active {
                format!("Motiv {label} (používá se)")
            } else {
                format!("Použít motiv {label}")
            };
            tiles = tiles.push(self.with_tip(tile, tip));
        }
        let tiles = tiles.wrap().vertical_spacing(8);
        let current = choices
            .iter()
            .position(|(name, _)| *value == Value::Text((*name).to_owned()));
        let (left, right) = neighbours(choices, current, |(name, _)| {
            Message::Settings(SettingsMessage::Set(
                "theme.preset",
                Value::Text((*name).to_owned()),
            ))
        });
        self.bare_stop(field_id("theme.preset"), tiles)
            .on_sides(left, right)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::keyring::tests::settle;
    use crate::app::tests::{app, vault_dir};
    use std::fs;

    #[test]
    fn samar_sections_match_shared_schema() {
        // Oddíly sdíleného schématu bez těch, které jsou na počítači součástí jiného.
        let merged = |id: &str| MERGED_SECTIONS.iter().any(|(section, _)| *section == id);
        let shared: Vec<(&str, &str)> = samar_settings::SECTIONS
            .into_iter()
            .filter(|(id, _)| !merged(id))
            .collect();
        let local: Vec<(&str, &str)> = SAMAR_SECTIONS
            .iter()
            .filter(|(id, _, _)| *id != VAULTS)
            .map(|(id, name, _)| (*id, *name))
            .collect();
        assert_eq!(local, shared);
        let app = app();
        for (section, page) in MERGED_SECTIONS {
            assert!(samar_settings::section_name(section).is_some());
            assert_eq!(app.page_of(section), Some(page));
        }
        assert_eq!(app.nav_order().len(), 14);
        assert_eq!(app.page_of("neznámý"), None);
    }

    /// Vault s vlastním a společným `config.toml` a otevřeným Nastavením.
    fn layered(global: &str, vault: &str) -> (tempfile::TempDir, PathBuf, Samar) {
        let dir = vault_dir(&[("a.md", "x"), (".samar/config.toml", vault)]);
        let file = dir.path().join("global.toml");
        fs::write(&file, global).unwrap();
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(file.clone())).unwrap());
        app.load_modules();
        let _ = app.open_settings();
        (dir, file, app)
    }

    fn state_of(app: &Samar, key: &str, scope: Scope) -> OptionState {
        let schema = app.schema();
        let setting = schema.iter().find(|s| s.key == key).unwrap();
        app.option_state(setting, &scope)
    }

    #[test]
    fn every_core_setting_is_on_exactly_one_card() {
        let app = app();
        let blocks = BLOCKS
            .iter()
            .filter(|block| app.modules.manifest(block.section).is_none())
            .map(|block| (block.key, block.section));
        let options: Vec<(&str, &str)> = core_schema()
            .iter()
            .map(|setting| (setting.key, setting.section))
            .chain(blocks)
            .collect();
        for (key, section) in &options {
            let cards: Vec<&Card> = CARDS.iter().filter(|card| card.holds(key)).collect();
            assert_eq!(cards.len(), 1, "volba {key} je na kartách {cards:?}");
            assert_eq!(app.page_of(section), Some(cards[0].page), "{key}");
        }
        // Žádná položka karty není navíc.
        for own in CARDS.iter().flat_map(|card| card.keys) {
            assert!(options.iter().any(|(key, _)| covers(own, key)), "{own}");
        }
    }

    #[test]
    fn vaults_with_the_same_name_are_told_apart() {
        let labels = |open: Option<&str>, others: &[&str]| -> Vec<String> {
            let others: Vec<PathBuf> = others.iter().map(PathBuf::from).collect();
            scope_items(open.map(Path::new), &others)
                .into_iter()
                .map(|item| item.label)
                .collect()
        };
        assert_eq!(labels(None, &[]), ["Všechny vaulty"]);
        assert_eq!(
            labels(Some("/a/Deník"), &["/b/Deník", "/b/Práce"]),
            ["a/Deník (otevřený)", "b/Deník", "Práce", "Všechny vaulty"]
        );
        assert_eq!(
            labels(Some("/x/a/Deník"), &["/y/a/Deník"]),
            ["/x/a/Deník (otevřený)", "/y/a/Deník", "Všechny vaulty"]
        );
        // Dlouhý název se zkrátí uprostřed, začátek i konec zůstanou.
        let long = labels(None, &["/a/Velmi dlouhý název složky s poznámkami 2026"]);
        assert!(long[0].chars().count() <= SCOPE_NAME_MAX);
        assert!(long[0].starts_with("Velmi") && long[0].contains('…'));
        assert!(long[0].ends_with("2026"), "{}", long[0]);
    }

    /// Otevřený vault, vedle něj známý jiný (vrací se jeho cesta) a společný `config.toml`.
    fn two_vaults() -> ([tempfile::TempDir; 3], PathBuf, Samar) {
        let other = vault_dir(&[("a.md", "A")]);
        let open = vault_dir(&[("b.md", "B")]);
        let global = tempfile::tempdir().unwrap();
        let mut app = app();
        app.global_config = Some(global.path().join("config.toml"));
        let _ = app.open_vault(other.path());
        let _ = app.open_vault(open.path());
        let _ = app.open_settings();
        let path = app.recent.paths()[1].clone();
        app.settings_message(SettingsMessage::Scope(Scope::Other(path.clone())));
        ([other, open, global], path, app)
    }

    #[test]
    fn another_vault_is_edited_without_changing_the_running_app() {
        use super::super::modules::{TASKS, TOC};
        let ([_other, open, global], path, mut app) = two_vaults();
        let config = || fs::read_to_string(path.join(".samar/config.toml")).unwrap_or_default();
        let window = app.settings.as_ref().unwrap();
        assert_eq!(window.scopes.len(), 3);
        let scope = Scope::Other(path.clone());
        assert_eq!(window.scope, scope);
        let size = app.theme.font.size;
        let keymap = format!("{:?}", app.keymap);

        app.settings_message(SettingsMessage::Set("editor.wrap", Value::Bool(false)));
        assert!(config().contains("wrap = false"), "{}", config());
        let state = state_of(&app, "editor.wrap", scope.clone());
        assert_eq!((state.value, state.own), (Value::Bool(false), true));
        app.settings_message(SettingsMessage::Step("theme.font.size", 3));
        let theme = fs::read_to_string(path.join(".samar/theme.toml")).unwrap();
        assert!(theme.contains("size = 16"), "{theme}");
        app.assign_shortcut("find", "Ctrl+Alt+F1".to_owned());
        assert!(config().contains("find = \"Ctrl+Alt+F1\""), "{}", config());
        assert_eq!(app.effective_shortcuts().0["find"], "Ctrl+Alt+F1");
        app.settings_message(SettingsMessage::Section("editor"));
        *app.settings_blocks.get_mut("editor.rule").unwrap() =
            iced::widget::text_editor::Content::with_text(
                "[[editor.rule]]\nfolder = \"Deník\"\nmode = \"reading\"\n",
            );
        app.settings_message(SettingsMessage::BlockSave("editor.rule"));
        assert!(config().contains("[[editor.rule]]"), "{}", config());

        // Moduly: hned, nebo po potvrzení i se závislými.
        app.settings_message(SettingsMessage::Module(TOC, false));
        assert!(!app.shown_modules().is_enabled(TOC) && app.module_on(TOC));
        app.settings_message(SettingsMessage::Module(TASKS, false));
        assert!(app.prompt.is_some() && app.shown_modules().is_enabled(TASKS));
        let _ = app.update(Message::PromptSubmit);
        assert!(!app.shown_modules().is_enabled(TASKS) && app.module_on(TASKS));
        assert!(config().contains("tasks = false") && config().contains("time = false"));

        // Běžící aplikace a otevřený vault zůstaly, jak byly.
        assert!(app.editor.wraps());
        assert!((app.theme.font.size - size).abs() < f32::EPSILON);
        assert_eq!(format!("{:?}", app.keymap), keymap);
        assert!(!open.path().join(".samar/config.toml").exists());
        assert!(!open.path().join(".samar/theme.toml").exists());

        // Pravidla vrstev platí stejně: jen globální volba jde do společného souboru, přímé
        // mazání jen pro všechny vaulty.
        app.settings_message(SettingsMessage::Set("images.network", Value::Bool(true)));
        let shared = fs::read_to_string(global.path().join("config.toml")).unwrap();
        assert!(shared.contains("network = true"), "{shared}");
        assert!(!config().contains("network"));
        let state = state_of(&app, "images.network", scope);
        assert_eq!(state.value, Value::Bool(true));
        let direct = Value::Text("direct".into());
        app.settings_message(SettingsMessage::Set("files.delete-to", direct));
        assert!(!config().contains("direct"));
        let window = app.settings.as_ref().unwrap();
        assert!(window.errors.contains_key("files.delete-to"));

        // Zpět u otevřeného vaultu jsou zase jeho hodnoty.
        app.settings_message(SettingsMessage::Scope(Scope::Vault));
        assert_eq!(
            state_of(&app, "editor.wrap", Scope::Vault).value,
            Value::Bool(true)
        );
        assert!(app.shown_modules().is_enabled(TOC));
    }

    #[test]
    fn a_vanished_vault_returns_the_window_to_the_open_one() {
        let ([other, _open, _global], _path, mut app) = two_vaults();
        app.settings_message(SettingsMessage::Section("files"));
        drop(other);
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        let gone = app.recent.paths()[1].clone();
        app.settings_message(SettingsMessage::Scope(Scope::Other(gone)));
        let window = app.settings.as_ref().unwrap();
        assert_eq!(window.scope, Scope::Vault);
        assert!(window.errors.contains_key(SCOPE_ERROR));
    }

    #[test]
    fn without_a_vault_the_shared_and_known_vaults_can_be_set() {
        let ([_other, _open, global], path, app_before) = two_vaults();
        let mut app = app();
        app.global_config = Some(global.path().join("config.toml"));
        app.recent = app_before.recent.clone();
        let _ = app.open_settings();
        let window = app.settings.as_ref().unwrap();
        assert_eq!((&window.scope, window.scopes.len()), (&Scope::Global, 3));
        app.settings_message(SettingsMessage::Set("editor.wrap", Value::Bool(false)));
        let shared = fs::read_to_string(global.path().join("config.toml")).unwrap();
        assert!(shared.contains("wrap = false"), "{shared}");
        let state = state_of(&app, "editor.wrap", Scope::Global);
        assert_eq!((state.value, state.own), (Value::Bool(false), true));
        let scope = Scope::Other(path.clone());
        app.settings_message(SettingsMessage::Scope(scope.clone()));
        assert!(state_of(&app, "editor.wrap", scope).inherited);
        app.settings_message(SettingsMessage::Set("editor.indent", Value::Int(4)));
        let config = fs::read_to_string(path.join(".samar/config.toml")).unwrap();
        assert!(config.contains("indent = 4"), "{config}");
        // Otevřený vault okno převezme.
        let _ = app.open_vault(&path);
        assert_eq!(app.settings.as_ref().unwrap().scope, Scope::Vault);
        assert_eq!(
            state_of(&app, "editor.indent", Scope::Vault).value,
            Value::Int(4)
        );
    }

    #[test]
    fn direct_deleting_is_turned_on_only_for_all_vaults() {
        let (dir, global, mut app) = layered("", "");
        let direct = Value::Text("direct".to_owned());
        app.write_setting("files.delete-to", Some(&direct));
        let vault = dir.path().join(".samar/config.toml");
        assert!(!fs::read_to_string(&vault).unwrap().contains("direct"));
        assert!(!app.deletes_directly());
        let window = app.settings.as_ref().unwrap();
        assert!(window.errors["files.delete-to"].contains("Všechny vaulty"));

        app.settings_message(SettingsMessage::Scope(Scope::Global));
        app.write_setting("files.delete-to", Some(&direct));
        assert!(fs::read_to_string(&global).unwrap().contains("direct"));
        assert!(app.deletes_directly());
        assert!(
            !app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("files.delete-to")
        );
    }

    #[test]
    fn the_shared_view_shows_and_steps_the_shared_value() {
        let (dir, global, mut app) = layered("[editor]\nindent = 2\n", "[editor]\nindent = 6\n");
        let state = state_of(&app, "editor.indent", Scope::Vault);
        assert_eq!((state.value, state.own), (Value::Int(6), true));
        assert_eq!(state.reset, Some(ResetKind::Shared));
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        let state = state_of(&app, "editor.indent", Scope::Global);
        assert_eq!(state.value, Value::Int(2));
        assert_eq!(state.vault_value, Some(Value::Int(6)));
        app.settings_message(SettingsMessage::Step("editor.indent", 1));
        assert!(fs::read_to_string(&global).unwrap().contains("indent = 3"));
        let vault = dir.path().join(".samar/config.toml");
        assert!(fs::read_to_string(&vault).unwrap().contains("indent = 6"));
        // Odebrání vlastní hodnoty vaultu: začne platit společná a řekne se to.
        app.settings_message(SettingsMessage::Scope(Scope::Vault));
        app.settings_message(SettingsMessage::Reset("editor.indent"));
        let state = state_of(&app, "editor.indent", Scope::Vault);
        assert_eq!((state.value, state.own), (Value::Int(3), false));
        assert!(state.inherited && state.reset.is_none());
        assert!(fs::read_to_string(&global).unwrap().contains("indent = 3"));
    }

    #[test]
    fn shortcuts_follow_the_shown_scope() {
        let (_dir, _global, mut app) = layered(
            "[keys]\nfind = \"Ctrl+Alt+F1\"\n",
            "[keys]\nfind = \"Ctrl+Alt+F2\"\n",
        );
        let find = |app: &Samar| app.effective_shortcuts().0.get("find").cloned();
        assert_eq!(find(&app).as_deref(), Some("Ctrl+Alt+F2"));
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        assert_eq!(find(&app).as_deref(), Some("Ctrl+Alt+F1"));
    }

    #[test]
    fn a_taken_shortcut_waits_for_a_decision() {
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        let (dir, _global, mut app) = layered("", "");
        let config =
            || fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
        let record = |app: &mut Samar, key: Key, modifiers| {
            app.settings_message(SettingsMessage::KeyRecord("find"));
            assert!(app.record_key(&key, modifiers));
        };
        let taken = Key::Character("o".into());
        record(&mut app, taken.clone(), Modifiers::CTRL);
        let clash = app.settings.as_ref().unwrap().key_clash.clone().unwrap();
        assert_eq!(
            (clash.shortcut.as_str(), clash.others.as_slice()),
            ("Ctrl+O", ["quick-switcher"].as_slice())
        );
        assert!(!config().contains("find"), "{}", config());
        // Esc a „Zrušit“ nechají vše, jak bylo.
        app.settings_message(SettingsMessage::Escape);
        assert!(app.settings.as_ref().unwrap().key_clash.is_none());
        assert_eq!(app.effective_shortcuts().0["find"], "Ctrl+F");
        // „Přesunout sem“ zkratku přesune, takže opravdu platí.
        record(&mut app, taken, Modifiers::CTRL);
        app.settings_message(SettingsMessage::KeyForce);
        let (shortcuts, clashes) = app.effective_shortcuts();
        assert_eq!(
            (&*shortcuts["find"], &*shortcuts["quick-switcher"]),
            ("Ctrl+O", "")
        );
        assert!(clashes.is_empty());
        let running = |app: &Samar, action| app.keymap.shortcut(action).map(ToString::to_string);
        assert_eq!(running(&app, "find").as_deref(), Some("Ctrl+O"));
        assert_eq!(running(&app, "quick-switcher"), None);
        // Delete odebere, samotný Enter ani Tab zkratkou není.
        app.settings_message(SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Enter), Modifiers::empty()));
        assert_eq!(app.settings.as_ref().unwrap().recording, Some("find"));
        assert!(app.record_key(&Key::Named(Named::Delete), Modifiers::empty()));
        assert_eq!(app.effective_shortcuts().0["find"], "");
        assert!(config().contains("find = \"\""), "{}", config());
        app.settings_message(SettingsMessage::KeyReset("find"));
        assert_eq!(app.effective_shortcuts().0["find"], "Ctrl+F");
    }

    #[test]
    fn the_shortcut_filter_takes_names_and_keys() {
        let label = "Editor: smazat řádek";
        let found = |filter: &str| shortcut_matches(filter, &[label], "Ctrl+Shift+K");
        assert!(found("") && found("radek smaz") && found("ctrl+k") && found("k ctrl"));
        assert!(found("Ctrl+") && found("shift radek"));
        assert!(!found("ctrl+l") && !found("alt") && !found("vlozit"));
        assert!(shortcut_matches("vlevo", &["Zpět"], "Alt+Left"));
        assert!(shortcut_matches("alt+left", &["Zpět"], "Alt+Left"));
    }

    #[test]
    fn a_value_equal_to_the_default_is_not_changed() {
        let (_dir, _global, mut app) = layered("", "");
        app.settings_message(SettingsMessage::Set("editor.wrap", Value::Bool(true)));
        let state = state_of(&app, "editor.wrap", Scope::Vault);
        assert!(state.own && state.reset.is_none(), "{state:?}");
        app.settings_message(SettingsMessage::Set("editor.wrap", Value::Bool(false)));
        let state = state_of(&app, "editor.wrap", Scope::Vault);
        assert_eq!(state.reset, Some(ResetKind::Default));
        // Kde nenastavená volba znamená něco jiného než výchozí, jde zápis odebrat.
        let root = Value::Text("root".into());
        app.settings_message(SettingsMessage::Set("new-notes.location", root));
        let state = state_of(&app, "new-notes.location", Scope::Vault);
        assert_eq!(state.reset, Some(ResetKind::Unset));
        for key in UNSET_DIFFERS {
            assert!(app.schema().iter().any(|s| s.key == key), "{key}");
        }
    }

    #[test]
    fn the_scope_switch_is_only_where_both_scopes_make_sense() {
        let (_dir, _global, app) = layered("", "");
        let schema = app.schema();
        let switch = |page| app.has_scope_switch(page, &schema);
        for page in ["general", "appearance", "editor", "files", "keys"] {
            assert!(switch(page), "{page}");
        }
        assert!(!switch("about") && !switch(VAULTS));
        // Volba mapy je vždy globální, rozšíření ale jde nastavit v obou vrstvách.
        assert!(switch(ModuleGroup::Blocks.id()));
        assert!(switch(ModuleGroup::Tasks.id()));
        // Lišty a panely: tlačítka lišty poznámky.
        assert!(switch(ModuleGroup::Panels.id()));
    }

    #[test]
    fn search_ignores_diacritics_and_takes_words_separately() {
        use super::super::modules::{GRAPH, SYNC};
        let (_dir, _global, mut app) = layered("", "");
        let found = |app: &Samar, query: &str| -> Vec<Hit> {
            app.settings_hits(query)
                .into_iter()
                .flat_map(|group| group.items)
                .map(|(_, hit)| hit)
                .collect()
        };
        let has = |hits: &[Hit], key: &str| {
            hits.iter()
                .any(|hit| matches!(hit, Hit::Setting(s) if s.key == key))
        };
        assert!(has(&found(&app, "PISMO"), "theme.font.ui"));
        assert!(has(&found(&app, "editoru  pismo"), "theme.font.editor"));
        // Volby se najdou i podle příbuzných slov, která v popisu nejsou.
        for (query, key) in [
            ("msaa", samar_settings::ANTIALIASING_KEY),
            ("sidebar", samar_settings::LEFT_WIDTH_KEY),
            ("abeceda", samar_settings::TREE_SORT_KEY),
            ("sobota", samar_settings::FIRST_WEEKDAY_KEY),
            ("rozměry", samar_settings::WINDOW_WIDTH_KEY),
            ("nehotové", samar_settings::TASK_FILTER_KEY),
            ("rámeček", "theme.colors.border"),
        ] {
            assert!(has(&found(&app, query), key), "{query}");
        }
        assert!(!has(&found(&app, "editoru nesmysl"), "theme.font.editor"));
        // Název modulu slova doplní, ale sám jeho volby nevypíše.
        assert!(has(&found(&app, "jira token"), "jira.token"));
        let sync = found(&app, "synchronizace");
        assert!(sync.contains(&Hit::Module(SYNC)));
        // Připojení k WebDAV je na stránce Vaulty, dřívější společné volby se nenabízejí.
        for query in ["webdav", "synchronizace", "vault", "sync.url", "heslo"] {
            let groups = app.settings_hits(query);
            assert_eq!(
                groups.iter().any(|group| group.page == VAULTS),
                query != "sync.url",
                "{query}"
            );
            assert!(
                !found(&app, query)
                    .iter()
                    .any(|hit| matches!(hit, Hit::Setting(s) if s.section == SYNC)),
                "{query}"
            );
        }
        // Seznam skrytých voleb odpovídá schématu modulu.
        let shared: Vec<&str> = super::super::modules::sync_settings()
            .iter()
            .map(|s| s.key)
            .collect();
        assert_eq!(shared, SHARED_CONNECTION);
        // Zkratky podle názvu akce, oddíly podle názvu.
        assert!(found(&app, "hledat dalsi").contains(&Hit::Key("find-next")));
        assert_eq!(app.settings_hits("o aplikaci")[0].page, "about");
        // Volby vypnutého modulu se najdou také a jdou změnit.
        app.settings_message(SettingsMessage::Module(GRAPH, false));
        assert!(has(&found(&app, "popisky uzlu"), "graph.labels"));
        app.settings_message(SettingsMessage::Set("graph.labels", Value::Bool(false)));
        let state = state_of(&app, "graph.labels", Scope::Vault);
        assert_eq!(state.value, Value::Bool(false));
        assert!(app.settings_hits("  ").is_empty() && app.settings_hits("xyzq").is_empty());
    }

    #[test]
    fn a_match_in_the_name_comes_before_the_description() {
        let words = query_words("velikost písma");
        assert_eq!(match_rank(&words, "Velikost písma", &[], ""), Some(0));
        assert_eq!(
            match_rank(&words, "Písmo: velikost písma", &[], ""),
            Some(1)
        );
        assert_eq!(match_rank(&words, "Velikost", &["písma"], ""), Some(2));
        assert_eq!(match_rank(&words, "Jiné", &["velikost"], "písma"), Some(2));
        assert_eq!(match_rank(&words, "Jiné", &[], "velikost písma"), None);
        let (_dir, _global, app) = layered("", "");
        for query in ["pismo", "slozka", "graf"] {
            let groups = app.settings_hits(query);
            // Zkratky jsou vždy až za stránkami a volbami.
            let others = groups.iter().filter(|group| !group.only_shortcuts());
            assert!(others.map(HitGroup::best).is_sorted(), "{query}");
            assert!(
                groups.iter().map(HitGroup::only_shortcuts).is_sorted(),
                "{query}"
            );
            for group in groups {
                assert!(group.items.iter().map(|(rank, _)| *rank).is_sorted());
            }
        }
    }

    #[test]
    fn pages_are_found_by_card_names_and_synonyms() {
        let (_dir, _global, mut app) = layered("", "");
        for (query, page) in [
            ("motiv", "appearance"),
            ("téma", "appearance"),
            ("tmavý", "appearance"),
            ("světlý motiv", "appearance"),
            ("barvy", "appearance"),
            ("webdav", VAULTS),
            ("odebrat vault", VAULTS),
            ("smazat vault", VAULTS),
            ("zrušit vault", VAULTS),
            ("odpojit", VAULTS),
            ("přílohy a obrázky", "files"),
        ] {
            assert_eq!(app.settings_hits(query)[0].page, page, "{query}");
            app.settings_message(SettingsMessage::Search(query.to_owned()));
            app.settings_message(SettingsMessage::SearchSubmit);
            assert_eq!(app.settings.as_ref().unwrap().section, page, "{query}");
        }
        // Karta najde i volby, které na ní jsou.
        let hits = app.settings_hits("přílohy a obrázky");
        assert!(
            hits[0]
                .items
                .iter()
                .any(|(_, hit)| matches!(hit, Hit::Setting(s) if s.key == "images.network"))
        );
    }

    #[test]
    fn the_shared_theme_applies_until_the_vault_has_its_own() {
        let (dir, _global, mut app) = layered("", "");
        app.theme_path = Some(dir.path().join(".samar/theme.toml"));
        let own = dir.path().join(".samar/theme.toml");
        let shared = dir.path().join("theme.toml");
        let set = |app: &mut Samar, key, value: &str| {
            app.settings_message(SettingsMessage::Set(key, Value::Text(value.to_owned())));
        };
        let accent = |app: &Samar| app.theme.colors.accent.to_string();
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        set(&mut app, "theme.colors.accent", "#123456");
        assert!(!own.exists());
        assert!(fs::read_to_string(&shared).unwrap().contains("#123456"));
        assert_eq!(
            accent(&app),
            "#123456",
            "vault bez vlastní barvy ji převezme"
        );
        assert!(state_of(&app, "theme.colors.accent", Scope::Vault).inherited);
        // Vault má přednost a „Vrátit“ jde o vrstvu níž.
        app.settings_message(SettingsMessage::Scope(Scope::Vault));
        set(&mut app, "theme.colors.accent", "#654321");
        assert_eq!(accent(&app), "#654321");
        let state = state_of(&app, "theme.colors.accent", Scope::Vault);
        assert_eq!(state.reset, Some(ResetKind::Shared));
        let state = state_of(&app, "theme.colors.accent", Scope::Global);
        assert_eq!(state.vault_value, Some(Value::Text("#654321".into())));
        assert_eq!(state.value, Value::Text("#123456".into()));
        app.settings_message(SettingsMessage::Reset("theme.colors.accent"));
        assert_eq!(accent(&app), "#123456");
        // Vlastní motiv vaultu má vlastní barvy: společná k němu nepatří.
        set(&mut app, "theme.preset", "dark");
        let dark = samar_theme::preset_colors("dark").unwrap().accent;
        assert_eq!(accent(&app), dark.to_string());
        assert!(!state_of(&app, "theme.colors.accent", Scope::Vault).inherited);
        // Efekt se zapisuje jako true/false, „Podle motivu“ zápis odebere.
        set(&mut app, "theme.effects.glow", "true");
        assert!(app.theme.effects.glow);
        assert!(fs::read_to_string(&own).unwrap().contains("glow = true"));
        let state = state_of(&app, "theme.effects.glow", Scope::Vault);
        assert_eq!(state.value, Value::Text("true".into()));
        set(&mut app, "theme.effects.glow", "");
        assert!(!fs::read_to_string(&own).unwrap().contains("glow"));
    }

    #[test]
    fn modules_can_be_off_for_all_vaults_and_on_in_one() {
        let (dir, global, mut app) = layered("", "");
        let vault = || fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        let shared = || fs::read_to_string(&global).unwrap();
        let toc = super::super::modules::TOC;
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        app.settings_message(SettingsMessage::Module(toc, false));
        assert!(shared().contains("toc = false"), "{}", shared());
        assert!(!app.module_on(toc) && !app.shown_modules().is_enabled(toc));
        app.settings_message(SettingsMessage::Scope(Scope::Vault));
        app.settings_message(SettingsMessage::Module(toc, true));
        assert!(app.module_on(toc) && vault().contains("toc = true"));
        assert_eq!(app.module_layers(toc), (Some(true), Some(false)));
        app.reload_config();
        assert!(app.module_on(toc), "platí i po novém načtení");
        // Odebrání vlastní hodnoty: platí společné vypnutí.
        app.settings_message(SettingsMessage::ModuleReset(toc));
        assert!(!app.module_on(toc) && !vault().contains("toc"));
        // Vypnutí modulu se závislými se ptá i pro všechny vaulty.
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        app.settings_message(SettingsMessage::Module(TASKS, false));
        assert!(!shared().contains("tasks"));
        let _ = app.update(Message::PromptSubmit);
        assert!(shared().contains("tasks = false"), "{}", shared());
        assert!(!app.module_on(TASKS));
        assert!(!vault().contains("tasks"));
    }

    #[test]
    fn a_dismissed_config_warning_returns_only_when_its_text_changes() {
        let (_dir, global, mut app) = layered("[editor\n", "");
        let wrap = |app: &mut Samar, on: bool| {
            app.settings_message(SettingsMessage::Set("editor.wrap", Value::Bool(on)));
        };
        let sentence = |app: &Samar| {
            let notice = app.notice.as_deref();
            notice.and_then(|n| n.lines().next()).map(str::to_owned)
        };
        let on_line = |line: usize| {
            Some(format!(
                "Společné nastavení se nepodařilo načíst: chyba v global.toml na řádku {line}."
            ))
        };
        wrap(&mut app, false);
        assert_eq!(sentence(&app), on_line(1));
        let _ = app.update(Message::DismissNotice);
        wrap(&mut app, true);
        assert_eq!(app.notice, None, "zavřené varování se nevrací");
        // Jiná zavřená hláška na to nemá vliv.
        app.notice = Some("Něco se nepovedlo.".to_owned());
        let _ = app.update(Message::DismissNotice);
        wrap(&mut app, false);
        assert_eq!(app.notice, None);
        // Jiná chyba se ukáže, a po ní i ta původní.
        fs::write(&global, "[editor]\nindent = = 2\n").unwrap();
        wrap(&mut app, true);
        assert_eq!(sentence(&app), on_line(2));
        fs::write(&global, "[editor\n").unwrap();
        wrap(&mut app, false);
        assert_eq!(sentence(&app), on_line(1));
        // Nové otevření Nastavení si zavřené hlášky nepamatuje.
        let _ = app.update(Message::DismissNotice);
        app.close_settings();
        let _ = app.open_settings();
        wrap(&mut app, true);
        assert_eq!(sentence(&app), on_line(1));
    }

    #[test]
    fn a_jump_to_a_module_setting_opens_its_group_and_expands_it() {
        use super::super::modules::EXPORT;
        let (_dir, _global, mut app) = layered("", "");
        assert!(app.settings_memory.expanded.is_empty());
        app.settings_message(SettingsMessage::Goto("export.html-theme"));
        let window = app.settings.as_ref().unwrap();
        assert_eq!(window.section, ModuleGroup::Connections.id());
        assert_eq!(window.focus, Some("export.html-theme"));
        assert!(app.settings_memory.expanded.contains(EXPORT));
        // Rozbalení přežije zavření Nastavení.
        app.settings_message(SettingsMessage::Close);
        let _ = app.open_settings();
        assert!(app.settings_memory.expanded.contains(EXPORT));
        app.settings_message(SettingsMessage::Expand(EXPORT));
        assert!(app.settings_memory.expanded.is_empty());
    }

    #[test]
    fn tab_moves_focus_only_in_open_settings() {
        use iced::keyboard::{Key, Modifiers, key::Named};
        let tab = Key::Named(Named::Tab);
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        assert!(app.settings_tab(&tab, Modifiers::empty()).is_none());
        let _ = app.update(Message::OpenSettings);
        assert!(app.settings_tab(&tab, Modifiers::empty()).is_some());
        assert!(app.settings_tab(&tab, Modifiers::SHIFT).is_some());
        assert!(app.settings_tab(&tab, Modifiers::CTRL).is_none());
        let enter = Key::Named(Named::Enter);
        assert!(app.settings_tab(&enter, Modifiers::empty()).is_none());
    }

    /// Ukázky zápisu u seznamů projdou stejnými parsery jako `config.toml` a formulář je umí ukázat.
    #[test]
    fn the_examples_of_lists_parse() {
        let source: String = BLOCKS
            .iter()
            .map(|b| format!("{}\n\n", b.example))
            .collect();
        let config: VaultConfig = toml::from_str(&source).unwrap();
        let (items, warnings) = config.toolbar_items();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(items[0].label, "Uložit");
        let command = samar_core::ToolbarCommand::Action("save".into());
        assert_eq!(items[0].command, command);
        let (tasks, warnings) = config.task_options();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(tasks.statuses[0].name, "Rozpracováno");
        let mode = config.rule_mode("Deník/a.md");
        assert_eq!(mode, Some(samar_core::EditorMode::Reading));
        let template = config.template_for("Projekty/a.md");
        assert_eq!(template, (Some("Projekt".to_owned()), Vec::new()));
        assert!(config.extension("slova").0.read);
        let table: toml::Table = toml::from_str(&source).unwrap();
        for block in BLOCKS {
            let entries = samar_core::settings::list::entries(&table, block.key);
            let entries = entries.unwrap().unwrap();
            let loaded = list_form::load(block.key, &entries[0]);
            assert!(!loaded.broken && loaded.unknown.is_empty(), "{}", block.key);
        }
    }

    #[test]
    #[cfg(unix)]
    fn passwords_go_to_the_keyring_and_never_into_config_toml() {
        let dir = vault_dir(&[("a.md", "A")]);
        let tools = tempfile::tempdir().unwrap();
        let _tool = crate::secrets::tests::fake_tool(tools.path());
        let global = dir.path().join("global.toml");
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        app.load_modules();
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Draft(
            "sync.password",
            "tajne-heslo-1".into(),
        ));
        app.settings_message(SettingsMessage::Commit("sync.password"));
        settle(&mut app);
        let written = fs::read_to_string(&global).unwrap_or_default();
        assert!(!written.contains("tajne-heslo-1"), "{written}");
        assert_eq!(
            crate::secrets::lookup("sync.password"),
            Ok(Some("tajne-heslo-1".to_owned()))
        );
        assert!(
            app.message().contains("klíčenky"),
            "volba v okně není, řekne to stavový řádek"
        );
        // Potvrzené smazání heslo odebere i z klíčenky.
        app.settings_message(SettingsMessage::Reset("sync.password"));
        let _ = app.update(Message::PromptSubmit);
        settle(&mut app);
        assert_eq!(crate::secrets::lookup("sync.password"), Ok(None));
    }

    /// Každá volba s přihlašovacím údajem (token, heslo, passphrase, secret, API klíč v názvu
    /// klíče) je v Nastavení skrytá; token Jiry patří do klíčenky jako hesla synchronizace.
    #[test]
    fn every_credential_setting_is_masked() {
        let dir = vault_dir(&[("a.md", "A")]);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let credential = |key: &str| {
            let key = key.to_ascii_lowercase();
            [
                "token",
                "password",
                "passphrase",
                "secret",
                "api-key",
                "apikey",
                "api_key",
            ]
            .iter()
            .any(|word| key.contains(word))
        };
        let keys: Vec<&str> = app
            .schema()
            .iter()
            .map(|s| s.key)
            .filter(|key| credential(key))
            .collect();
        assert!(keys.contains(&"jira.token"), "{keys:?}");
        assert!(keys.contains(&"sync.password"), "{keys:?}");
        for key in keys {
            assert!(crate::secrets::is_masked(key), "{key} se ukazuje čitelně");
        }
        assert!(crate::secrets::is_secret("jira.token"));
        assert!(!crate::secrets::is_masked("jira.email"));
    }

    #[test]
    #[cfg(unix)]
    fn the_jira_token_goes_to_the_keyring_and_an_old_one_in_config_still_works() {
        let dir = vault_dir(&[("a.md", "A")]);
        let tools = tempfile::tempdir().unwrap();
        let _tool = crate::secrets::tests::fake_tool(tools.path());
        let global = dir.path().join("global.toml");
        // Starý token v globálním config.toml (bez klíčenky) platí dál.
        fs::write(
            &global,
            "[jira]\nurl = \"https://jira.example.com\"\nemail = \"user@user.abc\"\ntoken = \"stary-token\"\n",
        )
        .unwrap();
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        app.load_modules();
        assert_eq!(app.jira_config().unwrap().unwrap().token, "stary-token");
        // Uložení v Nastavení token přesune do klíčenky a ze souboru zmizí.
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Draft("jira.token", "novy-token".into()));
        app.settings_message(SettingsMessage::Commit("jira.token"));
        settle(&mut app);
        let written = fs::read_to_string(&global).unwrap();
        assert!(!written.contains("token"), "{written}");
        assert_eq!(
            crate::secrets::lookup("jira.token"),
            Ok(Some("novy-token".to_owned()))
        );
        assert!(app.jira_config().is_none(), "token se čte na pozadí");
        settle(&mut app);
        assert_eq!(app.jira_config().unwrap().unwrap().token, "novy-token");
        app.settings_message(SettingsMessage::Reset("jira.token"));
        let _ = app.update(Message::PromptSubmit);
        settle(&mut app);
        assert_eq!(crate::secrets::lookup("jira.token"), Ok(None));
    }

    #[test]
    fn without_a_keyring_the_password_goes_to_config_toml_only_with_consent() {
        let dir = vault_dir(&[("a.md", "A")]);
        let _tool = crate::secrets::tests::no_tool();
        let global = dir.path().join("global.toml");
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        app.load_modules();
        let _ = app.open_settings();
        let type_it = |app: &mut Samar| {
            app.settings_message(SettingsMessage::Draft("sync.password", "heslo-2".into()));
            app.settings_message(SettingsMessage::Commit("sync.password"));
            settle(app);
            assert!(!global.exists(), "bez souhlasu se nic nezapíše");
            assert!(matches!(
                app.prompt,
                Some(Prompt::PlainOption {
                    key: "sync.password",
                    locked: false
                })
            ));
            assert!(!format!("{:?}{:?}", app.prompt, app.keyring).contains("heslo-2"));
        };
        type_it(&mut app);
        let _ = app.update(Message::PromptCancel);
        assert!(!global.exists() && app.prompt.is_none());
        assert!(app.settings.as_ref().unwrap().drafts.is_empty());
        type_it(&mut app);
        let _ = app.update(Message::PromptSubmit);
        assert!(fs::read_to_string(&global).unwrap().contains("heslo-2"));
        assert!(app.message().contains("config.toml"));
    }

    #[test]
    fn global_only_settings_ignore_the_vault_and_are_written_globally() {
        // map.network ve vaultu se ignoruje; klik v Nastavení zapíše globální hodnotu (#136).
        let dir = vault_dir(&[(".samar/config.toml", "[map]\nnetwork = true\n")]);
        let global = dir.path().join("global.toml");
        let mut app = app();
        app.workspace =
            Some(crate::workspace::Workspace::open_with(dir.path(), Some(global.clone())).unwrap());
        let _ = app.open_settings();
        app.settings.as_mut().unwrap().scope = Scope::Vault;
        let network = super::super::modules::map_network_setting();
        let layers = app.workspace.as_ref().unwrap().layers().clone();
        assert_eq!(
            layers.global_value(&network),
            (Value::Bool(false), Source::Default)
        );
        app.settings_message(SettingsMessage::Set("map.network", Value::Bool(true)));
        let written = fs::read_to_string(&global).unwrap();
        assert!(written.contains("network = true"), "{written}");
        let layers = app.workspace.as_ref().unwrap().layers().clone();
        assert_eq!(
            layers.global_value(&network),
            (Value::Bool(true), Source::Global)
        );
    }

    #[test]
    fn graph_settings_reach_the_open_graph_tab() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        app.open_graph_view();
        assert!(app.graph.labels);
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Set("graph.labels", Value::Bool(false)));
        assert!(
            !app.graph.labels,
            "otevřený graf převezme volbu hned (#139)"
        );
        // Jiná změna nastavení nepřepíše přepínač z lišty grafu.
        app.graph.labels = true;
        app.settings_message(SettingsMessage::Set("tasks.done-date", Value::Bool(false)));
        assert!(app.graph.labels);
    }

    #[test]
    fn appearance_goes_to_the_theme_file_and_applies_at_once() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        let set = |app: &mut Samar, m| app.settings_message(m);
        set(
            &mut app,
            SettingsMessage::Set("theme.preset", Value::Text("light".into())),
        );
        // „light“ je starý název tématu Default; nové barvy platí hned (prolnutí je v testech
        // vypnuté).
        assert_eq!(app.theme.colors.bg, samar_theme::Rgba::hex(0xFBF7F0));
        set(
            &mut app,
            SettingsMessage::Draft("theme.colors.accent", "zelená".into()),
        );
        set(&mut app, SettingsMessage::Commit("theme.colors.accent"));
        assert!(
            app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("theme.colors.accent")
        );
        set(
            &mut app,
            SettingsMessage::Draft("theme.colors.accent", "#123456".into()),
        );
        set(&mut app, SettingsMessage::Commit("theme.colors.accent"));
        assert_eq!(
            app.theme.colors.accent,
            samar_theme::Rgba::rgb(0x12, 0x34, 0x56)
        );
        set(
            &mut app,
            SettingsMessage::Draft("theme.font.size", "16".into()),
        );
        set(&mut app, SettingsMessage::Commit("theme.font.size"));
        assert!((app.theme.font.size - 16.0).abs() < f32::EPSILON);
        let theme = fs::read_to_string(dir.path().join(".samar/theme.toml")).unwrap();
        assert!(
            theme.contains("preset = \"light\"") && theme.contains("#123456"),
            "{theme}"
        );
        // Do config.toml se vzhled nezapisuje.
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap_or_default();
        assert!(!config.contains("theme"), "{config}");
    }

    #[test]
    fn editor_options_and_lists_are_applied() {
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        let set = |app: &mut Samar, m| app.settings_message(m);
        set(
            &mut app,
            SettingsMessage::Draft("editor.indent", "2".into()),
        );
        set(&mut app, SettingsMessage::Commit("editor.indent"));
        set(
            &mut app,
            SettingsMessage::Draft("editor.line-width", "700".into()),
        );
        set(&mut app, SettingsMessage::Commit("editor.line-width"));
        assert_eq!(app.line_width, Some(700.0));
        assert!(app.editor.wraps());
        set(
            &mut app,
            SettingsMessage::Set("editor.wrap", Value::Bool(false)),
        );
        assert!(!app.editor.wraps());
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(config.contains("wrap = false"), "{config}");
        let _ = app.update(Message::OpenNote("a.md".into()));
        app.editor.apply(Action::Indent);
        assert!(
            app.editor.editor().text().starts_with("  "),
            "{:?}",
            app.editor.editor().text()
        );

        set(&mut app, SettingsMessage::Section("editor"));
        let content = app.settings_blocks.get_mut("editor.rule").unwrap();
        *content = iced::widget::text_editor::Content::with_text(
            "[[editor.rule]]\nfolder = \"Deník\"\nmode = \"reading\"\n",
        );
        set(&mut app, SettingsMessage::BlockSave("editor.rule"));
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(
            config.contains("[[editor.rule]]") && config.contains("Deník"),
            "{config}"
        );
        let content = app.settings_blocks.get_mut("editor.rule").unwrap();
        *content = iced::widget::text_editor::Content::with_text("homepage = \"x\"");
        set(&mut app, SettingsMessage::BlockSave("editor.rule"));
        assert!(
            app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("editor.rule")
        );
    }

    #[test]
    fn lists_are_next_to_the_options_they_belong_to() {
        let (_dir, _global, mut app) = layered("", "");
        assert_eq!(app.page_of("lists"), None);
        for (key, page) in [
            ("editor.rule", "editor"),
            ("tasks.status", ModuleGroup::Tasks.id()),
            ("templates.rule", ModuleGroup::Notes.id()),
            ("toolbar.item", ModuleGroup::Panels.id()),
            ("extensions", ModuleGroup::Blocks.id()),
        ] {
            let block = BLOCKS.iter().find(|b| b.key == key).unwrap();
            // Hledání seznam najde podle názvu i klíče a dovede na něj.
            for query in [block.label, key] {
                let groups = app.settings_hits(query);
                let found = groups
                    .iter()
                    .find(|g| g.items.iter().any(|(_, hit)| *hit == Hit::Block(block)));
                assert_eq!(found.map(|g| g.page), Some(page), "{query}");
            }
            app.settings_message(SettingsMessage::Search(block.label.to_owned()));
            app.settings_message(SettingsMessage::SearchSubmit);
            let window = app.settings.as_ref().unwrap();
            assert_eq!((window.section, window.focus), (page, Some(key)));
            assert!(app.settings_blocks.contains_key(key), "{key}");
            if page != "editor" {
                assert!(app.module_has_settings(block.section));
                assert!(app.settings_memory.expanded.contains(block.section));
            }
        }
        assert_eq!(BLOCKS.len(), 5);
    }

    #[test]
    fn unsaved_list_text_survives_until_settings_close() {
        let (dir, global, mut app) = layered("[[editor.rule]]\nfolder = \"Společná\"\n", "");
        app.settings_message(SettingsMessage::Section("editor"));
        let text = |app: &Samar| app.settings_blocks["editor.rule"].text();
        let draft = "# rozepsáno";
        let write = |app: &mut Samar| {
            *app.settings_blocks.get_mut("editor.rule").unwrap() =
                iced::widget::text_editor::Content::with_text(draft);
        };
        write(&mut app);
        // Neplatné číslo zastaví odchod a vrátí na svůj řádek; text seznamu zůstane.
        app.settings_message(SettingsMessage::Draft("editor.indent", "x".into()));
        app.settings_message(SettingsMessage::Section("files"));
        assert_eq!(app.settings.as_ref().unwrap().section, "editor");
        assert!(text(&app).contains(draft));
        app.settings_message(SettingsMessage::Discard("editor.indent"));
        // Text přežije i odchod na jinou stránku.
        app.settings_message(SettingsMessage::Section("files"));
        app.settings_message(SettingsMessage::Section("editor"));
        assert!(text(&app).contains(draft));
        let asked = |app: &Samar, after: &After| {
            matches!(
                &app.prompt,
                Some(Prompt::UnsavedSettings { what: Unsaved::Block("editor.rule"), next })
                    if next == after
            )
        };
        // Změna rozsahu i zavření se nejdřív zeptají; „Zpět k úpravám“ nechá vše být.
        app.settings_message(SettingsMessage::Section("files"));
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        assert!(asked(&app, &After::Scope(Scope::Global)));
        let window = app.settings.as_ref().unwrap();
        assert_eq!(
            (&window.scope, window.section, window.focus),
            (&Scope::Vault, "editor", Some("editor.rule"))
        );
        let _ = app.update(Message::PromptCancel);
        assert!(app.prompt.is_none() && text(&app).contains(draft));
        // Zahození dokončí změnu rozsahu.
        app.settings_message(SettingsMessage::Scope(Scope::Global));
        let _ = app.update(Message::Settings(SettingsMessage::DiscardUnsaved));
        assert_eq!(app.settings.as_ref().unwrap().scope, Scope::Global);
        assert!(text(&app).contains("Společná"), "{}", text(&app));
        assert!(!fs::read_to_string(&global).unwrap().contains(draft));
        app.settings_message(SettingsMessage::Scope(Scope::Vault));
        assert!(app.prompt.is_none(), "beze změny se neptá");

        // Uložit při zavření: neplatný text Nastavení nezavře, platný ano.
        let put = |app: &mut Samar, toml: &str| {
            *app.settings_blocks.get_mut("editor.rule").unwrap() =
                iced::widget::text_editor::Content::with_text(toml);
        };
        put(&mut app, "homepage = \"x\"");
        app.settings_message(SettingsMessage::Close);
        assert!(asked(&app, &After::Close));
        let _ = app.update(Message::PromptSubmit);
        let window = app.settings.as_ref().expect("zůstalo otevřené");
        assert!(window.errors.contains_key("editor.rule") && app.prompt.is_none());
        put(
            &mut app,
            "[[editor.rule]]\nfolder = \"Deník\"\nmode = \"reading\"\n",
        );
        app.settings_message(SettingsMessage::Close);
        let _ = app.update(Message::PromptSubmit);
        assert!(app.settings.is_none());
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(config.contains("Deník"), "{config}");
    }

    #[test]
    fn opening_another_vault_asks_about_unsaved_list_text() {
        let ([_other, open, _global], path, mut app) = two_vaults();
        app.settings_message(SettingsMessage::Section("editor"));
        *app.settings_blocks.get_mut("editor.rule").unwrap() =
            iced::widget::text_editor::Content::with_text("# rozepsáno");
        let root = |app: &Samar| app.workspace.as_ref().unwrap().vault().root().to_owned();
        let before = root(&app);
        let _ = app.update(Message::OpenVault(path.clone()));
        assert_eq!(root(&app), before);
        assert!(app.prompt.is_some());
        let _ = app.update(Message::Settings(SettingsMessage::DiscardUnsaved));
        assert_eq!(root(&app), path);
        assert!(open.path().exists());
    }

    #[test]
    fn every_shortcut_is_in_exactly_one_group() {
        use super::super::modules::GRAPH;
        let (_dir, _global, mut app) = layered("", "");
        let sorted = |app: &Samar| {
            let mut all: Vec<&str> = app
                .shortcut_groups()
                .into_iter()
                .flat_map(|(_, actions)| actions)
                .collect();
            all.sort_unstable();
            all
        };
        // Skupiny dají přesně akce, které editor zkratek zná, každou jednou.
        let known =
            |app: &Samar| -> Vec<&str> { app.effective_shortcuts().0.into_keys().collect() };
        assert_eq!(sorted(&app), known(&app));
        let groups = app.shortcut_groups();
        let of = |action: &str| {
            groups
                .iter()
                .find(|(_, actions)| actions.contains(&action))
                .map(|(name, _)| *name)
        };
        assert_eq!(of("quick-switcher"), Some("Soubory a navigace"));
        assert_eq!(of("find"), Some("Hledání"));
        assert_eq!(of("format-bold"), Some("Editor a formátování"));
        assert_eq!(of("split-right"), Some("Zobrazení a panely"));
        assert_eq!(of("task-edit"), Some(ModuleGroup::Tasks.name()));
        assert_eq!(of("graph-view"), Some(ModuleGroup::Documents.name()));
        // Skupiny jádra obsahují jen existující akce jádra; nezařazená žádná není.
        for (name, actions) in keys::CORE_GROUPS {
            for action in *actions {
                assert!(
                    keys::DEFAULTS.iter().any(|(id, _)| id == action),
                    "{action}"
                );
                assert_eq!(app.modules.owner_of_action(action), None, "{action}");
                assert_eq!(of(action), Some(*name));
            }
        }
        assert!(groups.iter().all(|(name, _)| *name != "Ostatní"));
        // Akce vypnutého modulu ve skupinách není.
        app.settings_message(SettingsMessage::Module(GRAPH, false));
        assert!(!sorted(&app).contains(&"graph-view"));
        assert_eq!(sorted(&app), known(&app));
    }

    #[test]
    fn unchecking_a_module_others_depend_on_asks_first() {
        use super::super::modules::{CALENDAR, DAILY_NOTES};
        let dir = vault_dir(&[("a.md", "x")]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        app.settings_message(SettingsMessage::Module(DAILY_NOTES, false));
        assert!(
            matches!(
                &app.prompt,
                Some(Prompt::ConfirmModuleOff { id, dependents, .. })
                    if *id == DAILY_NOTES && dependents == &["Kalendář"]
            ),
            "{:?}",
            app.prompt
        );
        assert!(app.module_on(DAILY_NOTES) && app.module_on(CALENDAR));
        // Zrušení vrátí do Nastavení a nic nevypne.
        let _ = app.update(Message::PromptCancel);
        assert!(app.prompt.is_none() && app.settings.is_some());
        assert!(app.editor.is_suspended());
        assert!(app.module_on(DAILY_NOTES) && app.module_on(CALENDAR));
        // Potvrzení vypne i Kalendář.
        app.settings_message(SettingsMessage::Module(DAILY_NOTES, false));
        let _ = app.update(Message::PromptSubmit);
        assert!(app.prompt.is_none() && app.settings.is_some());
        assert!(!app.module_on(DAILY_NOTES) && !app.module_on(CALENDAR));
    }

    #[test]
    fn settings_are_written_reloaded_and_validated() {
        let dir = vault_dir(&[
            ("a.md", "x"),
            (".samar/config.toml", "# můj\n[tasks]\ndone-date = true\n"),
        ]);
        let mut app = app();
        let _ = app.open_vault(dir.path());
        let _ = app.open_settings();
        assert!(app.settings.is_some());
        let set = |app: &mut Samar, m| app.settings_message(m);
        set(
            &mut app,
            SettingsMessage::Set("tasks.done-date", Value::Bool(false)),
        );
        assert!(!app.editor.tasks().done_date);
        set(
            &mut app,
            SettingsMessage::Draft("pomodoro.work", "50".into()),
        );
        set(&mut app, SettingsMessage::Commit("pomodoro.work"));
        set(
            &mut app,
            SettingsMessage::Draft("pomodoro.short-break", "nula".into()),
        );
        set(&mut app, SettingsMessage::Commit("pomodoro.short-break"));
        assert!(
            app.settings
                .as_ref()
                .unwrap()
                .errors
                .contains_key("pomodoro.short-break")
        );
        let config = fs::read_to_string(dir.path().join(".samar/config.toml")).unwrap();
        assert!(
            config.contains("# můj")
                && config.contains("done-date = false")
                && config.contains("work = 50"),
            "{config}"
        );
        set(&mut app, SettingsMessage::Reset("tasks.done-date"));
        assert!(app.editor.tasks().done_date);

        // Nahrání stiskem (UX-06): modifikátor sám nic, kombinace se uloží, Esc zruší,
        // Backspace odpojí.
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        set(&mut app, SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Control), Modifiers::CTRL));
        assert!(app.record_key(
            &Key::Character("y".into()),
            Modifiers::CTRL | Modifiers::SHIFT
        ));
        assert_eq!(
            app.effective_shortcuts().0.get("find").map(String::as_str),
            Some("Ctrl+Shift+Y")
        );
        assert!(
            !app.record_key(&Key::Character("k".into()), Modifiers::CTRL),
            "už nenahrává"
        );
        set(&mut app, SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Escape), Modifiers::empty()));
        assert_eq!(
            app.effective_shortcuts().0.get("find").map(String::as_str),
            Some("Ctrl+Shift+Y"),
            "Esc nic nezmění"
        );
        set(&mut app, SettingsMessage::KeyRecord("find"));
        assert!(app.record_key(&Key::Named(Named::Backspace), Modifiers::empty()));
        assert_eq!(
            app.effective_shortcuts().0.get("find").map(String::as_str),
            Some("")
        );
        set(&mut app, SettingsMessage::KeyReset("find"));

        // Moduly z okna; neplatná hodnota ručně v souboru = varování.
        set(
            &mut app,
            SettingsMessage::Module(super::super::modules::TOC, false),
        );
        assert!(!app.module_on(super::super::modules::TOC));
        fs::write(
            dir.path().join(".samar/config.toml"),
            "[pomodoro]\nwork = 0\n",
        )
        .unwrap();
        app.reload_config();
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("pomodoro.work")),
            "{:?}",
            app.notice
        );
        // Neplatná hodnota z pole výš zavření zastaví, dokud se nezahodí.
        set(&mut app, SettingsMessage::Close);
        assert!(app.settings.is_some());
        set(&mut app, SettingsMessage::Discard("pomodoro.short-break"));
        set(&mut app, SettingsMessage::Close);
        assert!(app.settings.is_none());
    }
}
