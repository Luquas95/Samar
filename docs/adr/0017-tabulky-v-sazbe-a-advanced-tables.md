# 0017: Tabulky zůstávají textem v sazbě, sloupce zarovnává mezera za svislicí; úpravy a vzorce jako Advanced Tables

- **Stav:** Přijato
- **Datum:** 2026-11-11

## Kontext

Issue 2.7 chce nativní vykreslení tabulek, navigaci Tab/Enter s automatickým zarovnáním a přidáváním
a mazáním řádků a sloupců (plugin Advanced Tables), vzorce a vložení tabulky z Excelu, Sheets nebo
LibreOffice (plugin Excel to Markdown Table). Live Preview (ADR 0012) drží jednu sazbu s celým
zdrojem a mění jen atributy řádků; bloky, které se do textu nevejdou (kód, callouty, embedy),
dokreslí widget. Tabulka potřebuje sloupce zarovnané pod sebou, ale formátování v buňkách (tučné,
odkazy, zvýraznění, tagy) by mělo zůstat a klik i výběr v buňkách fungovat.

## Zvažované varianty

1. **Tabulka jako kresba widgetu** (jako embed poznámky): řádky se sbalí a widget nakreslí mřížku
   s textem buněk. Jednoduché, ale buňky by byly prostý text bez formátování a odkazů a výběr
   ani kopírování z vykreslené tabulky by nefungovaly.
2. **Text v sazbě se zarovnáním přes `letter_spacing`**: řádky zůstanou textem, svislice jsou
   průhledné a dostanou mezeru za sebou (cosmic-text přičítá `letter_spacing` k šířce glyfu),
   mezery kolem obsahu buněk mají nulovou šířku. Šířky obsahu se změří ze sazby a mezery se
   dopočítají druhým průchodem. Mřížku dokreslí widget.
3. **Vlastní layout tabulky v editoru** (buňky jako samostatné textové bloky s vlastní sazbou):
   nejvěrnější, ale rozbíjí model jedné sazby, na kterém stojí kurzor, výběr, hledání a undo.

## Rozhodnutí

- **Varianta 2.** `samar_md::table_line` rozebere každý řádek se svislicí (buňky, svislice, escapy
  `\|`, zarovnání oddělovače); zda řádky tvoří tabulku, určí `Styler::table_extent` podle sousedů
  (záhlaví a pod ním oddělovač se stejným počtem buněk, pak souvislé řádky se svislicemi a řádky
  `<!-- TBLFM: … -->`). Svislice aliasu ve wikilinku buňky neodděluje.
- **Zarovnání** (`editor_view/syntax/tables.rs`): po každém stylování se tabulky, jejichž řádky se
  změnily, vysází bez mezer, z glyfů se změří šířka obsahu buněk, spočítají se hranice sloupců
  (obsah + vnitřní okraj) a každá svislice dostane mezeru tak, aby další buňka začínala podle
  zarovnání sloupce (`:--`, `:-:`, `--:`). Záhlaví je tučné, oddělovač se sbalí na čáru, vzorce
  zmizí. Tabulka širší než editor se nezarovná (svislice zůstanou vidět), protože zalomený řádek
  by mřížku rozbil. Kurzor v tabulce ji jako ostatní bloky rozbalí do zdroje, který se sází
  neproporcionálním písmem, aby zarovnání mezerami sedělo i ve zdroji.
- **Úpravy** jsou čisté funkce nad textem řádků (`samar_md::edit_table`, `TableOp`): tabulka se
  přepíše zarovnaná pro neproporcionální písmo (šířka podle `unicode-width`) a vrátí se nový výběr.
  Editor je použije jako jednu úpravu (jedno undo). Tab vybere obsah další buňky (na konci tabulky
  přidá řádek), Shift+Tab předchozí, Enter skočí do stejného sloupce dalšího řádku (na konci přidá
  řádek, na prázdném posledním řádku tabulku opustí). Ostatní úpravy (řádky, sloupce, posun,
  zarovnání sloupce, přepočet vzorců) jsou příkazy palety s akcemi `table-*` v `[keys]` bez výchozí
  zkratky. Mimo tabulku Tab a Enter fungují jako dosud.
- **Vzorce** mají syntaxi Advanced Tables (org-mode) v řádku `<!-- TBLFM: … -->` pod tabulkou:
  `@řádek$sloupec`, `@>`, `@-1`, rozsahy `..`, aritmetika a funkce `sum`, `mean`, `min`, `max`,
  `count`, `round`… Řádek `@1` je záhlaví, oddělovač se nepočítá. Počítá se jen na příkaz
  „Tabulka: přepočítat vzorce“, ne při každém Tabu, aby se nepřepisovaly buňky během psaní.
  Desetinná čárka a mezery v číslech se čtou, výsledek má čárku, když ji tabulka používá.
- **Vložení ze schránky** (Ctrl+V): text s aspoň dvěma řádky se stejným počtem buněk oddělených
  tabulátorem (aspoň dvě) se vloží jako zarovnaná Markdown tabulka (první řádek je záhlaví, buňky
  v uvozovkách smějí obsahovat konec řádku → `<br>`, `|` se escapuje). V bloku kódu se vloží text.
  Ctrl+Shift+V vloží text vždy beze změny. Schránka v Icedu dává jen prostý text, HTML z prohlížeče
  se proto nepřevádí.

## Důsledky

- Formátování, odkazy (Ctrl+klik, ve čtení klik), výběr a kopírování fungují i ve vykreslené tabulce,
  protože je to pořád text sazby.
- Zarovnání stojí jedno vysázení řádků tabulky navíc, a jen když se tabulka změnila nebo změnila
  šířka editoru; psaní mimo tabulky to nezpomalí.
- Řádek bez úvodní svislice (`a | b`) nemůže mít odsazenou první buňku, takže první sloupec může
  být o vnitřní okraj posunutý; tabulky zapsané Samarem úvodní svislici mají vždy.
- Escapovaná svislice aliasu `[[cíl\|alias]]` se teď bere i v indexu (cíl bez `\`) a přepis odkazů
  při přejmenování ji zachová; verze schématu indexu se zvýšila na 3, takže se index jednou
  sestaví znovu.
- Tabulky uvnitř citací a calloutů (`> | a |`) se zatím nevykreslují.
