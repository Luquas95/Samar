# Stav projektů

Dashboard projektů jako blok `samar-js` (cíl fáze 5): průběh podle úkolů a tabulka stavů.

```samar-js
const projects = vault.pages({ tag: "projekt" });
const states = projects.map(p => ({ page: p, state: (p.tag("stav/") || "stav/neznámý").slice(5) }));
const open = tasks.filter(t => !t.cancelled && projects.some(p => p.path === t.path));
const done = open.filter(t => t.done).length;
ui.progress(done, { max: open.length || 1, label: `Úkoly projektů ${done}/${open.length}` });
ui.table(
  ["Projekt", "Stav", "Úkoly", "Upraveno"],
  states.map(({ page, state }) => {
    const mine = open.filter(t => t.path === page.path);
    return [ui.link(page), state, `${mine.filter(t => t.done).length}/${mine.length}`, page.mtime.slice(0, 10)];
  }),
);
const counts = {};
for (const { state } of states) counts[state] = (counts[state] || 0) + 1;
ui.chart({ type: "pie", labels: Object.keys(counts), values: Object.values(counts) });
```
