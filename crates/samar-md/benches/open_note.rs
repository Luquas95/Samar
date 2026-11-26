//! Otevření poznámky: rozebrání Markdownu a zvýraznění všech řádků (to, co se spočítá, než se
//! poznámka ukáže). Cíl: 1 snímek (16 ms) i u dlouhé poznámky. Spuštění: `cargo bench -p samar-md`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use samar_md::{State, analyze_line, parse};

fn note(lines: usize) -> String {
    let mut text = String::from("---\ntags: [projekt, test]\naliases: [Ukázka]\n---\n# Ukázka\n\n");
    for i in 0..lines {
        text.push_str(&match i % 10 {
            0 => format!("## Nadpis {i}\n"),
            1 => format!("- [ ] Úkol {i} 📅 2026-12-01 ⏫ #tag{}\n", i % 7),
            2 => format!("> [!note] Poznámka {i}\n"),
            3 => "```rust\nfn main() { println!(\"ahoj\"); }\n```\n".to_owned(),
            _ => format!(
                "Řádek {i}: příliš žluťoučký kůň úpěl ďábelské ódy, **tučně**, *kurzívou*, ==zvýrazněno== a [[Odkaz {}]].\n",
                i % 50
            ),
        });
    }
    text
}

fn highlight_all(text: &str) -> usize {
    let mut state = State::default();
    let mut segments = 0;
    for (i, line) in text.lines().enumerate() {
        let (marks, next) = analyze_line(line, state, i == 0);
        segments += marks.segments.len();
        state = next;
    }
    segments
}

fn open_note(c: &mut Criterion) {
    for lines in [200, 10_000] {
        let text = note(lines);
        c.bench_function(&format!("parse poznámky ({lines} řádků)"), |b| {
            b.iter(|| black_box(parse(black_box(&text))));
        });
        c.bench_function(
            &format!("zvýraznění poznámky ({lines} řádků)"),
            |b| {
                b.iter(|| black_box(highlight_all(black_box(&text))));
            },
        );
    }
}

criterion_group!(benches, open_note);
criterion_main!(benches);
