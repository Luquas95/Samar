# 0016: Zvýraznění kódu přes syntect po řádcích, barvy z palety motivu, ini/toml/env vlastním lexerem

- **Stav:** Přijato
- **Datum:** 2026-11-08

## Kontext

Issue 2.6 žádá zvýraznění syntaxe v blocích kódu (bash, yaml, js, html, rust, php, ini, env…),
tlačítko „kopírovat“ a Ctrl+K, který vloží blok kódu. Zvýrazňování v editoru (ADR 0005, 0012) se
počítá po řádcích a mezi řádky se přenáší jen malý stav, takže po úpravě stačí přepočítat změněné
řádky (`Highlighter`). Zvýraznění kódu musí do tohoto modelu zapadnout, jinak by psaní v dlouhé
poznámce zpomalilo. Architektura (`docs/ARCHITECTURE.md`) nechávala volbu mezi tree-sitterem a syntectem.

## Zvažované varianty

1. **tree-sitter**: přesný syntaktický strom, ale každý jazyk je zvláštní crate s gramatikou
   v C (potřebuje překladač C, na Androidu další práce), parsuje se po celém bloku a přírůstkový
   přepočet po řádcích neumí. Pro obarvení klíčových slov a řetězců je to zbytečně těžké.
2. **syntect** (MIT) s regulárními výrazy `fancy-regex` (čisté Rust, bez `onig`): gramatiky ve formátu
   Sublime, parser běží po řádcích a jeho stav (`ParseState`) jde klonovat a porovnávat, což přesně
   odpovídá `Highlighter`. Vestavěný balík (asi 370 kB) má bash, yaml, javascript, html, rust, php,
   json, python, css, sql, markdown a další.
3. **Vlastní lexery pro všechno**: žádná závislost, ale psát a udržovat gramatiky desítek jazyků.

## Rozhodnutí

- **syntect** s `default-features = false` a vlastnostmi `parsing`, `default-syntaxes`,
  `regex-fancy`. Žádný C kód, žádné načítání motivů ani YAML (`yaml-load`, `plist`) a nic se nečte
  z disku. Všechny závislosti jsou MIT nebo Apache-2.0.
- **Stav bloku** je `samar_md::Code`: `ParseState` a zásobník scope za `Arc`, takže klonování stavu
  mezi řádky je levné a srovnání (konec přepočtu, když se stav nezměnil) jde po hodnotě.
  `highlight::State::Fence` ho nese vedle znaku a délky ohrady, proto `State` už není `Copy`.
  Jazyk se pozná z informačního řetězce ohrady (` ```rust title="x" `); neznámý jazyk nebo žádný
  zůstane nezvýrazněný a má barvu `code` jako dosud.
- **Zvýraznění vrací jen druh úseku** (`Token`: klíčové slovo, funkce, typ, konstanta, číslo, řetězec,
  komentář, operátor, vlastnost, proměnná), ne barvu. Scope syntectu se mapují na druhy tabulkou
  předpon (`code.rs`, první shoda od nejhlubšího scope). Barvy skládá aplikace z `[highlight]` v
  `theme.toml` (fialová klíčová slova, modrá funkce, azurová typy, oranžová čísla a konstanty,
  zelená řetězce, žlutá vlastnosti, růžová proměnné; komentáře a operátory `muted`), takže
  motiv se nerozšiřuje o nové klíče a barvy jdou změnit paletou.
- **ini, toml a env** balík syntectu nezná. Mají vlastní řádkový lexer bez stavu (`code/config.rs`):
  sekce, klíče, hodnoty, řetězce, čísla, logické hodnoty, komentáře `#` a `;`, `$PROMĚNNÁ`.
  Víceřádkové řetězce toml se neřeší. `ts`, `tsx`, `jsx` používají gramatiku javascriptu (balík
  TypeScript nemá), `php` začíná rovnou v kódu („PHP Source“), takže `<?php` není nutné.
- **Řádky delší než 4000 bajtů** se nezvýrazňují (a stav parseru se nemění), aby jedna obří řádka
  nezdržela psaní.
- **Hlavička bloku** v Live Preview a čtení: úvodní ohrada se přestane sbalovat na odsazení a ukáže
  jazyk vlevo a tlačítko „Kopírovat“ vpravo (`Decor::Copy`). Klik zapíše kód bloku bez ohrad do
  schránky (`EditorState::code_text`), tlačítko do další akce ukazuje „Zkopírováno“. Klik nepřesune
  kurzor a funguje i v režimu čtení. Kurzor, který vstoupí do bloku, ho jako dosud rozbalí do zdroje.
- **Ctrl+K** (`Editor::insert_code_block`, jedno undo): bez výběru vloží prázdný blok na prázdný řádek
  (jinak pod aktuální řádek) a kurzor dá dovnitř, s výběrem obalí ohradami vybrané řádky a výběr
  nechá na původním textu. Zkratka je zatím pevná jako ostatní editační zkratky v `key_action`.

## Důsledky

- Zvýraznění kódu je přírůstkové jako zbytek Markdownu; změna uvnitř bloku přepočítá jen řádky,
  dokud se stav parseru mění.
- Zvýrazněný kód má obyčejný text barvy editoru, nezvýrazněný barvu `code`; bloky bez jazyka tedy
  vypadají jako dřív.
- Binárka naroste o balík syntax (asi 370 kB) a regex knihovnu. Balík se načte líně při prvním bloku
  se známým jazykem, ne při startu.
- Gramatiky v balíku jsou ze starší verze Sublime (např. bez TypeScriptu a TOML); chybějící jazyky
  jdou doplnit vlastním lexerem po vzoru `code/config.rs`.
- Tlačítko „kopírovat“ zvětšuje úvodní ohradu na výšku řádku, takže šipka dolů nad blokem teď
  nejdřív zastaví na ní (a ukáže zdroj bloku), místo aby ji přeskočila.

## Doplněk 2026-12-17

Ctrl+K už není pevná zkratka: je to akce `code-block` v mapě kláves (`DEFAULTS`
v `samar-app/src/app/keys.rs`), jde přepsat v `[keys]` a platí i s fokusem v editoru (#213).
Totéž platí pro ostatní editační příkazy (#214).
