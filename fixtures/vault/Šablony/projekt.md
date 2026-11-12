---
tags: [projekt]
klient: "{{prompt:Klient}}"
priorita: "{{select:nízká|střední|vysoká}}"
vytvořeno: {{date}} {{time}}
---

# {{title}}

Složka: {{folder}} · založeno {{date:dddd D. MMMM YYYY}} (týden {{date:W}})

## Cíl

{{cursor}}

## Úkoly

- [ ] Rozepsat zadání 📅 {{js: const d = new Date(); d.setDate(d.getDate() + 7); d.toISOString().slice(0, 10)}}
