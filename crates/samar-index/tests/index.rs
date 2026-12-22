//! Integrační testy indexu nad skutečnými soubory v dočasném vaultu.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "testy")]

use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use samar_core::{EventKind, Vault, VaultEvent};
use samar_index::{
    Answer, Index, IndexEvent, IndexOptions, Indexer, Lookup, MAX_NOTE_BYTES, Progress, SyncReport,
};

fn write(vault: &Vault, relative: &str, text: &str) {
    let path = vault.root().join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path()).unwrap();
    (dir, vault)
}

fn sync(index: &mut Index, vault: &Vault) -> SyncReport {
    index.sync(vault, &|_| {}).unwrap()
}

#[test]
fn indexes_links_tags_tasks_props_and_resolves_names() {
    let (_dir, vault) = vault();
    write(
        &vault,
        "Základy.md",
        "---\naliases: [Základní]\ntags: [test/a]\n---\n# Základy\nText #tag\n- [ ] Úkol 📅 2026-11-01 ⏫ 🆔 a1 ⛔ b2, c3\n  - [x] Podúkol ✅ 2026-10-30\n",
    );
    write(
        &vault,
        "Projekty/Samar.md",
        "# Samar\n[[Základy#Seznamy]] a [[základní|alias]] ![[Nic]]\n",
    );
    write(
        &vault,
        "Odkazy.md",
        "[[Samar]] [[Projekty/Samar]] [[#Tady]] [x](Z%C3%A1klady.md)\n",
    );

    let mut index = Index::open(&vault).unwrap();
    let report = sync(&mut index, &vault);
    assert_eq!(
        report,
        SyncReport {
            added: 3,
            updated: 0,
            removed: 0,
            unchanged: 0
        }
    );
    assert_eq!(index.file_count().unwrap(), 3);

    let back = index.backlinks("Základy.md").unwrap();
    let from: Vec<_> = back
        .iter()
        .map(|b| (b.path.as_str(), b.kind.as_str()))
        .collect();
    // Wikilink s nadpisem, alias z frontmatteru a Markdown odkaz s procentovým kódováním.
    assert_eq!(
        from,
        [
            ("Odkazy.md", "markdown"),
            ("Projekty/Samar.md", "wiki"),
            ("Projekty/Samar.md", "wiki")
        ]
    );
    assert_eq!(back[1].heading.as_deref(), Some("Seznamy"));
    assert_eq!(index.backlinks("Projekty/Samar.md").unwrap().len(), 2);
    assert!(
        index.backlinks("Odkazy.md").unwrap().is_empty(),
        "odkaz na sebe není backlink"
    );

    let tags: Vec<_> = index.tags().unwrap().into_iter().map(|t| t.name).collect();
    assert_eq!(tags, ["tag", "test/a"]);
    assert_eq!(index.files_with_tag("tag").unwrap(), ["Základy.md"]);
    assert_eq!(index.files_with_tag_tree("TEST").unwrap().len(), 1);
    assert!(index.files_with_tag_tree("tes").unwrap().is_empty());
    assert_eq!(
        index.property("Základy.md", "aliases").unwrap(),
        ["Základní"]
    );

    let tasks = index.tasks(true).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].due.as_deref(), Some("2026-11-01"));
    assert_eq!(tasks[0].priority, Some(3));
    assert_eq!(tasks[0].id.as_deref(), Some("a1"));
    assert_eq!(tasks[0].depends_on, ["b2", "c3"]);
    let all = index.tasks(false).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].parent, Some(all[0].line));
    assert_eq!(all[1].depth, 1);
    assert_eq!(all[1].done.as_deref(), Some("2026-10-30"));
    assert_eq!(all[0].heading.as_deref(), Some("Základy"));
}

#[test]
fn second_sync_is_incremental() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "[[b]]");
    write(&vault, "b.md", "# B");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    assert_eq!(
        sync(&mut index, &vault),
        SyncReport {
            added: 0,
            updated: 0,
            removed: 0,
            unchanged: 2
        }
    );

    write(&vault, "b.md", "# B změněno, delší");
    write(&vault, "c.md", "[[a]]");
    fs::remove_file(vault.root().join("a.md")).unwrap();
    assert_eq!(
        sync(&mut index, &vault),
        SyncReport {
            added: 1,
            updated: 1,
            removed: 1,
            unchanged: 0
        }
    );
    assert_eq!(index.file_count().unwrap(), 2);
    assert!(index.backlinks("a.md").unwrap().is_empty());
}

#[test]
fn persists_between_opens_and_rebuilds_when_deleted_or_corrupt() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "slovo");
    {
        let mut index = Index::open(&vault).unwrap();
        sync(&mut index, &vault);
    }
    let mut index = Index::open(&vault).unwrap();
    assert_eq!(sync(&mut index, &vault).unchanged, 1);
    drop(index);

    fs::write(
        vault.cache_dir().join("index.sqlite"),
        "tohle není databáze",
    )
    .unwrap();
    let mut index = Index::open(&vault).unwrap();
    assert_eq!(index.file_count().unwrap(), 0);
    assert_eq!(sync(&mut index, &vault).added, 1);
}

#[test]
fn update_and_remove_single_files() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "[[b]]");
    write(&vault, "b.md", "#x");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);

    write(&vault, "b.md", "#y a [[a]]");
    index.update_file("b.md").unwrap();
    assert_eq!(index.tags().unwrap()[0].name, "y");
    assert_eq!(index.backlinks("a.md").unwrap().len(), 1);

    fs::remove_file(vault.root().join("b.md")).unwrap();
    index.update_file("b.md").unwrap();
    assert_eq!(index.file_count().unwrap(), 1);
    assert!(index.backlinks("b.md").unwrap().is_empty());
    index.remove_file("a.md").unwrap();
    assert_eq!(index.file_count().unwrap(), 0);
}

#[test]
fn recent_notes_come_newest_first() {
    let (_dir, vault) = vault();
    for (name, seconds) in [("stara.md", 100), ("nova.md", 300), ("prostredni.md", 200)] {
        write(&vault, name, "text");
        let file = fs::File::options()
            .write(true)
            .open(vault.root().join(name))
            .unwrap();
        file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
    }
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let recent = index.recent_notes(2).unwrap();
    let paths: Vec<&str> = recent.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(paths, ["nova.md", "prostredni.md"]);
    assert_eq!(recent[0].mtime_ns, 300_000_000_000);
    assert_eq!(index.recent_notes(10).unwrap().len(), 3);
}

#[test]
fn full_text_search_ignores_diacritics_and_case() {
    let (_dir, vault) = vault();
    write(
        &vault,
        "Kůň.md",
        "# Kůň\nPříliš žluťoučký kůň úpěl ďábelské ódy.\n",
    );
    write(&vault, "Jiná.md", "# Jiná\nNic o zvířatech.\n");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);

    let hits = index.search("ZLUTOUC kun", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "Kůň.md");
    assert!(hits[0].snippet.contains('['), "{}", hits[0].snippet);
    assert!(index.search("   ", 10).unwrap().is_empty());
    // Uvozovky ani operátory FTS nesmí rozbít dotaz.
    index.search("\" OR (", 10).unwrap();
}

#[test]
fn reports_progress_and_skips_non_markdown() {
    let (_dir, vault) = vault();
    for n in 0..250 {
        write(&vault, &format!("n{n}.md"), "text");
    }
    write(&vault, "obrazek.png", "x");
    let mut index = Index::open(&vault).unwrap();
    let seen = Mutex::new(Vec::new());
    index
        .sync(&vault, &|p: Progress| seen.lock().unwrap().push(p))
        .unwrap();
    let seen = seen.into_inner().unwrap();
    assert!(seen.iter().all(|p| p.total == 250));
    assert_eq!(seen.iter().map(|p| p.done).max(), Some(250));
    assert_eq!(index.file_count().unwrap(), 250);
}

#[test]
fn indexer_syncs_in_background_and_applies_watcher_events() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "[[b]]");
    write(&vault, "b.md", "x");
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let indexer = Indexer::spawn(&vault, move |event| {
        let _ = tx.lock().unwrap().send(event);
    });
    let wait = |rx: &mpsc::Receiver<IndexEvent>, wanted: fn(&IndexEvent) -> bool| loop {
        let event = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("událost indexu");
        assert!(!matches!(event, IndexEvent::Failed(_)), "{event:?}");
        if wanted(&event) {
            return event;
        }
    };
    let synced = wait(&rx, |e| matches!(e, IndexEvent::Synced(_)));
    assert_eq!(
        synced,
        IndexEvent::Synced(SyncReport {
            added: 2,
            ..SyncReport::default()
        })
    );

    write(&vault, "c.md", "[[a]]");
    indexer.apply(&[
        VaultEvent {
            kind: EventKind::Created,
            path: "c.md".into(),
        },
        VaultEvent {
            kind: EventKind::Modified,
            path: "obrazek.png".into(),
        },
    ]);
    wait(&rx, |e| matches!(e, IndexEvent::Updated(_)));
    drop(indexer);

    let index = Index::open(&vault).unwrap();
    assert_eq!(index.file_count().unwrap(), 3);
    assert_eq!(index.backlinks("a.md").unwrap()[0].path, "c.md");
}

#[test]
fn indexes_the_fixture_vault() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault");
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixtures, dir.path());
    let vault = Vault::open(dir.path()).unwrap();
    let mut index = Index::open(&vault).unwrap();
    let report = sync(&mut index, &vault);
    assert!(report.added >= 10, "{report:?}");
    // [[Samar]] z Odkazy.md vede na Projekty/Samar.md.
    assert!(
        index
            .backlinks("Projekty/Samar.md")
            .unwrap()
            .iter()
            .any(|b| b.path == "Odkazy.md")
    );
    // Relativní odkaz `../Projekty/Samar.md` z Obsidian/Kompatibilita.md (#223).
    assert!(
        index
            .backlinks("Projekty/Samar.md")
            .unwrap()
            .iter()
            .any(|b| b.path == "Obsidian/Kompatibilita.md")
    );
    assert!(
        index
            .backlinks("Archiv/Stará poznámka.md")
            .unwrap()
            .iter()
            .any(|b| b.path == "Obsidian/Kompatibilita.md")
    );
    assert!(index.tasks(false).unwrap().len() >= 25);
    // Windows.md má BOM a CRLF: frontmatter (tag) i úkol se poznají (#212).
    assert!(
        index
            .tags()
            .unwrap()
            .iter()
            .any(|tag| tag.name == "windows")
    );
    assert!(
        index
            .tasks(false)
            .unwrap()
            .iter()
            .any(|task| task.path == "Windows.md" && !task.text.contains('\r'))
    );
}

fn copy_dir(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir_all(&target).unwrap();
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn ignores_symlinked_notes_and_non_ascii_event_paths() {
    let (_dir, vault) = vault();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("tajne.md"), "tajné").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("tajne.md"),
        vault.root().join("odkaz.md"),
    )
    .unwrap();
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    index.update_file("odkaz.md").unwrap();
    assert_eq!(index.file_count().unwrap(), 0);

    // Cesta, která nekončí na hranici znaku, nesmí shodit vlákno indexu.
    let indexer = Indexer::spawn(&vault, |_| {});
    indexer.apply(&[VaultEvent {
        kind: EventKind::Modified,
        path: "ář".into(),
    }]);
}

#[test]
fn ignores_notes_behind_symlinked_folders() {
    let (_dir, vault) = vault();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("tajne.md"), "tajné").unwrap();
    std::os::unix::fs::symlink(outside.path(), vault.root().join("slozka")).unwrap();
    let mut index = Index::open(&vault).unwrap();
    index.update_file("slozka/tajne.md").unwrap();
    assert_eq!(index.file_count().unwrap(), 0);
}

#[test]
fn does_not_block_on_fifo_named_like_a_note() {
    let (_dir, vault) = vault();
    // Bez `unsafe` jde FIFO založit jen příkazem.
    let status = std::process::Command::new("mkfifo")
        .arg(vault.root().join("roura.md"))
        .status()
        .unwrap();
    assert!(status.success());
    let mut index = Index::open(&vault).unwrap();
    index.update_file("roura.md").unwrap();
    assert_eq!(sync(&mut index, &vault).added, 0);
    assert_eq!(index.file_count().unwrap(), 0);
}

#[test]
fn full_text_search_tolerates_typos() {
    let (_dir, vault) = vault();
    write(
        &vault,
        "Kůň.md",
        "# Kůň\nPříliš žluťoučký kůň úpěl ďábelské ódy.\n",
    );
    write(&vault, "Jiná.md", "# Jiná\nNic o zvířatech.\n");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);

    // Chybějící a prohozené písmeno, u dlouhého slova dva překlepy.
    for typo in [
        "zlutoucky",
        "zlutocuky",
        "zltoucky",
        "zlutouckyy",
        "abelske",
    ] {
        let hits = index.search(typo, 10).unwrap();
        assert_eq!(hits.len(), 1, "{typo}");
        assert_eq!(hits[0].path, "Kůň.md");
    }
    // Příliš vzdálené nebo krátké slovo se neopravuje.
    assert!(index.search("zvuk", 10).unwrap().is_empty());
    assert!(index.search("nac", 10).unwrap().is_empty());
}

#[test]
fn typo_tolerance_keeps_exact_hits_first() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "# A\nsamar notes\n");
    write(&vault, "b.md", "# B\nsamor notes\n");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);

    let hits = index.search("samar", 10).unwrap();
    let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
    assert_eq!(paths, ["a.md", "b.md"]);
    assert_eq!(index.search("samar", 1).unwrap().len(), 1);
}

#[test]
fn indexer_answers_only_the_latest_search_of_a_burst() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "# A\nžluťoučký kůň\n");
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let indexer = Indexer::spawn(&vault, move |event| {
        let _ = tx.lock().unwrap().send(event);
    });
    loop {
        let event = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        if matches!(event, IndexEvent::Synced(_)) {
            break;
        }
    }
    indexer.search(1, "zlutoucky", 10);
    indexer.search(2, "zltoucky", 10);
    let mut answers = Vec::new();
    while let Ok(event) = rx.recv_timeout(Duration::from_millis(500)) {
        if let IndexEvent::Found { id, hits } = event {
            answers.push((id, hits.unwrap().len()));
        }
    }
    // Druhé hledání je vždy zodpovězeno; první jen když ho vlákno stihlo před zařazením druhého.
    assert_eq!(answers.last(), Some(&(2, 1)));
}

fn linked_vault() -> (tempfile::TempDir, Vault, Index) {
    let (dir, vault) = vault();
    write(
        &vault,
        "Samar.md",
        "---\naliases: [Notes]\n---\n# Samar\nÚvod\n\n## Cíl\nPoznámkový nástroj ^cil\n\n## Konec\nHotovo\n",
    );
    write(
        &vault,
        "Deník.md",
        "Dnes jsem psal o Samar a [[Samar]] a o notes.\n",
    );
    write(
        &vault,
        "Nápady.md",
        "Zmínka o samar bez odkazu, jinak Samarkand ne. A [[Jiná|Samar]] taky ne.\nA ještě notes.\n",
    );
    write(&vault, "Jiná.md", "# Jiná\n[[Samar#Cíl]] ![[Neexistuje]]\n");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    (dir, vault, index)
}

#[test]
fn outgoing_links_come_with_their_resolved_targets() {
    let (_dir, _vault, index) = linked_vault();
    let out = index.outgoing("Jiná.md").unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].resolved.as_deref(), Some("Samar.md"));
    assert_eq!(out[0].heading.as_deref(), Some("Cíl"));
    assert_eq!(out[1].kind, "embed");
    assert_eq!(out[1].resolved, None);
    assert!(index.outgoing("Neznámá.md").unwrap().is_empty());
}

#[test]
fn outgoing_links_to_attachments_are_resolved_as_files() {
    let (_dir, vault) = vault();
    fs::create_dir_all(vault.root().join("Přílohy")).unwrap();
    fs::write(vault.root().join("Přílohy/logo.svg"), "<svg/>").unwrap();
    write(
        &vault,
        "A.md",
        "![[logo.svg]] ![x](Přílohy/logo.svg) ![[chybí.png]] [[Nic]]\n",
    );
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let out = index.outgoing("A.md").unwrap();
    let resolved: Vec<_> = out
        .iter()
        .map(|link| (link.resolved.as_deref(), link.attachment))
        .collect();
    assert_eq!(
        resolved,
        [
            (Some("Přílohy/logo.svg"), true),
            (Some("Přílohy/logo.svg"), true),
            (None, false),
            (None, false)
        ]
    );
}

#[test]
fn resolve_link_follows_the_same_rules_as_the_index() {
    let (_dir, _vault, index) = linked_vault();
    assert_eq!(
        index.resolve_link("samar").unwrap().as_deref(),
        Some("Samar.md")
    );
    assert_eq!(
        index.resolve_link("Notes").unwrap().as_deref(),
        Some("Samar.md")
    );
    assert_eq!(index.resolve_link("Nikde").unwrap(), None);
}

#[test]
fn relative_markdown_links_resolve_from_the_source_folder() {
    let (_dir, vault) = vault();
    write(&vault, "Projekty/Samar.md", "cíl");
    write(&vault, "Archiv/Samar.md", "jiný");
    write(
        &vault,
        "Projekty/Plán/a.md",
        "[s](../Samar.md) [b](../../Archiv/Samar.md)",
    );
    write(&vault, "Deník/b.md", "[s](../Projekty/Samar.md)");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let back: Vec<String> = index
        .backlinks("Projekty/Samar.md")
        .unwrap()
        .into_iter()
        .map(|b| b.path)
        .collect();
    assert_eq!(back, ["Deník/b.md", "Projekty/Plán/a.md"]);
    assert_eq!(index.backlinks("Archiv/Samar.md").unwrap().len(), 1);
    assert_eq!(
        index
            .resolve_link_from("Projekty/Plán/a.md", "../Samar.md")
            .unwrap()
            .as_deref(),
        Some("Projekty/Samar.md")
    );
}

#[test]
fn unlinked_mentions_skip_linking_notes_links_and_longer_words() {
    let (_dir, _vault, index) = linked_vault();
    let mentions = index.unlinked_mentions("Samar.md", 50).unwrap();
    let paths: Vec<_> = mentions.iter().map(|m| m.path.as_str()).collect();
    // Deník na Samar odkazuje, Jiná také; zbývá jen Nápady (název i alias).
    assert_eq!(paths, ["Nápady.md"]);
    assert!(mentions[0].snippet.contains("samar bez odkazu"));
    assert_eq!(mentions[0].pos, "Zmínka o ".len());
}

#[test]
fn suggests_notes_and_aliases_by_fuzzy_query() {
    let (_dir, _vault, index) = linked_vault();
    let hits = index.suggest_notes("sam", 10).unwrap();
    assert_eq!(hits[0].path, "Samar.md");
    assert_eq!(hits[0].alias, None);
    assert_eq!(hits[0].link, "Samar");
    let by_alias = index.suggest_notes("notes", 10).unwrap();
    assert_eq!(by_alias[0].alias.as_deref(), Some("Notes"));
    assert_eq!(by_alias[0].path, "Samar.md");
    let all = index.suggest_notes("", 10).unwrap();
    assert!(all.len() >= 4);
    assert!(index.suggest_notes("zzzz", 10).unwrap().is_empty());
}

#[test]
fn outline_lists_headings_and_blocks_from_disk() {
    let (_dir, _vault, index) = linked_vault();
    let outline = index.outline("Samar.md").unwrap();
    assert_eq!(outline.headings, ["Samar", "Cíl", "Konec"]);
    assert_eq!(outline.blocks.len(), 1);
    assert_eq!(outline.blocks[0].id, "cil");
    assert_eq!(outline.blocks[0].preview, "Poznámkový nástroj");
    assert_eq!(index.outline("Nikde.md").unwrap(), Default::default());
}

#[test]
fn excerpts_cover_notes_sections_and_blocks() {
    let (dir, _vault, index) = linked_vault();
    let note = index
        .excerpt("Deník.md", "Samar", None, None)
        .unwrap()
        .unwrap();
    assert_eq!(note.path, "Samar.md");
    assert!(
        note.text.starts_with("# Samar"),
        "bez frontmatteru: {note:?}"
    );
    assert!(!note.fragment_missing);

    let section = index
        .excerpt("Deník.md", "Samar", Some("cíl"), None)
        .unwrap()
        .unwrap();
    assert_eq!(section.text, "## Cíl\nPoznámkový nástroj ^cil");
    // Řádek, kterým úryvek v souboru začíná (#281).
    let source = fs::read_to_string(dir.path().join("Samar.md")).unwrap();
    assert_eq!(
        source.lines().nth(section.line),
        section.text.lines().next()
    );
    assert_eq!(source.lines().nth(note.line), note.text.lines().next());

    let block = index
        .excerpt("Deník.md", "Samar", None, Some("cil"))
        .unwrap()
        .unwrap();
    assert_eq!(block.text, "Poznámkový nástroj");
    assert_eq!(block.line, section.line + 1);

    let own = index
        .excerpt("Samar.md", "", Some("Konec"), None)
        .unwrap()
        .unwrap();
    assert_eq!(own.text, "## Konec\nHotovo");

    let missing = index
        .excerpt("Deník.md", "Samar", Some("Nic"), None)
        .unwrap()
        .unwrap();
    assert!(missing.fragment_missing);
    assert!(
        index
            .excerpt("Deník.md", "Nikde", None, None)
            .unwrap()
            .is_none()
    );
}

#[test]
fn indexer_answers_lookups_in_order() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "# A\n[[b]]");
    write(&vault, "b.md", "x");
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let indexer = Indexer::spawn(&vault, move |event| {
        let _ = tx.lock().unwrap().send(event);
    });
    loop {
        let event = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        if matches!(event, IndexEvent::Synced(_)) {
            break;
        }
    }
    indexer.lookup(
        1,
        Lookup::Resolve {
            from: String::new(),
            target: "B".into(),
        },
    );
    indexer.lookup(2, Lookup::Backlinks("b.md".into()));
    indexer.lookup(3, Lookup::Outgoing("a.md".into()));
    let mut answers = Vec::new();
    while answers.len() < 3 {
        if let IndexEvent::Answered { id, answer } =
            rx.recv_timeout(Duration::from_secs(10)).unwrap()
        {
            answers.push((id, answer.unwrap()));
        }
    }
    assert_eq!(answers[0], (1, Answer::Resolved(Some("b.md".into()))));
    assert!(matches!(&answers[1], (2, Answer::Backlinks(b)) if b[0].path == "a.md"));
    assert!(matches!(&answers[2], (3, Answer::Outgoing(o)) if o.len() == 1));
}

#[test]
fn suggestions_use_the_full_path_only_for_ambiguous_names() {
    let (_dir, vault) = vault();
    write(&vault, "Práce/Plán.md", "# Plán");
    write(&vault, "Domov/Plán.md", "# Plán");
    write(&vault, "Jedinečná.md", "x");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let links: Vec<_> = index
        .suggest_notes("", 10)
        .unwrap()
        .into_iter()
        .map(|s| s.link)
        .collect();
    assert!(links.contains(&"Jedinečná".to_owned()), "{links:?}");
    assert!(links.contains(&"Práce/Plán".to_owned()), "{links:?}");
    assert!(links.contains(&"Domov/Plán".to_owned()), "{links:?}");
    assert_eq!(
        index
            .outline_of("Jedinečná.md", "Domov/Plán")
            .unwrap()
            .headings,
        ["Plán"]
    );
    assert_eq!(
        index.outline_of("Jedinečná.md", "").unwrap().headings.len(),
        0
    );
}

#[test]
fn pages_carry_tags_and_properties_and_a_read_only_index_searches() {
    let (_dir, vault) = vault();
    write(
        &vault,
        "Projekty/A.md",
        "---\nstav: rozpracováno\ntags: [projekt]\nlidé: [Eva, Jan]\n---\n# A\nslon #web\n",
    );
    write(&vault, "B.md", "nic");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let pages = index.pages().unwrap();
    assert_eq!(pages.len(), 2);
    let a = pages.iter().find(|p| p.path == "Projekty/A.md").unwrap();
    assert_eq!(a.tags, ["projekt", "web"]);
    assert!(a.props.contains(&("stav".into(), "rozpracováno".into())));
    let people: Vec<&str> = a
        .props
        .iter()
        .filter(|(k, _)| k == "lidé")
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(people, ["Eva", "Jan"]);
    assert!(a.mtime_ns > 0 && a.size > 0);

    let reader = Index::open_read_only(&vault).unwrap();
    assert_eq!(reader.search("slon", 5).unwrap()[0].path, "Projekty/A.md");
    drop(index);
    let empty = tempfile::tempdir().unwrap();
    assert!(Index::open_read_only(&Vault::open(empty.path()).unwrap()).is_err());
}

#[test]
fn link_pairs_list_resolved_links_between_notes_once() {
    let (_dir, vault) = vault();
    write(
        &vault,
        "A.md",
        "[[B]] a znovu [[B]] a [[Neexistuje]] a ![[C]]",
    );
    write(&vault, "B.md", "zpět [[A]]");
    write(&vault, "C.md", "nic");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let pairs = index.link_pairs().unwrap();
    let expected: Vec<(String, String)> = [("A.md", "B.md"), ("A.md", "C.md"), ("B.md", "A.md")]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .to_vec();
    assert_eq!(pairs, expected);
}

/// Dvě spojení k téže databázi, která zapisují současně (indexer na pozadí a jiný zápis), si
/// počkají; dřív to občas skončilo „database is locked“.
#[test]
fn concurrent_connections_wait_instead_of_failing_with_busy() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path()).unwrap();
    for n in 0..60 {
        fs::write(
            dir.path().join(format!("n{n}.md")),
            format!("# {n}\n#tag{n}\n"),
        )
        .unwrap();
    }
    // Databáze už existuje (první otevření dělá jediné spojení, jako při startu aplikace).
    Index::open(&vault).unwrap().sync(&vault, &|_| {}).unwrap();
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let vault = vault.clone();
            std::thread::spawn(move || {
                for _ in 0..3 {
                    let mut index = Index::open(&vault).unwrap();
                    index.sync(&vault, &|_| {}).unwrap();
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
}

fn wait_for(rx: &mpsc::Receiver<IndexEvent>, wanted: fn(&IndexEvent) -> bool) -> IndexEvent {
    loop {
        let event = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("událost indexu");
        assert!(!matches!(event, IndexEvent::Failed(_)), "{event:?}");
        if wanted(&event) {
            return event;
        }
    }
}

fn spawn(vault: &Vault, options: IndexOptions) -> (Indexer, mpsc::Receiver<IndexEvent>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let indexer = Indexer::spawn_with(vault, options, move |event| {
        let _ = tx.lock().unwrap().send(event);
    });
    wait_for(&rx, |e| matches!(e, IndexEvent::Synced(_)));
    (indexer, rx)
}

fn paths(vault: &Vault) -> Vec<String> {
    let index = Index::open(vault).unwrap();
    let mut paths: Vec<String> = index.pages().unwrap().into_iter().map(|p| p.path).collect();
    paths.sort();
    paths
}

#[test]
fn renaming_or_removing_a_folder_updates_the_index() {
    let (_dir, vault) = vault();
    write(&vault, "Projekty/a.md", "[[b]]");
    write(&vault, "Projekty/Pod/b.md", "b");
    write(&vault, "c.md", "[[a]]");
    let (indexer, rx) = spawn(&vault, IndexOptions::default());

    fs::rename(vault.root().join("Projekty"), vault.root().join("Archiv")).unwrap();
    indexer.apply(&[VaultEvent {
        kind: EventKind::Renamed {
            from: "Projekty".into(),
        },
        path: "Archiv".into(),
    }]);
    wait_for(&rx, |e| matches!(e, IndexEvent::Synced(_)));
    assert_eq!(paths(&vault), ["Archiv/Pod/b.md", "Archiv/a.md", "c.md"]);

    fs::remove_dir_all(vault.root().join("Archiv")).unwrap();
    indexer.apply(&[VaultEvent {
        kind: EventKind::Removed,
        path: "Archiv".into(),
    }]);
    wait_for(&rx, |e| matches!(e, IndexEvent::Synced(_)));
    assert_eq!(paths(&vault), ["c.md"]);
}

#[test]
fn excluded_folders_and_node_modules_are_not_indexed() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "- [ ] úkol");
    write(&vault, "Šablony/Den.md", "# {{title}}\n- [ ] ze šablony");
    write(&vault, "web/node_modules/pkg/README.md", "balík");
    write(&vault, "node_modules.md", "poznámka se jménem složky");
    let options = IndexOptions {
        excluded: vec!["Šablony".into()],
    };
    let (indexer, rx) = spawn(&vault, options);
    assert_eq!(paths(&vault), ["a.md", "node_modules.md"]);
    assert_eq!(Index::open(&vault).unwrap().tasks(false).unwrap().len(), 1);

    // Změna voleb: šablony se zase indexují.
    indexer.configure(IndexOptions::default());
    wait_for(&rx, |e| matches!(e, IndexEvent::Synced(_)));
    assert_eq!(paths(&vault), ["a.md", "node_modules.md", "Šablony/Den.md"]);
}

#[test]
fn rebuild_starts_from_an_empty_index() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "a");
    let (indexer, rx) = spawn(&vault, IndexOptions::default());
    indexer.rebuild();
    let synced = wait_for(&rx, |e| matches!(e, IndexEvent::Synced(_)));
    assert_eq!(
        synced,
        IndexEvent::Synced(SyncReport {
            added: 1,
            ..SyncReport::default()
        })
    );
}

#[test]
fn huge_notes_are_read_only_up_to_the_limit() {
    let (_dir, vault) = vault();
    let mut text = "# Obří\n[[začátek]]\n".to_owned();
    text.push_str(&"x".repeat(usize::try_from(MAX_NOTE_BYTES).unwrap()));
    text.push_str("\n[[konec]]\n");
    write(&vault, "obr.md", &text);
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    let targets: Vec<String> = index
        .outgoing("obr.md")
        .unwrap()
        .into_iter()
        .map(|l| l.target)
        .collect();
    assert_eq!(targets, ["začátek"]);
}

#[test]
fn editing_a_note_keeps_links_to_it_and_resolves_its_own() {
    let (_dir, vault) = vault();
    write(&vault, "a.md", "[[b]]");
    write(&vault, "b.md", "b");
    write(&vault, "c.md", "c");
    let mut index = Index::open(&vault).unwrap();
    sync(&mut index, &vault);
    // Úprava b (bez změny seznamu poznámek): odkaz z a na b zůstane vyřešený.
    write(&vault, "b.md", "jiný text [[c]]");
    index.update_file("b.md").unwrap();
    assert_eq!(index.backlinks("b.md").unwrap()[0].path, "a.md");
    assert_eq!(index.backlinks("c.md").unwrap()[0].path, "b.md");
    // Nový alias mění cíle i u ostatních: přepočítá se všechno.
    write(&vault, "d.md", "[[Céčko]]");
    index.update_file("d.md").unwrap();
    write(&vault, "c.md", "---\naliases: [Céčko]\n---\nc");
    index.update_file("c.md").unwrap();
    assert!(
        index
            .backlinks("c.md")
            .unwrap()
            .iter()
            .any(|b| b.path == "d.md")
    );
}

/// Měření pro #224: úprava jedné poznámky ve vaultu s 5000 poznámkami.
/// `cargo test -p samar-index --release --test index -- --ignored --nocapture measure`
#[test]
#[ignore = "měření, ne test"]
fn measure_single_update_in_a_large_vault() {
    let (_dir, vault) = vault();
    for i in 0..5000 {
        write(
            &vault,
            &format!("p{}/n{i}.md", i % 50),
            &format!(
                "# N{i}\n[[n{}]] [[n{}]] [[p{}/n{}]] #tag{}\n- [ ] úkol",
                (i + 1) % 5000,
                (i * 7) % 5000,
                i % 50,
                (i + 3) % 5000,
                i % 20
            ),
        );
    }
    let mut index = Index::open(&vault).unwrap();
    let start = std::time::Instant::now();
    sync(&mut index, &vault);
    println!("úplná synchronizace: {:?}", start.elapsed());
    let start = std::time::Instant::now();
    for round in 0..20 {
        write(&vault, "p0/n0.md", &format!("# N0\n[[n1]] změna {round}"));
        index.update_file("p0/n0.md").unwrap();
    }
    println!("úprava jedné poznámky: {:?} průměrně", start.elapsed() / 20);
}

#[test]
fn two_connections_write_at_once_without_database_is_locked() {
    // Dvě spojení zapisují souběžně (indexer aplikace vedle příkazu nebo testu): zápis čeká
    // na zámek, místo aby hned spadl na „database is locked“.
    let (_dir, vault) = vault();
    for i in 0..40 {
        write(
            &vault,
            &format!("n{i}.md"),
            &format!("# {i}\n[[n{}]] #t\n", i + 1),
        );
    }
    let mut first = Index::open(&vault).unwrap();
    sync(&mut first, &vault);
    let mut second = Index::open(&vault).unwrap();
    std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            for i in 0..20 {
                first.update_file(&format!("n{i}.md")).unwrap();
            }
        });
        let b = scope.spawn(|| {
            for i in 20..40 {
                write(&vault, &format!("n{i}.md"), &format!("# {i} nový\n#u\n"));
                second.update_file(&format!("n{i}.md")).unwrap();
            }
            sync(&mut second, &vault);
        });
        a.join().unwrap();
        b.join().unwrap();
    });
}
