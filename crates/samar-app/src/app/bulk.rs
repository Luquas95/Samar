//! Hromadné operace (přesun s přepisem odkazů, přejmenování tagu, úprava vlastností, sloučení):
//! nejdřív plán a náhled s potvrzením, pak atomický zápis s historií verzí a možností vrátit
//! poslední operaci (ADR 0048).

use samar_index::BulkPlan;

use super::bars::plural;
use super::{Prompt, Samar};

/// Kolik cest náhled vypíše jmenovitě.
const LISTED: usize = 8;

/// Co se po potvrzení náhledu provede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BulkAction {
    /// Přejmenování nebo přesun (`plan.rename`); `reveal` ukáže cíl ve stromu.
    Relocate {
        reveal: bool,
    },
    RenameTag {
        old: String,
        new: String,
    },
    /// Hromadná úprava vlastností; `errors` jsou poznámky, které nešly přečíst.
    Properties {
        errors: Vec<String>,
    },
    /// Sloučení `source` do `target`; plán zapíše cíl a přesměruje odkazy, zdroj se pak smaže.
    Merge {
        source: String,
        target: String,
    },
    /// Rozdělení poznámky `source` na nové poznámky (`plan.created`) s odkazy v původní.
    Split {
        source: String,
    },
    /// Nahrazení `query` ve všech poznámkách vaultu; `occurrences` je počet výskytů z náhledu.
    Replace {
        query: String,
        occurrences: usize,
    },
}

/// Řádky náhledu: kolik a které poznámky se přepíšou, a na co si dát pozor.
pub(crate) fn preview_lines(plan: &BulkPlan) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some((from, to)) = &plan.rename {
        lines.push(format!("„{from}“ → „{to}“"));
    }
    if !plan.created.is_empty() {
        lines.push(format!(
            "Vznikne {}:",
            plural(
                plan.created.len(),
                "nová poznámka",
                "nové poznámky",
                "nových poznámek"
            )
        ));
        let mut listed = plan
            .created
            .iter()
            .take(LISTED)
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if plan.created.len() > LISTED {
            listed.push_str(&format!(" a {} dalších", plan.created.len() - LISTED));
        }
        lines.push(listed);
    }
    let count = plan.changes.len();
    if count > 0 {
        lines.push(format!(
            "Přepíše se {}:",
            plural(count, "poznámka", "poznámky", "poznámek")
        ));
        let mut paths = plan.paths();
        paths.sort();
        let mut listed = paths
            .into_iter()
            .take(LISTED)
            .collect::<Vec<_>>()
            .join(", ");
        if count > LISTED {
            listed.push_str(&format!(" a {} dalších", count - LISTED));
        }
        lines.push(listed);
    }
    if !plan.ambiguous.is_empty() {
        lines.push(format!(
            "Pozor, po změně by mířily na jinou poznámku stejného jména (odkazy: {}). \
             Přepíšou se na plnou cestu původního cíle:",
            plan.ambiguous.len()
        ));
        lines.push(
            plan.ambiguous
                .iter()
                .take(LISTED)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    lines.push("Vrátit jde příkazem „Vrátit poslední hromadnou operaci“.".into());
    lines
}

impl Samar {
    /// Přejmenuje nebo přesune `from` na `to`. Když přesun přepisuje odkazy v poznámkách,
    /// nejdřív ukáže náhled s potvrzením.
    /// `Err` = přesun nejde připravit (cíl existuje, neplatná cesta); nic se nezměnilo.
    pub(super) fn relocate_or_confirm(
        &mut self,
        from: &str,
        to: &str,
        reveal: bool,
    ) -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        let Some(workspace) = &mut self.workspace else {
            return Ok(());
        };
        if workspace.vault().resolve(to).is_ok_and(|p| p.exists()) && !from.eq_ignore_ascii_case(to)
        {
            return Err(format!("„{to}“ už existuje."));
        }
        let plan = workspace.plan_relocate(from, to, &self.editor)?;
        if plan.changes.is_empty() {
            self.run_bulk(BulkAction::Relocate { reveal }, plan);
        } else {
            let title = if parent_of(from) == parent_of(to) {
                "Přejmenovat s přepisem odkazů?"
            } else {
                "Přesunout s přepisem odkazů?"
            };
            self.confirm_bulk(title, BulkAction::Relocate { reveal }, plan);
        }
        Ok(())
    }

    /// Otevře náhled hromadné operace. Prázdný plán jen oznámí, že není co měnit.
    pub(super) fn confirm_bulk(&mut self, title: &str, action: BulkAction, plan: BulkPlan) {
        self.confirm_bulk_with(title, Vec::new(), action, plan);
    }

    /// [`Samar::confirm_bulk`] s úvodními řádky náhledu (např. počet výskytů).
    pub(super) fn confirm_bulk_with(
        &mut self,
        title: &str,
        intro: Vec<String>,
        action: BulkAction,
        plan: BulkPlan,
    ) {
        if plan.changes.is_empty() && plan.rename.is_none() && plan.created.is_empty() {
            self.inform("Žádná poznámka se nemění.");
            return;
        }
        self.notice = None;
        let mut lines = intro;
        lines.extend(preview_lines(&plan));
        let _ = self.open_bulk_prompt(Prompt::ConfirmBulk {
            title: title.to_owned(),
            lines,
            action,
            plan,
        });
    }

    fn open_bulk_prompt(&mut self, prompt: Prompt) -> iced::Task<super::Message> {
        self.prompt = Some(prompt);
        self.editor.set_suspended(true);
        iced::Task::none()
    }

    /// Provede potvrzenou hromadnou operaci.
    pub(super) fn run_bulk(&mut self, action: BulkAction, plan: BulkPlan) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let count = plan.changes.len();
        let result = match &action {
            BulkAction::Relocate { reveal } => {
                let to = plan.rename.as_ref().map(|(_, to)| to.clone());
                let done = match &plan.rename {
                    Some((from, to)) if parent_of(from) == parent_of(to) => "Přejmenováno",
                    _ => "Přesunuto",
                };
                workspace.apply_relocate(plan, &mut self.editor).map(|()| {
                    if let (true, Some(to)) = (reveal, &to) {
                        workspace.reveal(to);
                    }
                    // Zpětná vazba i bez přepsaných odkazů: kam se položka přesunula.
                    Some(if count > 0 {
                        format!(
                            "{done}, odkazy přepsány v {}.",
                            plural(count, "poznámce", "poznámkách", "poznámkách")
                        )
                    } else {
                        format!("{done}: {}", to.as_deref().unwrap_or_default())
                    })
                })
            }
            BulkAction::RenameTag { old, new } => {
                let label = format!("přejmenování tagu #{old}");
                workspace
                    .apply_bulk(&label, plan, Vec::new(), &mut self.editor)
                    .map(|count| {
                        Some(format!(
                            "Tag #{old} → #{new} v {}.",
                            plural(count, "poznámce", "poznámkách", "poznámkách")
                        ))
                    })
            }
            BulkAction::Properties { errors } => workspace
                .apply_bulk("úprava vlastností", plan, Vec::new(), &mut self.editor)
                .map(|count| {
                    let mut notice = format!(
                        "Vlastnosti: upraveno {}.",
                        plural(count, "poznámka", "poznámky", "poznámek")
                    );
                    if !errors.is_empty() {
                        notice.push(' ');
                        notice.push_str(&errors.join(" "));
                    }
                    Some(notice)
                }),
            BulkAction::Merge { source, target } => {
                let removed = workspace
                    .vault()
                    .resolve(source)
                    .ok()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .map(|text| vec![(source.clone(), text)])
                    .unwrap_or_default();
                let label = format!("sloučení „{source}“ do „{target}“");
                workspace
                    .apply_bulk(&label, plan, removed, &mut self.editor)
                    .and_then(|_| workspace.trash_entry(source, &mut self.editor))
                    .map(|()| Some(format!("Poznámka „{source}“ sloučena do „{target}“.")))
            }
            BulkAction::Split { source } => {
                let parts = plan.created.len();
                let label = format!("rozdělení „{source}“");
                workspace
                    .apply_bulk(&label, plan, Vec::new(), &mut self.editor)
                    .map(|_| {
                        Some(format!(
                            "Poznámka rozdělena: {}.",
                            plural(parts, "nová poznámka", "nové poznámky", "nových poznámek")
                        ))
                    })
            }
            BulkAction::Replace { query, occurrences } => {
                let label = format!("nahrazení „{query}“ ve vaultu");
                workspace
                    .apply_bulk(&label, plan, Vec::new(), &mut self.editor)
                    .map(|count| {
                        Some(format!(
                            "Nahrazeno: {} v {}.",
                            plural(*occurrences, "výskyt", "výskyty", "výskytů"),
                            plural(count, "poznámce", "poznámkách", "poznámkách")
                        ))
                    })
            }
        };
        self.settle_autosave();
        match result {
            Ok(notice) => {
                self.notice = None;
                if let Some(notice) = notice {
                    self.inform(notice);
                }
                match action {
                    BulkAction::RenameTag { new, .. } => {
                        self.meta.renaming = None;
                        self.meta.selected = Some(new.trim().trim_start_matches('#').to_owned());
                        self.refresh_tags();
                    }
                    BulkAction::Merge { target, .. } => self.open_note(&target),
                    _ => {}
                }
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// „Vrátit poslední hromadnou operaci“.
    pub(super) fn undo_bulk(&mut self) {
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        let result = workspace.undo_bulk(&mut self.editor);
        self.settle_autosave();
        match result {
            Ok(notice) => self.inform(notice),
            Err(error) => self.notice = Some(error),
        }
        self.refresh_tags();
    }
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}
