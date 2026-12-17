# Vault z Obsidianu

Samar otevře vault z Obsidianu beze změny. Ze souboru `.obsidian/app.json` jen čte (nikdy do něj
nezapisuje) složku příloh, umístění nových poznámek a tvar nových odkazů (wikilink nebo Markdown;
nejkratší, relativní nebo absolutní cesta). Vlastní volby v Nastavení → Soubory mají přednost.

## Relativní odkazy

Odkazy zapsané relativně k poznámce se rozpoznají a při přesunu souboru zůstanou relativní:

- [Samar](../Projekty/Samar.md)
- [[../Archiv/Stará poznámka]]
- [Úvod do odkazů](<../Odkazy.md>)

## Bloky pluginů

Bloky Dataview se vykreslí beze změny souboru (modul Deklarativní bloky). Dotaz DQL běží jako
blok `query`, klauzule smí být i za sebou na jednom řádku:

```dataview
TABLE file.mtime AS "Změněno"
FROM "Projekty"
SORT file.mtime DESC
```

```dataview
LIST WITHOUT ID file.name FROM #projekt WHERE contains(file.tags, "#stav/aktivni") LIMIT 5
```

Skript `dataviewjs` má funkce `dv.pages`, `dv.current`, `dv.header`, `dv.list`, `dv.table`, `dv.el`,
`dv.fileLink` a `dv.container`:

```dataviewjs
dv.header(3, "Projekty")
dv.list(dv.pages("#projekt").file.name)
dv.table(["Poznámka", "Priorita"], dv.pages('"Projekty"').sort(p => p.file.name).map(p => [p.file.link, p.priority]))
```

`GROUP BY` seskupí poznámky; skupina má `key` a `rows`:

```dataview
TABLE length(rows) AS "Počet", rows.file.link AS "Poznámky"
FROM #projekt OR "Projekty"
GROUP BY file.folder AS Složka
```

`FLATTEN` dá řádek pro každou hodnotu pole:

```dataview
TABLE WITHOUT ID file.link AS "Poznámka", t AS "Tag"
FROM #projekt
FLATTEN file.tags AS t
SORT t
```

Co Samar nemá, ohlásí v bloku chybou (`TASK`, `CALENDAR`, jiné `dv.*`):

```dataview
CALENDAR file.mtime FROM "Projekty"
```

Příkazy Templateru se ukážou jako kód: <% tp.date.now("YYYY-MM-DD") %>. Vlastní šablony Samaru
popisuje [[Šablony]].
