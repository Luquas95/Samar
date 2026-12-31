# Uživatelská příručka

Samar je nativní Markdown poznámkový nástroj. Poznámky jsou obyčejné soubory `.md` ve složce (vaultu);
Samar je jen čte, hledá v nich a upravuje. Nic se neukládá do uzavřené databáze.

Příručka popisuje verzi pro Linux. Omezení dnešní verze pro Android jsou
[na konci](#android).

## První spuštění

```sh
cargo run --release -p samar-app            # nebo nainstalovaná binárka `samar`
samar ~/poznamky                            # rovnou otevře složku jako vault
samar ~/poznamky/Nápad.md                   # otevře vault se složkou souboru a v něm poznámku
```

Spuštění bez argumentu otevře naposledy otevřený vault a obnoví v něm taby a rozdělení editoru
z minula (volba „Obnovit poslední vault“ v Nastavení → Obecné, jen v globálním nastavení). Taby se
smazanými soubory se vynechají. Vault, který už neexistuje, se přeskočí.

Bez otevřeného vaultu ukáže Samar uvítací obrazovku. Akci vybírají šipky nebo `Tab`, `Enter` ji
spustí, číslice `1`–`4` rovnou (i na české klávesnici bez `Shift` a na numerické):

- **Vytvořit nový vault** založí složku `~/samar` s poznámkou `Vítej.md` (základy a zkratky)
  a otevře ji. Existující složku nepřepíše, jen ji otevře.
- **Vytvořit vault jinde…** totéž ve složce podle výběru.
- **Otevřít existující složku…** pro složku s poznámkami, například vault z Obsidianu.
- **Prohlédnout ukázkový vault** rozbalí ukázky všech syntaxí do `~/.local/share/samar/ukazka`
  (upravené soubory při dalším otevření nepřepíše).
- **Vaulty z Obsidianu** (z `~/.config/obsidian/obsidian.json`, i Flatpak) a **nedávné** vaulty
  jdou otevřít jedním klikem.

Jiný vault otevře „Otevřít jinou složku…“ pod stromem nebo v paletě příkazů.

Všechny známé vaulty jsou v **Nastavení → Vaulty**: každý jde otevřít, ukázat jeho nastavení,
[připojit k WebDAV](#synchronizace-webdav) nebo **odebrat ze seznamu**. Odebráním se vault jen
přestane nabízet; soubory na disku zůstanou, připojení WebDAV se neruší a složku jde kdykoli otevřít
znovu. Otevřený vault odebrat nejde, nejdřív otevři jiný. Vault, jehož složka na disku není, má
v seznamu poznámku „složka nenalezena“.

Složka `.samar/` ve vaultu drží nastavení vaultu, šablony, historii verzí a záchranné kopie.
Index je mimo vault (`~/.cache/samar/vaults/`), takže ho synchronizace složky nepřenáší.
Ze Syncthingu nebo Nextcloudu jde vynechat ještě `.samar/history` a `.samar/rescue`; se zapnutou
vestavěnou synchronizací Samaru i `.samar/sync-state.json`, `.samar/sync-base` a
`.samar/sync-trash` (patří jen jednomu zařízení).

Vault z Obsidianu se otevře beze změny. Ze souboru `.obsidian/app.json` se převezme složka příloh,
umístění nových poznámek a tvar nových odkazů (Nastavení → Soubory a odkazy má přednost). Relativní
odkazy `[x](../složka/x.md)` fungují a přesun je opraví. Bloky Dataview se vykreslí bez přepsání
souboru (modul Deklarativní bloky): ` ```dataview ` umí `TABLE`/`LIST` (i `WITHOUT ID`), `FROM`
se složkou v uvozovkách nebo `#tagem`, `WHERE`, `SORT`, `GROUP BY` (s `key` a `rows`, např.
`rows.file.link`), `FLATTEN` a `LIMIT` v pořadí zápisu, ` ```dataviewjs ` funkce `dv.pages`,
`dv.current`, `dv.page`, `dv.el`, `dv.header`, `dv.paragraph`, `dv.list`, `dv.table`,
`dv.fileLink` a `dv.container`. Co Samar nemá (`TASK`, `CALENDAR`, `FROM [[odkaz]]`, inline pole
`klíč::`, jiné `dv.*`), ohlásí v bloku chybou. Příkazy Templateru `<% … %>` Samar nevykonává,
ukáže je jako kód.

## Základy

- **Levý panel:** nahoře řada ikon (skrýt panel, Domů, Hledat, Úkoly, Kalendář, Graf, Moduly),
  pod ní název vaultu s výběrem jiného vaultu, nová poznámka a složka, pole „Filtrovat soubory…“,
  připnuté poznámky, strom s počty poznámek ve složkách, Koš, „Otevřít složku vaultu“ a úplně
  dole Nastavení. Skrytý panel vrátí tlačítko na začátku lišty tabů. Každý prvek má bublinu
  s popisem a zkratkou.
- **Lišta tabů:** zpět a vpřed, taby a na konci přepínač režimu (Zdroj / Live / Čtení,
  u nástěnky Nástěnka / Markdown), rozdělení editoru a pravý panel. Dlouhý název tabu se zkrátí
  výpustkou, celá cesta je v bublině.
- **Editační lišta** pod taby: vrátit, znovu, tučně, kurzíva, nadpis, odrážka, úkol, odkaz, kód
  a tabulka. Lišta stojí pořád na svém místě; když nejde psát do poznámky (klávesnice je ve
  stromu nebo v panelu, otevřený je pohled), jsou tlačítka jen tlumená a nereagují. Na nástěnce
  z ní zůstane jen vrátit a znovu. Obě lišty i plovoucí
  lišta nad výběrem jdou vypnout v Nastavení → Lišty a panely.
- **Panely:** levý `Ctrl+Shift+B`, pravý `Ctrl+Shift+R`; rozdělení vpravo a dolů a zavření panelu
  jsou v liště a v paletě.
- **Plocha Domů** (ikona Domů, `Ctrl+T`): datum, souhrn dne, hledání, nová poznámka a widgety
  v mřížce 12 sloupců: Denní poznámka („Otevřít a psát“, „Včera“), Úkoly (dnes, týden nebo
  vlastní filtr, odškrtnutí přímo; „dnes“ ukazuje a počítá totéž co Agenda: „2 dnes · 14 po
  termínu“), Kalendář, Nedávné poznámky, Graf okolí poznámky, Poznámka
  (celá nebo oddíl), Blok (blok kódu z poznámky: mermaid, `tasks`, `base`, `button`, `samar-js`…
  s výsledkem jako v poznámce; klik do výsledku otevře poznámku s blokem), Hledání (pole nebo
  uložený dotaz) a Rychlý zápis (připíše text na konec dnešní denní nebo zvolené poznámky).
  Ozubené kolo u widgetu otevře jeho nastavení. „Upravit plochu“: widget přesunete za hlavičku,
  velikost změníte za roh, křížek ho odebere, nabídka vpravo přidá další; „Vrátit výchozí“
  a „Hotovo“ jsou v pruhu nahoře. Rozložení se ukládá do `.samar/dashboards/home.toml` ve vaultu
  (jde upravit i ručně, viz ADR 0058); další plochy založí „Nová plocha“. **Při spuštění otevřít**
  (Nastavení → Obecné, nebo dole v nabídce „Přidat widget“): plochu Domů, poslední poznámku,
  dnešní denní poznámku nebo vybranou poznámku (u „Vybranou…“ se pod volbou napíše, kterou);
  taby z minula se obnoví a zvolená stránka se otevře nad nimi.
- **Nová poznámka** `Ctrl+N` nebo „+“ v hlavičce stromu: název se zadá v dialogu uprostřed okna
  (stejně přejmenování a potvrzení smazání); titulek dialogu říká cílovou složku. Nová poznámka
  se otevře v novém tabu (domovský tab nahradí). Kam se zakládá (kořen, složka aktivní poznámky,
  pevná složka), určuje Nastavení → Soubory a odkazy. V potvrzovacím dialogu (smazání, hromadná operace)
  spustí hlavní tlačítko `Enter`, `Esc` zruší; u smazání bez koše je hlavní „Zrušit“. Chyba
  v zadání (např. „už existuje“) je přímo v dialogu a zmizí s další úpravou.
- **Hlášky** ve stavovém řádku: informace (výsledek akce, průběh exportu) je barvou textu a za
  5 s zmizí; chyba je červeně a zůstane, dokud ji nezavře `×`. Dlouhá hláška je zkrácená, celá je
  v nápovědě po najetí myší. Chyby systému jsou česky („chybí oprávnění“, „soubor nebo složka
  neexistuje“, „na disku není místo“…); vzácné druhy mají český úvod „systémová chyba:“ a za ním
  text systému.
- **Kontextové menu** pravým tlačítkem:
  - v editoru: schránka, „vložit jako prostý text“, vybrat vše, sbalení sekce, návrhy pravopisu;
    formátování jen s vypnutou plovoucí lištou nad výběrem (jinak je v ní);
  - na odkazu: otevřít, otevřít v novém tabu, kopírovat cíl;
  - na úkolu: upravit a přepnout stav;
  - v tabulce: řádky a sloupce;
  - ve stromu: otevřít v novém tabu, záložka, nová poznámka a složka, přejmenovat, duplikovat,
    přesunout do…, kopírovat cestu, ikona a barva, poznámka složky, ukázat ve správci souborů,
    přesunout do koše (nebo smazat natrvalo, podle nastavení mazání).

  Menu zavře klik mimo nebo `Esc`.
- **Posuvník** vpravo v editoru jde táhnout i kliknout do dráhy; při tažení výběru k okraji se roluje.
- **Příkazová paleta** `Ctrl+P`: všechny příkazy, i ty bez zkratky. Zapnutí či vypnutí modulů
  („Modul: zapnout/vypnout …“) nabídne, když dotaz obsahuje slovo „modul“. **Otevřít poznámku** `Ctrl+O`, **hledat v poznámkách**
  `Ctrl+Shift+F` (snese i překlep; otevřený výsledek skočí na shodu a `F3`, `Shift+F3` přejdou
  na další a předchozí), **nastavení** `Ctrl+,`. `Ctrl+O` hledá i kresby, plátna, PDF a přílohy,
  které jde otevřít (s příponou); „Vytvořit poznámku „…““ je vždy poslední řádek.
- **Hledání v poznámkách** nerozlišuje velikost písmen ani diakritiku: „ukol“ najde i „Úkol“,
  spočítá ho, v ukázkách řádků zvýrazní a po kliku označí v poznámce.
- **Taby** (`Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+W`, domovský tab `Ctrl+T`), **zpět a vpřed**
  v historii (`Alt+←`, `Alt+→`, boční tlačítka myši), **druhý panel** (`F6`). Každý tab si pamatuje
  kurzor, rolování a historii úprav.
- **Režimy editoru:** Live Preview (formátování se ukáže, značky zmizí mimo kurzor) a zdrojový režim,
  přepíná `Ctrl+E`; **režim čtení** `Ctrl+Shift+E`. Výchozí režim podle složky nebo vzoru:
  Nastavení → Editor → Režim podle složky (`[[editor.rule]]` v `config.toml`), pro jednu poznámku vlastnost `samar-mode` ve frontmatteru.
- **Hledat v poznámce** `Ctrl+F`, další a předchozí shoda `F3` a `Shift+F3`, **nahradit** `Ctrl+H`
  (i regulárním výrazem, s víceřádkovým výběrem i jen ve výběru). **Nahradit ve vaultu**
  `Ctrl+Shift+H` (i odkaz v hledání v poznámkách): náhled dotčených poznámek, potvrzení a vrácení
  příkazem „Vrátit poslední hromadnou operaci“.
- Poznámka se ukládá sama (`Ctrl+S` uloží hned); změnu z jiného programu Samar zachytí, a při
  souběžné úpravě ukáže nad textem pruh „Nechat moji verzi“ / „Načíst verzi z disku“. Dokud
  nevybereš, neukládá se; verze, kterou druhá nahradí, zůstane v historii verzí. Tlačítka
  z klávesnice: `Shift+F6`. Neuložený text z pádu nebo ukončení se nabídne k obnově po
  otevření vaultu (záchranné kopie).

## Strom souborů a záložky

- Složky nahoře; „Změnit řazení stromu“ (paleta) přepíná A–Z, Z–A a podle změny.
- **Klávesnice ve stromu:** klik myší na poznámku ji otevře a klávesnice zůstane ve stromu: řádek
  s fokusem je orámovaný a kurzor v textu není vidět. Klávesnici stromu dá i příkaz „Přejít do
  stromu / panelu / editoru“ (zkratka `Shift+F6`), strom se k řádku odroluje. Šipky nahoru a dolů
  posouvají výběr (`PageUp` a `PageDown` o 10 řádků, `Home` a `End` na začátek a konec), vpravo
  a vlevo rozbalí a sbalí složku, `Enter` otevře poznámku (`Shift+Enter` v novém tabu), `F2`
  přejmenuje, `Delete` smaže do koše, `Ctrl+Z` vrátí právě smazanou položku, `Esc` nebo `Tab`
  vrátí klávesnici editoru.
- **Psaní po kliku do stromu:** stačí začít psát. První znak i úprava textu (`Backspace`, `Ctrl+B`,
  `Ctrl+V`, `Ctrl+Z`, když není co vrátit z koše…) přejde do otevřené poznámky a klávesnice s ní.
  V režimu čtení a v pohledech bez textu zůstane stromu.
- **Klávesnice v pravém panelu:** další `Shift+F6` ze stromu dá klávesnici pravému panelu
  a třetí ji vrátí editoru (cyklus editor → strom → panel → editor). Položka s fokusem je
  orámovaná. Šipky nahoru a dolů (`Home`, `End`) chodí po zpětných, nepropojených a odchozích
  odkazech nebo po nadpisech osnovy, vlevo a vpravo přepínají záložky, `Enter` položku otevře
  (nadpis osnovy: skok na něj) a vrátí klávesnici editoru, `Esc` nebo `Tab` ji vrátí hned.
- Přesun tažením ve stromu nebo „Přesunout do…“ přepíše odkazy v ostatních poznámkách. Před
  přepsáním víc poznámek ukáže náhled. „Vrátit poslední hromadnou operaci“ (paleta) vrátí poslední
  přesun, přejmenování tagu, hromadnou úpravu vlastností, sloučení, rozdělení poznámky nebo
  nahrazení ve vaultu.
- Strom ukazuje i obrázky, zvuk a video; klik je otevře v systému.
- **Ikony a barvy** souborů a složek: „Ikona a barva…“ v kontextovém menu (`.samar/tree.toml`).
- **Poznámky složek** (modul): klik na složku otevře `Složka/Složka.md` (nebo `Složka.md` vedle ní,
  Nastavení → Poznámky a šablony → Poznámky složek); „Poznámka složky“ v menu složky ji založí.
- Po založení nebo otevření poznámky (přepínač, odkaz, paleta) se strom rozbalí a odroluje k ní.
- **Záložky:** „Přidat záložku“ a „Odebrat záložku“ v paletě (otevřená poznámka) nebo v menu stromu.
  Záložky jsou nad stromem (`.samar/bookmarks.toml`).
- Smazání jde do koše systému. Kde koš systému není (vault na připojené vzdálené složce), přesune se soubor do `.samar/trash` ve vaultu. Hláška „Smazáno: …“ má tlačítko „Zpět“, které soubor vrátí, a vydrží 10 s. Pohled „Koš“ (viz [Údržba](#údržba)) ho ukáže a obnoví.
- Do koše se maže bez dotazu; Samar se zeptá jen u složky s více položkami nebo se soubory, které strom neukazuje, a vždy u mazání bez koše.
- Kam se maže, určuje Nastavení → Soubory a odkazy → **Mazání** (`[files] delete-to`):
  - „Koš systému“ (`"trash"`, výchozí): popsáno výše, včetně zálohy v `.samar/trash`;
  - „Koš ve vaultu (.samar/trash)“ (`"vault"`): vždy do vaultu, koš systému se nezkouší. „Zpět“
    i pohled „Koš“ fungují stejně;
  - „Smazat přímo (koš serveru)“ (`"direct"`): bez koše Samaru a bez „Zpět“. Je pro vault na
    připojené složce cloudu, kde smazaný soubor skončí v koši serveru a obnovuje se tam. Na
    běžném disku je to smazání natrvalo. Historie verzí zůstává. Zapnout jde jen v rozsahu
    „Všechny vaulty“ (hodnota `"direct"` v `config.toml` samotného vaultu se nepoužije); vault
    si pak může vybrat některý z košů.

## Psaní

- Formátování: `Ctrl+B` tučně, `Ctrl+I` kurzívou, tabulky, úkoly `- [ ]`, callouty `> [!note]`,
  kód v ohradách (`Ctrl+K` vloží blok kódu), `$$ vzorce $$`, diagramy ` ```mermaid `.
- **Barevné zvýraznění** (modul Barevné zvýraznění): `Ctrl+Alt+1…4` obalí výběr barvou
  (zelená, oranžová, červená, fialová), `Ctrl+Alt+-` zvýraznění odebere. Číslice platí podle
  klávesy, i na české klávesnici. `==text==` má barvu
  z volby „Barva ==zvýraznění==“. V paletě jsou i „Zvýraznit výběr: …“ a „Barva textu: …“.
- **Editační zkratky:**

  | Zkratka | Akce |
  |---|---|
  | `Ctrl+D` | vybrat další výskyt (další kurzor) |
  | `Ctrl+klik`, `Ctrl+Alt+↑`/`↓` | přidat kurzor (Ctrl+klik na odkazu ho otevře); `Home`/`End` pak posunou všechny kurzory |
  | `Alt+↑`, `Alt+↓` | přesunout řádek |
  | `Ctrl+Shift+D` | duplikovat řádek |
  | `Ctrl+Shift+K` | smazat řádek |
  | `Ctrl+/` | komentář `%% %%` |
  | `Ctrl+1` … `Ctrl+6` | nadpis 1–6 (podle klávesy, i na české klávesnici) |
  | `Ctrl+Shift+L` | vložit odkaz `[text](url)` (adresa ve schránce obalí výběr) |
  | `Ctrl+Shift+V` | vložit text beze změny (bez převodu tabulky) |
  | `Tab`, `Shift+Tab` | odsadit; v tabulce přejít na další a předchozí buňku |

  Odrážky, číslovaný seznam, úkoly a „Nadpis: odebrat“ jsou v paletě bez zkratky. Všechny
  zkratky jde změnit (viz [Nastavení a zkratky](#nastavení-a-zkratky)).
- **Odkazy** `[[Poznámka]]`, `[[Poznámka#Nadpis]]`, `[[Poznámka|popisek]]`; našeptávač při psaní `[[`.
  Přejmenování a přesun souboru aktualizují odkazy. **Embedy** `![[Poznámka]]`,
  `![[Poznámka#Nadpis]]`, `![[Poznámka#^blok]]` a obrázky: panel ukáže obsah vysázený jako
  v Live Preview (formátování, barvy, obrázky, úkoly, tabulky, nejvýš 20 řádků, pak „…“).
  Klik na odkaz v panelu ho otevře (cíl se hledá od vložené poznámky), `Ctrl+klik` v novém tabu. Embed v embedu se ukáže do tří
  úrovní; embed, který vede zpátky (A vkládá B a B vkládá A), se nevnořuje a panel to napíše.
  Úkoly v panelu se zaškrtávají ve vložené poznámce, ne v panelu.
  Webový odkaz otevře `Ctrl+klik` (v režimu čtení klik) v prohlížeči.
- **Klik na odkaz:** v Live Preview prostý klik na vykreslený odkaz (mimo řádek s kurzorem) odkaz
  otevře, `Ctrl+klik` v novém tabu. Zdroj odkazu se upravuje kurzorem z klávesnice nebo klikem
  vedle odkazu. Našeptávač `[[` se otevře jen při psaní, ne po kliknutí. Odkaz na poznámku,
  která neexistuje, je tlumený.
- **Náhled odkazu** (modul): po podržení myši nad odkazem se ukáže začátek cíle; prodleva je
  v Nastavení → Lišty a panely → Náhled odkazu.
- **Emoji** (modul): `:` a část anglického názvu nabídne emoji (`:smile` → 😄; vypíná volba
  „Doplňovat po dvojtečce“, `[formatting] emoji-completion = false`), okno „Vložit emoji…“
  `Ctrl+Shift+J`.
- **Přílohy:** `Ctrl+V` s obrázkem ve schránce ho uloží do složky příloh a vloží odkaz
  (potřebuje `wl-paste`, na X11 `xclip`); soubor přetažený z jiné aplikace se zkopíruje do vaultu
  a vloží se odkaz. Složka příloh: Nastavení → Soubory a odkazy. Obrázek uprostřed řádku s textem
  (`Logo: ![[logo.png|64]]`, `![popis](cesta.png)`) Live Preview vykreslí v řádku, řádek se zvýší
  na výšku obrázku; řádek s kurzorem ukazuje zdroj. Vykreslí se i SVG (bez skriptů a bez
  načítání cizích souborů nebo adres z obrázku, na pozadí, takže editor nečeká). SVG větší než
  5 MB, s víc než 50 000 prvky po rozbalení odkazů, víc než 32 filtry nebo vnořené hlouběji než
  128 úrovní zůstane zdrojem, stejně jako SVG, jehož pravidla v `<style>` odkazují přes `url(#…)` na něco jiného než existující přechod nebo obsahují escape, komentář či `@import`, a SVG s duplicitním `id` nebo nečitelným odkazem `url(…)`; komprimované SVGZ se nezobrazuje. Dále se vykreslí obrázek v buňce tabulky, zmenšený na výšku
  řádku; svislici před velikostí je v tabulce potřeba escapovat (`![[logo.svg\|48]]`). Export HTML
  a PDF obrázky z buněk tabulky vloží také. Obrázky z internetu (`![](https://…)`) se
  stahují jen se zapnutou globální volbou „Stahovat obrázky z internetu“ a nikdy z místní sítě.
- **Tagy** `#tag`, `#projekt/podtag` a **vlastnosti** ve frontmatteru (YAML); záložky Osnova,
  Vlastnosti a Tagy jsou v pravém panelu. Hodnota vlastnosti se uloží, jakmile pole opustíš;
  `Tab` jde po vlastnostech a zaškrtávátko přepíná mezerník.
  `Tab` a `Shift+Tab` ji uloží a přejdou na sousední vlastnost (dokola), `Enter` ji uloží a `Esc`
  vrátí původní; obojí pak vrátí klávesnici do textu. Neplatná zůstane rozepsaná s chybou u pole,
  i po zavření a novém spuštění aplikace (drží se ve stavu aplikace, ne ve vaultu). V záložce Tagy „Přejmenovat nebo sloučit #tag…“ přepíše
  tag ve všech poznámkách (s náhledem).
- **Šablony** a **denní, týdenní a měsíční poznámky**: v paletě příkazů („Šablona: vložit do
  poznámky…“, „Denní poznámka: dnes“…). Kalendář je záložka pravého panelu.

## Skládání, zoom a pravopis

- **Skládání** (modul): `Ctrl+Alt+F` sbalí nebo rozbalí nadpis s jeho sekcí nebo položku seznamu
  s vnořenými položkami (paleta „Skládání: sbalit nebo rozbalit nadpis či položku“, kontextové
  menu). „Skládání: sbalit všechny nadpisy“ a „Skládání: rozbalit vše“ jsou v paletě. Za sbaleným
  řádkem je `⋯`, klik na něj rozbalí. Šipka u nadpisu v okraji není.
- **Zoom textu** (modul): `Ctrl+kolečko`, `Ctrl+=`, `Ctrl+-`, `Ctrl+0`. Velikost zůstane i po
  restartu.
- **Kontrola pravopisu** (modul): neznámá slova jsou podtržená, návrhy a „Přidat do slovníku“
  jsou v kontextovém menu. Čeština a angličtina jsou přibalené a fungují hned, bez dalšího
  programu; jazyky jsou v Nastavení → Psaní a úpravy → Kontrola pravopisu (výchozí `cs_CZ, en_US`). Další jazyk
  přidáš tak, že soubory slovníku ve formátu Hunspellu (např. `de_DE.aff` a `de_DE.dic`) vložíš do
  `~/.local/share/samar/dictionaries` a v nabídce jazyků ho zaškrtneš (jazyk bez slovníku je označený „slovník chybí“); použijí se i slovníky
  nainstalované v systému (`/usr/share/hunspell`). Vlastní slova jsou v `.samar/slovnik.txt`;
  běžné výrazy aplikace („vault“, „wikilink“, „Markdown“…) Samar zná. V režimu čtení se nic
  nepodtrhává.
  Kontrola běží po otevření a uložení poznámky. Slova se podtrhnou hned, návrhy se u nich
  doplňují postupně (nejvýš k 200 novým slovům při jedné kontrole).

## Úkoly

Řádky `- [ ] text 📅 2026-12-01 ⏫` jsou úkoly (termín, priorita, opakování, závislosti 🆔/⛔).

- `Ctrl+L` přepne stav úkolu, `Ctrl+Shift+T` otevře dialog úkolu (vytvořit nebo upravit): `Tab`
  a `Shift+Tab` chodí mezi poli a tlačítky, `Enter` uloží, `Esc` zruší. Nahoře jsou Popis,
  Termín, Priorita a Opakování, ostatní pole pod „Další údaje“ (vyplněná se rozbalí sama).
  Opakování má předvolby (Každý den, Každé 2 týdny…), „Vlastní…“ bere česky i pravidla pluginu
  Tasks (`každé 3 dny`, `every 3 days`) a do souboru vždy zapíše tvar pluginu. Odložení
  o den a týden a změna priority jsou v paletě.
- „Úkoly: seznam, kanban, měsíc a agenda“ (`Ctrl+Alt+U`) ukáže úkoly celého vaultu. Seznam,
  kanban a měsíc filtrují tlačítka Nehotové, Dnes, Po termínu a Vše, „Vlastní dotaz“ ukáže pole
  pro dotaz v jazyce pluginu Tasks. Termín, který už minul, je barvou chyby s textem „po
  termínu“. V měsíci se tlačítko měření času ukáže po najetí na úkol. Prázdné sloupce kanbanu
  jsou úzké; co se nevejde, jde odrolovat lištou dole.
- Blok ` ```tasks ` v poznámce ukáže výsledek dotazu v jazyce pluginu Tasks (`not done`,
  `due before tomorrow`, `group by`…).
- „Čas: Pomodoro a měření času“: časovač a měření času u úkolů („Úkol: měřit čas“).
- **Nástěnka Kanban** (modul): poznámka s `kanban-plugin: basic` ve frontmatteru (formát pluginu
  Kanban) se ukáže jako nástěnka; karty jde přetahovat, přepínač „Nástěnka / Markdown“ (`Ctrl+E`)
  ukáže zdroj. Na nástěnce text není vidět, proto na ní nefungují úpravy textu ani `Ctrl+F`;
  vrátit a znovu ano.

## Bloky v poznámkách

| Blok | K čemu |
|---|---|
| ` ```mermaid ` | diagramy (flowchart, sequence, class, ER, C4, architecture, state, pie, gantt, timeline, mindmap); export do SVG a PNG z palety |
| ` ```toc ` | obsah poznámky (volby `title`, `minLevel`, `maxLevel`) |
| ` ```tasks ` | dotaz na úkoly |
| ` ```query ` | tabulka, seznam nebo karty poznámek: `table pole…` / `list` / `cards`, `from "Složka" or #tag`, `where`, `sort`, `group by`, `flatten`, `limit` |
| ` ```base ` | pohled ve stylu Obsidian Bases (YAML: `filters`, `formulas`, `views` typu `table` nebo `cards`) |
| ` ```progress ` | ukazatel průběhu (`value` a `max`, nebo `tasks: this` pro úkoly poznámky) |
| ` ```heatmap ` | počty po dnech (např. `source: tasks` pro dokončené úkoly) |
| ` ```button ` | tlačítko: `action: command` (`command: daily-note`), `action: template` (`template: název`) nebo `action: open` (`open: poznámka nebo adresa`) |
| ` ```dataview `, ` ```dataviewjs ` | bloky z Obsidianu (viz [První spuštění](#první-spuštění)) |
| ` ```columns `, ` ```timeline `, ` ```statblock ` | sloupce, osa událostí, karta příšery |
| ` ```map ` | mapa poznámek se souřadnicemi (OpenStreetMap vyžaduje `map.network` v globálním nastavení) |
| ` ```samar-js ` | skript v JavaScriptu (QuickJS) s přístupem k poznámkám |
| ` ```jira ` | stav úkolů z Jiry (viz Integrace) |

Příklady všech bloků jsou ve `fixtures/vault/` (deklarativní bloky a skripty v `Skripty.md`).
Blok vypnutého modulu se ukáže jako obyčejný kód.

### Skripty `samar-js`

Skript běží v QuickJS bez sítě a bez disku mimo vault, s limitem času a paměti. Dostupné:

- `vault.pages({ folder, tag })`, `vault.page(cesta)`, `vault.read(cesta)`, `vault.search(dotaz)`;
  `here` (aktuální poznámka), `tasks` (úkoly vaultu), `state`, `setState()`, `open()`, `run()`
  (příkaz palety), `console.log()`;
- `ui.text`, `ui.header`, `ui.list`, `ui.table`, `ui.card`, `ui.grid`, `ui.link`, `ui.progress`,
  `ui.heatmap`, `ui.chart` (sloupcový, čárový, koláčový), `ui.input` a `ui.button`.
  Graf se barví podle motivu: první řada má barvu zvýraznění, další řady mají odstíny
  čitelné na světlém i tmavém pozadí.

Sdílené moduly jdou importovat z `.samar/scripts/`.

Chyba ve skriptu se ukáže místo výstupu: řádek v bloku i v poznámce, český popis druhu chyby
(„neznámý název“, „chyba v zápisu kódu“, „hodnota nemá očekávaný typ“…) a na dalším řádku
v uvozovkách původní text interpretu, např. `Interpret hlásí: „ReferenceError: x is not defined“`.

### Wasm rozšíření

Rozšíření (`.wasm` komponenta) v `.samar/extensions/` přidá vlastní typ bloku. Ukázka je
v repozitáři v `extensions/samar-slova` (blok ` ```slova `). Oprávnění `read`, `write` a `network`
se `sha256` souboru platí jen z globálního `config.toml`. Zapneš je v Nastavení u modulu Rozšíření
s „Platí pro: Všechny vaulty“, nebo ručně:

```toml
[extensions.samar-slova]
read = true
sha256 = "…"        # otisk souboru; bez shody se oprávnění nepoužijí
```

Bez oprávnění rozšíření běží, ale k poznámkám nesmí; blok pak napíše, co mu chybí a kde to povolit.
Když se soubor od schválení změní, oprávnění přestanou platit: blok to napíše a položka v Nastavení
ukáže „otisk nesouhlasí“ i to, která oprávnění teď neplatí. Stejně ukáže soubor, který nikdo
neschválil nebo který ve vaultu chybí. Sbalená karta modulu pak píše, kolik rozšíření čeká na
schválení. Změnu souboru na disku otevřené Nastavení pozná samo.

Poškozený soubor (nebo soubor, který rozšířením není) položka označí „poškozený soubor, rozšíření
neběží“ a schválit nejde. Blok pojmenovaný stejně jako soubor pak místo výsledku ukáže „Soubor
zly.wasm je poškozený nebo to není rozšíření.“ Po otevření vaultu na rozšíření, která potřebují
pozornost, upozorní stavový řádek; když jich je víc, napíše jejich počet a podrobnosti jsou u položek.
Když se hláška do stavového řádku nevejde, ustoupí jí ostatní údaje, a teprve pak se zkrátí; celý text
je v bublině po najetí myší.

„Schválit novou verzi“ (u nového souboru „Schválit soubor“) se nejdřív zeptá. Dotaz vypíše název
rozšíření, oprávnění, která začnou platit (Čtení poznámek, Změna poznámek, Přístup k síti), cestu
souboru ve vaultu a dosavadní i nový otisk; „Zobrazit celé otisky“ je ukáže bez zkrácení. `Enter`
a `Esc` dotaz zruší. Teprve „Schválit“ zapíše nový otisk do společného nastavení a Nastavení to dole
potvrdí. Když se soubor nebo oprávnění mezitím změní, nezapíše se nic a položka tě vyzve ke kontrole.
Schválit jde jen soubor otevřeného vaultu.

Vault smí rozšíření jen vypnout. Oprávnění, otisk ani zapnutí z jeho `config.toml` neplatí a schválit
je nejde. Rozšíření vypnuté ve společném nastavení vault nezapne: přepínač „Zapnuté“ je u něj
zamčený a souhrn píše, která oprávnění budou platit po zapnutí. Položka s oprávněními ve vaultu má
pod souhrnem poznámku „Oprávnění zapsaná ve vaultu se nepoužijí.“ Rozbalená místo ní vyjmenuje, co je
ve vaultu zapsané, a „Odebrat zapsaná oprávnění“ tato oprávnění i s otiskem z jeho `config.toml` smaže (ostatní
volby položky zůstanou, „Zpět“ v hlášce je vrátí). Odkaz „Otevřít ve společném nastavení“ přepne
„Platí pro“ na Všechny vaulty a rozbalí tam stejné rozšíření; když tam není, předvyplní novou položku
s vypnutými oprávněními.

## Pohledy

- **Graf** (`Ctrl+Shift+G`): graf odkazů, lokální graf a radar podle témat a priority. `Tab` chodí
  mezi poli filtru a tlačítky nad grafem. „Legenda“ ukáže, co která barva uzlu znamená;
  vlastní barvu má osm nejčastějších tagů nebo složek, zbytek je „ostatní“.
- **Plátno, kresby, diagramy:** soubory `.canvas`, `.excalidraw(.md)` a `.drawio(.svg)` se otevřou
  jako taby; kreslí se nástroji v liště (výběr, obdélník, elipsa, čára, šipka, tužka, text), změny
  se ukládají hned a jdou vrátit. „Nové plátno“ a podobně: paleta příkazů. Karty plátna ukazují
  Markdown bez značek: nadpisy větším tučným písmem, odrážky jako tečky, úkoly jako zaškrtávátka,
  z odkazů jen text; co se do karty nevejde, utne „…“.
- **Čtečka:** `.pdf` a `.epub`; anotace se ukládají do poznámky `<soubor>.anotace.md`.

## Údržba

- **Linter:** „Linter: upravit poznámku“; s volbou „při uložení“ upraví poznámku i `Ctrl+S`
  (automatické ukládání neformátuje). Ve stavovém řádku řekne, jestli poznámku upravil (vrátí
  `Ctrl+Z`), nebo jestli odpovídá pravidlům. Pravidla jsou pravidla **markdownlint** se stejnými
  výchozími hodnotami, takže poznámku jiný editor s markdownlint nepřeformátuje. Výjimkou jsou
  MD018, MD020 (`##Nadpis` bez mezery) a MD037 (`** text **`): ve výchozím stavu jsou vypnuté,
  protože Obsidian takový řádek ukazuje jako text a oprava by z něj udělala nadpis nebo tučné
  písmo. Linter opravuje jen to, co markdownlint umí opravit sám a co nemění obsah: odrážky (MD004, MD005, MD007, MD029,
  MD030, MD032), mezery a tabulátory (MD009, MD010, MD027), prázdné řádky (MD012, MD022, MD031,
  MD058, MD047), nadpisy (MD018–MD021, MD023), zvýraznění, kód a odkazy v řádku (MD037–MD039,
  MD049, MD050) a holé adresy (MD034, `<https://…>`). Každé pravidlo jde vypnout v Nastavení →
  Psaní a úpravy → Linter (u volby je kód pravidla). Frontmatter, bloky kódu, matematika, komentáře `%%…%%`, HTML,
  wikilinky, callouty, tagy (`#tag` na začátku řádku není nadpis), úkoly a ID bloků zůstanou.
  Pravidla, která markdownlint opravit neumí (úrovně nadpisů MD001, délka řádku MD013, jeden
  nadpis 1. úrovně MD025…), linter nehlásí. Zalomení řádku (dvě mezery na konci) zůstane.
  Kresby Excalidraw (`.excalidraw.md`) a nástěnky Kanban (`kanban-plugin` ve frontmatteru) linter
  nemění vůbec: jejich formát drží plugin Obsidianu.
- **Historie verzí:** „Historie verzí: obnovit…“. Verze vznikají při ukládání (interval, stáří
  a strop velikosti v Nastavení → Poznámky a šablony → Historie verzí).
- **Koš** (dole v levém panelu nebo v paletě): co je v koši z tohoto vaultu, jde obnovit nebo smazat natrvalo,
  „Vysypat…“ smaže vše. Každé mazání natrvalo se nejdřív zeptá a `Enter` ho nepotvrdí. Smazanou poznámku jde obnovit i z historie verzí a u verzí
  poznámky ukázat rozdíl proti aktuálnímu textu. Rozdíl je nahoře v pohledu a ukazuje jen změněné
  řádky se třemi řádky okolí a počtem přidaných (+) a odebraných (−) řádků; nezměněné úseky jsou
  sbalené („… 40 řádků beze změn (rozbalit)“) a klik je rozbalí. Historie jde s poznámkou při přejmenování;
  historie smazaných poznámek zmizí po „Držet dní“.
- **Slučování a rozdělení poznámek:** „Poznámka: sloučit do jiné…“ připojí otevřenou poznámku na konec jiné
  a přesměruje na ni odkazy; „Poznámka: extrahovat výběr do nové…“ udělá z výběru novou poznámku
  a nahradí ho odkazem. „Poznámka: rozdělit podle nadpisů nebo v místě kurzoru…“ rozdělí otevřenou
  poznámku podle nadpisů zvolené úrovně nebo v místě kurzoru; části se přesunou do nových poznámek
  a v původní zůstanou odkazy na ně.
- **Vlastnosti:** „Vlastnosti: rychlá a hromadná úprava…“ nastaví, přejmenuje nebo odebere
  vlastnost v otevřené poznámce, ve složce, u poznámek s tagem nebo v celém vaultu.
- **Import:** „Import: JSON/CSV do poznámek…“ udělá z každého záznamu poznámku; šablona dostane
  hodnoty jako `{{field:sloupec}}`, bez šablony se sloupce zapíšou jako vlastnosti.

## Export a tisk

Modul Export a tisk, příkazy v paletě:

- „Export: poznámka do PDF…“ a „Export: poznámka do HTML…“ uloží soubor (HTML má obrázky
  a diagramy uvnitř);
- „Export: kopírovat poznámku jako HTML“ dá poznámku do schránky (potřebuje `wl-copy`, na X11
  `xclip`);
- „Tisk: vytisknout poznámku…“ připraví PDF a otevře ho v systémovém prohlížeči PDF, tiskne se
  z něj. Vlastní tiskový dialog Samar nemá.

Diagramy Mermaid a vzorce se vykreslí. Vlastní bloky (`tasks`, `query`, `dataview`, `samar-js`,
`toc`, `columns` a další) a embedy poznámek `![[Poznámka]]` vyjdou jako jejich výsledek, stejně jako
v Live Preview. Blok vypnutého modulu nebo blok bez výsledku zůstane v exportu zdrojem
s upozorněním; blok `jira` použije jen už stažený výsledek. S vypnutým modulem Tabulky zůstanou
tabulky poznámky i v exportu textem. Komentáře `%% %%` se vynechají.

## Integrace

Vše, co spouští program nebo sahá na internet, se zapíná **jen mimo vault**, v globálním nastavení
(`~/.config/samar/config.toml`, připojení WebDAV v `sync.toml` vedle něj); cizí vault tak nemůže nic
spustit ani posílat soubory na vlastní server:

- **AI agent:** panel „AI agent“ spustí Claude Code, Codex nebo OpenCode s vaultem jako pracovním adresářem;
  „AI: upravit výběr agentem…“ pošle vybraný text. Příkaz jde změnit (`agent.command`).
- **Jira:** `[jira] url`, `email`, `token`; blok ` ```jira ` s `key: PROJ-1` nebo `jql: …`.
  „Jira: obnovit bloky“ zahodí stažené výsledky; hláška řekne, jestli otevřená poznámka blok
  `jira` má, nebo že žádná poznámka otevřená není (ostatní poznámky načtou bloky znovu při
  otevření). Když Jira dotaz odmítne (chyba v JQL, neexistující úkol), blok ukáže její důvod.
- **Import médií:** tab „Média“, hledání seriálů, filmů, alb a her (`media-import.network`).
- **Synchronizace (WebDAV):** každý vault se svou složkou na serveru, viz níže.
- **Úkoly v kalendáři (CalDAV):** úkoly s termínem v kalendářové službě, viz níže.

### Synchronizace (WebDAV)

Každý vault má **vlastní připojení**. Nastavuje se v **Nastavení → Vaulty**, i u vaultu, který není
otevřený:

1. U vaultu zvol „Připojit WebDAV…“ a vyplň adresu složky na serveru (např.
   `https://dav.example.com/poznamky`), uživatele (např. `user`) a heslo. Dva vaulty nemůžou
   používat tutéž složku na serveru ani složku uvnitř té druhé, poznámky by se smíchaly.
2. „Ověřit připojení“ zkontroluje údaje stejně jako uložení, zkusí přihlášení a řekne, co je
   špatně; na server nic nezapisuje. Složku, která na serveru ještě není, založí první
   synchronizace.
3. „Uložit“ (nebo Enter) připojení uloží. Čeká-li klíčenka na odemčení, formulář ukazuje „Čekám na
   klíčenku…“ a aplikace běží dál. „Zrušit“ a `Esc` formulář zavřou. I ony, zavření Nastavení,
   otevření jiného vaultu i zavření celé aplikace se u změněného formuláře zeptají, jestli údaje
   uložit, zahodit, nebo se k nim vrátit.

Chyba je pod polem, kterého se týká. Karta vaultu ukazuje, kdy připojení naposledy fungovalo: „Ověřeno“
nebo „Poslední synchronizace“ s časem (pamatuje se i po ukončení aplikace), jinak „Uloženo, zatím
neověřeno“, a jak se synchronizuje: „Synchronizuje se jen ručně.“, „Synchronizuje se samo po N
minutách.“, nebo před první synchronizací „Automaticky začne až po první synchronizaci.“ Po uložení
nového připojení otevřeného vaultu se plán první synchronizace spočítá a ukáže hned; do první
synchronizace je tlačítko „Synchronizovat teď“ zvýrazněné. Karta ukazuje také, jestli je uložené
heslo (i to, že je uložené čitelně); dokud klíčenka neodpoví, stojí tam „Zjišťuji…“.
Je-li klíčenka zamčená, karta to řekne a „Zkusit znovu“ požádá o její odemčení. Když se výzva
k odemčení neukáže, odemkni klíčenku v systému, např. v aplikaci Hesla a klíče, a zkus to znovu.

Další volby formuláře: **Povolit nešifrované http://** (jen pro server v důvěryhodné síti),
**Šifrovat obsah souborů** heslem o aspoň 8 znacích (názvy souborů zůstanou vidět, všechna zařízení
musí mít stejné heslo a při jeho ztrátě nejdou soubory na serveru přečíst), **Synchronizovat
každých** tolik minut (0 = jen ručně) a **Přenášet i nastavení vaultu**.

- **Spuštění:** „Synchronizovat teď“ u otevřeného vaultu, příkaz „Synchronizovat vault (WebDAV) teď“,
  nebo sama po nastavených minutách. Synchronizuje se jen otevřený vault se zapnutým modulem
  Synchronizace. První běh ukáže plán a víc mazání najednou čeká na potvrzení. Dotaz vypíše soubory
  jménem, zvlášť ty, které se smažou na serveru, a ty, které se smažou v tomto počítači (jejich
  kopie zůstane v `.samar/sync-trash`); z každé skupiny nejvýš pět, zbytek počtem. Enter dotaz
  nepotvrdí: patří tlačítku „Teď ne“, které nic nezmění a dotaz nechá čekat. Po ručním spuštění se
  dotaz na mazání ukáže hned; automatický běh ho neotevírá a ve stavovém řádku nechá „Sync: N
  smazání čeká na potvrzení“, na které stačí kliknout, a na kartě vaultu odkaz „Potvrdit mazání…“.
  Mazání, které jednou čekalo, čeká dál, i když jich mezitím ubude (část souborů vrátíš nebo
  potvrdíš jen některá): samo se nesmaže nikdy. Čekat přestane po potvrzení, nebo když se soubor
  vrátí. Konflikty se slučují po řádcích, jinak vznikne kopie „(konflikt …)“.
- **Chyba:** stavový řádek hlásí krátce „Sync: nepovedlo se“; celý text je v bublině a na kartě
  vaultu. Když server neodpovídá, karta říká „Server neodpovídá. Zkontroluj adresu a připojení
  k síti.“ a technický důvod je v bublině. Mazání, které čekalo na potvrzení, chyba neschová:
  zůstává ve stavovém řádku i na kartě vedle ní.
- **Úzké okno:** když se stavový řádek nevejde, zmizí nejdřív vedlejší údaje (index, počet slov,
  pozice kurzoru). Stav synchronizace, který na tebe čeká, zůstává; nevejde-li se ani tak, zkrátí
  se výpustkou na celá slova a celý je v bublině. Souhrn běhu začíná konflikty a zkracuje se taky
  jen na celá slova.
- **Úprava:** „Upravit připojení“. Uložené heslo se neukazuje, prázdné pole ho ponechá; pro jiný
  server nebo uživatele se musí zadat znovu. Když se úprava neuloží, platí dál celé původní
  připojení i s hesly.
- **Odpojení:** „Odpojit“ synchronizaci vaultu zruší a odstraní jeho uložené heslo. Na serveru ani ve
  vaultu se nic nesmaže a vault jde připojit znovu. Než klíčenka heslo smaže, karta ukazuje
  „Odpojuji…“ a její tlačítka jsou zašedlá. Je-li klíčenka zamčená nebo neodpoví, vault se odpojí,
  ale karta řekne, že heslo v klíčence zůstalo, a nabídne „Smazat heslo“. Samar si to pamatuje i po
  ukončení a heslo smaže sám, jakmile klíčenku příště úspěšně použije, třeba při novém připojení.
- **Kde je co uložené:** připojení jsou v souboru `sync.toml` vedle globálního `config.toml`
  (`~/.config/samar/sync.toml`), nikdy ve vaultu. Hesla jsou v systémové klíčence (`secret-tool`),
  pro každý vault zvlášť. Když klíčenka není dostupná, Samar se zeptá, jestli smí heslo uložit čitelně
  do `sync.toml` (smí ho číst jen tvůj účet); bez souhlasu připojení neuloží. Čitelné heslo se do
  klíčenky zkusí přesunout při dalším uložení připojení, ne při synchronizaci. U zamčené klíčenky
  nabídne hlavně „Zkusit znovu“. Zámek zjišťuje přes `gdbus` nebo `busctl`; bez nich zamčenou
  klíčenku od chybějícího hesla nemusí poznat.
- **Dřívější společné připojení** (`[sync]` v globálním `config.toml`) platí dál jen pro vaulty, které
  se s ním už synchronizovaly; mají u sebe „Společné připojení“. Uložením úprav dostane vault
  vlastní. Nepřipojenému vaultu ho předá „Použít společné připojení“. V Nastavení už se společné
  připojení měnit nedá; když ho žádný vault nepoužívá, jde oddíl `[sync]` ze souboru smazat.
- **Nastavení vaultu** se přenáší spolu s poznámkami (výchozí zapnuto), aby zařízení připojená ke
  stejné složce měla vault nastavený stejně: `.samar/config.toml`, `theme.toml`, `types.toml`,
  `tree.toml`, `bookmarks.toml`, `slovnik.txt`, nástěnky (`dashboards/`) a šablony (`templates/`).
  Nepřenáší se připojení k serveru, historie verzí, koše, záchranné kopie, skripty ani rozšíření.
  Liší-li se nastavení na serveru a v zařízení, platí verze ze serveru a místní se uloží vedle jako
  kopie „(konflikt …)“.

### Úkoly v kalendáři (CalDAV)

Modul **Úkoly v kalendáři (CalDAV)** posílá úkoly z poznámek do kalendářové služby (Nextcloud,
Radicale, Baïkal a další servery CalDAV) a změny z ní vrací do poznámek. Úkoly pak vidíš a
odškrtáváš i v aplikaci na úkoly v telefonu. Potřebuje zapnutý modul Úkoly.

**Co se synchronizuje:** každý nedokončený úkol s termínem (`📅`) dostane ve službě jednu položku
úkolu (`VTODO`); když ho pak dokončíš nebo zrušíš, stav se přenese. Úkoly bez termínu a úkoly už
hotové zůstávají jen v poznámkách. Řádky v poznámkách zůstanou čisté, vazbu na položku ve službě si
Samar pamatuje ve vaultu v souboru `.samar/caldav-state.json`.

| V poznámce | Ve službě |
|---|---|
| text úkolu | název |
| termín `📅` | termín |
| začátek `🛫` | začátek |
| plánované datum `⏳` | plánované datum (vlastní pole Samaru, jiné aplikace ho neukazují) |
| priorita `🔺 ⏫ 🔼 🔽 ⏬` | priorita |
| stav: otevřený, rozpracovaný, hotový, zrušený | stav |
| opakování `🔁` | opakování |

**Připojení** se nastavuje v **Nastavení → Vaulty**, na kartě vaultu v části „Úkoly v kalendáři“:

1. Zvol „Připojit kalendář…“ a vyplň adresu, uživatele (např. `user`) a heslo. Kde to služba
   nabízí, použij **heslo aplikace**, ne heslo k účtu; u účtu s dvoufázovým ověřením to jinak nejde.
2. Adresa může být přímo kalendář pro úkoly (např. `https://server.example/dav/kalendare/ukoly/`),
   nebo jen adresa účtu či serveru. „Najít kalendáře“ se pak přihlásí a pod pokynem „Vyber
   kalendář:“ vypíše kalendáře, do kterých jdou ukládat úkoly, jako volby s kolečkem. Výběr
   vyplní adresu, kolečko se vyplní a pod formulářem stojí „Vybráno: … Potvrď tlačítkem Uložit.“;
   jediný nalezený kalendář se vybere sám. Mají-li dva kalendáře stejný název, je pod ním i adresa.
   Hledá se vždy v celém účtu, i když je v poli adresa jednoho kalendáře (třeba už připojeného):
   ten je v seznamu vybraný a jde vyměnit za jiný.
3. „Ověřit připojení“ zkusí přihlášení a zjistí, jestli kalendář přijímá úkoly; nic nezapisuje.
4. **Synchronizovat každých** tolik minut (0 = jen ručně) a **Povolit nešifrované http://** (jen pro
   server v důvěryhodné síti) fungují jako u WebDAV.
5. „Uložit“ adresu ověří stejně jako „Ověřit připojení“. Adresu, na které není kalendář pro úkoly,
   neuloží, řekne to u pole adresy a rovnou vyhledá kalendáře na serveru; dokud si z nich
   nevybereš, zůstává u adresy „Tohle není kalendář pro úkoly. Vyber jeden ze seznamu níže.“
   Špatné heslo hlásí u pole hesla. Když server neodpovídá, připojení se uloží s upozorněním
   „Uloženo, zatím neověřeno: server neodpovídá.“

Heslo je v systémové klíčence, připojení v souboru `sync.toml` vedle globálního `config.toml`, nikdy
ve vaultu. Bez dostupné klíčenky se Samar zeptá, jestli smí heslo uložit čitelně do `sync.toml`.
Čitelné heslo se do klíčenky zkusí přesunout při dalším uložení připojení, ne při synchronizaci.

**Na Androidu** je připojení v **Nastavení → Synchronizace**, v oddíle „Úkoly v kalendáři“ pod
připojením poznámek, zvlášť pro každý vault. Fungují tam stejně „Najít kalendáře“, „Ověřit
připojení“, plán první synchronizace i dotaz na hromadné mazání. Heslo je zašifrované klíčem
z úložiště klíčů Androidu. Na pozadí se úkoly synchronizují nejdřív po potvrzení první
synchronizace a nejčastěji jednou za 15 minut; běh na pozadí nikdy nic nepotvrzuje, čekající
mazání jen ukáže ve stavu.
Po změně serveru nebo uživatele se heslo zadává znovu.

- **Spuštění:** „Synchronizovat úkoly teď“ na kartě otevřeného vaultu, příkaz „Synchronizovat úkoly
  s kalendářem teď“, nebo samo po nastavených minutách. Synchronizuje se jen otevřený vault a nikdy
  současně se synchronizací souborů. Výsledek je ve stavovém řádku (např. „Úkoly 14:05: 2 nahrány,
  1 změněn v poznámkách“) a na kartě vaultu. Chybu stavový řádek hlásí krátce („Úkoly: nepovedlo
  se“); celý text je v bublině a na kartě vaultu, kliknutí otevře Nastavení → Vaulty.
- **První synchronizace** s kalendářem nejdřív ukáže plán: kolik úkolů se nahraje, kolik jich
  přibude v poznámkách a kolik se změní. Po uložení nového připojení otevřeného vaultu se plán
  spočítá a ukáže hned. Provede se až po potvrzení a sama od sebe se nespustí; do té doby karta
  říká „Automaticky začne až po první synchronizaci.“ a plán znovu otevře zvýrazněné tlačítko
  „Synchronizovat úkoly teď“.
- **Nové úkoly ze služby** se připíšou do denní poznámky dne svého termínu (volba „Nové úkoly ze
  služby ukládat do denní poznámky dne termínu“, potřebuje modul Denní poznámky); chybějící denní
  poznámka se založí. Jinak jdou do poznámky z volby „Poznámka pro nové úkoly ze služby, které do
  denní poznámky nejdou“ (výchozí „Přijaté úkoly“) v kořeni vaultu.
- **Mazání:** úkol smazaný ve službě se v poznámce označí jako zrušený, řádek nezmizí. Úkol smazaný
  z poznámky (nebo úkol, kterému zmizel termín) se smaže i ve službě.
- **Pojistka proti hromadnému mazání:** má-li jeden běh smazat nebo zrušit víc než tři úkoly nebo
  víc než čtvrtinu synchronizovaných, nic nesmaže a čeká na potvrzení. Dotaz vypíše úkoly jménem,
  zvlášť ty, které se smažou v kalendáři, a ty, které se označí jako zrušené v poznámkách (z každé
  skupiny nejvýš pět, zbytek počtem). Tlačítko říká, co se stane: „Označit jako zrušené“ (jen
  v poznámkách, řádky zůstanou), „Smazat v kalendáři“, nebo „Potvrdit a synchronizovat“ (obojí).
  Enter takový dotaz nepotvrdí: patří tlačítku „Teď ne“, které nic nezmění a dotaz nechá čekat.
- **Automatický běh dotaz neotevírá**, abys o nic nepřišel při psaní: ve stavovém řádku zůstane
  „Úkoly: N smazání čeká na potvrzení“ a dotaz otevře kliknutí na ten text nebo odkaz „Potvrdit
  mazání…“ na kartě vaultu. Po ručním spuštění se dotaz ukáže hned. Odložené mazání čeká dál,
  i když jich mezitím ubude, a neschová ho ani chyba dalšího běhu.
- **Konflikty** se řeší po polích: změníš-li v poznámce termín a ve službě prioritu, platí obojí.
  Změní-li se stejné pole na obou stranách, vyhraje novější změna a dosavadní verze poznámky se
  uloží do historie verzí (je-li modul Historie zapnutý). Stavový řádek ukáže počet („2
  konflikty“, v souhrnu vždy první); karta vaultu a bublina stavu pod nadpisem „Konflikty
  z 14:05“ jmenují úkol a zahozenou hodnotu, např. „Objednat revizi: ponechán termín
  „2027-02-01“ z poznámky, z kalendáře zahozen „2027-03-01“.“ (nejvýš pět, zbytek počtem). Seznam
  zůstává i po dalších bězích, dokud ho nenahradí další konflikt nebo dokud kalendář neodpojíš.
  Mazání, které čeká na potvrzení, čeká i po novém spuštění aplikace: karta ukáže čas poslední
  synchronizace a odkaz na dotaz.
- **Úprava a odpojení:** „Upravit připojení“ a „Odpojit“ v části „Úkoly v kalendáři“. Odpojení
  odstraní připojení a uložené heslo; úkoly v poznámkách i ve službě zůstanou.

Omezení:

- Synchronizují se jen úkoly, ne události kalendáře.
- Termíny jsou celé dny. Čas dne nastavený ve službě se v poznámce neukazuje.
- U opakování „when done“ je ve službě jen aktuální výskyt úkolu.
- Přihlášení je jménem a heslem; služby, které vyžadují přihlášení přes prohlížeč (OAuth), připojit
  nejdou.

## Nastavení a zkratky

- **Nastavení** otevře i zavře `Ctrl+,`; je to okno nad ztmavenou aplikací (v malém okně přes celou
  plochu). Zavře ho i křížek vpravo nahoře a `Esc` (ten nejdřív zavře otevřený seznam, vymaže
  hledání a zavře formulář připojení), klik vedle okna ne. Volby jsou v kartách podle toho, čeho se týkají; celý
  popis volby je v bublině.
  Vlevo jsou oddíly aplikace (Obecné, Vzhled, Editor, Soubory a odkazy, Vaulty, Zkratky, O aplikaci)
  a skupiny modulů: Úkoly a čas, Poznámky a šablony, Psaní a úpravy, Lišty a panely, Bloky
  a skripty, Kresby a dokumenty, Propojení a přenos. Ikona Moduly v levém panelu otevře
  první skupinu.
- **Nastavení bez myši:** `Tab` a `Shift+Tab` procházejí ovládací prvky okna (seznam oddílů vlevo je
  jedna zastávka, pak hlavička a stránka) a krouží jen v něm. Prvek na řadě má rámeček a odroluje se do
  pohledu; po kliku myší se rámeček ukáže až s první klávesou. Mezerník nebo `Enter` přepne přepínač,
  stiskne tlačítko nebo odkaz a rozbalí kartu modulu. Šipky vlevo a vpravo mění možnost vedle sebe
  (i motiv a barvu), šipky nahoru a dolů číslo v poli a v seznamu vlevo oddíl, `Home` a `End` tam
  přejdou na první a poslední. `Enter` v hledání otevře první výsledek a přejde na něj. Rozbalovací
  nabídku otevře `Enter`, mezerník nebo šipka dolů, šipky vybírají, `Enter` potvrdí a `Esc` nebo klik
  vedle ji zavře beze změny.
- **Výběry s hledáním:** složka, poznámka, šablona, písmo a slovníky pravopisu se vybírají z toho, co
  ve vaultu (nebo v systému) opravdu je. Po otevření nabídky se psaním hledá, bez ohledu na diakritiku;
  co v ní není, nabídne poslední řádek jako novou hodnotu. Uložená složka nebo poznámka, která
  neexistuje, zůstane vidět s poznámkou „neexistuje“. U slovníků a vyloučených složek klik položku
  přidá nebo odebere (✓).
- **Dotazy** (smazání, odpojení, neuložené změny a další): `Enter` spustí zvýrazněné tlačítko, `Esc`
  dotaz zavře, mezi tlačítky přechází `Tab` i šipky vlevo a vpravo. Nevratnou akci `Enter`
  nikdy nepotvrdí: smazání bez koše, smazání z koše a historie, mazání při synchronizaci, odpojení (maže uložená hesla), smazání
  uloženého tokenu, čitelné uložení hesla ani zavření bez uložení.
- **Ukládání:** přepínače a výběry platí hned. Text a číslo se uloží Enterem, přechodem jinam nebo
  zavřením Nastavení; neplatná hodnota se neuloží, Nastavení zůstane otevřené a ukáže u ní chybu
  i s tím, že hodnotu je potřeba opravit nebo zahodit.
  Položka seznamu se uloží, jakmile jsou její pole vyplněná správně; text seznamu jako TOML se ukládá
  tlačítkem. Neplatná položka i rozepsaný text zůstanou i po přechodu na jinou stránku a při
  zavření Nastavení nebo celé aplikace, otevření jiného vaultu nebo změně „Platí pro“ se okno
  zeptá, co s nimi. Hesla a tokeny jdou do systémové klíčenky; než je převezme, je pole zašedlé
  a stojí u něj „Ukládám do klíčenky…“. Když je klíčenka nepřevezme (je zamčená nebo není
  dostupná), Samar se zeptá: „Zkusit znovu“ (jen u zamčené), uložit čitelně do globálního
  `config.toml`, nebo „Neukládat“. Bez souhlasu se nikam čitelně nezapíšou. Zavření aplikace na klíčenku počká, druhé zavření už ne.
- **Uložené tokeny:** pole tokenu je vždy prázdné, u volby stojí, jestli a kde je uložený
  („Uložené v klíčence…“, „Uložené čitelně v globálním config.toml…“, „Není uložené.“). Prázdné pole
  nic nezmění; token smaže jen odkaz „Smazat uložený token“ po potvrzení. Když klíčenka neběží nebo
  je zamčená, řekne to volba i s odkazem „Zjistit znovu“ nebo „Odemknout klíčenku“.
- **Hlášky v Nastavení** jsou u prvku, kterého se týkají, nebo dole v okně Nastavení; chybu zavře
  křížek vedle ní.
- **Hledání v Nastavení** nerozlišuje diakritiku a velikost písmen a slova hledá v libovolném
  pořadí. Najde volby (i vypnutých modulů), moduly, oddíly, karty a zkratky (ty jsou poslední), oddíly
  i podle příbuzných slov (např. „tmavý“ nebo „odebrat vault“); volba jde změnit přímo ve
  výsledku, u seznamu výsledek otevře jeho místo. Seznamy se najdou i podle názvů polí (např. „vzor cesty“).
- **Moduly:** každý má na stránce skupiny kartu s vypínačem; klik na hlavičku karty rozbalí volby
  modulu. Moduly jde vypnout i v paletě. Vypnutý modul má kartu zašedlou a bez voleb; najde je
  hledání a změna se použije po zapnutí modulu. Vypnutí modulu, na kterém závisí jiný
  zapnutý modul (např. Úkoly → Pohledy na úkoly a Čas), si vyžádá potvrzení a vypne i závislé.
  S vypnutým modulem Tabulky jsou tabulky prostý text: bez mřížky, Tab a Enter odsadí a zalomí
  řádek a tabulka z tabulkového procesoru se vloží jako text s tabulátory.
  Strom, záložky, koš, záchranné kopie a přílohy jsou jádro a vypnout nejdou.
- Dvě vrstvy: **globální** (`~/.config/samar/config.toml`, platí všude) a **vault** (`.samar/config.toml`).
  Čí nastavení okno ukazuje a mění, určuje nabídka „Platí pro“ v hlavičce: otevřený vault, další
  známé vaulty (upraví se, aniž by se otevřely, a otevřený vault se nezmění) nebo všechny vaulty.
  Bez otevřeného vaultu jde nastavit všechny vaulty a známé vaulty. S „Všechny vaulty“ je u volby, kterou si vault přepsal, jeho vlastní hodnota;
  „Použít společné“ ji ve vaultu odebere. Stejně fungují moduly (modul vypnutý pro všechny vaulty jde
  v jednom vaultu zapnout) a vzhled (společný je v `~/.config/samar/theme.toml`; vault s vlastním
  motivem z něj nepřebírá barvy, efekty ani ikony). U změněné hodnoty stojí, odkud platí
  („Nastaveno pro tento vault“, „Ze společného nastavení“), a odkaz vedle ji vrátí o vrstvu níž:
  „Použít společné“, „Vrátit výchozí“, u barev a písem „Podle motivu“. Volba, kterou jiná volba právě vyřazuje
  (např. šířka okna se zapnutým pamatováním velikosti), je zašedlá a píše proč. Volby, které
  spouští programy, sahají na síť nebo obsahují hesla, a volby okna a vyhlazování hran berou jen globální vrstvu.
- **Zkratky** se mění v sekci Zkratky (jsou v ní po skupinách: soubory a navigace, hledání, editor,
  zobrazení, aplikace a pak skupiny modulů) nebo v `[keys]` (název akce = zkratka, např.
  `graph-view = "Ctrl+Shift+G"`, prázdný text akci odpojí). V sekci Zkratky klikněte na zkratku
  (nebo na ní stiskněte `Enter`) a stiskněte novou kombinaci; `Esc` nahrávání zruší, `Backspace`
  nebo `Delete` zkratku odebere. Je-li kombinace obsazená, řádek řekne, který
  příkaz o ni přijde, a nabídne „Přesunout sem“ a „Zrušit“; stejně se zeptá i „Vrátit výchozí“. Písmeno
  potřebuje `Ctrl` nebo `Alt`, `F1`–`F12` stačí samotné. Zkratky pro úpravu textu a systémové (`Ctrl+C`, `Ctrl+V`,
  `Ctrl+X`, `Ctrl+A`, `Ctrl+Z`, `Ctrl+Y`, `Ctrl+Shift+Z`, `Ctrl+Shift+V`, pohyb a mazání po slovech, `Alt+F4`…) přiřadit nejde;
  zapsané ručně do souboru se nepoužijí a Samar na to upozorní. Pole nahoře filtruje podle názvu i podle kláves
  (`ctrl k`). Zkratku jde dát každému příkazu palety kromě zapínání a vypínání modulů. `F1` ukáže přehled všech zkratek.
- **Motiv:** Default (výchozí, světlý), Dark, Ocean, X, UFO (se září a hvězdami), AMOLED nebo
  Podle systému, vybírané z dlaždic s náhledem barev; písma, všechny barvy motivu (barva odkazů a ovládacích prvků je „Hlavní barva“), barvy
  zvýraznění, efekty a ikony v sekci Vzhled (zapisuje se do `.samar/theme.toml`, s „Všechny vaulty“ do
  `~/.config/samar/theme.toml`); ruční úprava souboru se projeví živě.
- **Okno a panely:** v Obecném je velikost okna po startu a zda si ji (i polohu) Samar pamatuje;
  na Waylandu polohu určuje systém. Ve Vzhledu je šířka levého a pravého panelu („automaticky“ = 0, první „+“ nastaví nejmenší šířku), zda se pamatuje
  jejich ruční změna (každý vault má své šířky; návrat na „automaticky“ zapamatovanou zapomene), a záložka pravého panelu po otevření vaultu.
- **Vyhlazování hran** (Vzhled → Vykreslování) platí po restartu, stejně jako šířka a výška okna; dokud
  aplikace běží s jinou hodnotou, stojí u volby „Projeví se po restartu.“ Proměnná prostředí `SAMAR_MSAA=0|1`
  má přednost.
- **První den týdne** (Obecné → Kalendář): pondělí, neděle nebo sobota ve všech kalendářích a v souhrnu
  času. Čísla týdnů a týdenní poznámky zůstávají podle ISO.
- **Řazení stromu** (Soubory a odkazy → Strom souborů): název, změněno nebo vytvořeno, vzestupně či
  sestupně, složky první. Tlačítko nad stromem řazení změní jen do zavření vaultu.
- **Úkoly:** u modulu Pohledy na úkoly je výchozí pohled a filtr po otevření vaultu.
- **Omezit animace:** vypne animace rozhraní a pohyblivé efekty UFO; vypnutý pohyb v systému
  platí i bez volby. Ve Vzhledu je i zpoždění bubliny a zda bublina ukazuje zkratku.
- **Editor:** odsazení Tabem (tabulátor nebo 2–8 mezer), šířka řádku, zalamování řádků a **Automatické
  uložení**: za kolik sekund po poslední úpravě se poznámka uloží (0,2–60 s, po 0,5 s; jde zadat
  i `2,5`). V `config.toml` je to `[editor] autosave-delay` v milisekundách (`1000` = 1 s). Po vypnutí **Zalamování řádků** (`[editor] wrap = false`) zůstanou dlouhé
  řádky, tabulky a bloky kódu na jednom řádku a editor roluje do strany: Shift+kolečko, vodorovný
  pohyb na touchpadu nebo posuvník u spodního okraje; kurzor se drží v zorném poli. Se zapnutým
  zalamováním se nezalamují jen tabulky a bloky kódu: širší než editor se posouvají do strany
  každý zvlášť (Shift+kolečko nebo vodorovný pohyb touchpadu nad nimi, tenký ukazatel polohy dole),
  ostatní text se zalamuje dál. **Čísla řádků** vlevo od textu zapne Nastavení → Editor → Čísla
  řádků (ve zdroji i v Live Preview, ne v režimu čtení).
- **Seznamy** se upravují formulářem, každý u voleb, ke kterým patří:

  | Seznam | Kde | Pole |
  |---|---|---|
  | Režim editoru podle složky | Editor | Složka, Vzor cesty (stačí jedno), Režim |
  | Vlastní stavy úkolů | modul Úkoly | Znak (každý jen jednou; vestavěný stav jde přebít), Název, Druh, Po odškrtnutí změnit na |
  | Šablona podle složky | modul Šablony | Složka, Vzor cesty (stačí jedno), Šablona |
  | Tlačítka lišty poznámky | modul Lišta poznámky | Název tlačítka, Po kliknutí (příkaz, vložit text, otevřít), Jen ve složce |
  | Oprávnění rozšíření | modul Rozšíření | Rozšíření, Zapnuté, Čtení poznámek, Změna poznámek, Přístup k síti, Otisk souboru |

  Klik na položku ji rozbalí, „Přidat položku“ založí novou. „Odebrat“ jde vrátit odkazem „Zpět“
  v hlášce dole. Pořadí mění „Nahoru“ a „Dolů“ nebo `Alt+↑` a `Alt+↓` (u pravidel platí první, které
  poznámce odpovídá); oprávnění rozšíření pořadí nemají. „Vrátit výchozí“ odebere celý seznam a
  nejdřív se zeptá. Seznam ze společného nastavení se při první změně ve vaultu zkopíruje do vaultu
  a dál platí vaultu vlastní; „Použít společné“ ho odebere. Oprávnění rozšíření jdou zapnout jen
  s „Platí pro: Všechny vaulty“ a potřebují otisk souboru (doplní ho odkaz „Schválit soubor“
  pod polem, nejdřív se zeptá), vault smí rozšíření jen vypnout. Odebrané oprávnění vrátí „Zpět“ taky jen tam.
  Pod seznamem je **Pokročilé: upravit jako TOML** pro ruční zápis. Komentáře a klíče, které
  formulář nezná, v souboru zůstanou; taková položka má štítek „upraveno ručně“. Dokud je rozepsaný
  text, nejdou měnit položky, a naopak.
- **Soubory:** umístění nových poznámek, tvar a cesta odkazů (wikilink / Markdown), složka příloh,
  vynechání složek z indexu, stahování obrázků z internetu.
- **Nápověda:** F1 otevře přehled zkratek, příkaz „Nápověda: uživatelská příručka“ tento text;
  „O aplikaci“ ukáže verzi, licenci a cesty ke konfiguraci.

### Proměnné prostředí

| Proměnná | Účinek |
|---|---|
| `SAMAR_VAULT` | vault, který se otevře bez argumentu na příkazové řádce |
| `SAMAR_THEME` | cesta k vlastnímu `theme.toml`, má přednost před motivem vaultu |
| `SAMAR_MSAA=0` / `1` | vypne nebo zapne vyhlazování hran (jinak se vypne samo na grafikách Intel Gen7–8 s ovladačem hasvk) |

## Když něco nefunguje

- Index poznámek je jen cache: příkaz palety „Sestavit index znovu“ ho zahodí a sestaví od nuly
  (stejně jako smazání `~/.cache/samar/vaults/<název vaultu>-…/`).
- Index vynechává složku šablon, složky `node_modules` a složky z volby „Vynechat z indexu“
  (Nastavení → Soubory a odkazy, v `config.toml` `[index] exclude = "Export, Archiv/Staré"`). Z obří poznámky čte
  prvních 8 MiB. Graf pojmenovává uzly názvem souboru jako strom.
- Poznámka se neuloží: konflikt s diskem ukáže pruh nad textem, jiný důvod (práva) stavový řádek.
- Kontrola pravopisu nic nepodtrhává: pro některý ze zvolených jazyků chybí slovník
  (Nastavení → Psaní a úpravy → Kontrola pravopisu), nebo je modul vypnutý.
- Hlášení a nápady: issues na GitHubu (`Luquas95/Samar`).

## Android

Dnešní verze pro Android (zkušební, v Icedu) je stejná aplikace s dotykovým ovládáním: horní
lišta, šuplíky se stromem a pravým panelem (švihnutí), editační lišta nad klávesnicí (pevných
14 tlačítek včetně schránky), dlouhý stisk vybere slovo. Oproti desktopu:

- výchozí vault je v úložišti aplikace (s poznámkou `Vítej.md`). Jiný otevřete příkazem „Otevřít
  jinou složku…“ (paleta nebo nabídka pod stromem): aplikace ukáže složky sdíleného úložiště,
  klepnutím do složky vstoupíte, položkou „Otevřít tuto složku jako vault“ ji potvrdíte; napsáním
  jména založíte novou složku. Poprvé aplikace požádá o oprávnění „Přístup ke všem souborům“, po
  jeho zapnutí volbu zopakujte. Naposledy otevřený vault se po spuštění otevře znovu;
- export se ukládá bez dialogu do složky `Download/Samar` (obsazené jméno dostane číslo), tisk
  tam uloží PDF; soubor pro import JSON/CSV vyberete stejným procházením úložiště; kopírování
  jako HTML nefunguje;
- vložení obrázku ze schránky a přetažení souboru nejsou, náhled odkazu (najetí myší) také ne;
- kontrola pravopisu funguje jako na počítači; návrhy jsou v nabídce po dlouhém stisku slova;
- smazané poznámky jdou do `.samar/trash` ve vaultu (s volbou „Smazat přímo“ se smažou rovnou), hesla synchronizace zůstávají v souborech
  nastavení aplikace (klíčenka chybí);
- rozepsané slovo z klávesnice (preedit) není v editoru vidět, dokud se nepotvrdí.

Nová aplikace pro Android v Kotlinu je rozpracovaná. Její plocha Domů má stejné widgety a stejný
soubor plochy jako počítač: na tabletu mřížku jako na počítači, na telefonu dlaždice pod sebou.
Plochu upravíte tlačítkem „Upravit plochu“ (tužka v horní liště): widget přesunete dlouhým
stiskem a tažením (na telefonu i šipkami), na tabletu mu změníte velikost tažením rohu vpravo
dole nebo v nabídce ⋮, přidáte ho tlačítkem „Přidat widget“ a „Vrátit výchozí“ obnoví výchozí
plochu. Obrazovka Hledání má pod polem hledání záložky Text (fulltext) a Tagy (strom tagů,
pole ho filtruje); klepnutí na tag v poznámce otevře rovnou záložku Tagy s poznámkami tohoto
tagu a dotaz začínající `#` nabídne nad výsledky řádek „Zobrazit tag“. Widget Graf ukazuje okolí zvolené poznámky (bez výběru naposledy otevřené) jako na
počítači; klepnutím na uzel poznámku otevřete. Táhnout uzly ani graf přibližovat na Androidu
nejde. „Při spuštění
otevřít“ (na počítači Nastavení → Obecné) platí i na Androidu. Mazání se řídí stejnou volbou
jako na počítači (Nastavení → Soubory a odkazy, volba Mazání): do koše ve vaultu s tlačítkem „Vrátit“,
nebo s volbou „Smazat přímo“ (jde zapnout jen pro všechny vaulty) natrvalo; aplikace na to před
smazáním upozorní a „Vrátit“ nenabídne. Obrazovka Synchronizace má přepínač „Přenášet i nastavení
vaultu“ (`sync.settings`, výchozí zapnuto). Když „Synchronizovat teď“ nemá vše potřebné, napíše důvod u
tlačítka a přejde na pole, které je potřeba opravit. Modul na jeho stránce zapíná a vypíná jen
přepínač; vypnutí Synchronizace s nastaveným připojením je potřeba potvrdit. Nově založená denní
poznámka má hned klávesnici, i když ji vyplnila šablona.
