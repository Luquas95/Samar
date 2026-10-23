//! Psaní v dokumentu s 10 000 řádky (roadmapa 0.3). Spuštění: `cargo bench -p samar-editor`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use samar_editor::{Editor, Movement};

fn document(lines: usize) -> String {
    (0..lines)
        .map(|i| {
            format!("Řádek {i}: příliš žluťoučký kůň úpěl ďábelské ódy, **tučně** a [[odkaz]].\n")
        })
        .collect()
}

fn typing(c: &mut Criterion) {
    let text = document(10_000);

    c.bench_function("psaní uprostřed 10 000 řádků (znak + drain)", |b| {
        let mut editor = Editor::new(&text);
        editor.set_selection(text.len() / 2, text.len() / 2);
        b.iter(|| {
            editor.insert(black_box("ž"));
            black_box(editor.drain_line_edits());
        });
    });

    c.bench_function("psaní + undo uprostřed 10 000 řádků", |b| {
        let mut editor = Editor::new(&text);
        editor.set_selection(text.len() / 2, text.len() / 2);
        b.iter(|| {
            editor.insert(black_box("x"));
            editor.undo();
            black_box(editor.drain_line_edits());
        });
    });

    c.bench_function("pohyb o řádek dolů na 10 000 řádcích", |b| {
        let mut editor = Editor::new(&text);
        b.iter(|| {
            editor.move_cursor(black_box(Movement::Down), false);
        });
    });

    c.bench_function("načtení dokumentu s 10 000 řádky", |b| {
        b.iter(|| Editor::new(black_box(&text)));
    });
}

criterion_group!(benches, typing);
criterion_main!(benches);
