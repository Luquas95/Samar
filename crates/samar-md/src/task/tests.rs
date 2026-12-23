use jiff::civil::Date;

use super::*;

fn date(text: &str) -> Date {
    Date::strptime("%Y-%m-%d", text).expect("datum")
}

fn next(rule: &str, from: &str) -> String {
    Recurrence::parse(rule)
        .unwrap_or_else(|| panic!("pravidlo {rule}"))
        .next(date(from))
        .expect("další výskyt")
        .strftime("%Y-%m-%d")
        .to_string()
}

fn options() -> ToggleOptions {
    ToggleOptions::new(date("2026-11-11"))
}

#[test]
fn simple_recurrences() {
    assert_eq!(next("every day", "2026-11-11"), "2026-11-12");
    assert_eq!(next("every 3 days", "2026-11-30"), "2026-12-03");
    assert_eq!(next("every week", "2026-11-11"), "2026-11-18");
    assert_eq!(next("every 2 weeks", "2026-11-11"), "2026-11-25");
    assert_eq!(next("every other week", "2026-11-11"), "2026-11-25");
    assert_eq!(next("every month", "2026-01-31"), "2026-02-28");
    assert_eq!(next("every year", "2024-02-29"), "2025-02-28");
}

#[test]
fn weekday_recurrences() {
    // 2026-11-13 je pátek.
    assert_eq!(next("every weekday", "2026-11-13"), "2026-11-16");
    assert_eq!(next("every weekday", "2026-11-11"), "2026-11-12");
    assert_eq!(
        next("every week on Monday, Friday", "2026-11-11"),
        "2026-11-13"
    );
    assert_eq!(
        next("every week on Monday and Friday", "2026-11-13"),
        "2026-11-16"
    );
    assert_eq!(next("every Tuesday", "2026-11-11"), "2026-11-17");
    assert_eq!(next("every 2 weeks on Monday", "2026-11-11"), "2026-11-23");
}

#[test]
fn monthly_and_yearly_days() {
    assert_eq!(next("every month on the 1st", "2026-11-01"), "2026-12-01");
    assert_eq!(next("every month on the 15th", "2026-11-11"), "2026-11-15");
    assert_eq!(next("every month on the 31st", "2026-11-11"), "2026-11-30");
    assert_eq!(next("every month on the last", "2026-11-30"), "2026-12-31");
    assert_eq!(
        next("every month on the 2nd Tuesday", "2026-11-11"),
        "2026-12-08"
    );
    assert_eq!(
        next("every month on the last Friday", "2026-11-11"),
        "2026-11-27"
    );
    assert_eq!(
        next("every 3 months on the 1st", "2026-11-01"),
        "2027-02-01"
    );
    assert_eq!(next("every year on January 5", "2026-11-11"), "2027-01-05");
    assert_eq!(next("every year on Dec 24th", "2026-11-11"), "2026-12-24");
}

#[test]
fn recurrences_at_month_and_year_ends() {
    // Listopad ani prosinec 2026 pátý pátek nemají, leden 2027 ano.
    assert_eq!(
        next("every month on the 5th Friday", "2026-11-11"),
        "2027-01-29"
    );
    assert_eq!(next("every month on the 31st", "2026-01-31"), "2026-02-28");
    assert_eq!(next("every year on Feb 29", "2026-03-01"), "2027-02-28");
    assert_eq!(next("every week on Monday", "2026-12-31"), "2027-01-04");
    assert_eq!(next("every 12 months", "2028-02-29"), "2029-02-28");
    // Mimo rozsah dat žádný další výskyt (a žádná panika).
    let far = Recurrence::parse("every 4000000000 days").expect("pravidlo");
    assert_eq!(far.next(date("2026-11-11")), None);
    let far = Recurrence::parse("every 4000000000 years").expect("pravidlo");
    assert_eq!(far.next(date("2026-11-11")), None);
    let mut fields = TaskFields {
        due: Some("2026-11-20".into()),
        ..TaskFields::default()
    };
    assert_eq!(fields.postpone(u64::MAX, date("2026-11-11")), None);
    assert_eq!(fields.due.as_deref(), Some("2026-11-20"));
}

#[test]
fn invalid_rules_and_when_done() {
    for rule in [
        "",
        "every",
        "every 0 days",
        "each week",
        "every week on Funday",
        "daily",
    ] {
        assert_eq!(Recurrence::parse(rule), None, "{rule}");
    }
    let rule = Recurrence::parse("every week when done").expect("pravidlo");
    assert!(rule.when_done);
    assert_eq!(rule.unit, Unit::Week(Vec::new()));
}

#[test]
fn statuses_cycle_and_custom_overrides() {
    let statuses = TaskStatuses::default();
    assert_eq!(statuses.next(' '), 'x');
    assert_eq!(statuses.next('x'), ' ');
    assert_eq!(statuses.next('/'), 'x');
    assert_eq!(statuses.kind('-'), StatusKind::Cancelled);
    assert_eq!(statuses.kind('Q'), StatusKind::Todo);
    let custom = TaskStatuses::with([
        TaskStatus::new('/', "Dělám", StatusKind::InProgress, '-'),
        TaskStatus::new('b', "Blokováno", StatusKind::Todo, '/'),
    ]);
    assert_eq!(custom.next('/'), '-');
    assert_eq!(custom.get('b').name, "Blokováno");
    assert_eq!(
        StatusKind::parse("in-progress"),
        Some(StatusKind::InProgress)
    );
}

#[test]
fn status_position_in_nested_quoted_and_numbered_lines() {
    assert_eq!(task_status_at("- [ ] a"), Some((3, ' ')));
    assert_eq!(task_status_at("    * [/] a"), Some((7, '/')));
    assert_eq!(task_status_at("> - [x] a"), Some((5, 'x')));
    assert_eq!(task_status_at("12. [?]"), Some((5, '?')));
    assert_eq!(task_status_at("- [ ]a"), None);
    assert_eq!(task_status_at("-[ ] a"), None);
    assert_eq!(task_status_at("text [ ] a"), None);
}

#[test]
fn completing_adds_done_date_and_reopening_removes_it() {
    let statuses = TaskStatuses::default();
    let done = toggle_task("- [ ] Úkol 📅 2026-11-12", &statuses, &options());
    assert_eq!(
        done.as_deref(),
        Some("- [x] Úkol 📅 2026-11-12 ✅ 2026-11-11")
    );
    let open = toggle_task(done.as_deref().unwrap_or_default(), &statuses, &options());
    assert_eq!(open.as_deref(), Some("- [ ] Úkol 📅 2026-11-12"));
    let with_id = toggle_task("- [ ] Úkol ^abc", &statuses, &options());
    assert_eq!(with_id.as_deref(), Some("- [x] Úkol ✅ 2026-11-11 ^abc"));
    let cancelled = set_task_status("- [ ] Úkol", '-', &statuses, &options());
    assert_eq!(cancelled.as_deref(), Some("- [-] Úkol ❌ 2026-11-11"));
    let mut plain = options();
    plain.done_date = false;
    assert_eq!(
        toggle_task("- [/] Úkol", &statuses, &plain).as_deref(),
        Some("- [x] Úkol")
    );
}

#[test]
fn completing_a_recurring_task_adds_the_next_instance() {
    let statuses = TaskStatuses::default();
    let line = "  - [ ] Zalít ➕ 2026-11-01 🔁 every week ⏳ 2026-11-09 📅 2026-11-10";
    let result = toggle_task(line, &statuses, &options());
    assert_eq!(
        result.as_deref(),
        Some(
            "  - [ ] Zalít ➕ 2026-11-11 🔁 every week ⏳ 2026-11-16 📅 2026-11-17\n  \
             - [x] Zalít ➕ 2026-11-01 🔁 every week ⏳ 2026-11-09 📅 2026-11-10 ✅ 2026-11-11"
        )
    );
    let mut below = options();
    below.new_instance = NewInstance::Below;
    let result = toggle_task(
        "- [ ] Nájem 🔁 every month on the 1st 📅 2026-11-01",
        &statuses,
        &below,
    );
    assert_eq!(
        result.as_deref(),
        Some(
            "- [x] Nájem 🔁 every month on the 1st 📅 2026-11-01 ✅ 2026-11-11\n\
             - [ ] Nájem 🔁 every month on the 1st 📅 2026-12-01"
        )
    );
}

#[test]
fn when_done_counts_from_today_and_invalid_rule_adds_nothing() {
    let statuses = TaskStatuses::default();
    let result = toggle_task(
        "- [ ] Vlasy 🔁 every 2 weeks when done 📅 2026-10-01",
        &statuses,
        &options(),
    );
    assert_eq!(
        result.as_deref(),
        Some(
            "- [ ] Vlasy 🔁 every 2 weeks when done 📅 2026-11-25\n\
             - [x] Vlasy 🔁 every 2 weeks when done 📅 2026-10-01 ✅ 2026-11-11"
        )
    );
    let result = toggle_task("- [ ] Nevím 🔁 sometimes", &statuses, &options());
    assert_eq!(
        result.as_deref(),
        Some("- [x] Nevím 🔁 sometimes ✅ 2026-11-11")
    );
}

#[test]
fn dependencies_are_split() {
    assert_eq!(dependencies("abc, def ghi"), ["abc", "def", "ghi"]);
    let doc = crate::parse("- [ ] A 🆔 abc\n- [ ] B ⛔ abc,def\n");
    assert_eq!(doc.tasks[0].id.as_deref(), Some("abc"));
    assert_eq!(doc.tasks[1].dependencies(), ["abc", "def"]);
}

/// Každé opakování ve fixtuře `Úkoly.md` je platné pravidlo a každý úkol se dá dokončit.
#[test]
fn fixture_recurrences_parse_and_tasks_toggle() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let text = std::fs::read_to_string(dir.join("Úkoly.md")).expect("fixtura");
    let doc = crate::parse(&text);
    let recurring: Vec<_> = doc
        .tasks
        .iter()
        .filter(|t| t.recurrence.is_some())
        .collect();
    assert!(recurring.len() >= 10);
    for task in recurring {
        assert!(task.recurrence_rule().is_some(), "{}", task.text);
        let line = &text[task.range.clone()];
        let toggled = toggle_task(line, &TaskStatuses::default(), &options()).expect("úkol");
        if !task.is_done() {
            assert_eq!(toggled.lines().count(), 2, "{line}");
        }
    }
}

#[test]
fn fields_roundtrip_in_tasks_order() {
    let line =
        "  - [/] Napsat #práce 📅 2026-11-20 ⏫ 🔁 every week ➕ 2026-11-01 🆔 a1 ⛔ b2, c3 ^blok";
    let (prefix, fields) = TaskFields::from_line(line).expect("úkol");
    assert_eq!(prefix, "  - [");
    assert_eq!(fields.status, '/');
    assert_eq!(fields.description, "Napsat #práce");
    assert_eq!(fields.priority, Some(Priority::High));
    assert_eq!(fields.due.as_deref(), Some("2026-11-20"));
    assert_eq!(fields.recurrence.as_deref(), Some("every week"));
    assert_eq!(fields.depends_on, ["b2", "c3"]);
    assert_eq!(fields.block_id.as_deref(), Some("blok"));
    assert_eq!(
        fields.render(&prefix),
        "  - [/] Napsat #práce 🆔 a1 ⛔ b2,c3 ⏫ 🔁 every week ➕ 2026-11-01 📅 2026-11-20 ^blok"
    );
    // Text za metadaty se přesune do popisu.
    let (_, fields) = TaskFields::from_line("- [ ] A 📅 2026-11-20 #tag").expect("úkol");
    assert_eq!(fields.description, "A #tag");
    assert_eq!(TaskFields::default().render("- ["), "- [ ] ");
}

#[test]
fn postpone_and_priority_shift() {
    let today = date("2026-11-11");
    let mut fields = TaskFields {
        due: Some("2026-11-20".into()),
        ..TaskFields::default()
    };
    assert_eq!(fields.postpone(1, today), Some("📅"));
    assert_eq!(fields.due.as_deref(), Some("2026-11-21"));
    // Úkol po termínu se odkládá od dneška.
    let mut late = TaskFields {
        scheduled: Some("2026-11-01".into()),
        ..TaskFields::default()
    };
    assert_eq!(late.postpone(7, today), Some("⏳"));
    assert_eq!(late.scheduled.as_deref(), Some("2026-11-18"));
    assert_eq!(TaskFields::default().postpone(1, today), None);

    let mut fields = TaskFields::default();
    fields.shift_priority(true);
    assert_eq!(fields.priority, Some(Priority::Medium));
    for _ in 0..5 {
        fields.shift_priority(true);
    }
    assert_eq!(fields.priority, Some(Priority::Highest));
    let mut fields = TaskFields::default();
    fields.shift_priority(false);
    assert_eq!(fields.priority, Some(Priority::Low));
    assert_eq!(
        edit_task_line("- [ ] A ⏬", |f| {
            f.shift_priority(true);
            true
        })
        .as_deref(),
        Some("- [ ] A 🔽")
    );
}

#[test]
fn tasks_know_their_heading() {
    let doc = crate::parse("- [ ] nahoře\n# Sekce *A*\n- [ ] dole\n## Pod\n- [ ] hlouběji\n");
    let headings: Vec<_> = doc.tasks.iter().map(|t| t.heading.as_deref()).collect();
    assert_eq!(headings, [None, Some("Sekce A"), Some("Pod")]);
}

#[test]
fn retag_and_move_to_heading() {
    assert_eq!(
        retag_task_line(
            "- [ ] A #práce 📅 2026-11-12",
            Some("#Práce"),
            Some("domov")
        )
        .as_deref(),
        Some("- [ ] A #domov 📅 2026-11-12")
    );
    assert_eq!(
        retag_task_line("- [ ] A #x", None, Some("x")).as_deref(),
        Some("- [ ] A #x")
    );
    assert_eq!(retag_task_line("text", None, Some("x")), None);

    let text =
        "# Plán\n## Dnes\n- [ ] A\n  - [ ] pod A\n- [ ] B\n\n## Zítra\n- [ ] C\n\n## Prázdná\n";
    let moved = move_task_to_heading(text, 2, "Zítra").expect("přesun");
    assert_eq!(
        moved,
        "# Plán\n## Dnes\n- [ ] B\n\n## Zítra\n- [ ] C\n- [ ] A\n  - [ ] pod A\n\n## Prázdná\n"
    );
    let moved = move_task_to_heading(text, 4, "Prázdná").expect("přesun");
    assert!(moved.ends_with("## Prázdná\n\n- [ ] B\n"), "{moved:?}");
    assert_eq!(move_task_to_heading(text, 2, "Dnes"), None);
    assert_eq!(move_task_to_heading(text, 2, "Neexistuje"), None);
}
