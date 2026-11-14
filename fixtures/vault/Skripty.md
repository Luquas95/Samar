# Skripty

Blok `samar-js` je JavaScript (QuickJS) nad poznámkami a úkoly vaultu: `vault.pages()`,
`vault.read()`, `vault.search()`, `here`, `tasks`, `open()`. Výstup píše `ui.text()`
a `console.log()`; chyba se ukáže přímo v bloku s číslem řádku. Sdílené moduly jsou
ve `.samar/scripts/` (`import { x } from "util"`).

## samar-js

```samar-js
const pages = vault.pages({ folder: "Projekty" });
ui.text(`Projekty: ${pages.length} poznámek`);
for (const p of pages) ui.text(`• ${p.name} (${p.tags.join(", ") || "bez tagů"})`);
const open = tasks.filter(t => !t.done && !t.cancelled);
ui.text(`Otevřené úkoly ve vaultu: ${open.length}, s termínem: ${open.filter(t => t.due).length}`);
ui.text(`Tahle poznámka: ${here.name}, upravena ${here.mtime.slice(0, 10)}`);
```

## Chyba v bloku

```samar-js
ui.text("tohle se vypíše");
neexistujici_funkce();
```

## Cílová syntaxe (fáze 5.2 a 5.3)

```query
table title, tags
from "Projekty"
sort title asc
```

```progress
value: 7
max: 10
label: Fáze 0
```

```button
label: Nová denní poznámka
action: template
template: denni
```
