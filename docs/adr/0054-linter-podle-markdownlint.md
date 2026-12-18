# 0054: Linter podle markdownlint

- **Stav:** Přijato
- **Datum:** 2026-12-18

## Kontext

Linter (ADR 0028) měl pět vlastních pravidel s vlastními výchozími hodnotami. Soubory `.md`
ze Samaru se mají dát předat komukoli a otevřít v jiném editoru bez kolizí: když každý editor
formátuje jinak, vzniká při každém uložení rozdíl jen ve formě (#270). Uživatel pravidla sám
vybírat nechce.

## Zvažované varianty

1. Vlastní sada pravidel podle pluginu Linter pro Obsidian.
2. Pravidla **markdownlint** (`MD001`…`MD060`) nad CommonMark a GFM se stejnými výchozími
   hodnotami, napsaná nad parserem Samaru (`pulldown-cmark`).
3. Spouštět markdownlint (JavaScript) nebo jiný externí nástroj.

## Rozhodnutí

Varianta 2. markdownlint je nejrozšířenější sada pravidel pro Markdown (VS Code, CI, GitHub)
a jeho výchozí hodnoty jsou de facto obecný styl. Varianta 3 by přinesla závislost na Node.js
a cizí parser, který nezná syntaxi Obsidianu.

- Linter v aplikaci **opravuje**, nehlásí. Proto obsahuje jen pravidla, která markdownlint umí
  opravit sám (`Fixable`) a jejichž oprava mění jen formu: MD004, MD005, MD007, MD009, MD010,
  MD012, MD018–MD023, MD027, MD029–MD032, MD034, MD037–MD039, MD047, MD049, MD050, MD058.
- Výchozí hodnoty jsou výchozí hodnoty markdownlint (MD004 `consistent`, MD007 `indent = 2`,
  MD009 `br_spaces = 2`, MD012 `maximum = 1`, MD029 `one_or_ordered`, MD030 jedna mezera,
  MD049 a MD050 `consistent`, MD022 bez prázdného řádku hned za frontmatterem).
- *Doplněno 2026-12-18:* výchozí oprava nesmí změnit, jak poznámku ukáže Obsidian. Proto jsou
  **MD018, MD020 a MD037 ve výchozím stavu vypnuté** (markdownlint je má zapnuté): z `##Nadpis`
  a `##Nadpis##`, které Obsidian ukazuje jako text, by udělaly nadpis, a z `** text **`
  (v Obsidianu i s hvězdičkami) tučné písmo. Kdo je chce, zapne je v Nastavení → Linter.
  Ostatní výchozí opravy mění jen formu zápisu; nejvíc je vidět rozdíl mezer mezi těsným
  a volným seznamem (MD031, MD032 nebo MD004 vloží prázdný řádek či sloučí seznamy), stejně jako
  u markdownlint.
- *Doplněno 2026-12-18:* soubory, jejichž formát drží plugin Obsidianu, linter nemění vůbec
  (ani nezapíše čas úpravy): frontmatter s `excalidraw-plugin` (kresba Excalidraw) nebo
  `kanban-plugin` (nástěnka Kanban) a soubor `.excalidraw.md`. Plugin je čte vlastním parserem
  (odsazení tabulátorem v kartě, `**Complete**` hned nad seznamem, prázdné řádky a zakódovaná data
  kresby), úpravy podle markdownlint by mu je mohly rozbít.
- Každé pravidlo je volba ve schématu Nastavení (ADR 0010) s kódem markdownlint v popisu.
  Původních pět klíčů (`trailing-spaces`, `max-blank-lines`, `heading-blank-lines`,
  `list-marker`, `final-newline`) zůstává se stejným významem, migrace není potřeba.
- Kde by oprava podle markdownlint změnila obsah nebo rozbila syntaxi Obsidianu, Samar opraví
  méně (výsledek pravidlu dál vyhovuje, nebo zůstane jako dřív):
  - MD009: tři a víc mezer před dalším řádkem odstavce zkrátí na dvě (zalomení zůstane),
    markdownlint by je smazal celé.
  - MD010: v odsazení doplní mezery do násobku čtyř sloupců (CommonMark tak tabulátor čte),
    jinde jedna mezera (`spaces_per_tab = 1`); obsah bloků kódu a kód v řádku nemění
    (markdownlint má `code_blocks = true`).
  - MD018 a MD020: řádek s jedním `#` (`#tag`) je tag Obsidianu, ne nadpis; opravují se jen
    dva a víc `#`.
  - MD029: seznam, který nezačíná očekávaným číslem (0 nebo 1), zůstane, protože by se změnilo
    zobrazené číslo.
  - MD037: jen když je mezi značkami slovo (písmeno), `2 * 3 * 4` zůstane.
  - MD058: řádek se vzorci `<!-- TBLFM: … -->` zůstane hned pod tabulkou.
  - MD031, MD032, MD022, MD058 neoddělují bloky uvnitř víceřádkového komentáře `%%…%%`
    (např. nastavení pluginu Kanban).
  - Blok `$$` na samostatných řádcích je matematika, i když obsahuje prázdný řádek.
- Linter nesahá na frontmatter, obsah bloků kódu, HTML, matematiku, komentáře `%%…%%`, wikilinky
  a embedy (i s `|` v tabulce), callouty (jen MD027 mezera za `>`), tagy, úkoly a jejich
  metadata, poznámky pod čarou a ID bloků `^id`.
- Každá úprava pravidla se ověří parserem: když se změní význam textu (události parseru mimo
  mezery a rozdíl těsného a volného seznamu), úprava se nepoužije. Pravidla se opakují, dokud se
  text mění, takže druhý průchod nic nezmění.

Vynechaná pravidla:

- **Bez automatické opravy v markdownlint** (linter by je mohl jen hlásit, což v aplikaci
  neumí): MD001, MD003, MD013, MD024, MD025, MD028, MD033, MD035, MD036, MD040, MD041, MD042,
  MD043, MD045, MD046, MD048, MD052, MD055, MD056, MD059.
- **Oprava mění obsah:** MD011 (z textu udělá odkaz), MD014 (mění obsah bloku kódu), MD026
  (mění text nadpisu, rozbije odkazy `[[poznámka#Nadpis]]`), MD051 (mění cíl odkazu podle
  pravidel GitHubu, Obsidian odkazuje na text nadpisu), MD053 (maže definice odkazů).
- **Výchozí nastavení nic neopravuje:** MD044 (prázdný seznam jmen), MD054 (všechny styly
  odkazů povolené).
- **Zatím neuděláno:** MD060 (zarovnání sloupců tabulky, výchozí `any`).

## Důsledky

- Poznámka upravená Samarem projde markdownlint v pravidlech výše a jiný editor s markdownlint
  ji nepřeformátuje.
- Výchozí chování se proti ADR 0028 změnilo: odrážky se sjednotí podle první (dřív neměnit),
  přibyla nová pravidla zapnutá ve výchozím stavu, za frontmatterem se před nadpis nevkládá
  prázdný řádek. Kdo chce dřívější chování, pravidla vypne v Nastavení → Linter.
- MD004 sloučí sousední seznamy s různou značkou do jednoho (jako markdownlint); MD029
  přečísluje i seznam, který pokračuje po prázdném řádku (CommonMark ho čte jako jeden seznam,
  zobrazená čísla se nemění).
- Ověření parserem stojí několik rozborů textu na pravidlo; u běžné poznámky jde o milisekundy.
- Pravidla bez opravy (MD001, MD013, MD025…) dál hlídá jen markdownlint mimo Samar.
