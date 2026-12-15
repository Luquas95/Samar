---
aliases:
  - Wikilinky
  - Propojení
tags:
  - test/odkazy
---

# Odkazy

## Wikilinky

- Prostý: [[Základy]]
- S aliasem: [[Základy|základní syntaxe]]
- S mezerou a diakritikou: [[Prázdná poznámka]]
- Na poznámku ve složce: [[Projekty/Samar]]
- Krátký název (jednoznačný): [[Samar]]
- Na nadpis: [[Základy#Seznamy]]
- Na nadpis s aliasem: [[Základy#Seznamy|seznamy]]
- Na blok: [[Odkazy#^cil-bloku]]
- Na nadpis v aktuální poznámce: [[#Embedy]]
- Neexistující poznámka: [[Ještě neexistuje]]
- Markdown odkaz na poznámku: [Formátování](Formátování.md)
- Markdown odkaz s mezerou: [Prázdná](Prázdná%20poznámka.md)

Tenhle odstavec je cílem odkazu na blok. ^cil-bloku

## Embedy

Celá poznámka:

![[Tabulky]]

Sekce:

![[Základy#Citace]]

Blok:

![[Odkazy#^cil-bloku]]

Obrázek:

![[samar.svg]]

## Odkazy mimo vault

Ctrl+klik (v režimu čtení klik) otevře výchozí aplikaci systému: [web](https://example.com),
<https://example.org>, [pošta](mailto:user@user.abc). Obrázek [ukazka.png](Přílohy/ukazka.png)
otevře prohlížeč obrázků. Odkaz [file:](file:///etc/hostname) Samar neotevře.

## Nepropojená zmínka

Tady se zmiňuje Matematika, ale bez odkazu (pro panel nepropojených zmínek).

## Ruční test (2.4)

1. Napiš `[[Zák` – nabídka ukáže *Základy* i alias *Základní syntaxe*, Enter vloží odkaz a `]]`.
2. Napiš `[[Základy#` (nadpisy) a `[[Odkazy#^` (bloky s ID).
3. Ctrl+klik na odkaz otevře cíl v novém tabu; v režimu čtení stačí klik.
4. Najeď myší na `[[Projekty/Samar]]` – po chvilce se ukáže náhled.
5. Pravý panel ukazuje zpětné odkazy, nepropojené zmínky (Matematika výše) a odchozí odkazy
   (neexistující cíl je označený).
