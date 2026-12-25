//! Blok skriptu ` ```samar-js ` v Live Preview a ve čtení (ADR 0029).
//!
//! Jako bloky `toc` a `tasks`: úvodní ohrada si rezervuje výšku výstupu, kód a závěrečná ohrada
//! se sbalí a výstup kreslí widget. Skript ale neběží tady: editor jen sbírá zdroje bloků
//! ([`Styler::script_sources`]) a aplikace mu vrátí vykreslené výsledky (`Env::scripts`).
//! Dokud výsledek nepřijde, ukazuje blok „Počítám…“.

use std::collections::BTreeMap;

use iced::advanced::graphics::text::cosmic_text::Buffer;
use samar_md::LineBlock;
use samar_script::{Inline, Node};

use samar_md::{MATH_LANGUAGE, MERMAID_LANGUAGE};
use samar_render::math::{MathStyle, measure};
use samar_render::mermaid;

use super::{Env, Styler};
use crate::editor_view::state::LINE_HEIGHT_FACTOR;

/// Jazyk bloku skriptu.
pub(crate) const SCRIPT_LANGUAGE: &str = "samar-js";

/// Je jazyk bloku skript nebo deklarativní blok, jehož výsledek počítá aplikace?
fn is_script_language(language: &str) -> bool {
    language == SCRIPT_LANGUAGE
        || language == MATH_LANGUAGE
        || language == MERMAID_LANGUAGE
        || samar_script::DECLARATIVE.contains(&language)
        || language == samar_script::MAP_LANGUAGE
        || language == "jira"
        || is_static_language(language)
}

/// Blok, který se rozebere rovnou na uzly (bez skriptu): `columns`, `timeline`, `statblock`.
fn is_static_language(language: &str) -> bool {
    samar_script::STATIC_BLOCKS.contains(&language)
}

/// Zvětšení inline vzorce proti okolnímu textu. Písma KaTeXu mají nižší střední výšku písmen než
/// bezpatkové písmo rozhraní, při stejné velikosti by vzorec v řádku působil menší než text.
/// Stejně to vyrovnává sám KaTeX (výchozí `font-size: 1.21em`).
const INLINE_MATH_SCALE: f32 = 1.2;

/// Velikost písma vzorce při dané výšce řádku.
pub(crate) fn math_size(text_height: f32) -> f32 {
    text_height / LINE_HEIGHT_FACTOR
}

/// Jak se vysází vzorec bloku: barva se řeší až při kreslení, rozměry na ní nezávisí.
pub(crate) fn math_style(display: bool, text_height: f32, color: [u8; 3]) -> MathStyle {
    MathStyle {
        display,
        size: math_size(text_height) * if display { 1.25 } else { INLINE_MATH_SCALE },
        color,
    }
}

/// Mezera nad a pod vzorcem bloku.
pub(crate) const MATH_PAD: f32 = 6.0;

/// Mezera nad a pod diagramem mermaid.
pub(crate) const DIAGRAM_PAD: f32 = 6.0;

/// Velikost písma diagramu při dané výšce řádku (stejná jako v textu).
pub(crate) fn diagram_font(text_height: f32) -> f32 {
    text_height / LINE_HEIGHT_FACTOR
}

/// Téma pro měření diagramu: rozměry na barvách nezávisí.
pub(crate) fn diagram_theme(font: f32) -> mermaid::Theme {
    mermaid::Theme {
        font_size: font,
        ..mermaid::Theme::amoled()
    }
}

/// Velikost diagramu na obrazovce: přirozená, nejvýš `max_width` široká (0 = bez omezení).
pub(crate) fn diagram_size(source: &str, font: f32, max_width: f32) -> Option<(f32, f32)> {
    let (w, h) = mermaid::measure(source, &diagram_theme(font))?;
    let fit = if max_width > 0.0 && w > max_width {
        max_width / w
    } else {
        1.0
    };
    Some((w * fit, h * fit))
}

/// Klíč výsledku bloku: jazyk a zdroj (oddělené koncem řádku).
pub(crate) fn script_key(language: &str, source: &str) -> String {
    format!("{language}\n{source}")
}

/// Mezera mezi uzly výstupu.
pub(crate) const NODE_GAP: f32 = 4.0;
/// Velikost a mezera buňky heatmapy.
pub(crate) const HEAT_CELL: f32 = 11.0;
pub(crate) const HEAT_GAP: f32 = 2.0;
/// Výška plochy grafu.
pub(crate) const CHART_HEIGHT: f32 = 180.0;
/// Vnitřní okraj karty, pole a tlačítka.
pub(crate) const BOX_PAD: f32 = 6.0;

/// Vykreslený výstup bloku skriptu: uzly, případná chyba a poznámka (výpočet běží, nic).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScriptView {
    pub nodes: Vec<Node>,
    pub error: Option<String>,
    pub note: Option<String>,
}

impl ScriptView {
    /// Výstup, na který se čeká.
    pub fn pending() -> Self {
        Self {
            nodes: Vec::new(),
            error: None,
            note: Some("Počítám…".to_owned()),
        }
    }

    /// Výška výstupu v pixelech (aspoň jeden řádek) při šířce `width`.
    pub fn height(&self, text_height: f32, width: f32) -> f32 {
        let nodes: f32 = self
            .nodes
            .iter()
            .map(|node| node_height(node, text_height, width) + NODE_GAP)
            .sum();
        // Chyba může mít víc řádků (český popis a text interpretu, UX-59).
        let error_lines = self
            .error
            .as_deref()
            .map_or(0, |error| error.lines().count().max(1));
        let extra = (error_lines + usize::from(self.note.is_some())) as f32 * text_height;
        (nodes + extra).max(text_height)
    }
}

/// Šířka výstupu bloku skriptu v editoru široké `view_width` (stejně jako při kreslení).
pub(crate) fn script_width(view_width: f32) -> f32 {
    (view_width - 2.0 * crate::editor_view::state::CODE_INSET).max(0.0)
}

/// Výška karty s `body` řádky.
pub(crate) fn card_height(body: usize, text_height: f32) -> f32 {
    (1 + body) as f32 * text_height + 2.0 * BOX_PAD
}

/// Výška nadpisu podle úrovně.
pub(crate) fn header_height(level: u8, text_height: f32) -> f32 {
    if level <= 2 {
        text_height * 1.5
    } else {
        text_height * 1.25
    }
}

/// Odhad šířky znaku vůči výšce řádku. Zalamuje se podle odhadu, ne podle změřené šířky, aby
/// výška bloku (počítá se při sazbě, bez měření písma) a kresba zalomily stejně.
const CHAR_WIDTH: f32 = 0.55 / LINE_HEIGHT_FACTOR;

/// Rozdělí kousky textu na řádky široké nejvýš `width` (po slovech; slovo delší než řádek
/// zůstane celé a ořízne se). Odkaz se láme po slovech jako text a zůstane klikací.
pub(crate) fn wrap_inlines(parts: &[Inline], width: f32, text_height: f32) -> Vec<Vec<Inline>> {
    let per_line = ((width / (text_height * CHAR_WIDTH)).floor() as usize).max(1);
    let mut lines: Vec<Vec<Inline>> = vec![Vec::new()];
    let mut used = 0usize;
    for part in parts {
        let label = part.label();
        // Slova i s mezerou za nimi, aby se mezery kolem odkazů zachovaly.
        for word in label.split_inclusive(' ') {
            let length = word.trim_end().chars().count();
            if used > 0 && used + length > per_line {
                lines.push(Vec::new());
                used = 0;
            }
            let word = if used == 0 { word.trim_start() } else { word };
            if word.is_empty() {
                continue;
            }
            used += word.chars().count();
            // `lines` má vždy aspoň jeden řádek (začíná jedním a jen přibývají).
            let Some(line) = lines.last_mut() else {
                continue;
            };
            match (part, line.last_mut()) {
                (Inline::Text(_), Some(Inline::Text(text))) => text.push_str(word),
                (
                    Inline::Link { target, .. },
                    Some(Inline::Link {
                        target: last,
                        label,
                    }),
                ) if last == target => label.push_str(word),
                (Inline::Text(_), _) => line.push(Inline::Text(word.to_owned())),
                (Inline::Link { target, .. }, _) => line.push(Inline::Link {
                    target: target.clone(),
                    label: word.to_owned(),
                }),
            }
        }
    }
    lines
}

/// Výška uzlu při šířce `width` (text se zalamuje).
pub(crate) fn node_height(node: &Node, text_height: f32, width: f32) -> f32 {
    let th = text_height;
    match node {
        Node::Text { parts } => wrap_inlines(parts, width, th).len().max(1) as f32 * th,
        Node::Progress { .. } => th,
        Node::Header { level, .. } => header_height(*level, th),
        Node::List { items, .. } => items.len().max(1) as f32 * th,
        Node::Table { rows, .. } => (rows.len() + 1) as f32 * th + 2.0,
        Node::Card(card) => card_height(card.body.len(), th),
        Node::Grid { columns, cards } => {
            let columns = (*columns).max(1);
            let rows = cards.len().div_ceil(columns);
            let tallest = cards.iter().map(|c| c.body.len()).max().unwrap_or(0);
            rows as f32 * card_height(tallest, th) + rows.saturating_sub(1) as f32 * NODE_GAP
        }
        Node::Heatmap { label, .. } => {
            let label = if label.is_empty() { 0.0 } else { th };
            label + 7.0 * (HEAT_CELL + HEAT_GAP)
        }
        Node::Chart { title, .. } => {
            let title = if title.is_empty() { 0.0 } else { th };
            title + CHART_HEIGHT + th
        }
        Node::Math { latex, display } => measure(latex, math_style(*display, th, [255; 3]))
            .map_or(th, |(_, height)| height + 2.0 * MATH_PAD),
        Node::Mermaid { source, max_width } => diagram_size(source, diagram_font(th), *max_width)
            .map_or(th, |(_, height)| height + 2.0 * DIAGRAM_PAD),
        Node::Columns { columns } => {
            let width = column_width(width, columns.len(), th);
            columns
                .iter()
                .map(|nodes| column_height(nodes, th, width))
                .fold(0.0, f32::max)
        }
        Node::Timeline { events } => events.len() as f32 * timeline_row(th),
        Node::Map { height, .. } => height.clamp(120.0, 900.0),
        Node::Input { .. } | Node::Button { .. } => th + 2.0 * BOX_PAD,
    }
}

/// Mezera mezi sloupci bloku `columns`.
pub(crate) fn column_gap(text_height: f32) -> f32 {
    text_height * 1.5
}

/// Šířka jednoho z `count` sloupců v bloku široké `width`.
pub(crate) fn column_width(width: f32, count: usize, text_height: f32) -> f32 {
    let count = count.max(1);
    ((width - column_gap(text_height) * (count - 1) as f32) / count as f32).max(0.0)
}

/// Výška jednoho sloupce bloku `columns` široké `width`.
pub(crate) fn column_height(nodes: &[Node], text_height: f32, width: f32) -> f32 {
    nodes
        .iter()
        .map(|node| node_height(node, text_height, width) + NODE_GAP)
        .sum()
}

/// Výška řádku osy událostí.
pub(crate) fn timeline_row(text_height: f32) -> f32 {
    text_height * 1.5
}

/// Výsledky skriptů podle zdroje bloku.
pub(crate) type ScriptResults = BTreeMap<String, ScriptView>;

impl Styler {
    /// Jazyk bloku skriptu s úvodní ohradou na řádku `line`, je-li jeho modul zapnutý.
    fn script_language<'a>(&'a self, line: usize, env: &Env) -> Option<&'a str> {
        let marks = self.marks.get(line)?;
        let language = marks.code_language.as_deref()?;
        let known = is_script_language(language) && env.blocks.contains(language)
            || env.extensions.contains(language);
        (marks.block == Some(LineBlock::FenceOpen) && known).then_some(language)
    }

    /// Výstup bloku skriptu s úvodní ohradou na řádku `line`.
    pub(crate) fn script_block(&self, line: usize) -> Option<&ScriptView> {
        self.script_blocks.get(&line).map(|(_, view)| view)
    }

    /// Řádek `line` patří do vykresleného bloku skriptu, jehož úvodní ohrada je výš: vrátí
    /// úvodní ohradu a o kolik je její horní okraj výš než horní okraj řádku `line` (výstup bloku
    /// se kreslí, i když jeho začátek odjel nad okno).
    pub(crate) fn script_block_above(
        &self,
        line: usize,
        text_height: f32,
        width: f32,
    ) -> Option<(usize, f32)> {
        let open = *self.extent(line)?.start();
        if open == line || !self.script_blocks.contains_key(&open) {
            return None;
        }
        let view = self.script_block(open)?;
        let open_height = view.height(text_height, script_width(width)) + super::CODE_PAD;
        Some((
            open,
            open_height + (line - open - 1) as f32 * super::COLLAPSED,
        ))
    }

    /// Patří řádek do bloku skriptu (kód a závěrečná ohrada)?
    pub(super) fn in_script_block(&self, line: usize) -> bool {
        self.extent(line)
            .is_some_and(|extent| self.script_blocks.contains_key(extent.start()))
    }

    /// Zdroje vykreslovaných bloků skriptů s řádkem úvodní ohrady.
    pub(crate) fn script_sources(&self) -> impl Iterator<Item = (usize, &str)> {
        self.script_blocks
            .iter()
            .filter(|(_, (source, _))| {
                let language = source.split('\n').next().unwrap_or_default();
                language != MATH_LANGUAGE
                    && language != MERMAID_LANGUAGE
                    && !is_static_language(language)
            })
            .map(|(line, (source, _))| (*line, source.as_str()))
    }

    /// Najde bloky skriptů, převezme jejich výsledky z `env.scripts` a přestyluje změněné.
    /// Ve zdrojovém režimu a s vypnutým modulem se bloky nevykreslují.
    pub(crate) fn refresh_script_blocks(&mut self, buffer: &mut Buffer, env: &Env) -> bool {
        let opens: Vec<(usize, String)> = if self.is_rendering() {
            (0..self.marks.len())
                .filter_map(|line| Some((line, self.script_language(line, env)?.to_owned())))
                .collect()
        } else {
            Vec::new()
        };
        if opens.is_empty() && self.script_blocks.is_empty() {
            return false;
        }
        let mut fresh = BTreeMap::new();
        for (open, language) in opens {
            let end = self.extent(open).map_or(open, |extent| *extent.end());
            let source: Vec<String> = (open + 1..=end)
                .filter(|line| self.marks[*line].block == Some(LineBlock::Code))
                .filter_map(|line| buffer.lines.get(line).map(|l| l.text().to_owned()))
                .collect();
            let source = script_key(&language, &source.join("\n"));
            let view = if language == MERMAID_LANGUAGE {
                // Diagram se vykresluje nativně hned; nepodporovaný typ nebo chybný zápis zůstane kódem.
                let diagram = source
                    .strip_prefix("mermaid\n")
                    .unwrap_or_default()
                    .to_owned();
                let max_width = if env.view.width > 1.0 {
                    (env.view.width - 2.0 * super::EMBED_INSET).max(160.0)
                } else {
                    0.0
                };
                if diagram_size(&diagram, env.size, max_width).is_none() {
                    continue;
                }
                ScriptView {
                    nodes: vec![Node::Mermaid {
                        source: diagram,
                        max_width,
                    }],
                    error: None,
                    note: None,
                }
            } else if is_static_language(&language) {
                // Bez skriptu: zdroj se rozebere hned; chyba se ukáže pod blokem.
                let body = source
                    .strip_prefix(language.as_str())
                    .and_then(|rest| rest.strip_prefix('\n'))
                    .unwrap_or_default();
                match samar_script::static_nodes(&language, body) {
                    Ok(nodes) => ScriptView {
                        nodes,
                        error: None,
                        note: None,
                    },
                    Err(message) => ScriptView {
                        nodes: Vec::new(),
                        error: Some(message),
                        note: None,
                    },
                }
            } else if language == MATH_LANGUAGE {
                // Vzorec se nepočítá skriptem: sází se hned při kreslení.
                let latex = source.strip_prefix("math\n").unwrap_or_default().to_owned();
                ScriptView {
                    nodes: vec![Node::Math {
                        latex,
                        display: true,
                    }],
                    error: None,
                    note: None,
                }
            } else {
                env.scripts
                    .get(&source)
                    .cloned()
                    .unwrap_or_else(ScriptView::pending)
            };
            fresh.insert(open, (source, view));
        }
        if fresh == self.script_blocks {
            return false;
        }
        let mut lines: Vec<usize> = self
            .script_blocks
            .keys()
            .chain(fresh.keys())
            .flat_map(|open| {
                let end = self.extent(*open).map_or(*open, |extent| *extent.end());
                *open..=end
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        self.script_blocks = fresh;
        for line in lines {
            if line < buffer.lines.len() && line < self.marks.len() {
                self.apply(buffer, env, line);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(parts: &[Vec<Inline>]) -> Vec<String> {
        parts
            .iter()
            .map(|line| line.iter().map(Inline::label).collect())
            .collect()
    }

    #[test]
    fn column_text_wraps_by_words_and_keeps_text_after_a_link() {
        // „Text s odkazem na [[Základy]] a dalším textem.“ v úzkém sloupci (#133).
        let parts = vec![
            Inline::Text("Text s odkazem na ".into()),
            Inline::Link {
                target: "Základy".into(),
                label: "Základy".into(),
            },
            Inline::Text(" a dalším textem.".into()),
        ];
        let th = 20.0;
        let per_char = th * CHAR_WIDTH;
        let lines = wrap_inlines(&parts, per_char * 20.0, th);
        assert_eq!(
            text(&lines),
            ["Text s odkazem na ", "Základy a dalším ", "textem."]
        );
        assert!(matches!(&lines[1][0], Inline::Link { label, .. } if label == "Základy"));
        // Široký sloupec: jeden řádek, nic se neztratí.
        let wide = wrap_inlines(&parts, per_char * 100.0, th);
        assert_eq!(wide.len(), 1);
        assert_eq!(text(&wide)[0], "Text s odkazem na Základy a dalším textem.");
        let node = Node::Text { parts };
        assert_eq!(node_height(&node, th, per_char * 20.0), 3.0 * th);
    }
}
