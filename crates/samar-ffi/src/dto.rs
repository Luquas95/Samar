//! Tvary JSON, které jdou přes hranici (kontrakt, interní dokument FFI, oddíl „Datové tvary“).
//!
//! Názvy polí jsou v camelCase jako v Kotlinu (`android/app/.../core/Models.kt`). Volitelná pole
//! se posílají jako `null`, nevynechávají se. Pozice v textu jsou v UTF-16, řádky od 0.
//! Změna tvaru = změna kontraktu: upravit zároveň `Models.kt` a dokument FFI a zvýšit
//! [`crate::CONTRACT_VERSION`].

use serde::{Deserialize, Serialize};

/// `version()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub contract: u32,
    pub core: String,
}

/// `vaultInfo()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInfo {
    pub name: String,
    pub root: String,
    /// Varování z nastavení (rozbitý `config.toml`, migrace, chybné stavy úkolů).
    pub warnings: Vec<String>,
    /// Stavy úkolů vaultu (výchozí + `[[tasks.status]]`).
    pub task_statuses: Vec<TaskStatusDto>,
}

/// Stav úkolu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStatusDto {
    /// Znak mezi hranatými závorkami (`" "`, `"x"`, `"/"`…), vždy jeden znak.
    pub symbol: String,
    pub name: String,
    /// `todo`, `in-progress`, `done`, `cancelled`, `non-task`.
    pub kind: String,
    /// Stav po klepnutí.
    pub next: String,
}

/// `syncIndex()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub unchanged: usize,
}

/// Řazení stromu (argument `sort` funkce `tree()`: `name-asc`, `name-desc`, `modified`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDto {
    NameAsc,
    NameDesc,
    Modified,
}

impl SortDto {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "name-asc" => Some(Self::NameAsc),
            "name-desc" => Some(Self::NameDesc),
            "modified" => Some(Self::Modified),
            _ => None,
        }
    }
}

/// Řádek stromu (`tree()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeEntryDto {
    pub path: String,
    pub name: String,
    pub depth: usize,
    /// `folder`, `note`, `document` (plátno, kresba, PDF, EPUB), `attachment` (obrázek, zvuk…).
    pub kind: String,
    /// U složky počet poznámek v ní včetně podsložek, jinak chybí.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

/// `readNote()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteContent {
    pub path: String,
    /// Text s normalizovanými konci řádků `\n` a bez BOM (podobu souboru si drží jádro).
    pub text: String,
    pub bom: bool,
    pub crlf: bool,
}

/// `saveNote()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub saved: bool,
    /// `null`, `modified` (soubor změnil jiný program) nebo `deleted`.
    pub conflict: Option<String>,
}

/// `createNote()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedNote {
    pub path: String,
    /// Šablona podle `[[templates.rule]]` / `[templates] default`, je-li; Kotlin ji může vyplnit.
    pub template: Option<String>,
}

/// `editorOptions()`: volby editoru ze sloučeného nastavení, už ořezané do platných mezí.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorOptions {
    /// Mezer na jedno odsazení (`[editor] indent`, 0–8), 0 = tabulátor.
    pub indent: usize,
    /// Zalamovat dlouhé řádky (`[editor] wrap`, výchozí ano).
    pub wrap: bool,
    /// Prodleva automatického uložení v ms (`[editor] autosave-delay`, 200–60000, výchozí 1000).
    pub autosave_delay_ms: u64,
}

/// `planRename()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePlanDto {
    pub from: String,
    pub to: String,
    /// Poznámky, ve kterých se přepíšou odkazy.
    pub changed_notes: Vec<String>,
    /// Odkazy na jiné poznámky stejného jména, které plán přepíše na plnou cestu.
    pub ambiguous: Vec<String>,
}

/// `renameEntry()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameResult {
    /// Poznámky (cesty po přesunu), ve kterých se přepsaly odkazy.
    pub updated: Vec<String>,
}

/// `quickSwitch()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchHit {
    pub path: String,
    /// Název poznámky bez složek a `.md`.
    pub title: String,
    pub score: i32,
    /// Pozice nalezených znaků v `path` (UTF-16) pro zvýraznění.
    pub positions: Vec<usize>,
}

/// `search()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHitDto {
    pub path: String,
    pub title: String,
    /// Úryvek; nalezená slova jsou v `[hranatých závorkách]`.
    pub snippet: String,
}

/// Úsek textu s pozicemi v UTF-16.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyledSpan {
    pub start: usize,
    pub end: usize,
    /// Druh: `marker`, `heading`, `quote`, `code`, `link`, `tag`, `highlight`, `comment`,
    /// `strike`, `frontmatter`, `footnote`, `task-meta`, `token-keyword`, `token-function`,
    /// `token-type`, `token-constant`, `token-number`, `token-string`, `token-comment`,
    /// `token-operator`, `token-property`, `token-variable`; `text` = obyčejný text, který je
    /// jen tučně nebo kurzívou. Obyčejný text bez řezu se neposílá.
    pub style: String,
    pub bold: bool,
    pub italic: bool,
}

/// Podbarvený nebo obarvený úsek (`==zvýraznění==`, `<mark>`, `<span style="color">`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSpan {
    pub start: usize,
    pub end: usize,
    /// `#RRGGBBAA`; `null` = výchozí barva zvýraznění tématu.
    pub color: Option<String>,
}

/// Tag v textu (rozsah včetně `#`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSpanDto {
    pub start: usize,
    pub end: usize,
    pub name: String,
}

/// Inline vzorec `$…$`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MathSpanDto {
    pub start: usize,
    pub end: usize,
    pub latex: String,
}

/// Zaškrtávátko úkolu na řádku.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskBoxDto {
    /// Rozsah `[x]` (UTF-16, v celém textu).
    pub start: usize,
    pub end: usize,
    pub status: String,
    pub checked: bool,
}

/// Údaje o řádku, které nejsou úsekem (posílají se jen řádky, kde je něco vyplněné).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineInfo {
    pub line: usize,
    /// Úroveň nadpisu 1–6.
    pub heading: Option<u8>,
    pub task: Option<TaskBoxDto>,
    /// `rule`, `fence-open`, `code`, `fence-close`, `frontmatter-start`, `frontmatter`,
    /// `frontmatter-end`, `callout-header`, `callout-body`.
    pub block: Option<String>,
    /// Typ calloutu (`note`, `warning`…) u `callout-header`.
    pub callout: Option<String>,
    /// Jazyk bloku kódu u `fence-open`.
    pub code_language: Option<String>,
}

/// Barvy tématu aplikace pro diagramy Mermaid (`renderMermaid`, `readingHtml`). Barvy jsou ARGB
/// z Kotlinu (`Color.toArgb()`), průhlednost se ignoruje.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramThemeDto {
    /// Tmavé téma (barvy řad z tmavé sady, jinak ze světlé).
    pub dark: bool,
    pub background: i32,
    pub text: i32,
    pub muted: i32,
    pub accent: i32,
}

/// Blok, který mobil ukazuje jako obrázek (diagram Mermaid, blok matematiky).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderBlock {
    /// `mermaid` nebo `math`.
    pub kind: String,
    /// Řádek úvodní ohrady (```` ``` ```` nebo `$$`) a závěrečné ohrady (včetně).
    pub start_line: usize,
    pub end_line: usize,
    /// Obsah bez ohrad.
    pub source: String,
}

/// `highlight()`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightResult {
    pub spans: Vec<StyledSpan>,
    pub fills: Vec<ColorSpan>,
    pub tints: Vec<ColorSpan>,
    pub tags: Vec<TagSpanDto>,
    pub math: Vec<MathSpanDto>,
    pub lines: Vec<LineInfo>,
    pub blocks: Vec<RenderBlock>,
}

/// `completionAt()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionDto {
    /// `note` (`[[Pozn`), `heading` (`[[Pozn#Nad`), `block` (`[[Pozn#^id`), `tag` (`#proj`).
    pub kind: String,
    /// Poznámka před `#` (u `heading`/`block`), jinak prázdné.
    pub note: String,
    /// Rozepsaný dotaz.
    pub query: String,
    /// Úsek (UTF-16), který vybraný návrh nahradí.
    pub replace_start: usize,
    pub replace_end: usize,
}

/// `suggestLinks()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSuggestion {
    pub path: String,
    pub title: String,
    /// Co vložit do `[[…]]`.
    pub link: String,
    pub alias: Option<String>,
}

/// Tag s počtem poznámek (`tags()`, `suggestTags()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCountDto {
    pub name: String,
    pub files: usize,
}

/// `linkAt()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTarget {
    /// `wiki`, `embed`, `markdown`.
    pub kind: String,
    pub target: String,
    pub heading: Option<String>,
    pub block: Option<String>,
    pub alias: Option<String>,
    /// Rozsah odkazu v textu (UTF-16).
    pub start: usize,
    pub end: usize,
    /// Cesta cíle ve vaultu; `null` = cíl neexistuje (nebo je to vnější adresa).
    pub resolved: Option<String>,
    /// Vnější adresa (`https://…`, `mailto:`); otevře se v prohlížeči.
    pub external: bool,
}

/// `backlinks()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BacklinkDto {
    pub path: String,
    /// `wiki`, `embed`, `markdown`.
    pub kind: String,
    /// Řádek odkazu ve zdrojové poznámce (od 0).
    pub line: usize,
    /// Text řádku s odkazem (oříznutý).
    pub snippet: String,
    pub heading: Option<String>,
    pub block: Option<String>,
}

/// `outgoingLinks()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingLinkDto {
    pub kind: String,
    pub target: String,
    pub heading: Option<String>,
    pub block: Option<String>,
    pub alias: Option<String>,
    pub resolved: Option<String>,
    pub attachment: bool,
}

/// Vlastnost frontmatteru (`properties()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyDto {
    pub key: String,
    /// `text`, `number`, `date`, `list`, `checkbox`.
    pub kind: String,
    /// Hodnota jako text (u `list` položky spojené `, `, u `checkbox` `true`/`false`).
    pub text: String,
    /// Položky u `list`, jinak prázdné.
    pub list: Vec<String>,
    /// Hodnota u `checkbox`, jinak `null`.
    pub checked: Option<bool>,
}

/// `properties()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertiesResult {
    /// `false` = frontmatter má chybu YAML (vlastnosti nejde upravovat).
    pub valid: bool,
    pub entries: Vec<PropertyDto>,
}

/// Úprava textu: nahradit `start..end` textem `text` a pak vybrat `selectionStart..selectionEnd`
/// (vše UTF-16 v textu PŘED úpravou u `start`/`end`, PO úpravě u výběru).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEditDto {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub selection_start: usize,
    pub selection_end: usize,
}

/// Úkol z indexu (součást výsledku `runTaskQuery()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDto {
    pub path: String,
    pub line: usize,
    pub depth: usize,
    pub parent: Option<usize>,
    pub status: String,
    /// `todo`, `in-progress`, `done`, `cancelled`, `non-task`.
    pub status_kind: String,
    /// Popis bez metadat.
    pub title: String,
    /// Celý text za zaškrtávátkem (pro `toggleTaskInFile(expectedText)`).
    pub text: String,
    /// Text pro výsledek dotazu (popis a viditelná pole podle `hide …`/`short mode`).
    pub display: String,
    pub due: Option<String>,
    pub scheduled: Option<String>,
    pub start: Option<String>,
    pub created: Option<String>,
    pub done: Option<String>,
    pub cancelled: Option<String>,
    /// 0 = nejnižší, 4 = nejvyšší; `null` = normální.
    pub priority: Option<u8>,
    pub recurrence: Option<String>,
    /// Opakování česky („každý den“); `null` bez opakování nebo s neznámým pravidlem.
    pub recurrence_text: Option<String>,
    pub id: Option<String>,
    pub depends_on: Vec<String>,
    pub heading: Option<String>,
}

/// Skupina výsledku dotazu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskGroupDto {
    /// Názvy skupin na každé úrovni `group by` (bez seskupení prázdné).
    pub names: Vec<String>,
    pub tasks: Vec<TaskDto>,
}

/// `runTaskQuery()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskQueryResult {
    pub groups: Vec<TaskGroupDto>,
    pub total: usize,
    /// Řádky dotazu, kterým jádro nerozumí.
    pub errors: Vec<String>,
    /// Vysvětlení dotazu (`explain`), jinak prázdné.
    pub explain: Vec<String>,
    pub hide_backlink: bool,
    pub hide_count: bool,
    pub short: bool,
}

/// `periodicNote()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodicNoteDto {
    pub path: String,
    pub exists: bool,
    /// Šablona z `[daily-notes] template` (`[weekly-notes]`, `[monthly-notes]`), je-li.
    pub template: Option<String>,
}

/// `periodicMonth()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarMonthDto {
    /// Dny mřížky měsíce (`YYYY-MM-DD`; 6 týdnů od pondělí, tedy i okrajové dny sousedních
    /// měsíců), které mají denní poznámku. Vzestupně.
    pub days: Vec<String>,
    /// Pondělí týdnů z mřížky měsíce, které mají týdenní poznámku.
    pub weeks: Vec<String>,
    /// Má měsíc měsíční poznámku?
    pub month: bool,
}

/// Otázka šablony (`templateQuestions()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateQuestionDto {
    /// `prompt` (volný text) nebo `select` (výběr z `options`).
    #[serde(rename = "type")]
    pub kind: String,
    /// Klíč odpovědi v `answersJson` funkce `renderTemplate()`.
    pub key: String,
    /// Otázka k zobrazení (u `select` je „Vyber“ jako na desktopu).
    pub label: String,
    pub options: Vec<String>,
}

/// `renderTemplate()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedTemplate {
    pub text: String,
    /// Pozice `{{cursor}}` v `text` (UTF-16).
    pub cursor: Option<usize>,
    pub errors: Vec<String>,
}

/// Požadavek `syncRun()` (JSON z Kotlinu).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    /// Adresa složky WebDAV (`https://…`).
    pub url: String,
    pub user: String,
    pub password: String,
    #[serde(default)]
    pub allow_http: bool,
    /// Heslo pro šifrování obsahu; `null` = nešifrovat.
    #[serde(default)]
    pub passphrase: Option<String>,
    /// Cesty, kterých se běh nedotkne (rozepsané neuložené poznámky).
    #[serde(default)]
    pub skip: Vec<String>,
    /// Mazání potvrzená uživatelem (z `heldDeletes` minulého běhu).
    #[serde(default)]
    pub confirmed_deletes: Vec<String>,
    /// Uživatel potvrdil plán první synchronizace (jinak první běh jen ukáže plán).
    #[serde(default)]
    pub first_approved: bool,
    /// Jen sestavit plán.
    #[serde(default)]
    pub dry_run: bool,
    /// Čas do názvů kopií při konfliktu (`YYYY-MM-DD HH-MM`).
    pub now: String,
}

/// Akce plánu synchronizace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncActionDto {
    /// `upload`, `download`, `delete-local`, `delete-remote`, `merge`, `compare`, `forget`.
    pub action: String,
    pub path: String,
}

/// `syncRun()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReportDto {
    /// Běh byl jen plán (první synchronizace bez potvrzení nebo `dryRun`).
    pub dry_run: bool,
    /// Je to první synchronizace s tímto úložištěm.
    pub first_run: bool,
    pub uploaded: usize,
    pub downloaded: usize,
    pub merged: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    /// Kopie vzdálených verzí uložené vedle místních souborů.
    pub conflicts: Vec<String>,
    pub errors: Vec<String>,
    pub plan: Vec<SyncActionDto>,
    /// Smazání čekající na potvrzení (poslat zpět v `confirmedDeletes`).
    pub held_deletes: Vec<String>,
    pub trash_removed: usize,
}

/// Položka koše (`deletedItems()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItemDto {
    /// Původní cesta od kořene vaultu.
    pub path: String,
    /// Čas smazání v UTC (`YYYY-MM-DDTHH:MM:SSZ`), `null` = neznámý.
    pub deleted: Option<String>,
    pub is_dir: bool,
}

/// Historie smazané poznámky (`deletedItems()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanHistoryDto {
    pub path: String,
    pub versions: usize,
    /// Čas poslední verze (místní, `YYYY-MM-DDTHH:MM:SS`).
    pub latest: String,
}

/// `deletedItems()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedItemsDto {
    pub trash: Vec<TrashItemDto>,
    pub orphans: Vec<OrphanHistoryDto>,
}

/// Verze poznámky v historii (`noteVersions()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteVersionDto {
    /// Místní čas `YYYY-MM-DDTHH:MM:SS`, klíč pro `readVersion()`.
    pub time: String,
    pub bytes: u64,
}

/// Řádek rozdílu (`diffLines()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLineDto {
    /// `same`, `added`, `removed`.
    pub kind: String,
    pub text: String,
}

/// `settingsSchema()`: schéma voleb Nastavení sdílené s počítačem (`samar-settings`) s platnými
/// hodnotami otevřeného vaultu.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSchemaDto {
    /// Oddíly skupiny Samar v pořadí navigace (i ty, které Android nemá; filtruje Kotlin).
    pub sections: Vec<SchemaSectionDto>,
    /// Oddíly s živým náhledem.
    pub preview_sections: Vec<String>,
    /// Ukázková poznámka živého náhledu.
    pub preview_note: String,
    /// Volby jádra a všech vestavěných modulů (oddíl modulu = jeho id).
    pub settings: Vec<SchemaSettingDto>,
}

/// Oddíl skupiny Samar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchemaSectionDto {
    pub id: String,
    pub name: String,
}

/// Možnost výběru (`kind` = `choice`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchemaChoiceDto {
    pub value: String,
    pub label: String,
}

/// Jedna volba schématu s platnou hodnotou.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaSettingDto {
    pub key: String,
    pub section: String,
    pub label: String,
    pub description: String,
    /// `bool`, `int`, `text`, `choice`.
    pub kind: String,
    /// Meze čísla (`int`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    /// Možnosti výběru (`choice`), jinak prázdné.
    pub choices: Vec<SchemaChoiceDto>,
    /// Výchozí hodnota (bool, číslo, text).
    pub default: serde_json::Value,
    /// Platná hodnota (neplatná v souboru = výchozí).
    pub value: serde_json::Value,
    /// Odkud hodnota je: `default`, `global`, `vault`.
    pub source: String,
    /// Volba platí jen z globální vrstvy (síť, přihlášení, spouštění programů).
    pub global_only: bool,
}

/// Vestavěný modul se stavem (`modules()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleInfoDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub depends: Vec<String>,
    pub enabled: bool,
    pub default_enabled: bool,
}

/// `setModule()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleToggleDto {
    /// `done`, `needs-confirmation`, `unknown`.
    pub status: String,
    /// Moduly, jejichž stav se změnil (u `done`).
    pub changed: Vec<String>,
    /// Zapnuté moduly, které by vypnutí vypnulo také (u `needs-confirmation`).
    pub dependents: Vec<String>,
    pub warnings: Vec<String>,
}

/// `readingHtml()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingHtmlDto {
    pub html: String,
}

/// Nadpis poznámky (`headings()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadingDto {
    pub line: usize,
    pub level: u8,
    pub text: String,
}

/// `importAttachment()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAttachmentDto {
    pub path: String,
    pub embed: String,
}

/// Nepropojená zmínka (`unlinkedMentions()`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MentionDto {
    pub path: String,
    pub line: usize,
    pub snippet: String,
}
