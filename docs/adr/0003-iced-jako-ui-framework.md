# 0003: Iced jako UI framework

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Potřebujeme nativní Rust UI pro Linux s výhledem na Android a s plnou kontrolou nad
kreslením textu, protože editor s Live Preview je vlastní (viz [0005](0005-vlastni-editor.md)).

## Zvažované varianty

1. GTK4 (gtk4-rs + Relm4): nejvíc nativní na Linuxu, skutečné CSS, GtkSourceView; Android prakticky ne
2. Iced (+ cosmic-text): čistý Rust, GPU, používá ho desktop COSMIC; Android zatím nezralý
3. GPUI (Zed): nejrychlejší text; bez Androidu, API vázané na Zed
4. Slint: oficiální Android; slabé nízkoúrovňové kreslení textu
5. Makepad: dobrý Android; malá komunita, slabá dokumentace

## Rozhodnutí

Varianta 2, Iced. Sazbu textu řeší cosmic-text.

## Důsledky

- Na Iced smí záviset jen crate `samar-app`, zbytek je čistá logika. Tím je UI vrstva vyměnitelná,
  pokud by se Android na Iced ukázal jako neschůdný.
- Editor je vlastní widget nad Iced canvasem a cosmic-text.
- Iced zatím nemá stabilní 1.0 API, takže s aktualizacemi počítáme jako s průběžnou prací.
