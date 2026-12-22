//! Studený start indexu u vaultu s 1000 poznámkami (cíl: pod 300 ms, viz interní dokument Architektura).
//!
//! - `cold_start`: otevření existujícího indexu a porovnání mtime + velikost, nic se nemění;
//! - `cold_start_10_changed`: totéž, když se mezitím změnilo 10 poznámek;
//! - `full_build`: sestavení indexu od nuly (po smazání cache).
#![allow(clippy::expect_used, reason = "benchmark")]

use std::fs;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use samar_core::Vault;
use samar_index::Index;

const NOTES: usize = 1000;

fn note(n: usize) -> String {
    let mut text = format!(
        "---\ntags: [projekt/{}]\naliases: [Poznámka {n}]\n---\n# Poznámka {n}\n\n",
        n % 20
    );
    for p in 0..12 {
        text.push_str(&format!(
            "Odstavec {p} o příliš žluťoučkém koni #tag{} s odkazem [[Poznámka {}]] a [[Projekty/Poznámka {}|alias]].\n\n",
            p % 7,
            (n * 7 + p) % NOTES,
            (n * 13 + p) % NOTES
        ));
    }
    text.push_str("- [ ] Úkol 📅 2026-11-01 ⏫\n- [x] Hotovo ✅ 2026-10-22\n");
    text
}

fn make_vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().expect("dočasná složka");
    let vault = Vault::open(dir.path()).expect("vault");
    for n in 0..NOTES {
        let sub = dir.path().join(format!("Složka {}", n % 25));
        fs::create_dir_all(&sub).expect("složka");
        fs::write(sub.join(format!("Poznámka {n}.md")), note(n)).expect("poznámka");
    }
    (dir, vault)
}

fn bench(c: &mut Criterion) {
    let (dir, vault) = make_vault();
    Index::open(&vault)
        .and_then(|mut index| index.sync(&vault, &|_| {}))
        .expect("první indexace");

    let mut group = c.benchmark_group("index");
    group
        .sample_size(20)
        .measurement_time(Duration::from_secs(5));
    group.bench_function("cold_start", |b| {
        b.iter(|| {
            let mut index = Index::open(&vault).expect("otevření");
            index.sync(&vault, &|_| {}).expect("sync")
        });
    });
    group.bench_function("cold_start_10_changed", |b| {
        b.iter_batched(
            || {
                for n in 0..10 {
                    let path = dir
                        .path()
                        .join(format!("Složka {}/Poznámka {n}.md", n % 25));
                    fs::write(path, note(n + NOTES)).expect("změna");
                }
            },
            |()| {
                let mut index = Index::open(&vault).expect("otevření");
                index.sync(&vault, &|_| {}).expect("sync")
            },
            criterion::BatchSize::PerIteration,
        );
    });
    group.sample_size(10).bench_function("full_build", |b| {
        b.iter_batched(
            || {
                for suffix in ["", "-wal", "-shm"] {
                    let _ =
                        fs::remove_file(vault.cache_dir().join(format!("index.sqlite{suffix}")));
                }
            },
            |()| {
                let mut index = Index::open(&vault).expect("otevření");
                index.sync(&vault, &|_| {}).expect("sync")
            },
            criterion::BatchSize::PerIteration,
        );
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
