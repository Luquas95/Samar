# 0043: Konce řádků CRLF a BOM: normalizace při čtení, zachování při uložení

- **Stav:** Přijato (2026-12-15)
- **Datum:** 2026-12-15
- **Souvisí:** [0004](0004-soubory-jako-zdroj-pravdy.md), issue #212

## Kontext

Poznámky z Windows (Poznámkový blok, starší Obsidian, synchronizace) mají konce řádků `\r\n` a někdy
BOM (`EF BB BF`) na začátku. Samar text načítal beze změny:

- `\r` zůstal součástí řádku v bufferu editoru: End skočil za něj, Enter vkládal jen `\n`, takže
  vznikaly smíšené konce řádků, a Enter na prázdné odrážce seznam neukončil;
- BOM na začátku zabránil rozpoznání frontmatteru i nadpisu na prvním řádku (parser, index);
- linter převáděl konce řádků potichu.

## Rozhodnutí

Editor, parser, index i úpravy souborů (přepnutí úkolu v jiné poznámce) pracují vždy s textem
**bez BOM a s konci řádků `\n`**. Podobu souboru si pamatuje `NoteSession` (`samar_core::TextFormat`:
`bom`, `crlf`) a **při uložení ji vrátí**. Soubor z Windows tak zůstane souborem z Windows a v diffu
(git, synchronizace) se změní jen to, co uživatel upravil.

- Soubor se smíšenými konci platí za CRLF, má-li `\r\n` aspoň tolik jako samotných `\n`. Po
  uložení má jednotné konce (převod se týká jen menšinových řádků).
- Samotné `\r` (starý Mac OS) se nepřevádí.
- Soubor, který není v UTF-8, se neotevře, chyba říká proč a jak ho převést. Odhadování kódování
  (cp1250, Latin-2) by mohlo soubor při uložení poškodit.

## Zvažované varianty

1. **Převést při načtení a uložit jako `\n`, uživateli to oznámit.** Jednodušší, ale každé otevření
   a uložení přepíše celý soubor (diff přes všechny řádky, konflikty v synchronizaci), i když se
   změnil jeden znak.
2. **Nechat `\r` v bufferu a naučit ho editor.** Každá funkce (pohyb, seznamy, tabulky, parser)
   by musela `\r` brát v úvahu. Zdroj chyb bez užitku pro uživatele.
3. **Normalizovat při čtení a zachovat při uložení (zvoleno).**

## Důsledky

- `NoteSession::open` a `reload` vrací normalizovaný text, `save` zapisuje v původní podobě; otisk
  pro detekci cizí změny se počítá z bajtů na disku.
- Index (`samar-index`) a embedy čtou přes `samar_core::normalized`.
- Ukázka `fixtures/vault/Windows.md` má BOM a CRLF; `.gitattributes` ji drží beze změny (`-text`).
