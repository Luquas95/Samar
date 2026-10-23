# Skripty

Bloky skriptů zatím nejsou implementované (fáze 5). Ukázky slouží jako cílová syntaxe.

## samar-js

```samar-js
const pages = vault.pages({ folder: "Projekty" });
const done = pages.filter(p => p.tags.includes("stav/hotovo")).length;
ui.progress(done / pages.length, { label: `${done}/${pages.length} hotovo` });
ui.table(["Poznámka", "Tagy"], pages.map(p => [ui.link(p), p.tags.join(", ")]));
```

## Deklarativní bloky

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
