# 0056: Bublina s popisem u každého ovládacího prvku

- **Stav:** Přijato
- **Datum:** 2026-12-21
- **Souvisí:** [0009](0009-vestavene-moduly.md), [0010](0010-nastaveni-ze-schematu.md), [0051](0051-android-kotlin-nad-jadrem-v-rustu.md), issue #298, #297

## Kontext

Nový vzhled rozhraní má sekce (Domů, Hledat, Úkoly, Kalendář, Graf, Moduly, Nastavení)
i tlačítko pro skrytí panelu jen jako ikony bez popisků, na počítači, tabletu i telefonu.
Ikona sama neříká, co udělá, a uživatel se to nesmí dozvídat zkoušením.

Bubliny dnes má jen část prvků (lišta úprav, hledání, prohlížeč dokumentů, stavový řádek)
a každé místo si je staví samo: liší se zpožděním, umístěním i tím, jestli ukazují zkratku.

## Zvažované varianty

1. **Popisky vedle ikon.** Čitelné bez najetí, ale berou místo; sedm sekcí se s popisky do
   šířky panelu nevejde a na telefonu už vůbec ne.
2. **Bubliny jen tam, kde to autor uzná za potřebné** (dnešní stav). Vede k mezerám: nový
   prvek bublinu nedostane, dokud si toho někdo nevšimne.
3. **Bublina povinně u každého ovládacího prvku**, z jednoho společného místa.

## Rozhodnutí

Varianta 3. V celém projektu platí: **když uživatel na něco najede myší, objeví se bublina
s popisem.**

- Týká se každého prvku, na který jde kliknout nebo který nese stav: ikony, tlačítka,
  přepínače, taby, řádky stromu, položky stavového řádku, widgety, volby v Nastavení.
- Bublina obsahuje název akce (rozkazem nebo podstatným jménem, stejně jako v paletě
  příkazů) a klávesovou zkratku, pokud ji akce má. Zkratka se bere z registru zkratek,
  neopisuje se.
- Prvek s viditelným popiskem má bublinu, jen když přidává něco navíc: zkratku, celé znění
  zkráceného textu (název tabu, cesta, hláška) nebo vysvětlení.
- Bubliny se staví jedním společným pomocníkem, který určuje zpoždění, umístění a vzhled.
  Přímé použití widgetu bubliny mimo něj se nepoužívá.
- Na dotykových zařízeních se stejný popis ukáže po dlouhém stisku a po najetí myší nebo
  perem. Tentýž text slouží jako popis prvku pro čtečku obrazovky.
- Texty jsou na jednom místě a jsou stejné na počítači i na Androidu.
- Test hlídá, že ovládací prvek s ikonou bez popisku popis má.

## Důsledky

- Nový ovládací prvek bez popisu neprojde testem.
- Rozhraní může používat ikony bez popisků, aniž by se zhoršila srozumitelnost.
- Zpoždění bubliny a zobrazení zkratek jsou volby v Nastavení (schéma voleb, ADR 0010).
- Dnešní bubliny se převedou na společného pomocníka; do té doby platí pravidlo pro nový
  a měněný kód.
