# 0012: Live Preview skrývá syntaxi atributy řádku v jedné sazbě

- **Stav:** Přijato
- **Datum:** 2026-10-27

## Kontext

Issue 2.2 žádá Live Preview: mimo řádek s kurzorem se skrývá syntaxe (`**`, `#`, hranaté závorky),
obrázky a bloky se vykreslují na místě a na klik se rozbalí do zdroje. Editor (ADR 0005) kreslí jeden
`cosmic-text` Buffer přes `fill_raw`; text v sazbě odpovídá modelu znak po znaku, na tom stojí kurzor,
výběr, hledání, více kurzorů i IME.

## Zvažované varianty

1. **Zobrazený text ≠ zdroj**: sazba obsahuje text bez značek a drží se mapování zobrazený text ↔ zdroj.
   Každá úprava, kurzor, výběr i hledání musí přes mapování.
2. **Vlastní sazba po blocích**: každý blok má vlastní Buffer a mezi nimi se kreslí widgety. Nejvíc práce,
   rozbíjí výběr přes bloky a zalamování.
3. **Jedna sazba, skrytí atributy řádku**: sazba dál obsahuje celý zdroj. Skrývaný úsek dostane
   zanedbatelnou velikost písma (`Attrs::metrics`, `cosmic-text` ji respektuje po glyfech) a průhlednou
   barvu, takže zabírá nulovou šířku. Řádky s kurzorem nebo výběrem ukážou zdroj. Výšku řádku určuje
   největší `line_height` jeho glyfů, takže nadpis a rezervované místo pro widget jsou také jen atributy.

## Rozhodnutí

Varianta 3. Model, kurzor, výběr, hledání i undo zůstávají beze změny, protože index v sazbě je index
ve zdroji. Skrývání je jen vzhled řádku, počítá ho `samar-md` (`LineMarks::hidden`) a do sazby ho přenáší
`Styler` v `samar-app`. Blokové widgety (obrázky, čára, kód, frontmatter, callouty) rezervují výšku řádku
a kreslí se jako překryv nad sazbou; víceřádkové bloky mají první řádek vysoký a ostatní nízké.

## Důsledky

- Kurzor nikdy neleží na skrytém znaku, protože řádek s kurzorem ukazuje celý zdroj. Klik do vykresleného
  řádku trefí znak pod myší ve vykresleném rozložení a řádek se pak rozbalí; text se může posunout.
- Změna aktivních řádků znovu sází jen tyto řádky, psaní zůstává nezávislé na délce dokumentu.
- Skrytý úsek není nikdy nulové šířky přesně, ale zlomek bodu; zalamování řádků to nemění znatelně.
- Pokud by se ukázalo, že vykreslování glyfů o velikosti 0,01 dělá potíže na některém rendereru,
  vrátí se rozhodnutí k variantě 1 jen pro skrývání (vzhled řádků by zůstal).
