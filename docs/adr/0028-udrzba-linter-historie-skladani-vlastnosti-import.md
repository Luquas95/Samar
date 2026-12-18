# 0028: Údržba: Linter při Ctrl+S, historie verzí v `.samar/history`, skládání poznámek, hromadné vlastnosti a import přes šablony

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

Issue 4.3 chce nahradit pluginy Linter (pravidla v `config.toml`, formátování při uložení),
MetaEdit (rychlá a hromadná změna frontmatteru), Note composer (sloučit poznámky, extrahovat
výběr), File recovery (lokální historie verzí) a JSON/CSV Importer (záznamy → poznámky podle
šablony). Samar ukládá automaticky po sekundě bez psaní (ADR 0004) a nemá ruční ukládání.

## Zvažované varianty

1. **Kdy formátovat:** při automatickém uložení, při opuštění poznámky, nebo **při Ctrl+S**.
   Automatické ukládání by měnilo text pod kurzorem během psaní (smazaná mezera na konci
   řádku po sekundě pauzy).
2. **Kam historii:** do indexu (SQLite), nebo **soubory `.samar/history/<cesta>/<čas>.md`**.
3. **Sloučení:** jen připojit text, nebo **připojit tělo, doplnit chybějící vlastnosti,
   přesměrovat odkazy a zdroj smazat do koše** (jako Note composer).
4. **Import:** vlastní mapování sloupců, nebo **šablony** (ADR 0026) s novou značkou
   `{{field:sloupec}}`.

## Rozhodnutí

- **Linter** (`samar_md::lint`, modul `linter`): pravidla `[linter]` `trailing-spaces`
  (dvě mezery = zalomení zůstanou), `max-blank-lines`, `heading-blank-lines`, `list-marker`,
  `final-newline`, `modified-property` (čas úpravy ve frontmatteru, jen když se poznámka
  změnila). Frontmatter, bloky kódu a matematiky se nemění. Výsledek nese mapu řádků, takže kurzor
  zůstane na svém řádku. Nová zkratka **Ctrl+S** (`save`, jádro) uloží hned a s `on-save = true`
  poznámku předtím upraví (varianta 1c); příkaz `lint-note` upraví kdykoli. Úprava je jedna
  změna v editoru (Ctrl+Z ji vrátí).
- **Historie verzí** (`samar_core::history`, modul `history`): při každém uložení z editoru vznikne
  kopie, nejvýš jednou za `[history] interval` minut a jen když se text liší; první uložení zachová
  i obsah před ním. Kopie starší než `keep-days` se mažou (poslední zůstává). Příkaz
  `history-restore` ukáže verze v okně palety a vybraná nahradí text jako jedna úprava.
  Cesta do historie nesmí vést přes symbolický odkaz. Přejmenování poznámky historii nepřenáší.
- **Skládání poznámek** (modul `note-composer`): `note-merge` připojí tělo otevřené poznámky
  na konec vybrané, doplní vlastnosti, které cíl nemá, přesměruje odkazy
  (`samar_index::retarget_links`, nejkratší zápis cíle; `#nadpis`, `^blok` a alias zůstanou)
  a zdroj smaže do koše. `note-extract` založí ze výběru poznámku ve stejné složce (název
  předvyplní první nadpis výběru) a výběr nahradí `[[odkazem]]`.
- **Úprava vlastností** (modul `meta-edit`): dialog s rozsahem (otevřená poznámka, její složka,
  poznámky s tagem včetně podtagů, celý vault) a operací (nastavit, přejmenovat klíč, odebrat).
  Mění jen řádky klíče (funkce z ADR 0019); typ hodnoty se drží stávající hodnoty, jinak se
  odhadne (zaškrtávátko, číslo, datum, text). Dialog ukazuje počet zasažených poznámek
  a klíče otevřené poznámky k rychlému výběru.
- **Import** (`samar_core::import`, modul `importer`): CSV s hlavičkou (oddělovač `,`, `;` nebo
  tabulátor podle hlavičky, BOM se ignoruje) nebo JSON (pole objektů, nebo objekt s jedním polem).
  Každý záznam = poznámka ve zvolené složce; název je šablona (výchozí `{{field:název}}` podle
  sloupce title/název/name, jinak první), obsah ze šablony s `{{field:…}}` a JS (`answers`).
  Bez šablony se sloupce zapíšou jako vlastnosti. Existující poznámky se přeskočí, znaky
  nepovolené v názvu se nahradí. Relativní cesta k souboru se bere od kořene vaultu.
- Dialogy se zaměřují až v dalším kroku (`Message::Focus`), protože fokus nastavený ve stejném
  kroku, kdy se zavírá paleta, se ztratil (týkalo se i „Nová poznámka“ z palety).

## Důsledky

- Formátování neběží samo; kdo chce automatiku, dá `on-save = true` a ukládá Ctrl+S.
- Historie zabírá místo ve vaultu (`.samar/history`), dá se smazat kdykoli.
- Sloučení a hromadné úpravy zapisují soubory přímo (bez undo v editoru); sloučený zdroj je v koši.

## Doplněk 2026-12-17

- **Historie při přejmenování:** věta „Přejmenování poznámky historii nepřenáší“ neplatí.
  Při přejmenování a přesunu poznámky i složky jde historie s ní (`samar_core::history::move_history`,
  volá ho `Workspace` po přesunu, #225). Úklid historie má navíc strop `[history] max-mb`
  a historii smazaných poznámek ukazuje pohled „Smazané a historie“.
- **Hromadné úpravy** (sloučení, úprava vlastností ve víc poznámkách) mají od
  [ADR 0048](0048-hromadne-operace-nahled-a-vraceni.md) náhled, atomický zápis, verzi v historii
  a příkaz „Vrátit poslední hromadnou operaci“.
- **Skládání poznámek** umí jen sloučení a extrakci výběru; rozdělení poznámky v kódu není.

## Doplněk 2026-12-18

Pravidla Linteru nahradila pravidla markdownlint s jeho výchozími hodnotami, viz
[ADR 0054](0054-linter-podle-markdownlint.md). Klíče `trailing-spaces`, `max-blank-lines`,
`heading-blank-lines`, `list-marker`, `final-newline` a `modified-property` platí dál;
`list-marker` má nově výchozí hodnotu `consistent` (dřív neměnit).
