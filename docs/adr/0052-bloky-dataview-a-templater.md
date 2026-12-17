# 0052: Bloky Dataview z Obsidianu a Templater

- **Stav:** Přijato (2026-12-17)
- **Datum:** 2026-12-17
- **Souvisí:** [0029](0029-bloky-samar-js-quickjs.md), [0031](0031-deklarativni-bloky.md),
  [0050](0050-kompatibilita-s-obsidianem-a-cache-mimo-vault.md), issue #226

## Kontext

Vault z Obsidianu má bloky pluginu Dataview (` ```dataview ` s dotazem DQL a ` ```dataviewjs `
se skriptem nad API `dv.*`) a šablony pluginu Templater (`<% tp… %>`). Samar je dosud ukazoval
jako kód (ADR 0050). Sčítání ve dvou skutečných vaultech (961 a 544 poznámek, jen čtení):

- `dataview`: 3 bloky, jen `LIST`, `TABLE WITHOUT ID`, `FROM`, `WHERE`, `SORT`, `LIMIT`;
  žádné `GROUP BY`, `FLATTEN` ani `TASK`;
- `dataviewjs`: 22 bloků, dohromady jen 8 funkcí (`dv.el`, `dv.pages`, `dv.container`,
  `dv.header`, `dv.current`, `dv.table`, `dv.list`, `dv.fileLink`);
- inline dotazy `= …` a `$= …`: žádné;
- Templater: jeden soubor, `tp.system.suggester`.

Zvažované cesty: jednorázový převodník do bloků Samaru, vrstva kompatibility, nebo nic.

## Rozhodnutí

1. **` ```dataview ` se vykoná jako blok `query`** (ADR 0031) bez přepisování souboru. Vault tak
   zůstane čitelný v Obsidianu i v Samaru. Převodník (původní návrh v #226) by soubory měnil
   a ve vaultu sdíleném s Obsidianem by blok přestal fungovat tam.
   - Klauzule smí být za sebou na jednom řádku (`LIST FROM #a WHERE x SORT y`).
   - `TABLE WITHOUT ID` a `LIST WITHOUT ID` vynechají odkaz na poznámku (platí i pro `query`).
   - `FROM` umí složky s mezerou v uvozovkách, `""` (celý vault), `#tag`, `-`, `and`/`or`
     a závorky.
   - Ve výrazech jsou funkce DQL `contains`, `icontains`, `length`, `lower`, `upper`,
     `startswith`, `endswith`, `date` (`today`, `now`, `yesterday`, `tomorrow`, `RRRR-MM-DD`),
     `default` a `choice` (platí i pro `query`).
   - `WHERE`, `SORT`, `GROUP BY`, `FLATTEN` a `LIMIT` se vykonají v pořadí zápisu, jako
     v Dataview. Po `GROUP BY výraz [AS jméno]` je řádkem skupina s `key` (a `jméno`) a `rows`;
     z `rows` jde vybírat naráz (`rows.file.link`, `length(rows)`). Skupiny jsou seřazené podle
     klíče, tabulka má místo sloupce „Poznámka“ sloupec skupiny. `FLATTEN výraz [AS jméno]` dá
     z pole řádek pro každý prvek; bez `AS` hodnota nahradí samotný výraz (`FLATTEN file.tags`).
     (Doplněno 2026-12-17: původně skončily chybou, vaulty je nepoužívaly.)
   - `TASK`, `CALENDAR` a `FROM [[odkaz]]` skončí chybou s vysvětlením; blok pak ukáže chybu
     místo výsledku.
2. **` ```dataviewjs ` běží jako `samar-js`** (QuickJS, stejné meze času, paměti a žádná síť
   ani zápis, ADR 0029). Před skriptem `__dv()` připraví globální `dv`, tenkou vrstvu nad API
   skriptů:
   - `dv.pages(zdroj)` a `dv.current()`, `dv.page()` vrací stránky ve tvaru Dataview
     (`p.file.name`, `p.file.link`, `p.file.tags` s `#`, `p.file.mtime` jako `Date`,
     vlastnosti frontmatteru jménem) v poli s `where`, `filter`, `map`, `sort(klíč, "desc")`,
     `limit`, `groupBy`, `first`, `last`, `array`;
   - výstup `dv.el`, `dv.header`, `dv.paragraph`, `dv.span`, `dv.list`, `dv.table`,
     `dv.fileLink`, `dv.container.createEl` jde do bloku jako u `ui.*`; HTML ani CSS třídy se
     nevykreslují, `h1`–`h6` je nadpis, ostatní značky text;
   - jiné `dv.*` vyhodí chybu „Samar nepodporuje“ se seznamem podporovaných funkcí.
3. **Templater se nepodporuje.** Šablony Samaru ([ADR 0026](0026-sablony-dvoufazove-vyplneni-a-quickjs.md)) mají vlastní syntaxi; jediný výskyt
   (`tp.system.suggester`) se převede ručně. `<% … %>` zůstává zvýrazněné jako kód (ADR 0050).
4. Bloky patří k modulu **Deklarativní bloky**; s vypnutým modulem jsou kódem s poznámkou.

## Důsledky

- Vault z Obsidianu ukáže dotazy Dataview bez úprav; v Obsidianu se nic nezmění.
- Vrstva `dv.*` pokrývá jen to, co se ve vaultech skutečně používá. Další funkce přibudou
  podle potřeby, chyba v bloku řekne, co chybí.
- Výsledky se mohou v detailech lišit od Dataview (formát dat, řazení bez `Intl`,
  `dv.el` bez HTML).
