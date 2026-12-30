//! Schéma voleb Nastavení (ADR 0010) sdílené počítačem (`samar-app`) a Androidem (`samar-ffi`).
//!
//! Tady jsou oddíly skupiny Samar, volby jádra a volby vestavěných modulů s názvy, popisy, typy
//! a výchozími hodnotami. Počítač z nich generuje okno Nastavení (moduly je registrují přes
//! `ModuleCtx::setting`), Android je dostává přes FFI (`settingsSchema`). Crate je bez UI, na
//! Icedu dál závisí jen `samar-app`.

pub use samar_core::settings::{Kind, Setting, Value};

use samar_core::Period;
use samar_core::module_ids::{
    AGENT, CALDAV, CANVAS, DAILY_NOTES, DRAWIO, EMOJI, EXCALIDRAW, EXPORT, FOLDER_NOTES, GRAPH,
    HISTORY, JIRA, LINK_PREVIEW, LINTER, MAP, MEDIA_IMPORT, READER, SPELLCHECK, SYNC, TASK_VIEWS,
    TASKS, TEMPLATES, TIME,
};

/// Předpona voleb, které se zapisují do `theme.toml` místo `config.toml`.
pub const THEME_PREFIX: &str = "theme.";

/// Oddíl s přehledem všech modulů („Všechny moduly…“).
pub const ALL_MODULES: &str = "modules";

/// Oddíly skupiny Samar v navigaci (id, název) v pořadí zobrazení. Volby mají id oddílu
/// v `Setting::section`, moduly mají oddíl se svým id.
pub const SECTIONS: [(&str, &str); 7] = [
    ("general", "Obecné"),
    ("appearance", "Vzhled"),
    ("home", "Plocha Domů"),
    ("editor", "Editor"),
    ("files", "Soubory a odkazy"),
    ("keys", "Zkratky"),
    ("about", "O aplikaci"),
];

/// Oddíly, u kterých má smysl živý náhled poznámky.
pub const PREVIEW_SECTIONS: [&str; 2] = ["appearance", "editor"];

/// Ukázková poznámka živého náhledu: nadpis, odstavec, podnadpis, odrážky a úkoly.
pub const PREVIEW_NOTE: &str = "# Základy\n\nSamar ukládá poznámky jako obyčejné soubory Markdown. Tahle poznámka ukazuje základní zápis: nadpisy, ==zvýraznění==, **tučné písmo**, seznamy a #štítky.\n\n## Seznamy\n\n- odrážka\n- odrážka s *formátováním*\n- [x] Fáze 0: základy\n- [ ] Projít šablony denních poznámek\n";

/// Název oddílu skupiny Samar podle id.
pub fn section_name(id: &str) -> Option<&'static str> {
    SECTIONS
        .iter()
        .find(|(section, _)| *section == id)
        .map(|(_, name)| *name)
}

/// Volby modulu `id` (vestavěné moduly, ADR 0009); modul bez voleb = prázdný seznam.
pub fn module_settings(id: &str) -> Vec<Setting> {
    match id {
        TASKS => tasks_settings(),
        TASK_VIEWS => task_view_settings(),
        TIME => time_settings(),
        MAP => vec![map_network_setting()],
        SYNC => sync_settings(),
        CALDAV => caldav_settings(),
        AGENT => agent_settings(),
        JIRA => jira_settings(),
        MEDIA_IMPORT => media_settings(),
        CANVAS => canvas_settings(),
        EXCALIDRAW => excalidraw_settings(),
        DRAWIO => drawio_settings(),
        READER => reader_settings(),
        GRAPH => graph_settings(),
        EMOJI => emoji_settings(),
        LINK_PREVIEW => link_preview_settings(),
        FOLDER_NOTES => folder_notes_settings(),
        TEMPLATES => templates_settings(),
        DAILY_NOTES => daily_notes_settings(),
        LINTER => linter_settings(),
        HISTORY => history_settings(),
        EXPORT => vec![html_theme_setting()],
        SPELLCHECK => vec![spell_languages_setting()],
        _ => Vec::new(),
    }
}

/// Celé schéma: volby jádra a pak volby všech vestavěných modulů v pořadí registru.
pub fn full_schema() -> Vec<Setting> {
    let mut schema = core_schema();
    for manifest in &samar_core::BUILTIN_MODULES {
        schema.extend(module_settings(manifest.id));
    }
    schema
}

const MODES: &[(&str, &str)] = &[
    ("live-preview", "Live Preview"),
    ("source", "Zdroj"),
    ("reading", "Čtení"),
];

const HIGHLIGHTS: &[(&str, &str)] = &[
    ("yellow", "Žlutá"),
    ("green", "Zelená"),
    ("orange", "Oranžová"),
    ("red", "Červená"),
    ("purple", "Fialová"),
    ("pink", "Růžová"),
    ("cyan", "Tyrkysová"),
    ("blue", "Modrá"),
    ("grey", "Šedá"),
];

/// Kam se zakládá nová poznámka (`[new-notes] location`).
const NEW_NOTE_LOCATIONS: &[(&str, &str)] = &[
    ("root", "Kořen vaultu"),
    ("current", "Složka aktivní poznámky"),
    ("folder", "Pevná složka"),
];

/// Kam Samar maže (`[files] delete-to`).
const DELETE_TARGETS: &[(&str, &str)] = &[
    ("trash", "Koš systému"),
    ("vault", "Koš ve vaultu (.samar/trash)"),
    ("direct", "Smazat přímo (koš serveru)"),
];

/// Stahování obrázků z internetu (`![](https://…)`); výchozí vypnuto, jen v globálním nastavení.
pub fn images_network_setting() -> Setting {
    Setting {
        key: "images.network",
        section: "files",
        label: "Stahovat obrázky z internetu",
        description: "Obrázky s adresou http(s):// se stáhnou do cache a ukážou v poznámce; vypnuto = jen už stažené. Platí jen v globálním nastavení. Adresy v místní síti (localhost, 192.168.…, 10.…) se nestahují nikdy.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

/// Čísla řádků vlevo od editoru (ve zdroji i v Live Preview); výchozí vypnuto.
pub fn line_numbers_setting() -> Setting {
    Setting {
        key: "editor.line-numbers",
        section: "editor",
        label: "Čísla řádků",
        description: "Vlevo od textu se ukazují čísla řádků poznámky (ve zdroji i v Live Preview, ne v režimu čtení). Zalomený řádek má číslo jen jednou.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

/// Volby jádra (bez modulů) v pořadí zobrazení.
pub fn core_schema() -> Vec<Setting> {
    let mut schema = vec![
        restore_setting(),
        startup_setting(),
        Setting {
            key: "homepage",
            section: "home",
            label: "Vybraná poznámka",
            description: "Poznámka pro „Při spuštění otevřít“ (cesta od kořene vaultu, .md lze vynechat). Vyplněná se otevře, i když ta volba není nastavená.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "editor.mode",
            section: "editor",
            label: "Výchozí režim",
            description: "Režim, ve kterém se poznámky otevírají (režim podle složky v seznamu níže má přednost).",
            kind: Kind::Choice(MODES),
            default: Value::Text("live-preview".to_owned()),
        },
        Setting {
            key: "new-notes.location",
            section: "files",
            label: "Nové poznámky",
            description: "Kam se zakládá nová poznámka z lišty, palety nebo Ctrl+N; menu stromu zakládá ve složce, na kterou se kliklo. Nenastavené = podle Obsidianu, jinak kořen.",
            kind: Kind::Choice(NEW_NOTE_LOCATIONS),
            default: Value::Text("root".to_owned()),
        },
        Setting {
            key: "new-notes.folder",
            section: "files",
            label: "Složka nových poznámek",
            description: "Cesta od kořene vaultu pro volbu „Pevná složka“; chybějící složka se založí.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "new-notes.link-format",
            section: "files",
            label: "Formát odkazů",
            description: "Jak Samar vkládá odkaz na poznámku nebo přílohu (např. po vyjmutí výběru do nové poznámky). Nenastavené = podle Obsidianu, jinak wikilink.",
            kind: Kind::Choice(&[
                ("wiki", "Wikilink [[Název]]"),
                ("markdown", "Markdown [Název](cesta.md)"),
            ]),
            default: Value::Text("wiki".to_owned()),
        },
        Setting {
            key: "new-notes.link-path",
            section: "files",
            label: "Cesta v odkazech",
            description: "Jak se ve vkládaném odkazu zapíše cesta. Nejkratší = jen název, je-li jednoznačný (Markdown vždy od kořene). Nenastavené = podle Obsidianu, jinak nejkratší.",
            kind: Kind::Choice(&[
                ("shortest", "Nejkratší"),
                ("relative", "Relativní k poznámce (../složka/x.md)"),
                ("absolute", "Od kořene vaultu"),
            ]),
            default: Value::Text("shortest".to_owned()),
        },
        images_network_setting(),
        Setting {
            key: "index.exclude",
            section: "files",
            label: "Vynechat z indexu",
            description: "Složky (cesty od kořene, oddělené čárkou), které se neindexují: nejsou v hledání, grafu ani Úkolech. Složka šablon a node_modules se vynechávají vždy.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "attachments.folder",
            section: "files",
            label: "Složka příloh",
            description: "Kam se ukládá obrázek ze schránky a soubor přetažený do poznámky. „/“ = kořen vaultu, „./“ = složka poznámky, „./Obrázky“ = její podsložka, jinak cesta od kořene. Prázdné = podle Obsidianu, jinak „Přílohy“.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "files.delete-to",
            section: "files",
            label: "Mazání",
            description: "Kam jde smazaná poznámka, soubor nebo složka; bez koše systému se použije koš ve vaultu. „Smazat přímo“ maže natrvalo, jen na připojené složce cloudu skončí soubor v koši serveru. Zapnout jde jen pro všechny vaulty, vault si pak může vybrat koš.",
            kind: Kind::Choice(DELETE_TARGETS),
            default: Value::Text("trash".to_owned()),
        },
        Setting {
            key: "editor.indent",
            section: "editor",
            label: "Odsazení",
            description: "Kolik mezer vloží Tab; 0 = tabulátor.",
            kind: Kind::Int { min: 0, max: 8 },
            default: Value::Int(0),
        },
        Setting {
            key: "editor.line-width",
            section: "editor",
            label: "Šířka řádku",
            description: "Nejširší řádek textu v pixelech, nejméně 200; editor se vycentruje. Automaticky = celá šířka panelu.",
            kind: Kind::AutoInt {
                min: 200,
                max: 4000,
            },
            default: Value::Int(0),
        },
        Setting {
            key: "editor.wrap",
            section: "editor",
            label: "Zalamování řádků",
            description: "Dlouhé řádky se zalomí do šířky editoru. Vypnuto = editor roluje i do strany (Shift+kolečko, touchpad, posuvník dole).",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        line_numbers_setting(),
        Setting {
            key: AUTOSAVE_DELAY,
            section: "editor",
            label: "Automatické uložení",
            description: "Za kolik sekund po poslední úpravě se poznámka uloží.",
            kind: Kind::Int {
                min: 200,
                max: 60_000,
            },
            default: Value::Int(1000),
        },
        Setting {
            key: "theme.preset",
            section: "appearance",
            label: "Motiv",
            description: "Barvy rozhraní i poznámek; vlastní barvy níže je přepíšou. „Podle systému“ střídá Default a Dark. Zapisuje se do theme.toml. Vault s vlastním motivem nepřebírá společné barvy, efekty ani ikony.",
            kind: Kind::Choice(samar_theme::PRESETS),
            default: Value::Text("default".to_owned()),
        },
        Setting {
            key: "theme.font.ui",
            section: "appearance",
            label: "Písmo rozhraní",
            description: "Název rodiny písma nainstalované v systému.",
            kind: Kind::Text,
            default: Value::Text("Figtree".to_owned()),
        },
        Setting {
            key: "theme.font.editor",
            section: "appearance",
            label: "Písmo editoru",
            description: "Název rodiny písma pro text poznámek.",
            kind: Kind::Text,
            default: Value::Text("Figtree".to_owned()),
        },
        Setting {
            key: "theme.font.size",
            section: "appearance",
            label: "Velikost písma",
            description: "Velikost písma rozhraní i editoru v pixelech.",
            kind: Kind::Int { min: 8, max: 40 },
            default: Value::Int(13),
        },
        Setting {
            key: "formatting.colored-tags",
            section: "appearance",
            label: "Barevné tagy",
            description: "Každý tag má vlastní barvu odvozenou z názvu.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "formatting.default-highlight",
            section: "appearance",
            label: "Barva ==zvýraznění==",
            description: "Barva z palety motivu pro zvýraznění bez vlastní barvy.",
            kind: Kind::Choice(HIGHLIGHTS),
            default: Value::Text("yellow".to_owned()),
        },
    ];
    schema.extend(theme_detail_settings());
    // Volby vzhledu v pohybu (ADR 0057).
    schema.extend(look_settings());
    schema.push(antialiasing_setting());
    schema.extend(panel_settings());
    schema.extend(window_settings());
    schema.push(first_weekday_setting());
    schema.extend(tree_settings());
    schema
}

/// Doladění motivu z `theme.toml`: barvy rolí, barvy zvýraznění, efekty a skin. Nenastavené
/// (prázdné) je podle motivu.
fn theme_detail_settings() -> Vec<Setting> {
    const COLORS: [(&str, &str, &str); 12] = [
        (
            "theme.colors.accent",
            "Hlavní barva",
            "Barva zvýraznění rozhraní: aktivní prvky, odkazy a kurzor.",
        ),
        (
            "theme.colors.fg",
            "Barva textu",
            "Běžný text poznámek i rozhraní.",
        ),
        (
            "theme.colors.bg",
            "Barva pozadí",
            "Pozadí editoru a okolí obsahu.",
        ),
        (
            "theme.colors.heading",
            "Barva nadpisů",
            "Nadpisy v poznámkách a názvy v rozhraní.",
        ),
        (
            "theme.colors.muted",
            "Barva tlumeného textu",
            "Cesty, data, počty a popisy.",
        ),
        (
            "theme.colors.surface",
            "Barva panelů",
            "Levý panel, dlaždice, dialogy a bubliny.",
        ),
        (
            "theme.colors.bars",
            "Barva lišt",
            "Taby, stavový řádek a lišta úprav.",
        ),
        (
            "theme.colors.border",
            "Barva okrajů",
            "Oddělovače a rámečky.",
        ),
        (
            "theme.colors.selection",
            "Barva výběru",
            "Podbarvení vybraného řádku a základ barvy označeného textu.",
        ),
        (
            "theme.colors.on_accent",
            "Text na hlavní barvě",
            "Text a ikony na ploše v hlavní barvě.",
        ),
        (
            "theme.colors.warning",
            "Barva varování",
            "Varování a úkoly po termínu.",
        ),
        (
            "theme.colors.error",
            "Barva chyb",
            "Chybové hlášky a neplatné hodnoty.",
        ),
    ];
    const HIGHLIGHT: [(&str, &str); 9] = [
        ("theme.highlight.yellow", "Žlutá"),
        ("theme.highlight.green", "Zelená"),
        ("theme.highlight.cyan", "Tyrkysová"),
        ("theme.highlight.blue", "Modrá"),
        ("theme.highlight.purple", "Fialová"),
        ("theme.highlight.pink", "Růžová"),
        ("theme.highlight.red", "Červená"),
        ("theme.highlight.orange", "Oranžová"),
        ("theme.highlight.grey", "Šedá"),
    ];
    const EFFECTS: [(&str, &str, &str); 5] = [
        (
            "theme.effects.glow",
            "Záře",
            "Záře v hlavní barvě kolem aktivních prvků.",
        ),
        (
            "theme.effects.breathe",
            "Dýchání záře",
            "Záře aktivního prvku pomalu sílí a slábne.",
        ),
        (
            "theme.effects.beam",
            "Tažný paprsek",
            "Kužel světla pod ikonou sekce při najetí a otevření panelu.",
        ),
        (
            "theme.effects.stars",
            "Hvězdy",
            "Hvězdné pozadí v prázdných plochách.",
        ),
        (
            "theme.effects.float",
            "Vznášení ilustrace",
            "Ilustrace talíře se pomalu vznáší; ukazuje ji jen skin s ilustracemi.",
        ),
    ];
    const SWITCH: &[(&str, &str)] = &[
        ("", "Podle motivu"),
        ("true", "Zapnuto"),
        ("false", "Vypnuto"),
    ];
    let setting = |key, label, description, kind| Setting {
        key,
        section: "appearance",
        label,
        description,
        kind,
        default: Value::Text(String::new()),
    };
    let colors = COLORS
        .into_iter()
        .map(|(key, label, text)| setting(key, label, text, Kind::Text));
    let highlight = HIGHLIGHT.into_iter().map(|(key, label)| {
        let text = "Barva zvýrazněného textu; poslední dvě číslice zápisu #rrggbbaa jsou krytí.";
        setting(key, label, text, Kind::Text)
    });
    let effects = EFFECTS
        .into_iter()
        .map(|(key, label, text)| setting(key, label, text, Kind::Choice(SWITCH)));
    let skin = [
        setting(
            "theme.skin.icons",
            "Ikony sekcí",
            "Sada ikon v levém panelu.",
            Kind::Choice(&[
                ("", "Podle motivu"),
                ("lucide", "Běžné"),
                ("space", "Vesmírné"),
            ]),
        ),
        setting(
            "theme.skin.illustrations",
            "Ilustrace",
            "Obrázky na uvítací obrazovce a v prázdných panelech.",
            Kind::Choice(&[("", "Podle motivu"), ("none", "Žádné"), ("ufo", "UFO")]),
        ),
    ];
    colors.chain(highlight).chain(effects).chain(skin).collect()
}

/// Klíč vyhlazování hran (MSAA).
pub const ANTIALIASING_KEY: &str = "appearance.antialiasing";

/// Vyhlazování hran; čte se při startu, než je otevřený vault, proto jen ze společného nastavení.
pub fn antialiasing_setting() -> Setting {
    Setting {
        key: ANTIALIASING_KEY,
        section: "appearance",
        label: "Vyhlazování hran",
        description: "Hladší hrany grafů, kreseb a ikon (MSAA). Automaticky = vypne se jen na starších grafikách Intel, kde se kreslí s chybami. Projeví se po restartu aplikace; proměnná prostředí SAMAR_MSAA má přednost.",
        kind: Kind::Choice(&[
            ("auto", "Automaticky"),
            ("on", "Zapnuto"),
            ("off", "Vypnuto"),
        ]),
        default: Value::Text("auto".to_owned()),
    }
}

/// Klíče voleb bočních panelů.
pub const LEFT_WIDTH_KEY: &str = "panels.left-width";
pub const RIGHT_WIDTH_KEY: &str = "panels.right-width";
pub const REMEMBER_WIDTH_KEY: &str = "panels.remember-width";
pub const RIGHT_TAB_KEY: &str = "panels.right-tab";

/// Boční panely: šířky a výchozí záložka pravého panelu.
fn panel_settings() -> [Setting; 4] {
    let width = |key, label, description| Setting {
        key,
        section: "appearance",
        label,
        description,
        kind: Kind::AutoInt {
            min: 120,
            max: 1200,
        },
        default: Value::Int(0),
    };
    [
        width(
            LEFT_WIDTH_KEY,
            "Šířka levého panelu",
            "Šířka v pixelech, nejméně 120. Automaticky = pětina okna.",
        ),
        width(
            RIGHT_WIDTH_KEY,
            "Šířka pravého panelu",
            "Šířka v pixelech, nejméně 120. Automaticky = čtvrtina místa vedle levého panelu.",
        ),
        Setting {
            key: REMEMBER_WIDTH_KEY,
            section: "appearance",
            label: "Pamatovat ruční změnu šířky",
            description: "Šířka panelu změněná tažením platí i po restartu. Vypnuto = po startu platí šířky nastavené výš.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: RIGHT_TAB_KEY,
            section: "appearance",
            label: "Záložka pravého panelu",
            description: "Která záložka je v pravém panelu vidět po otevření vaultu. Záložka vypnutého modulu se nahradí odkazy.",
            kind: Kind::Choice(&[
                ("links", "Odkazy"),
                ("outline", "Osnova"),
                ("properties", "Vlastnosti"),
                ("tags", "Tagy"),
                ("calendar", "Kalendář"),
            ]),
            default: Value::Text("links".to_owned()),
        },
    ]
}

/// Klíče voleb okna.
pub const REMEMBER_WINDOW_KEY: &str = "window.remember";
pub const WINDOW_WIDTH_KEY: &str = "window.width";
pub const WINDOW_HEIGHT_KEY: &str = "window.height";

/// Okno aplikace; čte se při startu, než je otevřený vault, proto jen ze společného nastavení.
pub fn window_settings() -> [Setting; 3] {
    [
        Setting {
            key: REMEMBER_WINDOW_KEY,
            section: "general",
            label: "Pamatovat velikost a polohu okna",
            description: "Okno se po startu otevře tak velké a tam, kde bylo při zavření. Polohu na Waylandu určuje systém, tam se pamatuje jen velikost.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: WINDOW_WIDTH_KEY,
            section: "general",
            label: "Šířka okna",
            description: "Šířka po startu v pixelech, když se nepamatuje poslední. Projeví se po restartu aplikace.",
            kind: Kind::Int {
                min: 640,
                max: 7680,
            },
            default: Value::Int(1280),
        },
        Setting {
            key: WINDOW_HEIGHT_KEY,
            section: "general",
            label: "Výška okna",
            description: "Výška po startu v pixelech, když se nepamatuje poslední. Projeví se po restartu aplikace.",
            kind: Kind::Int {
                min: 400,
                max: 4320,
            },
            default: Value::Int(800),
        },
    ]
}

/// Klíč prvního dne týdne.
pub const FIRST_WEEKDAY_KEY: &str = "calendar.first-weekday";

fn first_weekday_setting() -> Setting {
    Setting {
        key: FIRST_WEEKDAY_KEY,
        section: "general",
        label: "První den týdne",
        description: "Kterým dnem začíná týden v kalendáři denních poznámek, u úkolů, ve výběru data a v souhrnu času. Čísla týdnů a názvy týdenních poznámek zůstávají podle ISO (od pondělí).",
        kind: Kind::Choice(&[
            ("monday", "Pondělí"),
            ("sunday", "Neděle"),
            ("saturday", "Sobota"),
        ]),
        default: Value::Text("monday".to_owned()),
    }
}

/// Klíče řazení stromu souborů.
pub const TREE_SORT_KEY: &str = "tree.sort";
pub const TREE_DESCENDING_KEY: &str = "tree.sort-descending";
pub const TREE_FOLDERS_FIRST_KEY: &str = "tree.folders-first";

/// Trvalé řazení stromu souborů.
pub fn tree_settings() -> [Setting; 3] {
    [
        Setting {
            key: TREE_SORT_KEY,
            section: "files",
            label: "Řazení stromu",
            description: "Podle čeho se řadí soubory ve stromu. Tlačítko řazení nad stromem ho změní jen do zavření vaultu.",
            kind: Kind::Choice(&[
                ("name", "Název"),
                ("modified", "Změněno"),
                ("created", "Vytvořeno"),
            ]),
            default: Value::Text("name".to_owned()),
        },
        Setting {
            key: TREE_DESCENDING_KEY,
            section: "files",
            label: "Řadit sestupně",
            description: "Názvy od Z do A, u data nejnovější nahoře. Vypnuto = od A do Z, nejstarší nahoře.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: TREE_FOLDERS_FIRST_KEY,
            section: "files",
            label: "Složky první",
            description: "Složky jsou ve stromu před soubory. Vypnuto = řadí se společně se soubory.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
    ]
}

/// Klíče výchozího pohledu a filtru úkolů.
pub const TASK_VIEW_KEY: &str = "tasks.default-view";
pub const TASK_FILTER_KEY: &str = "tasks.default-filter";

fn task_view_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: TASK_VIEW_KEY,
            section: TASK_VIEWS,
            label: "Výchozí pohled",
            description: "Který pohled Úkoly ukážou po otevření vaultu.",
            kind: Kind::Choice(&[
                ("list", "Seznam"),
                ("kanban", "Kanban"),
                ("month", "Měsíc"),
                ("agenda", "Agenda"),
            ]),
            default: Value::Text("list".to_owned()),
        },
        Setting {
            key: TASK_FILTER_KEY,
            section: TASK_VIEWS,
            label: "Výchozí filtr",
            description: "Které úkoly Úkoly ukážou po otevření vaultu.",
            kind: Kind::Choice(&[
                ("open", "Nehotové"),
                ("today", "Dnes"),
                ("overdue", "Po termínu"),
                ("all", "Vše"),
            ]),
            default: Value::Text("open".to_owned()),
        },
    ]
}

/// Klíč prodlevy automatického uložení. V `config.toml` je v milisekundách, zadává se
/// v sekundách ([`display_unit`]).
pub const AUTOSAVE_DELAY: &str = "editor.autosave-delay";

/// V čem se číselná volba ukazuje a zadává. Uložený formát se nemění.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    /// Kolik uložených jednotek je jedna zobrazená (mocnina deseti; 1 = bez přepočtu).
    pub scale: i64,
    /// Přípona za číslem.
    pub suffix: &'static str,
    /// Krok v uložených jednotkách; `None` = podle rozsahu volby.
    pub step: Option<i64>,
}

const SECONDS: Unit = Unit {
    scale: 1000,
    suffix: "s",
    step: Some(500),
};
const MINUTES: Unit = Unit {
    scale: 1,
    suffix: "min",
    step: None,
};
const PIXELS: Unit = Unit {
    scale: 1,
    suffix: "px",
    step: None,
};
const MILLISECONDS: Unit = Unit {
    scale: 1,
    suffix: "ms",
    step: None,
};

/// Zobrazovací jednotka volby `key`; `None` = holé číslo.
pub fn display_unit(key: &str) -> Option<Unit> {
    match key {
        AUTOSAVE_DELAY => Some(SECONDS),
        "history.interval"
        | "pomodoro.work"
        | "pomodoro.short-break"
        | "pomodoro.long-break"
        | "sync.interval" => Some(MINUTES),
        "editor.line-width" | "theme.font.size" | "reader.font-size" | LEFT_WIDTH_KEY
        | RIGHT_WIDTH_KEY | WINDOW_WIDTH_KEY | WINDOW_HEIGHT_KEY => Some(PIXELS),
        TIP_DELAY | "links.preview-delay" => Some(MILLISECONDS),
        _ => None,
    }
}

impl Unit {
    /// Počet desetinných míst, která jde uložit.
    fn digits(self) -> usize {
        self.scale.max(1).ilog10() as usize
    }

    /// Číslo v zobrazené jednotce bez přípony: 1500 → „1,5“.
    pub fn number(self, value: i64) -> String {
        let scale = self.scale.max(1).unsigned_abs();
        let sign = if value < 0 { "-" } else { "" };
        let (whole, rest) = (value.unsigned_abs() / scale, value.unsigned_abs() % scale);
        if rest == 0 {
            return format!("{sign}{whole}");
        }
        let rest = format!("{rest:0width$}", width = self.digits());
        format!("{sign}{whole},{}", rest.trim_end_matches('0'))
    }

    /// Číslo s příponou: 1500 → „1,5 s“.
    pub fn text(self, value: i64) -> String {
        format!("{} {}", self.number(value), self.suffix)
    }

    /// Uložená hodnota z textu v zobrazené jednotce, s desetinnou čárkou nebo tečkou a případnou
    /// příponou. `None` = není to číslo, nebo má víc desetinných míst, než jde uložit.
    pub fn parse(self, text: &str) -> Option<i64> {
        let text = text.trim();
        let text = text.strip_suffix(self.suffix).unwrap_or(text).trim();
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, rest) = text.split_once([',', '.']).unwrap_or((text, ""));
        let numeric = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        let rest = rest.trim_end_matches('0');
        if whole.is_empty() || !numeric(whole) || !numeric(rest) || rest.len() > self.digits() {
            return None;
        }
        let rest: i64 = format!("{rest:0<width$}0", width = self.digits())
            .parse::<i64>()
            .ok()?
            / 10;
        let value = whole
            .parse::<i64>()
            .ok()?
            .checked_mul(self.scale)?
            .checked_add(rest)?;
        Some(if negative { -value } else { value })
    }
}

/// Co u volby znamená nula, je-li to jiné než množství: ukazuje se místo „0 px“.
pub fn zero_word(setting: &Setting) -> Option<&'static str> {
    match (setting.kind, setting.key) {
        (Kind::AutoInt { .. }, _) => Some("automaticky"),
        (_, "editor.indent") => Some("tabulátor"),
        (_, "sync.interval") => Some("jen ručně"),
        (_, "history.max-mb") => Some("bez stropu"),
        (_, "canvas.snap" | "excalidraw.snap" | "drawio.snap") => Some("vypnuto"),
        _ => None,
    }
}

/// Závislost volby: něco dělá, jen když má jiná volba některou z hodnot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dependency {
    /// Klíč řídící volby.
    pub key: &'static str,
    /// Její hodnoty ([`Value::as_text`]), se kterými závislá volba platí.
    pub values: &'static [&'static str],
    /// Platí závislá volba i s nenastavenou řídící volbou? `None` = rozhoduje výchozí hodnota.
    pub unset: Option<bool>,
    /// Proč volba teď nic nedělá, pro uživatele.
    pub reason: &'static str,
}

impl Dependency {
    /// Platí závislá volba, když má řídící hodnotu `value` (`explicit` = je v nastavení zapsaná)?
    pub fn met(&self, value: &Value, explicit: bool) -> bool {
        match self.unset {
            Some(met) if !explicit => met,
            _ => self.values.contains(&value.as_text().as_str()),
        }
    }
}

/// Na čem závisí volba `key`; `None` = platí vždy.
pub fn depends_on(key: &str) -> Option<Dependency> {
    let dependency = |key, values, unset, reason| {
        Some(Dependency {
            key,
            values,
            unset,
            reason,
        })
    };
    match key {
        // Vyplněná poznámka se otevře i s nenastaveným „Při spuštění otevřít“ (`startup_choice`).
        "homepage" => dependency(
            STARTUP_KEY,
            &["note"],
            Some(true),
            "Použije se, když „Při spuštění otevřít“ je Vybraná poznámka.",
        ),
        "new-notes.folder" => dependency(
            "new-notes.location",
            &["folder"],
            None,
            "Použije se, když „Nové poznámky“ jsou v Pevné složce.",
        ),
        WINDOW_WIDTH_KEY | WINDOW_HEIGHT_KEY => dependency(
            REMEMBER_WINDOW_KEY,
            &["false"],
            None,
            "Nepoužije se, dokud je zapnuté „Pamatovat velikost a polohu okna“.",
        ),
        "theme.effects.breathe" | "theme.effects.beam" | "theme.effects.float" => dependency(
            REDUCE_MOTION,
            &["false"],
            None,
            "Nepoužije se, dokud je zapnuté „Omezit animace“.",
        ),
        _ => None,
    }
}

/// Text hodnoty do pole volby, bez přípony jednotky.
pub fn input_text(setting: &Setting, value: &Value) -> String {
    match (display_unit(setting.key), value) {
        (Some(unit), Value::Int(value)) => unit.number(*value),
        _ => value.as_text(),
    }
}

/// Hodnota volby z textu v poli ([`input_text`]); `Err` = chyba pro uživatele. Volbu jmenuje
/// popiskem, ne klíčem: ten uživatel okna Nastavení nezná.
pub fn parse_input(setting: &Setting, text: &str) -> Result<Value, String> {
    let label = setting.label;
    let unit = display_unit(setting.key);
    let (min, max) = match setting.kind {
        Kind::Int { min, max } => (min, max),
        Kind::AutoInt { min, max } => {
            let word = text.trim();
            if word.is_empty() || Some(word) == zero_word(setting) {
                return Ok(Value::Int(0));
            }
            let value = unit.map_or_else(|| word.parse().ok(), |unit| unit.parse(word));
            return value
                .filter(|value| *value == 0 || (min..=max).contains(value))
                .map(Value::Int)
                .ok_or_else(|| {
                    let max = unit.map_or_else(|| max.to_string(), |unit| unit.text(max));
                    format!("{label} musí být od {min} do {max}, nebo 0 (automaticky).")
                });
        }
        Kind::Bool | Kind::Text | Kind::Choice(_) => {
            return setting
                .parse_input(text)
                .map_err(|_| format!("{label}: tuhle hodnotu nejde použít."));
        }
    };
    let value = match unit {
        Some(unit) => unit.parse(text),
        None => text.trim().parse().ok(),
    };
    value
        .filter(|value| (min..=max).contains(value))
        .map(Value::Int)
        .ok_or_else(|| match unit {
            Some(unit) => format!(
                "{label} musí být od {} do {}.",
                unit.number(min),
                unit.text(max)
            ),
            None => format!("{label} musí být číslo od {min} do {max}."),
        })
}

/// Klíč volby „Omezit animace“.
pub const REDUCE_MOTION: &str = "appearance.reduce-motion";
/// Klíč prodlevy bubliny v milisekundách.
pub const TIP_DELAY: &str = "appearance.tooltip-delay";
/// Klíč volby, zda bubliny ukazují klávesovou zkratku.
pub const TIP_SHORTCUTS: &str = "appearance.tooltip-shortcuts";

/// Výchozí prodleva bubliny.
pub const DEFAULT_TIP_DELAY: u64 = 450;

/// Volby vzhledu v pohybu (schéma nastavení, ADR 0010).
pub fn look_settings() -> [Setting; 3] {
    [
        Setting {
            key: REDUCE_MOTION,
            section: "appearance",
            label: "Omezit animace",
            description: "Vypne animace rozhraní a pohyblivé efekty motivu UFO (záře a hvězdy zůstanou bez pohybu). Omezení pohybu v systému platí i bez této volby.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: TIP_DELAY,
            section: "appearance",
            label: "Zpoždění bubliny",
            description: "Za kolik milisekund po najetí myší se ukáže bublina s popisem (0–3000).",
            kind: Kind::Int { min: 0, max: 3000 },
            default: Value::Int(DEFAULT_TIP_DELAY as i64),
        },
        Setting {
            key: TIP_SHORTCUTS,
            section: "appearance",
            label: "Zkratky v bublinách",
            description: "Bublina s popisem ukazuje i klávesovou zkratku akce.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
    ]
}

/// Volba obnovení posledního vaultu při spuštění.
pub const RESTORE_KEY: &str = "start.restore-last-vault";

/// Volba „Obnovit poslední vault“ (jen globální).
pub fn restore_setting() -> Setting {
    Setting {
        key: RESTORE_KEY,
        section: "general",
        label: "Obnovit poslední vault",
        description: "Spuštění bez argumentu otevře naposledy otevřený vault s taby a rozdělením editoru z minula. Když už vault neexistuje, ukáže se uvítání. Platí jen v globálním nastavení.",
        kind: Kind::Bool,
        default: Value::Bool(true),
    }
}

/// Volba „Při spuštění otevřít“ (rozšiřuje `homepage`, ADR 0058).
pub const STARTUP_KEY: &str = "startup";
pub const STARTUP_CHOICES: &[(&str, &str)] = &[
    ("home", "Plocha Domů"),
    ("last", "Poslední poznámka"),
    ("daily", "Denní poznámka"),
    ("note", "Vybraná poznámka"),
];

/// Volba „Při spuštění otevřít“.
pub fn startup_setting() -> Setting {
    Setting {
        key: STARTUP_KEY,
        section: "home",
        label: "Při spuštění otevřít",
        description: "Co se ukáže po otevření vaultu; „Poslední poznámka“ vrátí i taby z minula. Nenastavené = vybraná poznámka, je-li vyplněná, jinak plocha Domů.",
        kind: Kind::Choice(STARTUP_CHOICES),
        default: Value::Text("home".to_owned()),
    }
}

/// Co otevřít po otevření vaultu podle „Při spuštění otevřít“ (`value`): bez výslovné volby
/// (`explicit` = hodnota není v žádném `config.toml`) a s vyplněnou `homepage` vybranou
/// poznámku (zpětná kompatibilita starších vaultů), jinak hodnotu volby. Stejně na počítači
/// i na Androidu (`startupPage`).
pub fn startup_choice(value: &str, explicit: bool, homepage_set: bool) -> &str {
    if !explicit && homepage_set {
        "note"
    } else {
        value
    }
}

/// Popisy voleb pro dotykové zařízení (Android), kde se popis z počítače odvolává na myš nebo
/// touchpad. Jediné místo takové výjimky: volba je jinak stejná a zdvojovat ji nedává smysl,
/// proto se nahrazuje jen text popisu (`samar-ffi`, `settingsSchema`). Nová položka jen tam,
/// kde popis počítače na dotykovém zařízení neplatí.
pub const TOUCH_DESCRIPTIONS: &[(&str, &str)] = &[
    (
        "editor.wrap",
        "Dlouhé řádky se zalomí do šířky editoru. Vypnuto = editor se posouvá i do strany (tažením prstem).",
    ),
    (
        "new-notes.location",
        "Kam se zakládá nová poznámka z lišty nebo palety; menu stromu zakládá ve složce, u které se otevřelo. Nenastavené = podle Obsidianu, jinak kořen.",
    ),
    (
        "files.delete-to",
        "Kam jde smazaná poznámka, soubor nebo složka; koš je v tomto zařízení vždy ve vaultu (.samar/trash). „Smazat přímo“ maže natrvalo, jen ve složce synchronizované cloudem skončí soubor v koši serveru. Zapnout jde jen pro všechny vaulty, vault si pak může vybrat koš.",
    ),
];

/// Názvy možností, které na dotykovém zařízení znamenají něco jiného než na počítači
/// (klíč volby, hodnota, název): koš systému tam není.
pub const TOUCH_CHOICES: &[(&str, &str, &str)] =
    &[("files.delete-to", "trash", "Koš (v zařízení koš ve vaultu)")];

/// Název možnosti `value` volby `key` pro dotykové zařízení, je-li jiný než na počítači.
pub fn touch_choice(key: &str, value: &str) -> Option<&'static str> {
    TOUCH_CHOICES
        .iter()
        .find(|(k, v, _)| *k == key && *v == value)
        .map(|(_, _, label)| *label)
}

/// Popis volby `key` pro dotykové zařízení, je-li jiný než na počítači.
pub fn touch_description(key: &str) -> Option<&'static str> {
    TOUCH_DESCRIPTIONS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, text)| *text)
}

/// Volba stahování dlaždic OpenStreetMap (výchozí vypnuto, ADR 0035).
pub fn map_network_setting() -> Setting {
    Setting {
        key: "map.network",
        section: MAP,
        label: "Stahovat dlaždice z OpenStreetMap",
        description: "Povolí stahování z tile.openstreetmap.org do cache; vypnuto = jen už stažené dlaždice. Platí jen v globálním nastavení.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

/// Volby grafu; pořadí odpovídá čtení v `graph::load_graph_options`.
pub fn graph_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "graph.group-by",
            section: GRAPH,
            label: "Barvy uzlů podle",
            description: "Podle čeho se barví uzly grafu: tag, složka, nebo nic.",
            kind: Kind::Choice(&[("tag", "Tag"), ("folder", "Složka"), ("none", "Nic")]),
            default: Value::Text("tag".to_owned()),
        },
        Setting {
            key: "graph.orphans",
            section: GRAPH,
            label: "Poznámky bez odkazů",
            description: "Ukázat v globálním grafu i poznámky, které nemají žádný odkaz.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: "graph.labels",
            section: GRAPH,
            label: "Popisky uzlů",
            description: "Psát názvy poznámek k uzlům (při přiblížení).",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "graph.local-depth",
            section: GRAPH,
            label: "Hloubka lokálního grafu",
            description: "Kolik kroků od otevřené poznámky se v lokálním grafu ukáže.",
            kind: Kind::Int { min: 1, max: 6 },
            default: Value::Int(2),
        },
        Setting {
            key: "graph.node-size",
            section: GRAPH,
            label: "Velikost uzlů",
            description: "Základní poloměr uzlu v bodech; uzly s víc odkazy jsou větší.",
            kind: Kind::Int { min: 2, max: 12 },
            default: Value::Int(5),
        },
        Setting {
            key: "graph.radar-topic",
            section: GRAPH,
            label: "Vlastnost s tématem (radar)",
            description: "Vlastnost frontmatteru, podle které se poznámky řadí do výsečí radaru; bez ní se vezme první tag.",
            kind: Kind::Text,
            default: Value::Text("topic".to_owned()),
        },
        Setting {
            key: "graph.radar-priority",
            section: GRAPH,
            label: "Vlastnost s prioritou (radar)",
            description: "Vlastnost s prioritou: 1 až 3, high/medium/low nebo vysoká/střední/nízká. Vyšší priorita je blíž středu.",
            kind: Kind::Text,
            default: Value::Text("priority".to_owned()),
        },
    ]
}

/// Mřížka přichytávání karet plátna.
pub fn canvas_settings() -> Vec<Setting> {
    vec![snap_setting(
        "canvas.snap",
        CANVAS,
        "Mřížka přichytávání karet",
        20,
    )]
}

pub fn excalidraw_settings() -> Vec<Setting> {
    vec![snap_setting(
        "excalidraw.snap",
        EXCALIDRAW,
        "Mřížka přichytávání prvků",
        0,
    )]
}

pub fn drawio_settings() -> Vec<Setting> {
    vec![snap_setting(
        "drawio.snap",
        DRAWIO,
        "Mřížka přichytávání tvarů",
        10,
    )]
}

fn snap_setting(
    key: &'static str,
    section: &'static str,
    label: &'static str,
    default: i64,
) -> Setting {
    Setting {
        key,
        section,
        label,
        description: "Po přesunu se levý horní roh prvku přichytí k mřížce této velikosti (v bodech); 0 přichytávání vypíná.",
        kind: Kind::Int { min: 0, max: 100 },
        default: Value::Int(default),
    }
}

/// Volby čtečky; pořadí odpovídá čtení v `docs::load_doc_options`.
pub fn reader_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "reader.font-size",
            section: READER,
            label: "Velikost písma EPUBu",
            description: "Velikost textu při čtení knihy EPUB v bodech.",
            kind: Kind::Int { min: 10, max: 40 },
            default: Value::Int(16),
        },
        Setting {
            key: "reader.pdf-invert",
            section: READER,
            label: "Obrátit barvy stránek PDF",
            description: "Světlé stránky PDF se zobrazí tmavě (noční čtení).",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
    ]
}

/// Volby AI agenta; pořadí odpovídá čtení v `integrations`. Příkaz platí jen z globálního nastavení.
pub fn agent_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "agent.provider",
            section: AGENT,
            label: "Výchozí agent",
            description: "Který program se spustí: Claude Code, Codex, nebo OpenCode. Musí být nainstalovaný a přihlášený.",
            kind: Kind::Choice(&[
                ("claude", "Claude Code"),
                ("codex", "Codex"),
                ("opencode", "OpenCode"),
            ]),
            default: Value::Text("claude".to_owned()),
        },
        Setting {
            key: "agent.command",
            section: AGENT,
            label: "Vlastní příkaz agenta",
            description: "Šablona příkazu s {prompt}, např. claude -p --permission-mode acceptEdits {prompt}; prázdné = výchozí příkaz agenta. Spouští program, proto platí jen v globálním nastavení.",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
        Setting {
            key: "agent.trust-vault-config",
            section: AGENT,
            label: "Důvěřovat konfiguraci agentů ve vaultu",
            description: "Agent načte nastavení z vaultu (.claude, .codex, .opencode, opencode.json, .mcp.json) a může podle něj spouštět programy. Vypnuto = ve vaultu s takovou konfigurací se nespustí. Platí jen v globálním nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
    ]
}

/// Přihlášení k Jiře; platí jen v globálním nastavení.
pub fn jira_settings() -> Vec<Setting> {
    let text = |key: &'static str, label: &'static str, description: &'static str| Setting {
        key,
        section: JIRA,
        label,
        description,
        kind: Kind::Text,
        default: Value::Text(String::new()),
    };
    vec![
        text(
            "jira.url",
            "Adresa Jiry",
            "Např. https://firma.atlassian.net. Blok jira se připojí jen k této adrese. Platí jen v globálním nastavení.",
        ),
        text(
            "jira.email",
            "E-mail účtu Jiry",
            "E-mail, ke kterému patří API token. Platí jen v globálním nastavení.",
        ),
        text(
            "jira.token",
            "API token Jiry",
            "Token z id.atlassian.com. Ukládá se do systémové klíčenky; bez ní do globálního config.toml (nikdy do vaultu). V Nastavení je skrytý.",
        ),
    ]
}

/// Povolení sítě pro import médií (výchozí vypnuto, jen globálně).
pub fn media_settings() -> Vec<Setting> {
    vec![Setting {
        key: "media-import.network",
        section: MEDIA_IMPORT,
        label: "Hledat v internetových službách",
        description: "Povolí dotazy na TVmaze, Wikidata, iTunes Search a Steam při importu médií. Platí jen v globálním nastavení, ne v config.toml vaultu.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }]
}

/// Volby synchronizace; pořadí odpovídá čtení v `sync`. Adresa, přihlášení a šifrování platí jen
/// z globálního nastavení.
pub fn sync_settings() -> Vec<Setting> {
    let text = |key: &'static str, label: &'static str, description: &'static str| Setting {
        key,
        section: SYNC,
        label,
        description,
        kind: Kind::Text,
        default: Value::Text(String::new()),
    };
    vec![
        text(
            "sync.url",
            "Adresa WebDAV",
            "Složka na serveru, např. https://dav.example.com/poznamky. Platí jen v globálním nastavení, ne v config.toml vaultu.",
        ),
        text(
            "sync.user",
            "Uživatel",
            "Jméno pro přihlášení k WebDAV. Jen globální nastavení.",
        ),
        text(
            "sync.password",
            "Heslo",
            "Uloží se do systémové klíčenky (Secret Service), bez ní do globálního config.toml. Pole se nevypisuje. Jen globální nastavení.",
        ),
        Setting {
            key: "sync.allow-http",
            section: SYNC,
            label: "Povolit nešifrované http://",
            description: "Jen pro server v důvěryhodné síti (např. Tailscale). Heslo i soubory pak jdou bez TLS. Jen globální nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        Setting {
            key: "sync.encrypt",
            section: SYNC,
            label: "Šifrovat obsah souborů",
            description: "Obsah se před nahráním zašifruje heslem níže (ChaCha20-Poly1305); názvy souborů zůstanou vidět. Všechna zařízení musí mít stejné heslo. Jen globální nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(false),
        },
        text(
            "sync.passphrase",
            "Heslo k šifrování (aspoň 8 znaků)",
            "Uloží se do systémové klíčenky, bez ní do globálního config.toml. Při ztrátě hesla nejdou soubory na serveru přečíst. Jen globální nastavení.",
        ),
        Setting {
            key: "sync.interval",
            section: SYNC,
            label: "Automaticky po minutách",
            description: "Jak často se synchronizuje na pozadí; 0 = jen příkazem „Synchronizovat teď“.",
            kind: Kind::Int { min: 0, max: 1440 },
            default: Value::Int(0),
        },
        Setting {
            key: "sync.settings",
            section: SYNC,
            label: "Synchronizovat i nastavení vaultu",
            description: "Spolu s poznámkami se přenáší i nastavení vaultu ze složky .samar: volby, vzhled, typy vlastností, záložky, slovník, nástěnky a šablony. Přihlášení k synchronizaci, historie, koše, skripty ani rozšíření se nepřenášejí. Jen globální nastavení.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
    ]
}

/// Kam jdou úkoly, které vznikly v kalendářové službě. Připojení samo (adresa, přihlášení,
/// interval) je mimo vault v `sync.toml`, ne tady.
pub fn caldav_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "caldav.daily-note",
            section: CALDAV,
            label: "Nové úkoly ze služby ukládat do denní poznámky dne termínu",
            description: "Úkol, který vznikl v kalendářové službě, se připíše do denní poznámky dne svého termínu (chybějící se založí). Potřebuje zapnutý modul Denní poznámky; jinak a bez termínu jde úkol do poznámky níže.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "caldav.inbox",
            section: CALDAV,
            label: "Poznámka pro nové úkoly ze služby, které do denní poznámky nejdou",
            description: "Název poznámky v kořeni vaultu (bez přípony .md). Když neexistuje, založí se.",
            kind: Kind::Text,
            default: Value::Text("Přijaté úkoly".to_owned()),
        },
    ]
}

/// Volby, které platí jen z globálního nastavení uživatele: spouštějí programy, povolují síť nebo
/// nesou přihlášení a šifrování. Hodnota v `config.toml` vaultu (který může být cizí nebo
/// synchronizovaný) se ignoruje, čtou se přes `Layers::global_value` a Nastavení je zapisuje
/// vždy do globálního souboru (#136, #143, #144).
pub fn global_only(key: &str) -> bool {
    key.starts_with("sync.")
        || key.starts_with("jira.")
        // Okno vzniká dřív, než se otevře vault.
        || key.starts_with("window.")
        || matches!(
            key,
            "map.network"
                | "images.network"
                | RESTORE_KEY
                | ANTIALIASING_KEY
                | "media-import.network"
                | "agent.command"
                | "agent.trust-vault-config"
        )
}

/// Volby, které aplikace čte jen při startu: změna se projeví až po restartu.
pub fn needs_restart(key: &str) -> bool {
    matches!(key, ANTIALIASING_KEY | WINDOW_WIDTH_KEY | WINDOW_HEIGHT_KEY)
}

/// Volba exportu do HTML: v barvách aktuálního tématu, nebo papírově (výchozí). PDF a tisk
/// jsou vždy papírové.
pub fn html_theme_setting() -> Setting {
    Setting {
        key: "export.html-theme",
        section: EXPORT,
        label: "HTML v barvách motivu",
        description: "Export do HTML použije barvy aktuálního motivu; vypnuto = černý text na bílé. PDF a tisk jsou vždy papírové.",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }
}

/// Jazyky kontroly pravopisu.
pub fn spell_languages_setting() -> Setting {
    Setting {
        key: "spellcheck.languages",
        section: SPELLCHECK,
        label: "Jazyky",
        description: "Ve kterých jazycích se kontroluje pravopis. Přibalená je čeština a angličtina, \
                      další slovníky ve formátu Hunspellu jde přidat. Slovo je správně, když ho \
                      zná kterýkoli z vybraných jazyků.",
        kind: Kind::Text,
        default: Value::Text("cs_CZ, en_US".to_owned()),
    }
}

fn tasks_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "tasks.done-date",
            section: TASKS,
            label: "Datum dokončení",
            description: "Při dokončení úkolu doplnit ✅ s dnešním datem.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "tasks.cancelled-date",
            section: TASKS,
            label: "Datum zrušení",
            description: "Při zrušení úkolu doplnit ❌ s dnešním datem.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
        Setting {
            key: "tasks.recurrence-position",
            section: TASKS,
            label: "Nová instance opakovaného úkolu",
            description: "Kam vložit novou instanci po dokončení opakovaného úkolu.",
            kind: Kind::Choice(&[("above", "Nad dokončený"), ("below", "Pod dokončený")]),
            default: Value::Text("above".to_owned()),
        },
    ]
}

fn time_settings() -> Vec<Setting> {
    let mut settings = Vec::new();
    for (key, label, description, max, default) in [
        (
            "pomodoro.work",
            "Práce",
            "Délka pracovní fáze Pomodora.",
            240,
            25,
        ),
        (
            "pomodoro.short-break",
            "Krátká přestávka",
            "Délka krátké přestávky.",
            240,
            5,
        ),
        (
            "pomodoro.long-break",
            "Dlouhá přestávka",
            "Délka dlouhé přestávky.",
            240,
            15,
        ),
        (
            "pomodoro.long-break-every",
            "Dlouhá přestávka po",
            "Po kolika pomodorech přijde dlouhá přestávka.",
            20,
            4,
        ),
    ] {
        settings.push(Setting {
            key,
            section: TIME,
            label,
            description,
            kind: Kind::Int { min: 1, max },
            default: Value::Int(default),
        });
    }
    settings
}

fn emoji_settings() -> Vec<Setting> {
    vec![Setting {
        key: "formatting.emoji-completion",
        section: EMOJI,
        label: "Doplňovat po dvojtečce",
        description: "Po napsání dvojtečky a části názvu nabídnout emoji (:smile → 😄).",
        kind: Kind::Bool,
        default: Value::Bool(true),
    }]
}
fn link_preview_settings() -> Vec<Setting> {
    vec![Setting {
        key: "links.preview-delay",
        section: LINK_PREVIEW,
        label: "Prodleva náhledu",
        description: "Jak dlouho držet myš nad odkazem, než se ukáže náhled.",
        kind: Kind::Int {
            min: 100,
            max: 5000,
        },
        default: Value::Int(500),
    }]
}
fn folder_notes_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "folder-notes.location",
            section: FOLDER_NOTES,
            label: "Umístění",
            description: "Poznámka složky uvnitř (Složka/Složka.md) nebo vedle (Složka.md).",
            kind: Kind::Choice(&[("inside", "Uvnitř složky"), ("outside", "Vedle složky")]),
            default: Value::Text("inside".to_owned()),
        },
        Setting {
            key: "folder-notes.hide",
            section: FOLDER_NOTES,
            label: "Skrýt ve stromu",
            description: "Poznámku složky ve stromu souborů neukazovat.",
            kind: Kind::Bool,
            default: Value::Bool(true),
        },
    ]
}
fn templates_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "templates.folder",
            section: TEMPLATES,
            label: "Složka šablon",
            description: "Složka se šablonami od kořene vaultu.",
            kind: Kind::Text,
            default: Value::Text(samar_core::TEMPLATES_FOLDER.to_owned()),
        },
        Setting {
            key: "templates.default",
            section: TEMPLATES,
            label: "Výchozí šablona",
            description: "Šablona nové poznámky, na kterou neplatí žádná šablona podle složky (prázdné = žádná).",
            kind: Kind::Text,
            default: Value::Text(String::new()),
        },
    ]
}
fn daily_notes_settings() -> Vec<Setting> {
    let mut settings = Vec::new();
    for (key, label, description) in [
        (
            "daily-notes.folder",
            "Denní: složka",
            "Složka denních poznámek od kořene vaultu (prázdné = kořen).",
        ),
        (
            "daily-notes.format",
            "Denní: formát názvu",
            "Datum ve formátu moment.js, např. YYYY-MM-DD nebo YYYY/MM/YYYY-MM-DD.",
        ),
        (
            "daily-notes.template",
            "Denní: šablona",
            "Šablona nové denní poznámky (prázdné = bez šablony).",
        ),
        (
            "weekly-notes.folder",
            "Týdenní: složka",
            "Složka týdenních poznámek od kořene vaultu (prázdné = kořen).",
        ),
        (
            "weekly-notes.format",
            "Týdenní: formát názvu",
            "Pondělí týdne ve formátu moment.js, např. GGGG-[W]WW.",
        ),
        (
            "weekly-notes.template",
            "Týdenní: šablona",
            "Šablona nové týdenní poznámky (prázdné = bez šablony).",
        ),
        (
            "monthly-notes.folder",
            "Měsíční: složka",
            "Složka měsíčních poznámek od kořene vaultu (prázdné = kořen).",
        ),
        (
            "monthly-notes.format",
            "Měsíční: formát názvu",
            "První den měsíce ve formátu moment.js, např. YYYY-MM.",
        ),
        (
            "monthly-notes.template",
            "Měsíční: šablona",
            "Šablona nové měsíční poznámky (prázdné = bez šablony).",
        ),
    ] {
        let default = match key {
            "daily-notes.format" => Period::Day.default_format(),
            "weekly-notes.format" => Period::Week.default_format(),
            "monthly-notes.format" => Period::Month.default_format(),
            _ => "",
        };
        settings.push(Setting {
            key,
            section: DAILY_NOTES,
            label,
            description,
            kind: Kind::Text,
            default: Value::Text(default.to_owned()),
        });
    }
    settings
}
fn linter_settings() -> Vec<Setting> {
    let mut settings = vec![Setting {
        key: "linter.on-save",
        section: LINTER,
        label: "Upravit při uložení",
        description: "Upravit poznámku pravidly při uložení zkratkou Ctrl+S (automatické ukládání ne).",
        kind: Kind::Bool,
        default: Value::Bool(false),
    }];
    // Pravidla markdownlint se stejnými výchozími hodnotami (ADR 0054).
    for rule in samar_md::RULES {
        let (kind, default) = match rule.kind {
            samar_md::RuleKind::Bool(on) => (Kind::Bool, Value::Bool(on)),
            samar_md::RuleKind::Int { min, max, default } => {
                (Kind::Int { min, max }, Value::Int(default))
            }
            samar_md::RuleKind::Choice { choices, default } => {
                (Kind::Choice(choices), Value::Text(default.to_owned()))
            }
        };
        settings.push(Setting {
            key: rule.setting,
            section: LINTER,
            label: rule.label,
            description: rule.description,
            kind,
            default,
        });
    }
    settings.push(Setting {
        key: "linter.modified-property",
        section: LINTER,
        label: "Vlastnost s časem úpravy",
        description: "Klíč frontmatteru, do kterého linter zapíše čas úpravy (prázdné = nezapisovat).",
        kind: Kind::Text,
        default: Value::Text(String::new()),
    });
    settings
}
fn history_settings() -> Vec<Setting> {
    vec![
        Setting {
            key: "history.interval",
            section: HISTORY,
            label: "Odstup verzí",
            description: "Nejkratší odstup dvou uložených verzí jedné poznámky.",
            kind: Kind::Int { min: 1, max: 1440 },
            default: Value::Int(5),
        },
        Setting {
            key: "history.keep-days",
            section: HISTORY,
            label: "Držet dní",
            description: "Starší verze se smažou (u existující poznámky zůstane poslední verze vždy, historie smazané poznámky zmizí celá).",
            kind: Kind::Int { min: 1, max: 365 },
            default: Value::Int(7),
        },
        Setting {
            key: "history.max-mb",
            section: HISTORY,
            label: "Strop velikosti (MiB)",
            description: "Nad ním se mažou nejstarší verze (poslední verze existující poznámky zůstává). 0 = bez stropu. Historie smazaných poznámek zmizí po uplynutí „Držet dní“.",
            kind: Kind::Int {
                min: 0,
                max: 100_000,
            },
            default: Value::Int(200),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_sections_known() {
        let schema = full_schema();
        let mut keys: Vec<&str> = schema.iter().map(|s| s.key).collect();
        keys.sort_unstable();
        let count = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), count, "klíč voleb se opakuje");
        for setting in &schema {
            let known = section_name(setting.section).is_some()
                || samar_core::builtin_manifest(setting.section).is_some();
            assert!(known, "neznámý oddíl {} u {}", setting.section, setting.key);
        }
    }

    #[test]
    fn module_settings_belong_to_their_module() {
        for manifest in &samar_core::BUILTIN_MODULES {
            for setting in module_settings(manifest.id) {
                assert_eq!(setting.section, manifest.id, "{}", setting.key);
            }
        }
        assert!(
            module_settings(TASKS)
                .iter()
                .any(|s| s.key == "tasks.done-date")
        );
        assert!(module_settings("neznámý").is_empty());
    }

    #[test]
    fn autosave_delay_is_shown_in_seconds_and_stored_in_milliseconds() {
        let schema = full_schema();
        let delay = schema
            .iter()
            .find(|s| s.key == AUTOSAVE_DELAY)
            .expect("volba");
        assert_eq!(
            delay.kind,
            Kind::Int {
                min: 200,
                max: 60_000
            }
        );
        assert_eq!(delay.default, Value::Int(1000));
        for (value, text) in [(1000, "1"), (500, "0,5"), (200, "0,2"), (1050, "1,05")] {
            assert_eq!(input_text(delay, &Value::Int(value)), text);
            assert_eq!(parse_input(delay, text), Ok(Value::Int(value)));
        }
        assert_eq!(SECONDS.text(60_000), "60 s");
        for text in ["2,5", "2.5", " 2,50 ", "2,5 s"] {
            assert_eq!(parse_input(delay, text), Ok(Value::Int(2500)), "{text}");
        }
        // Mimo rozsah, moc desetinných míst a nesmysly.
        for text in [
            "0,1",
            "61",
            "1000",
            "-1",
            "1,2345",
            "",
            ",",
            "1,",
            "1,-5",
            "abc",
            "1,2,3",
            "99999999999999999999",
        ] {
            let result = parse_input(delay, text);
            assert_eq!(result.is_err(), text != "1,", "{text}: {result:?}");
        }
        let error = parse_input(delay, "61").expect_err("mimo rozsah");
        assert_eq!(error, "Automatické uložení musí být od 0,2 do 60 s.");
    }

    #[test]
    fn invalid_numbers_are_explained_by_the_label_without_the_key() {
        let schema = full_schema();
        let indent = schema
            .iter()
            .find(|s| s.key == "editor.indent")
            .expect("volba");
        for text in ["99999", "-1", "nula", ""] {
            let error = parse_input(indent, text).expect_err(text);
            assert_eq!(error, "Odsazení musí být číslo od 0 do 8.");
        }
        assert_eq!(parse_input(indent, " 4 "), Ok(Value::Int(4)));
        for setting in schema.iter().filter(|s| {
            matches!(
                s.kind,
                Kind::Int { .. } | Kind::AutoInt { .. } | Kind::Choice(_)
            )
        }) {
            let error = parse_input(setting, "nesmysl").expect_err(setting.key);
            assert!(error.starts_with(setting.label), "{error}");
            assert!(!error.contains(setting.key), "{error}");
        }
    }

    #[test]
    fn automatic_widths_refuse_numbers_below_the_minimum() {
        let schema = full_schema();
        for (key, min, max) in [
            (LEFT_WIDTH_KEY, 120, 1200),
            (RIGHT_WIDTH_KEY, 120, 1200),
            ("editor.line-width", 200, 4000),
        ] {
            let setting = schema.iter().find(|s| s.key == key).expect(key);
            assert_eq!(setting.kind, Kind::AutoInt { min, max });
            assert_eq!(zero_word(setting), Some("automaticky"));
            for text in ["0", "", "automaticky"] {
                assert_eq!(parse_input(setting, text), Ok(Value::Int(0)), "{text}");
            }
            let below = (min - 1).to_string();
            let error = parse_input(setting, &below).expect_err(key);
            assert_eq!(
                error,
                format!(
                    "{} musí být od {min} do {max} px, nebo 0 (automaticky).",
                    setting.label
                )
            );
        }
    }

    #[test]
    fn dependencies_name_existing_options_and_values() {
        let schema = full_schema();
        for setting in &schema {
            let Some(dependency) = depends_on(setting.key) else {
                continue;
            };
            let control = schema
                .iter()
                .find(|s| s.key == dependency.key)
                .expect(setting.key);
            for value in dependency.values {
                assert!(control.parse_input(value).is_ok(), "{}", setting.key);
            }
        }
        let homepage = depends_on("homepage").expect("závislost");
        let text = |value: &str| Value::Text(value.to_owned());
        assert!(homepage.met(&text("home"), false) && homepage.met(&text("note"), true));
        assert!(!homepage.met(&text("home"), true));
        let width = depends_on(WINDOW_WIDTH_KEY).expect("závislost");
        assert!(width.met(&Value::Bool(false), false) && !width.met(&Value::Bool(true), true));
    }

    #[test]
    fn descriptions_do_not_point_to_the_file_format() {
        let modules = samar_core::BUILTIN_MODULES.iter().map(|m| m.description);
        let options = full_schema();
        for text in options.iter().map(|s| s.description).chain(modules) {
            assert!(!text.contains("[["), "{text}");
        }
    }

    #[test]
    fn minutes_and_pixels_only_get_a_suffix() {
        let schema = full_schema();
        for key in [
            "history.interval",
            "pomodoro.work",
            "pomodoro.short-break",
            "pomodoro.long-break",
        ] {
            let setting = schema.iter().find(|s| s.key == key).expect(key);
            let unit = display_unit(key).expect(key);
            assert_eq!((unit.scale, unit.text(25)), (1, "25 min".to_owned()));
            assert_eq!(parse_input(setting, "25"), Ok(Value::Int(25)));
            assert!(parse_input(setting, "2,5").is_err());
        }
        assert_eq!(display_unit("pomodoro.long-break-every"), None);
        for (key, text) in [
            ("editor.line-width", "13 px"),
            ("theme.font.size", "13 px"),
            ("reader.font-size", "13 px"),
            ("links.preview-delay", "13 ms"),
            (TIP_DELAY, "13 ms"),
        ] {
            assert!(schema.iter().any(|s| s.key == key), "{key}");
            assert_eq!(display_unit(key).expect(key).text(13), text, "{key}");
        }
    }

    #[test]
    fn global_only_covers_secrets_and_network() {
        assert!(global_only("sync.password"));
        assert!(global_only("jira.token"));
        assert!(global_only(RESTORE_KEY));
        assert!(!global_only("editor.wrap"));
    }

    #[test]
    fn touch_descriptions_replace_only_known_keys_without_desktop_terms() {
        let schema = full_schema();
        for (key, text) in TOUCH_DESCRIPTIONS {
            assert!(schema.iter().any(|s| s.key == *key), "{key}");
            for word in ["Shift", "Ctrl", "kolečk", "touchpad", "myš", "posuvník"] {
                assert!(!text.contains(word), "{key}: {word}");
            }
        }
        assert!(touch_description("editor.wrap").is_some());
        for (key, value, _) in TOUCH_CHOICES {
            let setting = schema.iter().find(|s| s.key == *key).expect("volba");
            let Kind::Choice(choices) = &setting.kind else {
                panic!("{key} není výběr");
            };
            assert!(choices.iter().any(|(v, _)| v == value), "{key}: {value}");
        }
        assert!(touch_choice("files.delete-to", "trash").is_some());
        assert_eq!(touch_choice("files.delete-to", "direct"), None);
        assert_eq!(touch_description("editor.indent"), None);
    }

    #[test]
    fn descriptions_stay_short() {
        let schema = full_schema();
        let shared = schema.iter().map(|s| (s.key, s.description));
        for (key, text) in shared.chain(TOUCH_DESCRIPTIONS.iter().copied()) {
            let length = text.chars().count();
            assert!(length <= 270, "{key}: {length} znaků");
            assert!(!text.contains("Nextcloud"), "{key}");
        }
    }

    #[test]
    fn startup_falls_back_to_the_homepage_only_without_an_explicit_choice() {
        assert_eq!(startup_choice("home", false, true), "note");
        assert_eq!(startup_choice("home", false, false), "home");
        assert_eq!(startup_choice("home", true, true), "home");
        assert_eq!(startup_choice("daily", true, false), "daily");
    }
}
