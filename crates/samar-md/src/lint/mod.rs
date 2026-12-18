//! Linter poznámek podle pravidel markdownlint (ADR 0054): opravuje jen to, co markdownlint umí
//! opravit sám a co nemění význam textu, se stejnými výchozími hodnotami, aby soubory ze Samaru
//! byly stejné jako z jiných editorů.
//!
//! Frontmatter, obsah bloků kódu (ohrazených i odsazených), HTML, matematiku, komentáře `%%…%%`
//! a wikilinky nechává beze změny. Každé pravidlo se po úpravě ověří: když by se změnil význam
//! textu (události parseru), úprava se nepoužije. Linter si pamatuje, odkud který řádek výsledku
//! pochází (aby kurzor zůstal na svém řádku), a je idempotentní (pravidla se opakují, dokud se
//! text mění).

mod blocks;
mod edit;
mod scan;
mod spans;
#[cfg(test)]
mod tests;

use crate::properties::{PropertyValue, set_property};
use edit::{Check, Edits, Source};
use scan::Analysis;

/// Styl odrážek (MD004 `style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListStyle {
    /// Neměnit.
    Off,
    /// Jako první odrážka v poznámce (výchozí v markdownlint).
    Consistent,
    Dash,
    Asterisk,
    Plus,
    /// Každá úroveň vnoření jinou značkou.
    Sublist,
}

/// Číslování seznamů (MD029 `style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderedStyle {
    Off,
    /// `1. 1. 1.` nebo `1. 2. 3.` podle prvních dvou položek (výchozí v markdownlint).
    OneOrOrdered,
    One,
    Ordered,
    Zero,
}

/// Značka kurzívy a tučného písma (MD049, MD050 `style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkStyle {
    Off,
    /// Jako první výskyt v poznámce (výchozí v markdownlint).
    Consistent,
    Asterisk,
    Underscore,
}

/// Pravidla linteru. Názvy polí odpovídají klíčům `[linter]`, kód markdownlint je v komentáři.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintRules {
    /// MD004 ul-style.
    pub list_marker: ListStyle,
    /// MD005 list-indent.
    pub list_indent: bool,
    /// MD007 ul-indent: odsazení vnořené odrážky v mezerách (`0` = vypnuto).
    pub ul_indent: usize,
    /// MD009 no-trailing-spaces. Zalomení řádku (dvě a víc mezer před dalším řádkem odstavce)
    /// zůstane jako právě dvě mezery (`br_spaces = 2`).
    pub trailing_spaces: bool,
    /// MD010 no-hard-tabs (mimo kód).
    pub hard_tabs: bool,
    /// MD012 no-multiple-blanks: nejvíc tolik prázdných řádků za sebou (`0` = vypnuto).
    pub max_blank_lines: usize,
    /// MD018 no-missing-space-atx.
    pub heading_missing_space: bool,
    /// MD019 no-multiple-space-atx.
    pub heading_multiple_space: bool,
    /// MD020 no-missing-space-closed-atx.
    pub closed_heading_missing_space: bool,
    /// MD021 no-multiple-space-closed-atx.
    pub closed_heading_multiple_space: bool,
    /// MD022 blanks-around-headings.
    pub heading_blank_lines: bool,
    /// MD023 heading-start-left.
    pub heading_start_left: bool,
    /// MD027 no-multiple-space-blockquote.
    pub blockquote_space: bool,
    /// MD029 ol-prefix.
    pub ordered_prefix: OrderedStyle,
    /// MD030 list-marker-space (jedna mezera).
    pub list_marker_space: bool,
    /// MD031 blanks-around-fences.
    pub fence_blank_lines: bool,
    /// MD032 blanks-around-lists.
    pub list_blank_lines: bool,
    /// MD034 no-bare-urls.
    pub bare_urls: bool,
    /// MD037 no-space-in-emphasis.
    pub emphasis_space: bool,
    /// MD038 no-space-in-code.
    pub code_space: bool,
    /// MD039 no-space-in-links.
    pub link_space: bool,
    /// MD047 single-trailing-newline.
    pub final_newline: bool,
    /// MD049 emphasis-style.
    pub emphasis_style: MarkStyle,
    /// MD050 strong-style.
    pub strong_style: MarkStyle,
    /// MD058 blanks-around-tables.
    pub table_blank_lines: bool,
}

impl Default for LintRules {
    /// Výchozí hodnoty markdownlint (kromě vypnutých MD018, MD020 a MD037, viz [`RULES`]).
    fn default() -> Self {
        Self::from_settings(|_| None)
    }
}

/// Hodnota volby z `[linter]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleValue {
    Bool(bool),
    Int(i64),
    Text(String),
}

/// Výchozí hodnota a druh volby pravidla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    Bool(bool),
    Int {
        min: i64,
        max: i64,
        default: i64,
    },
    Choice {
        choices: &'static [(&'static str, &'static str)],
        default: &'static str,
    },
}

/// Pravidlo linteru pro schéma Nastavení.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LintRule {
    /// Kód pravidla markdownlint.
    pub code: &'static str,
    /// Klíč volby v Nastavení (`linter.…`).
    pub setting: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub kind: RuleKind,
}

impl LintRule {
    /// Klíč v sekci `[linter]` (bez předpony).
    pub fn key(&self) -> &'static str {
        self.setting.strip_prefix("linter.").unwrap_or(self.setting)
    }
}

const LIST_STYLES: &[(&str, &str)] = &[
    ("consistent", "Jako první odrážka"),
    ("-", "-"),
    ("*", "*"),
    ("+", "+"),
    ("sublist", "Jiná v každé úrovni"),
    ("", "Neměnit"),
];
const ORDERED_STYLES: &[(&str, &str)] = &[
    ("one_or_ordered", "1. 1. 1. nebo 1. 2. 3."),
    ("one", "1. 1. 1."),
    ("ordered", "1. 2. 3."),
    ("zero", "0. 0. 0."),
    ("", "Neměnit"),
];
const MARK_STYLES: &[(&str, &str)] = &[
    ("consistent", "Jako první výskyt"),
    ("asterisk", "*"),
    ("underscore", "_"),
    ("", "Neměnit"),
];

/// Pravidla v pořadí kódů markdownlint; výchozí hodnoty jsou výchozí hodnoty markdownlint až na
/// MD018, MD020 a MD037: ty jsou vypnuté, protože by změnily, jak poznámku ukáže Obsidian (z textu
/// by udělaly nadpis nebo tučné písmo). Ostatní výchozí opravy mění jen formu zápisu.
pub const RULES: &[LintRule] = &[
    LintRule {
        code: "MD004",
        setting: "linter.list-marker",
        label: "Značka odrážek",
        description: "MD004 ul-style: stejná značka odrážek v celé poznámce.",
        kind: RuleKind::Choice {
            choices: LIST_STYLES,
            default: "consistent",
        },
    },
    LintRule {
        code: "MD005",
        setting: "linter.list-indent",
        label: "Odsazení číslovaných položek",
        description: "MD005 list-indent: položky číslovaného seznamu na stejné úrovni stejně odsazené.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD007",
        setting: "linter.ul-indent",
        label: "Odsazení vnořených odrážek",
        description: "MD007 ul-indent: o kolik mezer se odsazuje každá úroveň odrážek (0 = neměnit).",
        kind: RuleKind::Int {
            min: 0,
            max: 8,
            default: 2,
        },
    },
    LintRule {
        code: "MD009",
        setting: "linter.trailing-spaces",
        label: "Mezery na konci řádků",
        description: "MD009 no-trailing-spaces: odstranit mezery na konci řádků; zalomení řádku (dvě a víc mezer před dalším řádkem odstavce) zůstane jako dvě mezery. Kód zůstane.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD010",
        setting: "linter.hard-tabs",
        label: "Tabulátory",
        description: "MD010 no-hard-tabs: tabulátory nahradit mezerami (v odsazení po čtyřech sloupcích, jinde jednou mezerou). Kód zůstane.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD012",
        setting: "linter.max-blank-lines",
        label: "Nejvíc prázdných řádků",
        description: "MD012 no-multiple-blanks: kolik prázdných řádků smí být za sebou (0 = bez omezení).",
        kind: RuleKind::Int {
            min: 0,
            max: 10,
            default: 1,
        },
    },
    LintRule {
        code: "MD018",
        setting: "linter.heading-missing-space",
        label: "Mezera za # v nadpisu",
        description: "MD018 no-missing-space-atx: doplnit mezeru v „##Nadpis“. Řádek s jedním # (#tag) je tag, ne nadpis, a zůstane. Ve výchozím stavu vypnuto: Obsidian „##Nadpis“ ukazuje jako text, oprava by z něj udělala nadpis.",
        kind: RuleKind::Bool(false),
    },
    LintRule {
        code: "MD019",
        setting: "linter.heading-multiple-space",
        label: "Jedna mezera za # v nadpisu",
        description: "MD019 no-multiple-space-atx: za # v nadpisu jen jedna mezera.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD020",
        setting: "linter.closed-heading-missing-space",
        label: "Mezery v uzavřeném nadpisu",
        description: "MD020 no-missing-space-closed-atx: doplnit mezery v „##Nadpis##“. Ve výchozím stavu vypnuto: Obsidian ho ukazuje jako text, oprava by z něj udělala nadpis.",
        kind: RuleKind::Bool(false),
    },
    LintRule {
        code: "MD021",
        setting: "linter.closed-heading-multiple-space",
        label: "Jedna mezera v uzavřeném nadpisu",
        description: "MD021 no-multiple-space-closed-atx: v „## Nadpis ##“ jen po jedné mezeře.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD022",
        setting: "linter.heading-blank-lines",
        label: "Prázdné řádky u nadpisů",
        description: "MD022 blanks-around-headings: prázdný řádek před nadpisem a za ním (ne hned za frontmatterem).",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD023",
        setting: "linter.heading-start-left",
        label: "Nadpis na začátku řádku",
        description: "MD023 heading-start-left: odstranit mezery před nadpisem.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD027",
        setting: "linter.blockquote-space",
        label: "Jedna mezera za > v citaci",
        description: "MD027 no-multiple-space-blockquote: za > v citaci (i v calloutu) jen jedna mezera.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD029",
        setting: "linter.ordered-prefix",
        label: "Číslování seznamů",
        description: "MD029 ol-prefix: čísla položek číslovaného seznamu. Seznam, který nezačíná 0 ani 1, zůstane (změnilo by se zobrazené číslo).",
        kind: RuleKind::Choice {
            choices: ORDERED_STYLES,
            default: "one_or_ordered",
        },
    },
    LintRule {
        code: "MD030",
        setting: "linter.list-marker-space",
        label: "Mezera za značkou seznamu",
        description: "MD030 list-marker-space: za značkou položky seznamu jedna mezera.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD031",
        setting: "linter.fence-blank-lines",
        label: "Prázdné řádky u bloků kódu",
        description: "MD031 blanks-around-fences: prázdný řádek před ohrazeným blokem kódu a za ním.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD032",
        setting: "linter.list-blank-lines",
        label: "Prázdné řádky u seznamů",
        description: "MD032 blanks-around-lists: prázdný řádek před seznamem a za ním.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD034",
        setting: "linter.bare-urls",
        label: "Holé adresy",
        description: "MD034 no-bare-urls: holou adresu a e-mail uzavřít do <…>.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD037",
        setting: "linter.emphasis-space",
        label: "Mezery ve zvýraznění",
        description: "MD037 no-space-in-emphasis: „** text **“ na „**text**“ (jen kolem slov, ne „2 * 3 * 4“). Ve výchozím stavu vypnuto: Obsidian „** text **“ ukazuje i s hvězdičkami, oprava by z něj udělala tučné písmo.",
        kind: RuleKind::Bool(false),
    },
    LintRule {
        code: "MD038",
        setting: "linter.code-space",
        label: "Mezery v kódu v řádku",
        description: "MD038 no-space-in-code: odstranit mezery navíc na kraji `kódu` (jedna mezera z obou stran zůstane).",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD039",
        setting: "linter.link-space",
        label: "Mezery v textu odkazu",
        description: "MD039 no-space-in-links: „[ text ](adresa)“ na „[text](adresa)“.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD047",
        setting: "linter.final-newline",
        label: "Konec souboru",
        description: "MD047 single-trailing-newline: soubor končí právě jedním koncem řádku.",
        kind: RuleKind::Bool(true),
    },
    LintRule {
        code: "MD049",
        setting: "linter.emphasis-style",
        label: "Značka kurzívy",
        description: "MD049 emphasis-style: stejná značka kurzívy (*text* nebo _text_); uvnitř slova jen *.",
        kind: RuleKind::Choice {
            choices: MARK_STYLES,
            default: "consistent",
        },
    },
    LintRule {
        code: "MD050",
        setting: "linter.strong-style",
        label: "Značka tučného písma",
        description: "MD050 strong-style: stejná značka tučného písma (**text** nebo __text__); uvnitř slova jen **.",
        kind: RuleKind::Choice {
            choices: MARK_STYLES,
            default: "consistent",
        },
    },
    LintRule {
        code: "MD058",
        setting: "linter.table-blank-lines",
        label: "Prázdné řádky u tabulek",
        description: "MD058 blanks-around-tables: prázdný řádek před tabulkou a za ní.",
        kind: RuleKind::Bool(true),
    },
];

impl LintRules {
    /// Pravidla z voleb `[linter]`: `get` vrátí hodnotu klíče (bez předpony `linter.`);
    /// chybějící nebo neplatná hodnota = výchozí hodnota markdownlint.
    pub fn from_settings(get: impl Fn(&str) -> Option<RuleValue>) -> Self {
        let value = |key: &str| -> RuleValue {
            let rule = RULES.iter().find(|r| r.key() == key);
            let default = match rule.map(|r| r.kind) {
                Some(RuleKind::Bool(b)) => RuleValue::Bool(b),
                Some(RuleKind::Int { default, .. }) => RuleValue::Int(default),
                Some(RuleKind::Choice { default, .. }) => RuleValue::Text(default.to_owned()),
                None => RuleValue::Bool(false),
            };
            match (get(key), rule.map(|r| r.kind)) {
                (Some(RuleValue::Bool(b)), Some(RuleKind::Bool(_))) => RuleValue::Bool(b),
                (Some(RuleValue::Int(n)), Some(RuleKind::Int { min, max, .. })) => {
                    RuleValue::Int(n.clamp(min, max))
                }
                (Some(RuleValue::Text(t)), Some(RuleKind::Choice { choices, .. }))
                    if choices.iter().any(|(v, _)| *v == t.trim()) =>
                {
                    RuleValue::Text(t.trim().to_owned())
                }
                _ => default,
            }
        };
        let flag = |key: &str| value(key) == RuleValue::Bool(true);
        let count = |key: &str| match value(key) {
            RuleValue::Int(n) => usize::try_from(n).unwrap_or(0),
            _ => 0,
        };
        let text = |key: &str| match value(key) {
            RuleValue::Text(t) => t,
            _ => String::new(),
        };
        let mark = |key: &str| match text(key).as_str() {
            "consistent" => MarkStyle::Consistent,
            "asterisk" => MarkStyle::Asterisk,
            "underscore" => MarkStyle::Underscore,
            _ => MarkStyle::Off,
        };
        Self {
            list_marker: match text("list-marker").as_str() {
                "consistent" => ListStyle::Consistent,
                "-" => ListStyle::Dash,
                "*" => ListStyle::Asterisk,
                "+" => ListStyle::Plus,
                "sublist" => ListStyle::Sublist,
                _ => ListStyle::Off,
            },
            list_indent: flag("list-indent"),
            ul_indent: count("ul-indent"),
            trailing_spaces: flag("trailing-spaces"),
            hard_tabs: flag("hard-tabs"),
            max_blank_lines: count("max-blank-lines"),
            heading_missing_space: flag("heading-missing-space"),
            heading_multiple_space: flag("heading-multiple-space"),
            closed_heading_missing_space: flag("closed-heading-missing-space"),
            closed_heading_multiple_space: flag("closed-heading-multiple-space"),
            heading_blank_lines: flag("heading-blank-lines"),
            heading_start_left: flag("heading-start-left"),
            blockquote_space: flag("blockquote-space"),
            ordered_prefix: match text("ordered-prefix").as_str() {
                "one_or_ordered" => OrderedStyle::OneOrOrdered,
                "one" => OrderedStyle::One,
                "ordered" => OrderedStyle::Ordered,
                "zero" => OrderedStyle::Zero,
                _ => OrderedStyle::Off,
            },
            list_marker_space: flag("list-marker-space"),
            fence_blank_lines: flag("fence-blank-lines"),
            list_blank_lines: flag("list-blank-lines"),
            bare_urls: flag("bare-urls"),
            emphasis_space: flag("emphasis-space"),
            code_space: flag("code-space"),
            link_space: flag("link-space"),
            final_newline: flag("final-newline"),
            emphasis_style: mark("emphasis-style"),
            strong_style: mark("strong-style"),
            table_blank_lines: flag("table-blank-lines"),
        }
    }

    /// Všechna pravidla vypnutá (pro testy jednotlivých pravidel).
    pub fn none() -> Self {
        Self {
            list_marker: ListStyle::Off,
            list_indent: false,
            ul_indent: 0,
            trailing_spaces: false,
            hard_tabs: false,
            max_blank_lines: 0,
            heading_missing_space: false,
            heading_multiple_space: false,
            closed_heading_missing_space: false,
            closed_heading_multiple_space: false,
            heading_blank_lines: false,
            heading_start_left: false,
            blockquote_space: false,
            ordered_prefix: OrderedStyle::Off,
            list_marker_space: false,
            fence_blank_lines: false,
            list_blank_lines: false,
            bare_urls: false,
            emphasis_space: false,
            code_space: false,
            link_space: false,
            final_newline: false,
            emphasis_style: MarkStyle::Off,
            strong_style: MarkStyle::Off,
            table_blank_lines: false,
        }
    }
}

/// Výsledek linteru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linted {
    pub text: String,
    /// Pro každý řádek vstupu řádek výsledku, na který připadl (smazaný řádek = následující).
    pub line_map: Vec<usize>,
}

impl Linted {
    /// Kam se posune kurzor z řádku `line` vstupu.
    pub fn map_line(&self, line: usize) -> usize {
        self.line_map
            .get(line)
            .copied()
            .unwrap_or_else(|| self.text.lines().count().saturating_sub(1))
    }
}

/// Jedno pravidlo: úpravy nad rozborem a co smí změnit.
type RuleFn = fn(&Analysis, &LintRules) -> Edits;

/// Pravidla v pořadí, v jakém se používají (tabulátory a mezery napřed, prázdné řádky nakonec).
fn steps(rules: &LintRules) -> Vec<(RuleFn, Check)> {
    let mut steps: Vec<(RuleFn, Check)> = Vec::new();
    let mut add = |on: bool, rule: RuleFn, check: Check| {
        if on {
            steps.push((rule, check));
        }
    };
    add(rules.hard_tabs, blocks::md010, Check::Strict);
    add(rules.trailing_spaces, blocks::md009, Check::Strict);
    add(rules.max_blank_lines > 0, blocks::md012, Check::Strict);
    // MD018 a MD020 z textu dělají nadpis, který autor zjevně chtěl.
    add(
        rules.closed_heading_missing_space,
        blocks::md020,
        Check::None,
    );
    add(rules.heading_missing_space, blocks::md018, Check::None);
    add(rules.heading_multiple_space, blocks::md019, Check::Strict);
    add(
        rules.closed_heading_multiple_space,
        blocks::md021,
        Check::Strict,
    );
    add(rules.heading_start_left, blocks::md023, Check::Strict);
    add(rules.blockquote_space, blocks::md027, Check::Strict);
    add(
        rules.list_marker != ListStyle::Off,
        blocks::md004,
        Check::MergeLists,
    );
    add(rules.list_marker_space, blocks::md030, Check::Strict);
    add(
        rules.ordered_prefix != OrderedStyle::Off,
        blocks::md029,
        Check::Strict,
    );
    add(rules.list_indent, blocks::md005, Check::Strict);
    add(rules.ul_indent > 0, blocks::md007, Check::Strict);
    add(rules.emphasis_space, spans::md037, Check::EmphasisMarkers);
    add(rules.code_space, spans::md038, Check::TrimCode);
    add(rules.link_space, spans::md039, Check::Strict);
    add(
        rules.emphasis_style != MarkStyle::Off,
        spans::md049,
        Check::Strict,
    );
    add(
        rules.strong_style != MarkStyle::Off,
        spans::md050,
        Check::Strict,
    );
    add(rules.bare_urls, spans::md034, Check::Autolinks);
    add(rules.heading_blank_lines, blocks::md022, Check::Strict);
    add(rules.fence_blank_lines, blocks::md031, Check::Strict);
    add(rules.list_blank_lines, blocks::md032, Check::Strict);
    add(rules.table_blank_lines, blocks::md058, Check::Strict);
    steps
}

/// Klíče frontmatteru, podle kterých se pozná soubor, jehož formát drží plugin Obsidianu:
/// kresba Excalidraw (`excalidraw-plugin`) a nástěnka Kanban (`kanban-plugin`). Plugin takový
/// soubor čte a zapisuje sám (odsazení tabulátorem, řádky bez prázdných řádků mezi sebou,
/// zakódovaná data kresby), linter ho proto nemění vůbec.
pub const PLUGIN_PROPERTIES: &[&str] = &["excalidraw-plugin", crate::kanban::KANBAN_PROPERTY];

/// Je text souborem pluginu Obsidianu (viz [`PLUGIN_PROPERTIES`]), který linter nemění?
pub fn is_plugin_data(text: &str) -> bool {
    crate::frontmatter_of(text)
        .is_some_and(|fm| PLUGIN_PROPERTIES.iter().any(|key| fm.get(key).is_some()))
}

/// Kolikrát nejvýš projít všechna pravidla (úprava jednoho může otevřít úpravu jiného).
const MAX_PASSES: usize = 5;

/// Upraví text podle pravidel. `modified` = (klíč, hodnota) vlastnosti s časem úpravy, kterou
/// linter nastaví ve frontmatteru (`[linter] modified-property`). Soubor pluginu
/// ([`is_plugin_data`]) vrátí beze změny, bez vlastnosti s časem úpravy.
pub fn lint(text: &str, rules: &LintRules, modified: Option<(&str, &str)>) -> Linted {
    let input_lines = text.lines().count().max(1);
    if is_plugin_data(text) {
        return Linted {
            text: text.to_owned(),
            line_map: (0..input_lines).collect(),
        };
    }
    // Řádek vstupu → řádek současného textu.
    let mut map: Vec<usize> = (0..input_lines).collect();
    let mut current = text.to_owned();
    if let Some((key, value)) = modified {
        let had_frontmatter = current
            .lines()
            .next()
            .is_some_and(|l| l.trim_end() == "---");
        let edit = set_property(&current, key, &PropertyValue::Text(value.to_owned()));
        if !had_frontmatter {
            let shift = edit.text.lines().count();
            map.iter_mut().for_each(|line| *line += shift);
        }
        current.replace_range(edit.range, &edit.text);
    }
    let mut source = Source::new(&current);
    let steps = steps(rules);
    for _ in 0..MAX_PASSES {
        let start = source.clone();
        for (rule, check) in &steps {
            let text = source.text();
            let analysis = Analysis::new(&text);
            let edits = rule(&analysis, rules);
            if let Some((next, step_map)) = edit::apply_checked(&source, edits, *check) {
                for line in map.iter_mut() {
                    *line = step_map
                        .get(*line)
                        .copied()
                        .unwrap_or_else(|| next.lines.len().saturating_sub(1));
                }
                source = next;
            }
        }
        if source == start {
            break;
        }
    }
    if rules.final_newline {
        blocks::md047(&mut source, &mut map);
    }
    let last = source.lines.len().saturating_sub(1);
    map.iter_mut().for_each(|line| *line = (*line).min(last));
    Linted {
        text: source.text(),
        line_map: map,
    }
}
