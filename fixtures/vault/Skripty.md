# Skripty

Blok `samar-js` je JavaScript (QuickJS) nad poznámkami a úkoly vaultu: `vault.pages()`,
`vault.read()`, `vault.search()`, `here`, `tasks`, `open()`. Výstup popisují `ui.text()`, `ui.header()`, `ui.list()`,
`ui.table()`, `ui.card()`, `ui.grid()`, `ui.link()`, `ui.progress()`, `ui.heatmap()`, `ui.chart()`,
`ui.input()` a `ui.button()` (s `setState()`, `open()` a `run()` v obsluze); chyba se ukáže přímo v bloku s číslem řádku. Sdílené moduly jsou
ve `.samar/scripts/` (`import { x } from "util"`).

## samar-js

```samar-js
const pages = vault.pages({ folder: "Projekty" });
ui.text(`Poznámky ve složce Projekty: ${pages.length}`);
for (const p of pages) ui.text(`• ${p.name} (${p.tags.join(", ") || "bez tagů"})`);
const open = tasks.filter(t => !t.done && !t.cancelled);
ui.text(`Otevřené úkoly ve vaultu: ${open.length}, s termínem: ${open.filter(t => t.due).length}`);
ui.text(`Tahle poznámka: ${here.name}, upravena ${here.mtime.slice(0, 10)}`);
```

## UI prvky

```samar-js
const projects = vault.pages({ folder: "Projekty" });
ui.header("Projekty", 2);
ui.table(["Poznámka", "Tagy", "Upraveno"], projects.map(p => [ui.link(p), p.tags.join(", "), p.mtime.slice(0, 10)]));
const open = tasks.filter(t => !t.done && !t.cancelled);
const done = tasks.filter(t => t.done);
ui.progress(done.length, { max: tasks.length, label: `Úkoly ${done.length}/${tasks.length}` });
ui.grid(projects.map(p => ({ title: ui.link(p), body: [p.tags.join(", ") || "bez tagů", `${p.size} B`] })), { columns: 3 });
const perNote = {};
for (const t of open) perNote[t.path] = (perNote[t.path] || 0) + 1;
const top = Object.entries(perNote).sort((a, b) => b[1] - a[1]).slice(0, 5);
ui.chart({ type: "bar", title: "Otevřené úkoly podle poznámky", labels: top.map(e => e[0].replace(/\.md$/, "")), values: top.map(e => e[1]) });
ui.chart({ type: "pie", labels: ["Otevřené", "Hotové"], values: [open.length, done.length] });
const days = {};
for (const p of vault.pages()) days[p.mtime.slice(0, 10)] = (days[p.mtime.slice(0, 10)] || 0) + 1;
ui.heatmap(days, { label: "Úpravy poznámek po dnech" });
ui.list(["Odkaz na [[Úkoly]] přes ui.link:", ui.link("Úkoly")], { ordered: false });
```

## Interaktivní prvky

```samar-js
const n = Number(state.n || 0);
const query = ui.input("hledat", { label: "Hledat", placeholder: "slovo z poznámek" });
ui.text(`Kliknuto ${n}×`);
ui.button("+1", () => setState("n", n + 1));
ui.button("Otevřít Úkoly", { open: "Úkoly" });
ui.button("Denní poznámka", { command: "daily-note" });
if (query) ui.list(vault.search(query, 5).map(hit => [ui.link(hit.path, hit.title), " – ", hit.snippet]));
```

## Chyba v bloku

```samar-js
ui.text("tohle se vypíše");
neexistujici_funkce();
```

## Deklarativní bloky

Bez psaní JS: `query` (podmnožina Dataview: TABLE/LIST/CARDS, FROM, WHERE, SORT, LIMIT),
`base` (podmnožina Obsidian Bases: filtry, vzorce, pohledy tabulka a karty), `progress`,
`heatmap` a `button`.

```query
table file.folder as "Složka", file.mtime as "Upraveno"
from "Projekty" or #projekt
sort file.name asc
```

```query
list
from #denni
```

```base
filters:
  or:
    - file.inFolder("Projekty")
    - file.hasTag("denni")
formulas:
  velikost: 'file.size > 300 ? "velká" : "malá"'
views:
  - type: table
    name: Tabulka
    order: [file.name, file.folder, formula.velikost]
    sort:
      - property: file.size
        direction: DESC
  - type: cards
    name: Karty
    order: [file.name, file.tags]
```

```progress
value: 7
max: 10
label: Fáze 0
```

```progress
tasks: this
label: Úkoly v této poznámce
```

```heatmap
source: tasks
label: Dokončené úkoly po dnech
```

```button
label: Nová denní poznámka
action: command
command: daily-note
```

```button
label: Vložit schůzku
action: template
template: schůzka
```

- [x] Ukázkový hotový úkol ✅ 2026-11-14
- [ ] Ukázkový otevřený úkol
