use jiff::civil::Date;
use samar_index::IndexedTask;
use samar_md::TaskStatuses;

use super::*;

fn today() -> Date {
    Date::new(2026, 11, 11).expect("datum")
}

/// Úkol `- [status] title` v poznámce `path` s volitelnými poli.
fn task(path: &str, line: usize, status: char, text: &str) -> IndexedTask {
    let doc = samar_md::parse(&format!("- [{status}] {text}\n"));
    let t = &doc.tasks[0];
    IndexedTask {
        path: path.to_owned(),
        line,
        depth: 0,
        parent: None,
        status,
        title: t.title.clone(),
        text: t.text.clone(),
        due: t.due.clone(),
        scheduled: t.scheduled.clone(),
        start: t.start.clone(),
        created: t.created.clone(),
        done: t.done.clone(),
        cancelled: t.cancelled.clone(),
        priority: t.priority.map(|p| p as u8),
        recurrence: t.recurrence.clone(),
        id: t.id.clone(),
        depends_on: t.dependencies(),
        heading: None,
    }
}

fn vault() -> Vec<IndexedTask> {
    vec![
        task(
            "Práce/Plán.md",
            1,
            ' ',
            "Napsat zprávu #práce 📅 2026-11-12 ⏫",
        ),
        task(
            "Práce/Plán.md",
            2,
            'x',
            "Odeslat fakturu ✅ 2026-11-10 📅 2026-11-09",
        ),
        task("Domov.md", 3, '/', "Uklidit #domov 📅 2026-11-20"),
        task(
            "Domov.md",
            4,
            ' ',
            "Koupit mléko 🔁 every week ⏳ 2026-11-11",
        ),
        task("Domov.md", 5, '-', "Zrušená věc"),
        task("Práce/Plán.md", 6, ' ', "Čeká na A ⛔ a1 🔽"),
        task("Práce/Plán.md", 7, ' ', "A 🆔 a1 📅 2026-11-30"),
    ]
}

/// Popisy úkolů ve výsledku dotazu, po skupinách.
fn run(source: &str) -> Vec<(Vec<String>, Vec<String>)> {
    let statuses = TaskStatuses::default();
    let context = Context {
        today: today(),
        file: Some("Domov.md"),
        statuses: &statuses,
    };
    let query = TaskQuery::parse(source, &context);
    assert!(query.errors.is_empty(), "{:?}", query.errors);
    let tasks = vault();
    query
        .run(&tasks, &context)
        .groups
        .into_iter()
        .map(|g| {
            (
                g.names,
                g.tasks.iter().map(|i| tasks[*i].title.clone()).collect(),
            )
        })
        .collect()
}

fn titles(source: &str) -> Vec<String> {
    run(source).into_iter().flat_map(|(_, t)| t).collect()
}

#[test]
fn date_expressions() {
    let day = |text: &str| parse_date(text, today()).map(|(a, b)| (a.to_string(), b.to_string()));
    let one = |d: &str| Some((d.to_owned(), d.to_owned()));
    assert_eq!(day("today"), one("2026-11-11"));
    assert_eq!(day("tomorrow"), one("2026-11-12"));
    assert_eq!(day("in two weeks"), one("2026-11-25"));
    assert_eq!(day("3 days ago"), one("2026-11-08"));
    assert_eq!(day("next monday"), one("2026-11-16"));
    assert_eq!(
        day("this week"),
        Some(("2026-11-09".into(), "2026-11-15".into()))
    );
    assert_eq!(
        day("next month"),
        Some(("2026-12-01".into(), "2026-12-31".into()))
    );
    assert_eq!(day("2026-01-05"), one("2026-01-05"));
    assert_eq!(day("someday"), None);
}

#[test]
fn date_expressions_at_month_ends_and_limits() {
    let on = |today: &str, text: &str| {
        let today = Date::strptime("%Y-%m-%d", today).expect("datum");
        parse_date(text, today).map(|(a, b)| (a.to_string(), b.to_string()))
    };
    let one = |d: &str| Some((d.to_owned(), d.to_owned()));
    let span = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
    // Posun o měsíc zkrátí den na konec kratšího měsíce.
    assert_eq!(on("2026-01-31", "in 1 month"), one("2026-02-28"));
    assert_eq!(on("2026-03-31", "a month ago"), one("2026-02-28"));
    assert_eq!(on("2028-02-29", "in a year"), one("2029-02-28"));
    assert_eq!(
        on("2026-03-31", "last month"),
        span("2026-02-01", "2026-02-28")
    );
    assert_eq!(
        on("2028-02-10", "this month"),
        span("2028-02-01", "2028-02-29")
    );
    assert_eq!(
        on("2026-11-11", "this year"),
        span("2026-01-01", "2026-12-31")
    );
    // Týden začíná pondělím i přes přelom roku; 2026-11-11 je středa.
    assert_eq!(
        on("2027-01-01", "this week"),
        span("2026-12-28", "2027-01-03")
    );
    assert_eq!(on("2026-11-11", "last friday"), one("2026-11-06"));
    assert_eq!(on("2026-11-11", "next wed"), one("2026-11-18"));
    assert_eq!(
        on("2026-11-11", "2026-11-30 2026-11-01"),
        span("2026-11-01", "2026-11-30")
    );
    assert_eq!(on("2026-11-11", "2026-02-30"), None);
    assert_eq!(on("2026-11-11", "in 99999999 years"), None);
    assert_eq!(on("2026-11-11", "99999999999 days ago"), None);
}

#[test]
fn default_order_is_status_due_priority_path() {
    assert_eq!(
        titles(""),
        [
            "Uklidit #domov",
            "Napsat zprávu #práce",
            "A",
            "Koupit mléko",
            "Čeká na A",
            "Odeslat fakturu",
            "Zrušená věc",
        ]
    );
}

#[test]
fn filters() {
    assert_eq!(titles("not done").len(), 5);
    assert_eq!(titles("done"), ["Odeslat fakturu", "Zrušená věc"]);
    assert_eq!(
        titles("due before 2026-11-15\nnot done"),
        ["Napsat zprávu #práce"]
    );
    assert_eq!(titles("due tomorrow"), ["Napsat zprávu #práce"]);
    assert_eq!(
        titles("due in this week"),
        ["Napsat zprávu #práce", "Odeslat fakturu"]
    );
    assert_eq!(titles("due before in two weeks\nnot done").len(), 2);
    assert_eq!(titles("scheduled today"), ["Koupit mléko"]);
    assert_eq!(
        titles("no due date\nnot done"),
        ["Koupit mléko", "Čeká na A"]
    );
    assert_eq!(titles("happens on 2026-11-11"), ["Koupit mléko"]);
    assert_eq!(titles("priority is high"), ["Napsat zprávu #práce"]);
    assert_eq!(titles("priority is below none"), ["Čeká na A"]);
    assert_eq!(titles("tag includes #práce"), ["Napsat zprávu #práce"]);
    assert_eq!(titles("has tags").len(), 2);
    assert_eq!(titles("path includes Práce/").len(), 4);
    assert_eq!(titles("path includes {{query.file.path}}").len(), 3);
    assert_eq!(titles("description includes MLÉKO"), ["Koupit mléko"]);
    assert_eq!(titles("description does not include a").len(), 3);
    assert_eq!(titles("is recurring"), ["Koupit mléko"]);
    assert_eq!(titles("is blocked"), ["Čeká na A"]);
    assert_eq!(titles("is blocking"), ["A"]);
    assert_eq!(titles("status.type is IN_PROGRESS"), ["Uklidit #domov"]);
    assert_eq!(titles("status.name includes zruš"), ["Zrušená věc"]);
}

#[test]
fn boolean_filters() {
    assert_eq!(
        titles("(due tomorrow) OR (is recurring)"),
        ["Napsat zprávu #práce", "Koupit mléko"]
    );
    assert_eq!(
        titles("(path includes Domov) AND NOT (done)"),
        ["Uklidit #domov", "Koupit mléko"]
    );
    assert_eq!(
        titles("NOT ((has due date) OR (done))"),
        ["Koupit mléko", "Čeká na A"]
    );
}

#[test]
fn sorting_grouping_and_limits() {
    assert_eq!(
        titles("not done\nsort by description reverse")[..2],
        ["Uklidit #domov", "Napsat zprávu #práce"]
    );
    assert_eq!(
        titles("not done\nsort by description"),
        [
            "A",
            "Čeká na A",
            "Koupit mléko",
            "Napsat zprávu #práce",
            "Uklidit #domov"
        ]
    );
    assert_eq!(
        titles("not done\nsort by priority\nlimit 1"),
        ["Napsat zprávu #práce"]
    );
    let groups = run("not done\ngroup by filename");
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].0, ["Domov"]);
    assert_eq!(groups[1].0, ["Plán"]);
    let groups = run("group by tags");
    let names: Vec<_> = groups.iter().map(|g| g.0[0].clone()).collect();
    assert_eq!(names, ["#domov", "#práce", "(bez tagů)"]);
    let groups = run("not done\ngroup by due");
    assert_eq!(
        groups.first().map(|g| g.0[0].as_str()),
        Some("2026-11-12 čtvrtek")
    );
    assert_eq!(groups.last().map(|g| g.0[0].as_str()), Some("Bez data"));
    let groups = run("group by status.type\ngroup by folder");
    assert_eq!(groups[0].0, ["Rozpracováno", "/"]);
    let groups = run("group by filename\nlimit groups 1");
    assert!(groups.iter().all(|g| g.1.len() == 1));
}

#[test]
fn layout_options_and_errors() {
    let statuses = TaskStatuses::default();
    let context = Context {
        today: today(),
        file: None,
        statuses: &statuses,
    };
    let query = TaskQuery::parse(
        "# komentář\nshort mode\nhide backlink\nhide due date\nhide edit button\nexplain\n\
         nesmysl\nsort by barvy\n(due today) AND",
        &context,
    );
    assert!(query.short && query.hide_backlink && query.explain);
    assert!(query.hidden.contains(&Field::Due));
    assert_eq!(query.errors.len(), 3, "{:?}", query.errors);
    let tasks = vault();
    let line = task_line(&tasks[0], &query);
    assert_eq!(line, "Napsat zprávu #práce ⏫");
    let full = TaskQuery::default();
    assert_eq!(
        task_line(&tasks[3], &full),
        "Koupit mléko 🔁 every week ⏳ 2026-11-11"
    );
    assert_eq!(tags_of("a #b/c d#e #1 #x-y"), ["b/c", "x-y"]);
}

#[test]
fn deeply_nested_filters_are_an_error_not_a_crash() {
    let statuses = TaskStatuses::default();
    let context = Context {
        today: today(),
        file: None,
        statuses: &statuses,
    };
    let deep = format!("{}done{}", "(".repeat(100_000), ")".repeat(100_000));
    assert_eq!(TaskQuery::parse(&deep, &context).errors.len(), 1);
    let nots = format!("{}(done)", "NOT ".repeat(100_000));
    assert_eq!(TaskQuery::parse(&nots, &context).errors.len(), 1);
    let ok = format!("{}done{}", "(".repeat(20), ")".repeat(20));
    assert!(TaskQuery::parse(&ok, &context).errors.is_empty());
}

/// Každý blok `tasks` ve fixturách vaultu se rozebere bez chyb.
#[test]
fn fixture_queries_parse_without_errors() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let statuses = TaskStatuses::default();
    let context = Context {
        today: today(),
        file: Some("Dotazy na úkoly.md"),
        statuses: &statuses,
    };
    let mut blocks = 0;
    for name in ["Dotazy na úkoly.md", "Úkoly.md"] {
        let text = std::fs::read_to_string(dir.join(name)).expect("fixtura");
        let mut source: Option<String> = None;
        for line in text.lines() {
            match (&mut source, line.trim()) {
                (None, "```tasks") => source = Some(String::new()),
                (Some(query), "```") => {
                    let parsed = TaskQuery::parse(query, &context);
                    assert!(parsed.errors.is_empty(), "{name}: {:?}", parsed.errors);
                    blocks += 1;
                    source = None;
                }
                (Some(query), line) => {
                    query.push_str(line);
                    query.push('\n');
                }
                (None, _) => {}
            }
        }
    }
    assert!(blocks >= 7);
}

/// Kopie `fixtures/vault` do dočasné složky (index si zakládá cache, fixtury se nesmí měnit).
fn fixture_vault() -> tempfile::TempDir {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).expect("složka");
        for entry in std::fs::read_dir(from).expect("fixtury") {
            let entry = entry.expect("položka");
            let target = to.join(entry.file_name());
            if entry.file_type().expect("typ").is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).expect("kopie");
            }
        }
    }
    let dir = tempfile::tempdir().expect("dočasná složka");
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    copy(&fixtures, dir.path());
    dir
}

/// Bloky `tasks` z poznámky: (text dotazu).
fn task_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut source: Option<String> = None;
    for line in text.lines() {
        match (&mut source, line.trim()) {
            (None, "```tasks") => source = Some(String::new()),
            (Some(_), "```") => blocks.extend(source.take()),
            (Some(query), line) => {
                query.push_str(line);
                query.push('\n');
            }
            (None, _) => {}
        }
    }
    blocks
}

/// Dotazy z fixtur běží nad úkoly z indexu fixtur a výsledek odpovídá tomu, co dotaz říká.
#[test]
fn fixture_queries_return_matching_tasks_from_the_indexed_fixture_vault() {
    let dir = fixture_vault();
    let vault = samar_core::Vault::open(dir.path()).expect("vault");
    let mut index = samar_index::Index::open(&vault).expect("index");
    index.sync(&vault, &|_| {}).expect("indexace");
    let tasks = index.tasks(false).expect("úkoly");
    assert!(
        tasks.iter().any(|t| t.path == "Úkoly.md") && tasks.iter().any(|t| t.status == 'x'),
        "fixtury mají otevřené i hotové úkoly"
    );

    let statuses = TaskStatuses::default();
    let file = "Dotazy na úkoly.md";
    let context = Context {
        today: today(),
        file: Some(file),
        statuses: &statuses,
    };
    let text = std::fs::read_to_string(dir.path().join(file)).expect("fixtura");
    let blocks = task_blocks(&text);
    assert!(blocks.len() >= 6, "{}", blocks.len());
    for source in &blocks {
        let query = TaskQuery::parse(source, &context);
        assert!(query.errors.is_empty(), "{source}: {:?}", query.errors);
        let result = query.run(&tasks, &context);
        let found: Vec<&IndexedTask> = result
            .groups
            .iter()
            .flat_map(|g| g.tasks.iter().map(|&i| &tasks[i]))
            .collect();
        assert_eq!(found.len(), result.total, "{source}");
        let first = source.lines().next().unwrap_or_default();
        if first == "not done" {
            assert!(found.iter().all(|t| t.status != 'x'), "{source}");
        }
        if first == "done" {
            assert!(found.iter().all(|t| t.status == 'x'), "{source}");
        }
        if source.contains("has due date") {
            assert!(found.iter().all(|t| t.due.is_some()), "{source}");
        }
        if source.contains("path includes {{query.file.path}}") {
            assert!(found.iter().all(|t| t.path == file), "{source}");
        }
        if source.contains("limit 10") {
            assert!(found.len() <= 10, "{source}");
        }
    }
}

#[test]
fn vault_statuses_add_custom_ones_and_skip_unknown_kinds() {
    let def = |symbol, kind: &str, next| samar_core::TaskStatusDef {
        symbol,
        name: format!("Stav {symbol}"),
        kind: kind.to_owned(),
        next,
    };
    let options = TaskOptions {
        done_date: true,
        cancelled_date: true,
        recurrence_above: true,
        statuses: vec![
            def('~', "in-progress", None),
            def('d', "done", None),
            def('x', "done", Some('/')),
            def('?', "nesmysl", None),
        ],
    };
    let mut warnings = Vec::new();
    let statuses = vault_statuses(&options, &mut warnings);
    assert_eq!(statuses.kind('~'), StatusKind::InProgress);
    assert_eq!(statuses.next('~'), 'x');
    assert_eq!(statuses.next('d'), ' ');
    // Vlastní stav přepíše výchozí se stejným znakem.
    assert_eq!(statuses.next('x'), '/');
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("nesmysl"));
}
