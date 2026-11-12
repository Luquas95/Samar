---
tags: [test/ukoly]
---

# Dotazy na úkoly

Blok `tasks` ukáže úkoly z celého vaultu podle dotazu (syntaxe pluginu Tasks). Klik na
zaškrtávátko úkol přepne i v jiné poznámce, klik na text otevře poznámku na řádku úkolu.

## Nehotové podle termínu

```tasks
not done
has due date
sort by due
group by due
```

## Tento týden, seskupené podle poznámky

```tasks
not done
(due in this week) OR (scheduled in this week)
group by filename
sort by priority
```

## Vysoká priorita, krátce

```tasks
not done
priority is above medium
short mode
hide backlink
```

## Opakované a blokované

```tasks
(is recurring) OR (is blocked)
not done
group by status.type
limit 10
```

## Jen tato poznámka a nadpis

```tasks
path includes {{query.file.path}}
group by heading
```

## Hotové za poslední měsíc

```tasks
done
done after 1 month ago
sort by done reverse
hide task count
explain
```

## Úkoly této poznámky

- [ ] Zkusit dialog úkolu (Ctrl+Shift+T) 📅 2026-11-14
- [ ] Odložit tento úkol (Úkol: odložit o den) ⏳ 2026-11-12 ⏫
- [/] Rozpracovaný dotaz #dotazy
