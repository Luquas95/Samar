---
tags: [test/ukoly]
---

# Úkoly

## Stavy

- [ ] Nehotový úkol
- [x] Hotový úkol
- [X] Hotový úkol s velkým X
- [/] Rozpracovaný
- [-] Zrušený
- [>] Odložený
- [<] Naplánovaný
- [?] Otázka
- [!] Důležitý
- [b] Vlastní stav (`[[tasks.status]]` v `config.toml`)

Klik na zaškrtávátko přepne stav na další: `[ ]` → `[x]` → `[ ]`, `[/]` → `[x]`, `[-]` → `[ ]`.
Dokončení doplní `✅ datum`, zrušení `❌ datum`.

## Metadata (syntaxe Tasks)

- [ ] Úkol s termínem 📅 2026-11-01
- [ ] Naplánovaný úkol ⏳ 2026-10-25
- [ ] Úkol se začátkem 🛫 2026-10-24
- [ ] Vytvořený úkol ➕ 2026-10-23
- [x] Dokončený úkol ✅ 2026-10-22
- [-] Zrušený úkol ❌ 2026-10-21
- [ ] Nejvyšší priorita 🔺
- [ ] Vysoká priorita ⏫
- [ ] Střední priorita 🔼
- [ ] Nízká priorita 🔽
- [ ] Nejnižší priorita ⏬
- [ ] Opakovaný úkol 🔁 every week 📅 2026-10-27
- [ ] Opakovaný měsíčně 🔁 every month on the 1st 📅 2026-11-01
- [ ] Úkol s ID 🆔 abc123
- [ ] Závislý úkol ⛔ abc123
- [ ] Závisí na dvou ⛔ abc123, def456
- [x] Hotový předpoklad 🆔 def456 ✅ 2026-10-20

## Opakování

Dokončení opakovaného úkolu vloží nad něj novou instanci s posunutými daty.

- [ ] Každý den 🔁 every day 📅 2026-11-01
- [ ] Každý třetí den 🔁 every 3 days 📅 2026-11-01
- [ ] Pracovní dny 🔁 every weekday 📅 2026-11-06
- [ ] Pondělí a pátek 🔁 every week on Monday, Friday 📅 2026-11-02
- [ ] Každé úterý 🔁 every Tuesday 📅 2026-11-03
- [ ] Poslední den měsíce 🔁 every month on the last 📅 2026-11-30
- [ ] Druhé úterý v měsíci 🔁 every month on the 2nd Tuesday 📅 2026-11-10
- [ ] Narozeniny 🔁 every year on January 5 📅 2027-01-05
- [ ] Od dokončení 🔁 every 2 weeks when done ⏳ 2026-11-01 📅 2026-11-03
- [ ] Kombinace #projekt ⏫ 🔁 every day ⏳ 2026-10-23 📅 2026-10-24

## Vnořené úkoly

- [ ] Rodičovský úkol
  - [ ] Podúkol 1
  - [x] Podúkol 2
    - [ ] Pod-podúkol

## Úkoly v číslovaném seznamu a citaci

1. [ ] Číslovaný úkol
2. [x] Hotový číslovaný

> - [ ] Úkol v citaci

## Dotaz

```tasks
not done
due before in two weeks
sort by priority
group by filename
```
