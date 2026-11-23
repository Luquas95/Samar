---
tags: [bloky, fáze-6]
---

# Další bloky

Bloky `columns`, `timeline` a `statblock` se rozeberou rovnou na uzly. Zdroj je prostý text,
takže poznámka zůstane čitelná i v jiných programech.

## Sloupce

```columns
# Vlevo
Text s odkazem na [[Základy]] a **tučným** písmem.
- první položka
- druhá položka
---
# Vpravo
1. číslovaný seznam
2. další bod

Odstavec ve druhém sloupci.
---
# Třetí
Sloupců může být nejvýš šest.
```

## Časová osa

```timeline
- [1998-09-04] Vznik Googlu
- [2004-02-04] Facebook
- [2005-02-14] YouTube
- [2007-06-29] První iPhone
  se prodává
```

## Statblock

```statblock
name: Goblin
size: Small
type: humanoid (goblinoid)
alignment: neutral evil
ac: 15 (kožená zbroj, štít)
hp: 7
hit_dice: 2d6
speed: 30 ft.
stats: [8, 14, 10, 10, 8, 8]
skillsaves:
  - stealth: 6
senses: darkvision 60 ft., passive Perception 9
languages: Common, Goblin
cr: 1/4
traits:
  - name: Nimble Escape
    desc: Goblin může jako bonusovou akci použít Disengage nebo Hide.
actions:
  - name: Scimitar
    desc: +4 k zásahu, dosah 5 ft., 5 (1d6 + 2) sečné zranění.
  - name: Shortbow
    desc: +4 k zásahu, dostřel 80/320 ft., 5 (1d6 + 2) bodné zranění.
```
