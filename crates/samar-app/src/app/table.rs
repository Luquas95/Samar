//! Příkazy tabulek (Advanced Tables): vložení tabulky, řádky a sloupce, zarovnání a vzorce.
//! Úpravy jsou čisté funkce v `samar_md::edit_table`; editor je použije jako jednu úpravu
//! (jedno undo). Tab, Shift+Tab a Enter v tabulce obsluhuje přímo editor.

use samar_md::{Align, TableOp};

use super::Samar;

/// Příkaz tabulky v paletě nebo na zkratce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableAction {
    Insert,
    Op(TableOp),
    Formulas,
}

impl TableAction {
    /// Všechny příkazy v pořadí, v jakém je ukazuje paleta.
    pub(crate) const ALL: [Self; 17] = [
        Self::Insert,
        Self::Op(TableOp::Format),
        Self::Op(TableOp::InsertRowBelow),
        Self::Op(TableOp::InsertRowAbove),
        Self::Op(TableOp::DeleteRow),
        Self::Op(TableOp::MoveRowUp),
        Self::Op(TableOp::MoveRowDown),
        Self::Op(TableOp::InsertColumnRight),
        Self::Op(TableOp::InsertColumnLeft),
        Self::Op(TableOp::DeleteColumn),
        Self::Op(TableOp::MoveColumnLeft),
        Self::Op(TableOp::MoveColumnRight),
        Self::Op(TableOp::Align(Align::Left)),
        Self::Op(TableOp::Align(Align::Center)),
        Self::Op(TableOp::Align(Align::Right)),
        Self::Op(TableOp::Align(Align::None)),
        Self::Formulas,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Insert => "Tabulka: vložit novou",
            Self::Formulas => "Tabulka: přepočítat vzorce",
            Self::Op(op) => match op {
                TableOp::Format => "Tabulka: zarovnat",
                TableOp::NextCell => "Tabulka: další buňka",
                TableOp::PreviousCell => "Tabulka: předchozí buňka",
                TableOp::NextRow => "Tabulka: další řádek",
                TableOp::InsertRowAbove => "Tabulka: přidat řádek nad",
                TableOp::InsertRowBelow => "Tabulka: přidat řádek pod",
                TableOp::DeleteRow => "Tabulka: smazat řádek",
                TableOp::InsertColumnLeft => "Tabulka: přidat sloupec vlevo",
                TableOp::InsertColumnRight => "Tabulka: přidat sloupec vpravo",
                TableOp::DeleteColumn => "Tabulka: smazat sloupec",
                TableOp::MoveRowUp => "Tabulka: posunout řádek nahoru",
                TableOp::MoveRowDown => "Tabulka: posunout řádek dolů",
                TableOp::MoveColumnLeft => "Tabulka: posunout sloupec vlevo",
                TableOp::MoveColumnRight => "Tabulka: posunout sloupec vpravo",
                TableOp::Align(Align::Left) => "Tabulka: zarovnat sloupec vlevo",
                TableOp::Align(Align::Center) => "Tabulka: zarovnat sloupec na střed",
                TableOp::Align(Align::Right) => "Tabulka: zarovnat sloupec vpravo",
                TableOp::Align(Align::None) => "Tabulka: zrušit zarovnání sloupce",
            },
        }
    }

    /// Akce v `[keys]` (bez výchozí zkratky, kromě vložení tabulky).
    pub(crate) fn shortcut_action(self) -> Option<&'static str> {
        Some(match self {
            Self::Insert => "table-insert",
            Self::Formulas => "table-formulas",
            Self::Op(op) => match op {
                TableOp::Format => "table-format",
                TableOp::InsertRowAbove => "table-row-above",
                TableOp::InsertRowBelow => "table-row-below",
                TableOp::DeleteRow => "table-row-delete",
                TableOp::InsertColumnLeft => "table-column-left",
                TableOp::InsertColumnRight => "table-column-right",
                TableOp::DeleteColumn => "table-column-delete",
                TableOp::MoveRowUp => "table-row-up",
                TableOp::MoveRowDown => "table-row-down",
                TableOp::MoveColumnLeft => "table-column-move-left",
                TableOp::MoveColumnRight => "table-column-move-right",
                TableOp::Align(Align::Left) => "table-align-left",
                TableOp::Align(Align::Center) => "table-align-center",
                TableOp::Align(Align::Right) => "table-align-right",
                TableOp::Align(Align::None) => "table-align-none",
                TableOp::NextCell | TableOp::PreviousCell | TableOp::NextRow => return None,
            },
        })
    }

    /// Akce z `[keys]` podle jména.
    pub(crate) fn from_shortcut_action(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.shortcut_action() == Some(name))
    }
}

impl Samar {
    /// Provede příkaz tabulky v aktivním editoru. S vypnutým modulem Tabulky nic (ani tlačítko
    /// lišty „Vložit tabulku“).
    pub(super) fn table_action(&mut self, action: TableAction) {
        if !self.editor.is_editable() || !self.module_on(super::modules::TABLES) {
            return;
        }
        let revision = self.editor.editor().revision();
        match action {
            TableAction::Insert => self.editor.insert_table(),
            TableAction::Op(op) => {
                if !self.editor.table_op(op) {
                    self.notice = Some(if self.editor.in_table() {
                        "Tuto úpravu tabulky nejde provést.".to_owned()
                    } else {
                        "Kurzor není v tabulce.".to_owned()
                    });
                }
            }
            TableAction::Formulas => {
                if let Err(error) = self.editor.table_formulas() {
                    self.notice = Some(error.to_string());
                }
            }
        }
        if self.editor.editor().revision() != revision {
            self.touch_autosave();
        }
    }
}
