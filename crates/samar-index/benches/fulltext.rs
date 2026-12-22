//! Fulltext nad 1000 poznámkami (cíl: pod 50 ms, viz interní dokument Architektura).
//! Spuštění: `cargo bench -p samar-index --bench fulltext`.
#![allow(clippy::expect_used, reason = "benchmark")]

use std::fs;
use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use samar_core::Vault;
use samar_index::Index;

const NOTES: usize = 1000;

fn note(n: usize) -> String {
    let mut text = format!("---\ntags: [projekt/{}]\n---\n# Poznámka {n}\n\n", n % 20);
    for p in 0..12 {
        text.push_str(&format!(
            "Odstavec {p} o příliš žluťoučkém koni číslo {} a jeho {} přátelích v lese.\n\n",
            (n * 7 + p) % 997,
            (n * 13 + p) % 389
        ));
    }
    text
}

fn bench(c: &mut Criterion) {
    let dir = tempfile::tempdir().expect("dočasná složka");
    let vault = Vault::open(dir.path()).expect("vault");
    for n in 0..NOTES {
        let sub = dir.path().join(format!("Složka {}", n % 25));
        fs::create_dir_all(&sub).expect("složka");
        fs::write(sub.join(format!("Poznámka {n}.md")), note(n)).expect("poznámka");
    }
    let mut index = Index::open(&vault).expect("otevření");
    index.sync(&vault, &|_| {}).expect("indexace");

    let mut group = c.benchmark_group("fulltext");
    group
        .sample_size(30)
        .measurement_time(Duration::from_secs(5));
    for query in [
        "kun",
        "žluťoučkém koni",
        "poznámka 500",
        "přátelích lese",
        "kunn",
    ] {
        group.bench_function(format!("hledání „{query}“"), |b| {
            b.iter(|| black_box(index.search(black_box(query), 20).expect("hledání")));
        });
    }
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
