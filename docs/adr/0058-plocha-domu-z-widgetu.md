# 0058: Plocha Domů z widgetů: soubor ve vaultu, mřížka a rozhraní widgetu

- **Stav:** Navrženo
- **Datum:** 2026-12-22
- **Souvisí:** [0004](0004-sqlite-index.md), [0009](0009-vestavene-moduly.md), [0010](0010-nastaveni.md), [0024](0024-moduly-s-nastavenim.md), [0051](0051-android-kotlin-nad-jadrem-v-rustu.md), [0056](0056-bubliny-s-popisem.md), [0057](0057-temata-jako-data-pismo-ikony-pohyb.md), issue #297

## Kontext

Domovský tab dosud ukazoval jen pole hledání, nedávné poznámky a záložky. Návrh nového
rozhraní (issue #297) z něj dělá **plochu Domů**: úvodní obrazovku složenou z widgetů
(denní poznámka, úkoly, kalendář, nedávné poznámky, graf, vybraná poznámka nebo blok,
hledání, rychlý zápis), kterou si uživatel sám poskládá. Stejnou plochu má mít tablet
a telefon (Android v Kotlinu nad jádrem v Rustu, ADR 0051).

Je třeba rozhodnout, kde a v jakém formátu rozložení žije, jak vypadá mřížka a co musí umět
widget, aby ho šlo vykreslit na počítači i na Androidu.

## Zvažované varianty

Formát souboru:

1. **Volba v `config.toml`** (`[[home.widget]]`). Jedna plocha, míchá se s nastavením, ruční
   úprava je skrytá mezi volbami.
2. **Markdown s frontmatterem** (`Domů.md` ve vaultu): čitelný a synchronizuje se s poznámkami,
   ale objeví se ve stromu, v indexu, v grafu i v Obsidianu jako poznámka bez obsahu
   a vnořené seznamy widgetů ve YAML se ručně píšou špatně.
3. **Vlastní soubor TOML ve `.samar/`** vaultu (`.samar/dashboards/<název>.toml`): stejný
   formát jako ostatní soubory Samaru (`config.toml`, `theme.toml`, `tree.toml`), nemíchá se
   s poznámkami, víc ploch = víc souborů.

Rozložení:

1. Volné umístění v pixelech (každé zařízení jinak).
2. **Mřížka o pevném počtu sloupců**, rozměry v buňkách; užší displej skládá pod sebe.

## Rozhodnutí

**Soubor plochy je TOML ve vaultu**, `.samar/dashboards/<název>.toml` (varianta 3). Zdrojem
pravdy je soubor; aplikace ho čte při každém ukázání plochy, takže ruční úprava se projeví
bez restartu. Plocha Domů je `home.toml`, další plochy jsou další soubory (výběr v pruhu
režimu úprav, „Nová plocha“). Soubor jde synchronizovat s vaultem jako ostatní `.samar/`.

```toml
version = 1
name = "Domů"

[[widget]]
kind = "tasks"   # druh widgetu
x = 8            # sloupec levého horního rohu (0–11)
y = 0            # řádek levého horního rohu (od 0)
w = 4            # šířka v sloupcích (1–12)
h = 4            # výška v řádcích (1–24)

[widget.options] # nastavení widgetu, podle druhu
filter = "today"
```

- **Neznámý druh** (`kind`, třeba z novější verze) se při čtení nezahodí: widget zůstane
  na svém místě s nápisem „Neznámý widget“ a při zápisu se vrátí i s `options`. Stejně se
  zachovají neznámé klíče souboru i widgetu. Komentáře se při uložení z aplikace nezachovají
  (soubor má na začátku hlavičku s popisem formátu).
- **Poškozený soubor** (chyba TOML, `x = "vlevo"`, widget bez `kind`, vyšší `version`) se
  nikdy tiše nepřepíše: aplikace ukáže výchozí plochu a hlášku s důvodem a místem chyby.
  Až uživatel plochu upraví, poškozený soubor se před zápisem odloží vedle
  (`home.toml.poskozeny`, další `…-2`) a aplikace to ohlásí.
- **Meze proti ručně upravenému nebo podvrženému souboru.** Plocha má nejvýš
  `MAX_WIDGETS` = 200 widgetů; soubor s víc widgety je poškozený (výchozí plocha + hláška,
  bez tichého přepisu), protože jde o zjevný nesmysl a ořezáním by se ztratila data. Pozice
  a rozměry mimo mřížku se naopak **bezpečně oříznou** (běžný překlep při ruční úpravě):
  záporná čísla na 0, `x + w` ≤ 12, `w` 1–12, `h` 1–24 (aspoň minimum druhu), začátek
  `y` ≤ 1000; i obří hodnoty (`u32::MAX`, `i64::MAX`). Geometrie počítá součty v `u32`
  bez přetečení a setřesení skáče po okrajích widgetů (žádná smyčka po jednom řádku), takže
  je omezené počtem widgetů. Kdyby widget nešel umístit nad řádek
  `MAX_BOARD_ROWS` (1000 + 200 × 24), čtení skončí chybou (soubor poškozený) a úprava
  v aplikaci se nepoužije; přidání na plnou plochu aplikace odmítne hláškou.
- **Bez souboru** platí výchozí plocha (podle návrhu: Denní poznámka 8 × 4, Úkoly dnes 4 × 4,
  Nedávné poznámky 5 × 5, Kalendář 4 × 5, Rychlý zápis 3 × 5). Soubor vznikne až při první
  úpravě, nový vault tedy nic nezapisuje.
- Zápis je atomický (`samar_core::write_atomic`).

**Mřížka** má 12 sloupců; výška řádku a mezery určuje zařízení (počítač 72 px řádek a 16 px
mezera, v užší ploše a v režimu úprav 10 px). Rozložení je **jedno pro všechna zařízení**.
Užší plocha než 720 px (úzké okno, telefon; v režimu úprav 520 px) skládá widgety pod sebe v pořadí čtení (podle řádku, pak sloupce), výška dlaždice
nejvýš 5 řádků; v tomto zobrazení jde widgety přidat a odebrat, přesun a velikost jen
v širší mřížce. Pravidla mřížky jsou v jádře (`samar_core::dashboard`), aby je Android použil
beze změny:

- obdélník se zarovná do mřížky (šířka 1–12 a nejvýš do posledního sloupce, výška aspoň
  minimum druhu, nejvýš 24);
- při přesunu nebo změně velikosti se widgety, do kterých tažený narazí, odsunou dolů a celá
  plocha se pak setřese nahoru (bez děr); během tažení zůstává tažený widget pod ukazatelem;
- nový widget jde na první volné místo shora zleva;
- překryvy z ručně upraveného souboru se při čtení vyřeší stejně.

**Rozhraní widgetu** (co musí umět každá platforma):

- `kind` je stálý identifikátor: `daily-note`, `tasks`, `calendar`, `recent`, `graph`,
  `note`, `block`, `search`, `quick-note`. Ke každému druhu jádro zná název, popis, modul,
  výchozí a nejmenší velikost (`KINDS`), z toho se staví nabídka „Přidat widget“.
- Widget modulu se řídí modulem (ADR 0009): vypnutý modul widget v nabídce nenabízí
  („Zapnout modul“) a widget už na ploše místo obsahu nabídne zapnutí modulu. Moduly:
  Denní poznámka → `daily-notes`, Úkoly → `tasks`, Kalendář → `calendar`, Graf → `graph`.
- Nastavení widgetu jsou jednoduché hodnoty v `options`: `tasks` `filter` (`today`, `week`,
  `custom`) a `query` (dotaz jako v bloku `tasks`, řádky oddělené `;`); `recent` `count`;
  `graph` `note` (prázdné = naposledy otevřená) a `depth` (1–3); `note` `note`
  a `heading`; `block` `note` a `index` (pořadí bloku kódu od 1); `search` `query`
  (prázdné = pole hledání); `quick-note` `target` (`daily`, `note`) a `note`.
- Obsah widgetu se vykresluje **existujícím kódem** aplikace (úryvek poznámky jako náhled
  odkazu, kalendář pravého panelu, plátno grafu, dotaz na úkoly, diagram mermaid), widget je
  jen rámec. Data čte z indexu (nedávné poznámky, úryvky, hledání, poznámky a odkazy grafu)
  nebo z úkolů vaultu, které aplikace už drží; zápis (odškrtnutí úkolu, rychlý zápis) jde
  přes stejné cesty jako v editoru.
- Výkon: data se načítají, jen když je plocha vidět (při ukázání a po změně indexu), a jen
  pro widgety na zobrazené ploše. Graf se rozloží najednou a dál se nehýbe (žádný časovač).
  Poloha ukazatele se posílá jen v režimu úprav; v klidu se plocha nepřekresluje.

**Index** dostal pro widget Nedávné poznámky dotaz podle času poslední úpravy
(`Lookup::Recent`, index `files_mtime`); verze schématu indexu je 5, starý index se při
otevření zahodí a sestaví znovu (je to jen cache, ADR 0004).

**Při spuštění otevřít** (volba `startup` ve schématu, ADR 0010) rozšiřuje `homepage`:
`home` (plocha Domů, výchozí), `last` (naposledy otevřená poznámka), `daily` (dnešní denní
poznámka) a `note` (poznámka z `homepage`). Taby z minulého sezení se obnoví vždy; výslovně
zvolená stránka se otevře nad nimi (`last` je nechá, jak byly). Bez výslovné volby zůstanou
obnovené poznámky jako dosud u `homepage` a plocha Domů se ukáže, jen když se žádná neobnovila. `homepage` zůstává řetězec (z něj
tabulka být nemůže, proto nový klíč). Starší vault bez `startup` s vyplněnou `homepage` dál
otevírá tu poznámku. Volba je v Nastavení → Plocha Domů
i dole v nabídce „Přidat widget“.

**Plocha je jádro**, ne modul (doplněk ADR 0009): nahrazuje domovský tab, tedy náhradní obsah
prázdného editoru, a nese hledání, kterým se ve vaultu najde a otevře poznámka. Nic nestojí
při startu (soubor se čte až při ukázání plochy). Moduly jsou jednotlivé widgety.

**Nabídka „Přidat widget“** je boční panel vpravo, který mřížku zúží (otevřená otázka
z #297): plovoucí okno by zakrylo část mřížky, kam se widget přidává. Na počítači se na dobu
úprav schová pravý panel aplikace (po „Hotovo“ se vrátí), jinak by mřížka v běžném okně
spadla do jednoho sloupce.

## Důsledky

- Plochu i její pravidla má jádro bez UI, Android ji převezme přes `samar-ffi` (zatím ne).
- Soubor ploch je čitelný a jde upravit ručně; aplikace ho při ukázání plochy čte znovu.
- Komentáře v souboru plochy přežijí jen do první úpravy v aplikaci.
- Domovský tab s polem hledání, nedávnými poznámkami a záložkami zmizel. Hledání je
  v hlavičce plochy a ve widgetu Hledání, nedávné poznámky ve widgetu; záložky zůstávají
  v levém panelu (Připnuté).
- Index má novou verzi schématu: první otevření vaultu po aktualizaci ho sestaví znovu.
