//! Blok dotazu na úkoly ` ```tasks ` v Live Preview a ve čtení.
//!
//! Stejně jako blok `toc`: úvodní ohrada si rezervuje výšku výsledku, řádky dotazu a závěrečná
//! ohrada se sbalí a výsledek kreslí widget (`Decor::TaskEntry`, popisky skupin). Dotaz běží
//! nad úkoly vaultu z indexu (`samar_query::tasks`) a přepočítá se po změně textu bloku, dat
//! úkolů nebo poznámky.

use iced::advanced::graphics::text::cosmic_text::Buffer;
use samar_md::{LineBlock, StatusKind};
use samar_query::tasks::{Context, TaskQuery, stem_of, task_line};

use super::super::state::Tone;
use super::{Env, Styler};

/// Řádek vykresleného výsledku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum QueryRow {
    /// Název skupiny; `level` je úroveň seskupení (0 = nejvyšší).
    Group { text: String, level: usize },
    /// Úkol z poznámky `path` na řádku `line`.
    Task {
        text: String,
        /// Text úkolu z indexu (kontrola před přepnutím).
        source: String,
        path: String,
        line: usize,
        status: char,
        kind: StatusKind,
        blocked: bool,
        /// Odkud úkol je (poznámka › nadpis); `None` s `hide backlink`.
        backlink: Option<String>,
        depth: usize,
    },
    /// Chyba dotazu, počet úkolů nebo vysvětlení.
    Note { text: String, tone: Tone },
}

/// Vykreslený výsledek bloku `tasks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskBlock {
    pub rows: Vec<QueryRow>,
}

impl TaskBlock {
    /// Počet řádků textu, které výsledek zabírá (aspoň jeden).
    pub fn rows(&self) -> usize {
        self.rows.len().max(1)
    }
}

/// Spustí dotaz z textu bloku a sestaví řádky výsledku.
fn evaluate(source: &str, env: &Env) -> TaskBlock {
    let settings = &env.tasks;
    let context = Context {
        today: settings.today,
        file: env.note.as_deref(),
        statuses: &settings.statuses,
    };
    let query = TaskQuery::parse(source, &context);
    let mut rows = Vec::new();
    if query.explain {
        rows.push(QueryRow::Note {
            text: "Dotaz:".to_owned(),
            tone: Tone::Muted,
        });
        for line in &query.lines {
            rows.push(QueryRow::Note {
                text: format!("  {line}"),
                tone: Tone::Muted,
            });
        }
    }
    for error in &query.errors {
        rows.push(QueryRow::Note {
            text: format!("Chyba dotazu: {error}"),
            tone: Tone::Error,
        });
    }
    let tasks = &settings.all;
    let result = query.run(tasks, &context);
    let mut previous: Vec<String> = Vec::new();
    for group in &result.groups {
        let common = previous
            .iter()
            .zip(group.names.iter())
            .take_while(|(a, b)| a == b)
            .count();
        for (level, name) in group.names.iter().enumerate().skip(common) {
            rows.push(QueryRow::Group {
                text: name.clone(),
                level,
            });
        }
        previous.clone_from(&group.names);
        for index in &group.tasks {
            let task = &tasks[*index];
            let status = settings.statuses.get(task.status);
            let blocked = status.kind.is_open()
                && task
                    .depends_on
                    .iter()
                    .any(|id| settings.open_ids.contains(id));
            let backlink = (!query.hide_backlink).then(|| {
                let name = stem_of(&task.path);
                match &task.heading {
                    Some(heading) => format!("{name} › {heading}"),
                    None => name.to_owned(),
                }
            });
            rows.push(QueryRow::Task {
                text: task_line(task, &query),
                source: task.title.clone(),
                path: task.path.clone(),
                line: task.line,
                status: task.status,
                kind: status.kind,
                blocked,
                backlink,
                depth: group.names.len(),
            });
        }
    }
    if !query.hide_count {
        let total = result.total;
        let noun = match total {
            1 => "úkol",
            2..=4 => "úkoly",
            _ => "úkolů",
        };
        rows.push(QueryRow::Note {
            text: format!("{total} {noun}"),
            tone: Tone::Muted,
        });
    }
    TaskBlock { rows }
}

impl Styler {
    /// Je řádek úvodní ohradou bloku `tasks`?
    fn is_tasks_open(&self, line: usize) -> bool {
        self.marks.get(line).is_some_and(|marks| {
            marks.block == Some(LineBlock::FenceOpen)
                && marks.code_language.as_deref() == Some("tasks")
        })
    }

    /// Výsledek bloku `tasks`, jehož úvodní ohrada je na řádku `line`.
    pub(crate) fn task_block(&self, line: usize) -> Option<&TaskBlock> {
        self.task_blocks.get(&line)
    }

    /// Patří řádek do bloku `tasks` (řádky dotazu a závěrečná ohrada)?
    pub(super) fn in_task_block(&self, line: usize) -> bool {
        self.extent(line)
            .is_some_and(|extent| self.task_blocks.contains_key(extent.start()))
    }

    /// Přepočítá výsledky bloků `tasks` a přestyluje ty, které se změnily. Vrací `true`, když
    /// se něco změnilo. Ve zdrojovém režimu se bloky nevykreslují.
    pub(crate) fn refresh_task_blocks(&mut self, buffer: &mut Buffer, env: &Env) -> bool {
        let opens: Vec<usize> = if self.is_rendering() && env.blocks.contains("tasks") {
            (0..self.marks.len())
                .filter(|line| self.is_tasks_open(*line))
                .collect()
        } else {
            Vec::new()
        };
        if opens.is_empty() && self.task_blocks.is_empty() {
            return false;
        }
        let mut fresh = std::collections::BTreeMap::new();
        for open in opens {
            let end = self.extent(open).map_or(open, |extent| *extent.end());
            let source: Vec<String> = (open + 1..=end)
                .filter(|line| self.marks[*line].block == Some(LineBlock::Code))
                .filter_map(|line| buffer.lines.get(line).map(|l| l.text().to_owned()))
                .collect();
            fresh.insert(open, evaluate(&source.join("\n"), env));
        }
        if fresh == self.task_blocks {
            return false;
        }
        let mut lines: Vec<usize> = self
            .task_blocks
            .keys()
            .chain(fresh.keys())
            .flat_map(|open| {
                let end = self.extent(*open).map_or(*open, |extent| *extent.end());
                *open..=end
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        self.task_blocks = fresh;
        for line in lines {
            if line < buffer.lines.len() && line < self.marks.len() {
                self.apply(buffer, env, line);
            }
        }
        true
    }
}
