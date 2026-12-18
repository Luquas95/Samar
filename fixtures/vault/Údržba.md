# Údržba

*   Linter: Ctrl+S upraví tuhle poznámku podle pravidel markdownlint (odrážky, mezery, prázdné řádky…).   



*   Historie verzí: příkaz „Historie verzí: obnovit…“.
## Skládání poznámek
Vyber odstavec a dej „Poznámka: extrahovat výběr do nové…“, nebo celou poznámku
„Poznámka: sloučit do jiné…“.

## Vlastnosti
„Vlastnosti: rychlá a hromadná úprava…“ nastaví, přejmenuje nebo odebere vlastnost
v poznámce, složce, u tagu nebo v celém vaultu.

## Import
„Import: JSON/CSV do poznámek…“ s `Import/knihy.csv` a šablonou [[Šablony/kniha|kniha]].

## Zalomení a odsazený kód
Řádek se třemi mezerami na konci je zalomení,   
linter z nich nechá dvě. Na konci odstavce mezery ořízne.   

Odsazený kód linter nemění, ani odrážku a mezery na konci:

    * položka v kódu   
    další řádek kódu   

## Pravidla markdownlint

Každý odstavec níž ukazuje jedno pravidlo; po Ctrl+S (nebo „Linter: upravit poznámku“) bude
podle markdownlint. Tag na začátku řádku není nadpis a zůstane. „##Bez mezery“, „##Uzavřený##“
a „** tučně **“ opraví jen zapnuté MD018, MD020 a MD037 (ve výchozím stavu vypnuté, Obsidian je
ukazuje jako text):

#tag-v-údržbě

##Bez mezery

##  Dvě mezery

##Uzavřený##

## Široký  ##

  ## Odsazený

>  Citace s dvěma mezerami za značkou.

Před seznamem:
- odrážka
     - vnořená odrážka o pět mezer

1. první
3. druhý
 3. třetí

Text	s tabulátorem uvnitř řádku.

Před kódem:
```sh
echo kód
```

Před tabulkou:
| Pravidlo | Kód |
| --- | --- |
| tabulka | MD058 |

Holá adresa na https://example.com. Zvýraznění s mezerami ** tučně **, `  kód  `
a [ odkaz ](https://example.com). Nejdřív *kurzíva* a **tučné**, pak
jiné značky: _jiná kurzíva_ a __jiné tučné__.

