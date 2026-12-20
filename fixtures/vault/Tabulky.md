# Tabulky

| Vlevo | Na střed | Vpravo |
|:------|:--------:|-------:|
| a     |    b     |      c |
| **tučně** | `kód` | [[Základy]] |
| dlouhý text v buňce | ==zvýrazněno== | 1 234,50 |

Tabulka bez zarovnání a s escapovanou svislicí:

| Příkaz | Popis |
| --- | --- |
| `a \| b` | roura v kódu |
| prázdná buňka | |

Wikilink s aliasem v tabulce (svislice musí být escapovaná):

| Odkaz |
|---|
| [[Základy\|základy]] |

Obrázky v buňkách (vykreslí se zmenšené, svislice před velikostí je escapovaná):

| Obrázek | Popis |
|---|---|
| ![[samar.svg\|48]] | logo (SVG) |
| ![Ukázka](Přílohy/ukazka.png) | rastr (PNG) |

Vzorce (Advanced Tables): příkaz „Tabulka: přepočítat vzorce“ přepíše sloupec Celkem a součet.

| Položka | Kusů | Cena | Celkem |
| ------- | ---: | ---: | -----: |
| jablka  |    4 | 12,5 |     50 |
| hrušky  |    2 |   15 |     30 |
| Součet  |      |      |     80 |
<!-- TBLFM: @2$4..@>$4=$2*$3 :: @>$4=sum(@2..@-1) -->

Tabulka širší než editor (zkuste úzké okno) se nezalomí: zarovná se a posouvá do strany sama
(Shift+kolečko nebo vodorovný pohyb touchpadu nad ní). Bez zalamování řádků posouvá celý editor:

| a | b | c | d |
|---|---|---|---|
| velmi dlouhý text v buňce, který se nevejde | další dlouhý text v buňce | ještě jeden dlouhý text | a poslední dlouhý text |
