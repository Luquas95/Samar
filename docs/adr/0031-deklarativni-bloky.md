# 0031: Deklarativní bloky se překládají na JS a běží jako `samar-js`; výrazy jsou JS-like

- **Stav:** Přijato
- **Datum:** 2026-11-14

## Kontext

Issue 5.3 chce bloky bez psaní JS: `query` (tabulka, seznam, karty nad indexem jako Dataview),
`progress`, `heatmap`, `button` (příkaz, odkaz, šablona jako Buttons) a pohledy nad poznámkami
(Obsidian Bases: tabulka, karty, filtry, vzorce). Bloky `samar-js` (ADR 0029) a UI prvky
(ADR 0030) už umí stránky, úkoly, tabulky, karty, průběh, heatmapu a tlačítka.

## Zvažované varianty

1. **Vlastní vyhodnocení v Rustu** (dotazovací jazyk nad stránkami, vlastní výrazy), nebo
   **překlad bloku na JS** nad pomocnými funkcemi prelude a běh stejnou cestou jako `samar-js`.
2. **Výrazy** (`where`, `sort`, vzorce, filtry): vlastní parser, nebo **JS-like výrazy**
   vyhodnocené v rozsahu poznámky (`file`, `note`, `formula`, vlastnosti jménem).
3. **Bases**: soubory `.base`, nebo **blok ` ```base `** se stejným YAML (Obsidian Bases
   umí obojí).

## Rozhodnutí

- **Překlad na JS** (varianta 1b, `samar_script::compile`): Rust rozebere blok (DQL, `klíč:
  hodnota`, YAML přes `serde_yaml_ng`) a vytvoří volání `__query`, `__base`, `__progress`,
  `__heatmap`, `__button` se specifikací v JSON. Bloky tak sdílejí vykreslení, cache, přepočet po
  změně dat a kliky. Chyba rozboru se ukáže s řádkem bloku; chyba při běhu bez řádku.
- **JS-like výrazy** (varianta 2b): převod `=` → `==`, `and`/`or`/`not` → `&&`/`||`/`!`,
  odmítnutí znaků mimo výrazy (`;`, `{`, zpětné uvozovky). Výraz se vyhodnotí ve `with`
  s rozsahem: vlastnosti frontmatteru jménem (neznámé jméno = `undefined`), `note`, `file`
  (`name`, `path`, `folder`, `mtime` jako `Date`, `size`, `tags`, `link`, `hasTag()`,
  `inFolder()`, `hasProperty()`), `formula` a `this` (poznámka s blokem).
- **`query`**: `TABLE|LIST|CARDS pole [as "Název"]…`, `FROM "složka" | #tag` (s `and`, `or`, `-`),
  `WHERE`, `SORT pole [asc|desc], …`, `LIMIT n`. Tabulka má první sloupec odkaz na poznámku.
- **`base`** (varianta 3b): `filters` (výraz nebo `and`/`or`/`not`), `formulas`, `views` (`type:
  table | cards`, `name`, `order`, `sort: [{ property, direction }]`, `limit`, `filters`,
  `columns`).
- **`progress`**: `value`, `max`, `label`, `color`, nebo `tasks: složka | this` (hotové/všechny
  úkoly). **`heatmap`**: `source: tasks` (dokončené úkoly podle data) nebo `notes` (poznámky podle
  `property` nebo času změny), `folder`, `tag`, `label`, `color`. **`button`**: `label`,
  `action: command | open | template` a hodnota (`command: daily-note`, `open: Úkoly`,
  `template: schůzka`); šablona se vloží na místo kurzoru (`Action::Template`).
- Řazení textu ignoruje diakritiku a velikost písmen (QuickJS nemá `Intl`).
- Modul `declarative` (závisí na `scripts`) registruje bloky `query`, `base`, `progress`,
  `heatmap`, `button`.

## Důsledky

- Výrazy umí víc než DQL (jakýkoli JS výraz), ale chyba v nich je chyba JS.
- Soubory `.base` se zatím neotevírají; pohled se píše do bloku ` ```base ` v poznámce.
- DQL bez `TASK` (úkoly mají blok `tasks`, ADR 0021). `GROUP BY` a `FLATTEN` přibyly s ADR 0052.
