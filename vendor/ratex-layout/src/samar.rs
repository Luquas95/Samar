//! Samar: rozšíření tabulek (`array`, `multline`…), která rozbor ratex-parser neumí zapsat.
//!
//! Hostitel je vyznačí ve zdroji vzorce znaky z konce soukromé roviny Unicode, které rozbor
//! propustí jako obyčejné symboly. Značky platí jen na začátku buňky (`VLINE` jako celá buňka);
//! jinde zůstanou znakem bez glyfu, takže hostitel ohlásí chybu.

use ratex_parser::parse_node::ParseNode;

use crate::layout_box::LayoutBox;
use crate::resource_limits::output_cost;
use crate::MAX_LAYOUT_OUTPUT_ITEMS;

/// `\vline`: svislá čára přes celou výšku řádku tabulky.
pub const VLINE: char = '\u{10fff0}';
/// Začátek první buňky: následuje skupina pro každé rozhraní sloupců (o jednu víc než sloupců),
/// prázdná, nebo uvozená značkou [`REPLACE_GAP`] či [`KEEP_GAP`].
pub const COLUMNS: char = '\u{10fff1}';
/// `@{…}`: obsah nahradí mezeru mezi sloupci.
pub const REPLACE_GAP: char = '\u{10fff2}';
/// `!{…}`: obsah se vloží mezi sloupce, mezery zůstanou.
pub const KEEP_GAP: char = '\u{10fff3}';
/// Začátek první buňky: mezi řádky je místo jako v `align`.
pub const JOT: char = '\u{10fff4}';
/// Začátek první buňky: první řádek vlevo, poslední vpravo, ostatní uprostřed.
pub const MULTLINE: char = '\u{10fff5}';
/// Začátek řádku: následuje skupina s textem přes celou šířku tabulky (`\intertext`).
pub const INTERTEXT: char = '\u{10fff6}';

/// O kolik em je `multline` širší než jeho první a poslední řádek.
pub(crate) const MULTLINE_INDENT: f64 = 2.0;

/// Obsah buňky bez obalu, který kolem něj dělá rozbor.
pub(crate) fn cell_nodes(cell: &ParseNode) -> &[ParseNode] {
    match cell {
        ParseNode::Styling { body, .. } => match body.as_slice() {
            [ParseNode::OrdGroup { body, .. }] => body,
            body => body,
        },
        ParseNode::OrdGroup { body, .. } => body,
        other => std::slice::from_ref(other),
    }
}

/// Buňka bez prvních `count` uzlů, ve stejném obalu.
fn without_prefix(cell: &ParseNode, count: usize) -> ParseNode {
    let mut cell = cell.clone();
    let nodes = match &mut cell {
        ParseNode::Styling { body, .. } => match body.as_mut_slice() {
            [ParseNode::OrdGroup { body, .. }] => body,
            _ => body,
        },
        ParseNode::OrdGroup { body, .. } => body,
        _ => return cell,
    };
    nodes.drain(..count.min(nodes.len()));
    cell
}

fn is_mark(node: &ParseNode, mark: char) -> bool {
    match node {
        ParseNode::MathOrd { text, .. } | ParseNode::TextOrd { text, .. } => {
            let mut chars = text.chars();
            chars.next() == Some(mark) && chars.next().is_none()
        }
        _ => false,
    }
}

fn starts_with(nodes: &[ParseNode], mark: char) -> bool {
    nodes.first().is_some_and(|node| is_mark(node, mark))
}

/// Je celá buňka `\vline`?
pub(crate) fn is_vline(cell: &ParseNode) -> bool {
    matches!(cell_nodes(cell), [node] if is_mark(node, VLINE))
}

/// Text řádku `\intertext`.
pub(crate) fn intertext(row: &[ParseNode]) -> Option<&ParseNode> {
    match row {
        [cell] => match cell_nodes(cell) {
            [mark, text] if is_mark(mark, INTERTEXT) => Some(text),
            _ => None,
        },
        _ => None,
    }
}

/// Obsah vložený na rozhraní sloupců.
pub(crate) struct Boundary {
    pub(crate) keep_gap: bool,
    pub(crate) body: Vec<ParseNode>,
}

/// Značky na začátku první buňky tabulky.
#[derive(Default)]
pub(crate) struct ArrayMarks {
    pub(crate) jot: bool,
    pub(crate) multline: bool,
    /// Rozhraní sloupců od levého okraje; prázdné, když je tabulka nemá.
    pub(crate) boundaries: Vec<Option<Boundary>>,
    /// První buňka bez značek; `None`, když v ní žádné nejsou.
    pub(crate) first_cell: Option<ParseNode>,
}

impl ArrayMarks {
    /// `columns` je počet sloupců v předpisu tabulky.
    pub(crate) fn read(body: &[Vec<ParseNode>], columns: usize) -> Self {
        let mut marks = Self::default();
        let Some(cell) = body.first().and_then(|row| row.first()) else {
            return marks;
        };
        let nodes = cell_nodes(cell);
        let mut used = 0;
        if starts_with(nodes, JOT) {
            marks.jot = true;
            used += 1;
        }
        if starts_with(&nodes[used..], MULTLINE) {
            marks.multline = true;
            used += 1;
        }
        if starts_with(&nodes[used..], COLUMNS) {
            let groups = nodes[used + 1..].iter().take(columns + 1);
            marks.boundaries = groups.map(boundary).collect();
            used += 1 + marks.boundaries.len();
        }
        if used > 0 {
            marks.first_cell = Some(without_prefix(cell, used));
        }
        marks
    }
}

fn boundary(group: &ParseNode) -> Option<Boundary> {
    let ParseNode::OrdGroup { body, .. } = group else {
        return None;
    };
    let keep_gap = starts_with(body, KEEP_GAP);
    (keep_gap || starts_with(body, REPLACE_GAP)).then(|| Boundary {
        keep_gap,
        body: body[1..].to_vec(),
    })
}

/// Kopie boxu pro každý řádek. Skončí, jakmile kopie překročí limit výstupu: takový vzorec
/// odmítne `validate_layout` a další kopie by jen zabíraly paměť.
pub(crate) fn repeat(box_: &LayoutBox, rows: usize) -> Vec<LayoutBox> {
    let cost = output_cost(box_).unwrap_or(MAX_LAYOUT_OUTPUT_ITEMS + 1);
    let copies = (MAX_LAYOUT_OUTPUT_ITEMS / cost.max(1)).saturating_add(1);
    let mut column = vec![box_.clone(); rows.min(copies)];
    column.resize_with(rows, LayoutBox::new_empty);
    column
}

/// Uzly s barvou rozbalené do okolního výrazu. Barva v TeXu nedělá skupinu: `a\textcolor{red}{=}b`
/// má kolem rovnítka stejné mezery jako `a=b`.
pub(crate) enum Flat<'a> {
    Node(&'a ParseNode),
    /// Od tohoto místa platí barva; `None` vrací předchozí.
    Color(Option<&'a str>),
}

pub(crate) fn flatten_colors(nodes: &[ParseNode]) -> Vec<Flat<'_>> {
    let mut flat = Vec::with_capacity(nodes.len());
    let mut pending: Vec<Flat<'_>> = nodes.iter().rev().map(Flat::Node).collect();
    while let Some(item) = pending.pop() {
        match item {
            // Obsah se zalomením řádku (`\\`) se sází jako vlastní blok.
            Flat::Node(ParseNode::Color { color, body, .. })
                if !body.iter().any(|node| matches!(node, ParseNode::Cr { .. })) =>
            {
                flat.push(Flat::Color(Some(color)));
                pending.push(Flat::Color(None));
                pending.extend(body.iter().rev().map(Flat::Node));
            }
            item => flat.push(item),
        }
    }
    flat
}
