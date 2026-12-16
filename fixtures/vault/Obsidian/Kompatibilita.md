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

Dotazy Dataview Samar nevykonává. Zůstanou kódem s poznámkou u názvu jazyka:

```dataview
TABLE file.mtime AS "Změněno"
FROM "Projekty"
SORT file.mtime DESC
```

```dataviewjs
dv.list(dv.pages("#projekt").file.name)
```

Příkazy Templateru se ukážou jako kód: <% tp.date.now("YYYY-MM-DD") %>. Vlastní šablony Samaru
popisuje [[Šablony]].
