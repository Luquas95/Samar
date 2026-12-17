//! Denní poznámky a šablony.
//!
//! Těla čekají na přesun logiky ze `samar-app` do jádra (výpočet cesty periodické poznámky,
//! seznam a čtení šablon), viz `android/PLAN.md`, balík R, úkoly R1 a R2.

use crate::dto::{CalendarMonthDto, PeriodicNoteDto, RenderedTemplate, TemplateQuestionDto};
use crate::error::{FfiError, FfiResult};
use crate::handle::VaultState;

/// Období z Kotlinu: `day`, `week`, `month`.
pub fn parse_period(text: &str) -> FfiResult<samar_core::Period> {
    match text {
        "day" => Ok(samar_core::Period::Day),
        "week" => Ok(samar_core::Period::Week),
        "month" => Ok(samar_core::Period::Month),
        other => Err(FfiError::invalid(format!(
            "Neznámé období „{other}“ (day, week, month)."
        ))),
    }
}

/// `periodicNote()`: cesta poznámky období, do kterého patří `date`, zda existuje a její šablona.
pub fn periodic_note(
    _state: &VaultState,
    _period: &str,
    _date: &str,
) -> FfiResult<PeriodicNoteDto> {
    Err(FfiError::not_implemented("periodicNote"))
}

/// `periodicMonth()`: které denní, týdenní a měsíční poznámky existují v měsíci `month`
/// (`YYYY-MM`), pro kalendář.
pub fn periodic_month(_state: &VaultState, _month: &str) -> FfiResult<CalendarMonthDto> {
    Err(FfiError::not_implemented("periodicMonth"))
}

/// `listTemplates()`: názvy šablon (cesty ve složce šablon bez `.md`), seřazené.
pub fn list_templates(_state: &VaultState) -> FfiResult<Vec<String>> {
    Err(FfiError::not_implemented("listTemplates"))
}

/// `templateQuestions()`: na co se šablona ptá před vyplněním (`{{prompt:…}}`, `{{select:…}}`).
pub fn template_questions(_state: &VaultState, _name: &str) -> FfiResult<Vec<TemplateQuestionDto>> {
    Err(FfiError::not_implemented("templateQuestions"))
}

/// `renderTemplate()`: vyplní šablonu pro poznámku `note` k času `now` s odpověďmi `answers`
/// (klíč otázky → odpověď).
pub fn render_template(
    _state: &VaultState,
    _name: &str,
    _note: &str,
    _now: &str,
    _answers: std::collections::BTreeMap<String, String>,
) -> FfiResult<RenderedTemplate> {
    Err(FfiError::not_implemented("renderTemplate"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_have_fixed_names() {
        assert_eq!(parse_period("week").ok(), Some(samar_core::Period::Week));
        assert!(parse_period("year").is_err());
    }
}
