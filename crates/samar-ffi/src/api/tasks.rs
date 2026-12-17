//! Úkoly: stavy vaultu, zaškrtnutí v textu i v souboru, dotazy `tasks`.

use chrono::NaiveDate;
use samar_core::{TaskOptions, TextFormat};
use samar_md::{NewInstance, StatusKind, TaskStatus, TaskStatuses, ToggleOptions};
use samar_query::tasks::{Context, TaskQuery, task_line};

use crate::dto::{
    TaskDto, TaskGroupDto, TaskQueryResult, TaskStatusDto, TextEditDto,
};
use crate::error::{ErrorCode, FfiError, FfiResult};
use crate::handle::{VaultState, lock};
use crate::text::{line_range, parse_date, utf16_at};

/// Stavy vaultu: výchozí sada doplněná o `[[tasks.status]]` (stejně jako desktop,
/// `samar-app/src/app/tasks.rs`). Neznámý druh se přeskočí s varováním.
pub(crate) fn statuses_of(options: &TaskOptions, warnings: &mut Vec<String>) -> TaskStatuses {
    let custom: Vec<TaskStatus> = options
        .statuses
        .iter()
        .filter_map(|def| {
            let Some(kind) = StatusKind::parse(&def.kind) else {
                warnings.push(format!("Úkoly: neznámý druh stavu „{}“.", def.kind));
                return None;
            };
            let next = def.next.unwrap_or(if kind.is_closed() { ' ' } else { 'x' });
            Some(TaskStatus::new(def.symbol, &def.name, kind, next))
        })
        .collect();
    TaskStatuses::with(custom)
}

pub(crate) fn kind_name(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Todo => "todo",
        StatusKind::InProgress => "in-progress",
        StatusKind::Done => "done",
        StatusKind::Cancelled => "cancelled",
        StatusKind::NonTask => "non-task",
    }
}

pub(crate) fn status_dto(status: &TaskStatus) -> TaskStatusDto {
    TaskStatusDto {
        symbol: status.symbol.to_string(),
        name: status.name.clone(),
        kind: kind_name(status.kind).to_owned(),
        next: status.next.to_string(),
    }
}

/// Stavy a volby dokončování z konfigurace vaultu.
fn settings(state: &VaultState, today: NaiveDate) -> (TaskStatuses, ToggleOptions) {
    let (options, mut warnings) = lock(&state.config).config.task_options();
    let statuses = statuses_of(&options, &mut warnings);
    let toggle = ToggleOptions {
        today,
        done_date: options.done_date,
        cancelled_date: options.cancelled_date,
        new_instance: if options.recurrence_above {
            NewInstance::Above
        } else {
            NewInstance::Below
        },
    };
    (statuses, toggle)
}

/// `toggleTask()`: přepne úkol na řádku `line` textu z editoru (další stav podle vaultu,
/// datum dokončení, nová instance opakovaného úkolu). `None` = na řádku není úkol.
pub fn toggle_task(state: &VaultState, text: &str, line: usize, today: &str) -> FfiResult<Option<TextEditDto>> {
    let (statuses, options) = settings(state, parse_date(today)?);
    let Some(range) = line_range(text, line) else {
        return Ok(None);
    };
    let Some(new) = samar_md::toggle_task(&text[range.clone()], &statuses, &options) else {
        return Ok(None);
    };
    let mut after = String::with_capacity(text.len() + new.len());
    after.push_str(&text[..range.start]);
    after.push_str(&new);
    after.push_str(&text[range.end..]);
    let cursor = utf16_at(&after, range.start + new.len());
    Ok(Some(TextEditDto {
        start: utf16_at(text, range.start),
        end: utf16_at(text, range.end),
        text: new,
        selection_start: cursor,
        selection_end: cursor,
    }))
}

/// `toggleTaskInFile()`: přepne úkol přímo v souboru (seznam úkolů, výsledek dotazu). Řádek
/// musí pořád obsahovat úkol s textem `expected` z indexu, jinak chyba `changed`.
pub fn toggle_task_in_file(
    state: &VaultState,
    path: &str,
    line: usize,
    expected: &str,
    today: &str,
) -> FfiResult<()> {
    let (statuses, options) = settings(state, parse_date(today)?);
    let changed = || {
        FfiError::new(
            ErrorCode::Changed,
            "Úkol se v poznámce mezitím změnil; seznam se obnoví po přeindexování.",
        )
    };
    let file = state.vault.resolve_note(path)?;
    let raw = std::fs::read_to_string(&file)?;
    // Úprava vidí text jako editor (bez BOM, `\n`); soubor si podobu ponechá (#212).
    let (content, format): (String, TextFormat) = TextFormat::decode(&raw);
    let mut lines: Vec<String> = content.split_inclusive('\n').map(str::to_owned).collect();
    let Some(current) = lines.get(line) else {
        return Err(changed());
    };
    let body = current.trim_end_matches('\n');
    let ending = &current[body.len()..];
    if samar_md::task_status_at(body).is_none() || !body.contains(expected.trim()) {
        return Err(changed());
    }
    let Some(new) = samar_md::toggle_task(body, &statuses, &options) else {
        return Err(changed());
    };
    let replaced = format!("{new}{ending}");
    lines[line] = replaced;
    let encoded = format.encode(&lines.concat());
    samar_core::write_atomic(&file, encoded.as_bytes())?;
    let _ = lock(&state.index).update_file(path);
    Ok(())
}

/// `runTaskQuery()`: dotaz `tasks` (jazyk pluginu Tasks) nad úkoly z indexu. `note` = poznámka
/// s blokem (pro `{{query.file.path}}`), u obrazovky Úkoly `null`.
pub fn run_query(state: &VaultState, source: &str, note: Option<&str>, today: &str) -> FfiResult<TaskQueryResult> {
    let today = parse_date(today)?;
    let (statuses, _) = settings(state, today);
    let tasks = lock(&state.index).tasks(false)?;
    let context = Context {
        today,
        file: note,
        statuses: &statuses,
    };
    let query = TaskQuery::parse(source, &context);
    let result = query.run(&tasks, &context);
    let groups = result
        .groups
        .iter()
        .map(|group| TaskGroupDto {
            names: group.names.clone(),
            tasks: group
                .tasks
                .iter()
                .filter_map(|index| tasks.get(*index))
                .map(|task| TaskDto {
                    path: task.path.clone(),
                    line: task.line,
                    depth: task.depth,
                    parent: task.parent,
                    status: task.status.to_string(),
                    status_kind: kind_name(statuses.kind(task.status)).to_owned(),
                    title: task.title.clone(),
                    text: task.text.clone(),
                    display: task_line(task, &query),
                    due: task.due.clone(),
                    scheduled: task.scheduled.clone(),
                    start: task.start.clone(),
                    created: task.created.clone(),
                    done: task.done.clone(),
                    cancelled: task.cancelled.clone(),
                    priority: task.priority,
                    recurrence: task.recurrence.clone(),
                    id: task.id.clone(),
                    depends_on: task.depends_on.clone(),
                    heading: task.heading.clone(),
                })
                .collect(),
        })
        .collect();
    Ok(TaskQueryResult {
        groups,
        total: result.total,
        errors: query.errors.clone(),
        explain: if query.explain {
            query.lines.clone()
        } else {
            Vec::new()
        },
        hide_backlink: query.hide_backlink,
        hide_count: query.hide_count,
        short: query.short,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestVault;

    #[test]
    fn tasks_toggle_in_text_and_in_files() {
        let vault = TestVault::new(&[("a.md", "# Úkoly\n- [ ] koupit mléko\n")]);
        let text = "úvod\n- [ ] koupit mléko";
        let edit = toggle_task(&vault.state, text, 1, "2026-12-17")
            .expect("přepnutí")
            .expect("úkol");
        assert_eq!((edit.start, edit.end), (5, 23));
        assert!(edit.text.starts_with("- [x] koupit mléko"));
        assert!(edit.text.contains("2026-12-17"));
        assert!(toggle_task(&vault.state, text, 0, "2026-12-17").expect("bez úkolu").is_none());

        toggle_task_in_file(&vault.state, "a.md", 1, "koupit mléko", "2026-12-17").expect("soubor");
        assert!(vault.read("a.md").contains("- [x] koupit mléko"));
        let stale = toggle_task_in_file(&vault.state, "a.md", 1, "jiný úkol", "2026-12-17");
        assert_eq!(stale.map_err(|e| e.code), Err(ErrorCode::Changed));
    }

    #[test]
    fn queries_run_over_indexed_tasks() {
        let vault = TestVault::new(&[
            ("a.md", "- [ ] první 📅 2026-12-20\n- [x] hotový\n"),
            ("b.md", "- [ ] druhý\n"),
        ]);
        crate::api::vault::sync_index(&vault.state, false).expect("index");
        let result = run_query(&vault.state, "not done\ngroup by filename", None, "2026-12-17")
            .expect("dotaz");
        assert_eq!(result.total, 2);
        assert_eq!(result.groups.len(), 2);
        assert!(result.errors.is_empty());
        let first = &result.groups[0].tasks[0];
        assert_eq!(first.due.as_deref(), Some("2026-12-20"));
        assert_eq!(first.status_kind, "todo");
    }
}
