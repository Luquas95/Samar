# Šablony

Šablony jsou poznámky ve složce šablon (výchozí `.samar/templates/`, tady `Šablony/`, viz
`fixtures/current-view-config.toml`). Nová poznámka ve složce `Projekty/` dostane šablonu
[[Šablony/projekt|projekt]]; [[Šablony/schůzka|schůzku]] vložíš do otevřené poznámky příkazem
„Šablona: vložit do poznámky…“. Denní poznámka (příkaz „Denní poznámka: dnes“ nebo klik
v záložce Kalendář) vzniká ze šablony [[Šablony/denní|denní]] ve složce `Denní/`. Odkazy
na týdenní a měsíční poznámku jsou jen názvem (`2026-W51`), takže vedou na skutečnou
poznámku, ať je ve složce z nastavení (`Denní/Týdny`), nebo ve výchozím kořeni vaultu.

| Značka | Výsledek |
|---|---|
| `{{title}}` | název poznámky |
| `{{folder}}` | složka poznámky |
| `{{date}}`, `{{date:D. MMMM YYYY}}` | dnešní datum (formát moment.js) |
| `{{time}}`, `{{time:HH:mm:ss}}` | čas |
| `{{cursor}}` | sem se postaví kurzor |
| `{{prompt:Klient}}` | zeptá se při vložení |
| `{{select:nízká\|vysoká}}` | výběr ze seznamu |
| `{{js: title.toUpperCase()}}` | výsledek skriptu (QuickJS) |
