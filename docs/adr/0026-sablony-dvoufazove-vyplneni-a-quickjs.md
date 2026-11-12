# 0026: Šablony se vyplňují ve dvou fázích, JS v šabloně běží v QuickJS, šablona podle složky v `[[templates.rule]]`

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

Issue 4.1 chce šablony v `.samar/templates/` s proměnnými (`{{title}}`, `{{date:FORMAT}}`…),
otázky (`{{prompt:…}}`, `{{select:a|b|c}}`), JS v šabloně, automatickou šablonu podle složky
a vložení šablony do existující poznámky. Obsidian to řeší pluginy Templates a Templater
(JS s plným přístupem k aplikaci). ADR 0006 vybralo QuickJS (`rquickjs`) pro skripty
v poznámkách, ale runtime (fáze 5) ještě neexistuje.

## Zvažované varianty

1. **Otázky:** ptát se během vyplňování (zpětné volání z rendereru do UI), nebo **dvě fáze**:
   nejdřív zjistit otázky, pak vyplnit s odpověďmi.
2. **JS:** odložit `{{js:…}}` do fáze 5, nebo **minimální runtime hned** (vyhodnocení výrazu
   s několika globálními proměnnými) s API, které fáze 5 rozšíří.
3. **Formát data:** `strftime` (`%Y-%m-%d`), nebo **tokeny moment.js** (`YYYY-MM-DD`), které
   znají šablony a denní poznámky Obsidianu.
4. **Šablona podle složky:** vlastnost ve frontmatteru složky, nebo **pravidla v `config.toml`**
   jako `[[editor.rule]]`.

## Rozhodnutí

- **Dvě fáze** (varianta 1b, `samar_template::{questions, render}`): `questions` vrátí otázky
  v pořadí výskytu (stejná otázka jen jednou), aplikace ukáže dialog (pole pro `prompt`, výběr
  pro `select`) a `render` vyplní šablonu s odpověďmi a vrátí text, pozici `{{cursor}}` a chyby
  skriptů. Bez otázek se šablona vyplní hned. Neznámá značka zůstane v textu.
- **QuickJS hned** (varianta 2b, `samar_script::eval_to_string`): skript je výraz nebo příkazy,
  výsledkem je hodnota posledního převedená na text. Globální proměnné `title`, `folder`,
  `path`, `date`, `time`, `here` a `answers`. Bez modulů `std`/`os`, tedy bez disku a sítě;
  limit 1 s a 32 MB na skript a 2 s na všechny skripty jedné šablony. Chyba skriptu nechá místo
  prázdné a ohlásí se ve stavovém řádku.
- **Tokeny moment.js** (varianta 3b, `samar_template::format_date`): `YYYY`, `MM`, `DD`, `dddd`,
  `MMMM` (česky, po dni ve 2. pádě), `W`/`WW` (ISO týden), `GGGG`, `HH`, `mm`…, text
  v `[hranatých závorkách]` se nepřekládá. Stejný formát použijí denní poznámky.
- **Pravidla v `config.toml`** (varianta 4b): `[templates] folder` (výchozí `.samar/templates`),
  `default` (šablona nové poznámky bez pravidla) a `[[templates.rule]]` s `folder` nebo `pattern`
  a `template`; platí první pravidlo, které sedí. Šablona se použije jen u poznámky založené
  v aplikaci (strom, paleta), ne u souboru, který vznikl jinak.
- **Modul `templates`** (ADR 0009): příkaz „Šablona: vložit do poznámky…“ (`template-insert`)
  otevře výběr šablon a vloží vyplněný text na místo kurzoru jako jednu úpravu; volby
  `templates.folder` a `templates.default` v sekci Šablony okna Nastavení.
- Složka šablon ani šablona nesmí vést mimo vault (symbolické odkazy se přeskakují).

## Důsledky

- Šablony z Obsidianu (core Templates) fungují beze změny; šablony Templateru (`<% tp… %>`) ne.
- Zrušení dialogu u nové poznámky nechá poznámku prázdnou (už je založená).
- Skripty v šabloně běží na vlákně UI; limity drží nejhorší případ na 2 s.
- Fáze 5 rozšíří `samar-script` o API `vault`, `ui`… a šablony ho dostanou také.
