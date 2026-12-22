# Stav práce a předávka

Shrnutí rozpracované práce, aby na ni mohl navázat další vývojář nebo agent.
Aktuální ke **2026-12-22**, `main` = merge PR #301. Podrobnosti jsou vždy v issues a PR na GitHubu.

## Co je na `main`

- **Fáze 0–9 a 11** z [ROADMAP](ROADMAP.md) jsou v kódu (desktop Linux). Které části nejsou
  ověřené ve skutečném okně nebo se skutečnou službou, říká ROADMAP u každé fáze a issue #83.
- **Milník Revize** (#205–#235, revize celé aplikace po prvním skutečném používání) je zavřený
  kromě #231, které bylo z milníku vyřazeno a zůstává otevřené. Hotové v PR #233–#268, mimo jiné:
  - lišta nástrojů a editační lišta (#233), kontextové menu (#234), posuvník (#236), dialog
    názvu a „+“ ve stromu (#237, #238), Nastavení: Vzhled, Seznamy, O aplikaci (#239);
  - opravy editoru: kurzor a undo pro každý tab (#240), CRLF a BOM (#241), Home/End a zkratky
    (#242), editační příkazy (#243);
  - otevření webových odkazů a příloh v systému (#244), přílohy ze schránky a přetažením (#245),
    Live Preview odrážek, citací, Setext a odsazeného kódu (#246);
  - kontrola pravopisu, skládání nadpisů a seznamů, zoom textu (#247), export PDF/HTML a tisk
    (#248);
  - bezpečnost synchronizace a hesla v klíčence (#249), hromadné operace s náhledem a vrácením
    (#250), záchranné kopie (#251), kompatibilita s vaultem z Obsidianu a cache mimo vault (#252),
    výkon indexu a velkého vaultu (#253), koš a historie verzí (#254), linter (#255), výkon editoru
    (#256), testy přes rozhraní a kouřový test (#259);
  - ADR 0051 (Android v Kotlinu, #260), volba Zalamování řádků (#262), bloky Dataview (#263,
    #266), obrázky z internetu jen z veřejných adres (#264), vodorovný posun širokých tabulek
    a bloků kódu (#267), oprava sestavení pro Android (#268).
- **#202** (ztracené klepnutí po zavření palety na Androidu) je zavřené: na APK z `main` po
  PR #268 se už neopakuje. Příčina se nenašla; kdyby se vrátilo, issue se otevře znovu.
- **Sestavení pro Android** bylo rozbité od PR #248 do PR #268 (`tempfile` jen na desktopu).
  CI Android nepřekládá, proto se to přišlo až při ručním sestavení APK.
- **Aktualizace verzí závislostí** jsou pozastavené (#199, `open-pull-requests-limit: 0`
  v `.github/dependabot.yml`). Verze aplikace se nemění.

## Právě rozpracováno (větve, nic z toho není na `main`)

| Větev | Co | Stav |
|---|---|---|
| `pc-dodelky-vzhledu` | dodělky nového vzhledu na počítači po #300 a #303 a zbytek #298 a #288 (UX-21, UX-27): doběh zavírání, vznášení talíře, hvězdy v panelech, patička v úzkém panelu, fulltext v panelu, HTML v barvách tématu, kontrola bublin; podrobně v oddílu [Větev `pc-dodelky-vzhledu`](#větev-pc-dodelky-vzhledu) | viz oddíl |
| `issue-300-novy-vzhled-android` | Android část #300: sedm témat, Figtree a Lucide, jeden výsuvný panel místo spodní lišty, animace s volbou „Omezit animace“, efekty UFO, bubliny s popisem; podrobně v `android/PLAN.md`, oddíl „Nový vzhled, etapa 1“ | sloučeno do `main` (PR #301) |
| `issue-303-ufo-skin-android` | Android část #303: kreslený skin tématu UFO jako data (ikony sekcí Phosphor, ilustrace v panelu, na Domů, v hledání bez výsledků a v prázdném koši, jen když se vejdou); podrobně v `android/PLAN.md`, oddíl „Kreslený skin UFO“ | `assembleDebug`, testy a lint prošly; ověřeno na tabletu (Domů, hledání, panel s dlouhým stromem, Omezit animace); neověřené: telefon, prázdný koš, krajina v krátkém stromu; PR #304 |
| `android-editor-nad-edittext` | editor Androidu nad platformním `EditText` pro všechny poznámky, zvýraznění jen viditelné části (ADR 0055, #284, #277); podrobně v `android/PLAN.md`, oddíl „Editor nad `EditText` pro všechny poznámky“ | Kotlin, `assembleDebug`, testy a lint prošly; ověřeno na telefonu včetně měření; otevřené: dlouhý odstavec nad cílem 12 ms, přístupnost pole, posuvník vlevo; nepushnuto, PR není |
| `opravy-po-revizi` | opravy chyb z auditu a soulad dokumentace s kódem, podrobně v oddílu [Větev `opravy-po-revizi`](#větev-opravy-po-revizi) | přeloženo; `fmt`, `clippy` a testy prošly, ruční test ve skutečném okně proběhl; čeká na PR |
| `issue-300-novy-vzhled-pc` | nový vzhled na počítači, etapa 1 (#300, ADR 0057): sedm témat jako data, výběr tématu z dlaždic, Figtree a ikony Lucide, jeden levý panel s řadou ikon, animace a „Omezit animace“, efekty UFO, bubliny přes společný prvek; podrobně v oddílu [Větev `issue-300-novy-vzhled-pc`](#větev-issue-300-novy-vzhled-pc) | sloučeno do `main` (PR #302) |
| `desktop-mezery-editoru` | rozdělení poznámky, uložení zoomu, nahrazování napříč vaultem, čísla řádků, export vlastních bloků a embedů (bloky vypnutých modulů zůstanou zdrojem), podrobně v oddílu [Větev `desktop-mezery-editoru`](#větev-desktop-mezery-editoru) | postavené na `opravy-po-revizi`; přeloženo, `fmt`, `clippy` a testy prošly, ruční test ve skutečném okně proběhl; čeká na PR |
| `issue-270-linter-podle-markdownlint` | jeden PR pro #270 (linter podle markdownlint, ADR 0054), #271 (plná sazba embedů) a #272 (výkon), podrobně v oddílu [Větev `issue-270-linter-podle-markdownlint`](#větev-issue-270-linter-podle-markdownlint) | z `main`; `fmt`, `clippy` a `cargo test --workspace` prošly, benchmark a ruční test ve skutečném okně proběhly (snímky `screenshots/270-…`, `271-…`, `272-…`); nepushnuto, PR není |
| `issue-34-android-kotlin` | nová aplikace pro Android v Kotlinu nad jádrem v Rustu podle [ADR 0051](adr/0051-android-kotlin-nad-jadrem-v-rustu.md) | přeskládaná na `main` po #276; sestavená a dvakrát ověřená na telefonu (Android 15), chyby z obou testů opravené; podrobně v oddílu [Větev `issue-34-android-kotlin`](#větev-issue-34-android-kotlin) |
| `issue-303-ufo-skin-pc` | kreslený skin tématu UFO na počítači (#303, doplněk ADR 0057): vesmírné ikony sekcí (Phosphor), ilustrace v panelu, na Domů, v pravém panelu a v prázdných stavech, jen ve volném místě; podrobně v oddílu [Větev `issue-303-ufo-skin-pc`](#větev-issue-303-ufo-skin-pc) | sloučeno do `main` (PR #305) |
| `issue-297-plocha-domu-pc` | plocha Domů z widgetů na počítači (#297, etapa 3 nového vzhledu, ADR 0058): mřížka 12 sloupců, devět druhů widgetů, režim úprav s nabídkou „Přidat widget“, soubor plochy ve vaultu, volba „Při spuštění otevřít“; podrobně v oddílu [Větev `issue-297-plocha-domu-pc`](#větev-issue-297-plocha-domu-pc) | sloučeno do `main` (PR #308) |
| `issue-306-nastaveni-pc` | nové Nastavení na počítači (#306, etapa 2 nového vzhledu): navigace se skupinami Samar a Moduly, hledání, řádky voleb ze schématu, Vrátit výchozí, přepínač tento vault / všechny vaulty, živý náhled; podrobně v oddílu [Větev `issue-306-nastaveni-pc`](#větev-issue-306-nastaveni-pc) | sloučeno do `main` (PR #307) |
| `ux-desktop-zkratky` | výchozí zkratky kolidující se systémem (#288, UX-05) a zkratky s číslicemi na českém rozložení, podrobně v oddílu [Větev `ux-desktop-zkratky`](#větev-ux-desktop-zkratky) | z `main` po PR #295; `fmt`, `clippy` a `cargo test --workspace` prošly, ruční test v headless Swayi (i s rozložením `cz`) proběhl; pushnuto, PR není |
| `ux-desktop-davka-4` | pátá dávka (#288): zbylé nálezy UX-57 až UX-62 druhého auditu, odolnost vykreslení SVG (bezpečnostní revize PR #294) a průchod denní cestou, podrobně v oddílu [Větev `ux-desktop-davka-4`](#větev-ux-desktop-davka-4) | z `main` po PR #294; `fmt`, `clippy` a `cargo test --workspace` prošly, ruční test v headless Swayi proběhl; pushnuto, PR není |
| `ux-desktop-davka-2` | třetí dávka oprav z UX auditu desktopu (#288) na `main` po PR #292, podrobně v oddílu [Větev `ux-desktop-davka-2`](#větev-ux-desktop-davka-2) | z `main`; `fmt`, `clippy` a `cargo test --workspace` prošly, ruční test v headless Swayi proběhl; pushnuto, PR není |
| `issue-272-vykon-editoru` | zbylé body #272: rozbor stisku v odstavci o 20 000 znacích a paměť v klidu, podrobně v oddílu [Větev `issue-272-vykon-editoru`](#větev-issue-272-vykon-editoru) | z `main`; `fmt`, `clippy` a `cargo test --workspace` prošly, benchmark a měření paměti v headless Swayi proběhly; nepushnuto, PR není |
| `issue-281-embedy-desktop` | opravy embedů, hledání a rozdělení poznámky na desktopu (#281), podrobně v oddílu [Větev `issue-281-embedy-desktop`](#větev-issue-281-embedy-desktop) | z `main`; `fmt`, `clippy` a `cargo test --workspace` prošly, ruční test ve skutečném okně proběhl; nepushnuto, PR není |
| `android-opravy-po-hloubkovem-testu` | jedna dávka oprav po závěrečném hloubkovém testu Androidu (#277, #278): zjednodušený editor velkých poznámek, historie verzí po přejmenování, řazení podle češtiny, bezpečné HTML ve čtení | sestaveno a ověřeno na telefonu (Android 15); podrobně v oddílu [Větev `android-opravy-po-hloubkovem-testu`](#větev-android-opravy-po-hloubkovem-testu) |

## Větev `pc-dodelky-vzhledu`

Dodělky nového vzhledu na počítači (#300, #303) a zbylé body #298 a #288. Android se nemění.

- **Doběh zavírání** (#300, doplněk ADR 0057): zavřený dialog, paleta, nabídka nebo okno
  160 ms odjíždí nahoru a sroluje se (`motion::Vanish`), zavřený tab se zúží na nulu
  (`motion::Collapse`), výběr vaultu se sroluje. Kopie stavu v `app/closing.rs`, bez „Omezit
  animace“.
- **Talíř se vznáší** (#303): efekt `float` (jen UFO), malý talíř na Domů a velký v prázdném
  tabu, ±3 px, 4,2 s; snímky jen když je vidět; „Omezit animace“ ho zastaví.
- **Hvězdy a ilustrace ve volném místě panelů** (#303): levý i pravý panel (`panel_spare`).
- **Patička v úzkém panelu**: „Otevřít složku vaultu“ se změní na ikonu s bublinou dřív, než by
  se „Koš“ stlačil (měří skutečnou šířku textu).
- **Fulltext v panelu** (#288 UX-21): Ctrl+Shift+F, ikona Hledat i pole na Domů otevřou
  hledání v levém panelu místo stromu; výsledky s počtem shod a řádky, klik otevře poznámku
  a vybere shodu (F3 další). V mobilním rozložení zůstává plovoucí okno.
- **AMOLED tlumený text** `#008f00` (4,9 : 1, #288 UX-27). Android má dál `#007700`.
- **Export**: volba `export.html-theme` (HTML v barvách tématu, výchozí papír); PDF a tisk
  zůstávají papírové. Režim čtení témata respektuje.
- **Bubliny** (#298): test `app/tip_audit.rs` (ikona nebo symbol bez bubliny = chyba),
  ozdobné ikony přes `icons::decor`, řádek stromu má v bublině celou cestu.
- **Drobnosti nových obrazovek** (po sloučení #307 a #308): hlavička úzké dlaždice se
  nezalomí (popisek velikosti na jednom řádku, název s výpustkou), řádky Nedávných s výpustkou,
  lišta formátování jen u poznámky, Tab a Shift+Tab v Nastavení přechází mezi poli (přepínače
  a tlačítka fokus v Icedu 0.14 nemají, ty Tab přeskočí).
- **Bezpečnost: token Jiry** (`jira.token`) patří do klíčenky jako hesla synchronizace
  (`secrets::SECRET_KEYS`); starý token v globálním `config.toml` platí dál jako záloha
  a do klíčenky se přesune při uložení v Nastavení, je-li klíčenka. Blok `jira` čte token
  z klíčenky jednou (do další změny konfigurace). Nastavení skrývá každou volbu
  s přihlašovacím údajem (`secrets::is_masked`, test `every_credential_setting_is_masked`).
- **Ověřeno v headless Swayi** (izolovaný `HOME`/`XDG_*`, kopie `fixtures/vault`): vznášení
  obou talířů (poloha se mezi snímky mění o 1–5 px), hvězdy a ilustrace v obou panelech,
  patička v okně 900 px s bublinou, doběh zavření palety (snímky po ~55 ms), zúžení
  zavřeného tabu bez zbytku, skupina bez tabů v UFO i Default, hledání v panelu a skok na
  shodu, AMOLED tlumený `#008f00` v editoru i čtení, výpustka v dlaždici, skrytá lišta
  formátování na ploše, Tab mezi poli Nastavení. Snímky `screenshots/dodelky-pc-*.png`.
- **Neověřeno v okně:** export HTML v barvách tématu (dialog uložení; pokrývá test).
- **Známé, neopravené:** v UFO je v Live Preview nadpis na řádku s kurzorem skoro neviditelný
  (tmavý na tmavém); v úzkém levém panelu se řada ikon sekcí ořízne vpravo.
## Větev `issue-297-plocha-domu-pc`

Počítačová část #297 (etapa 3 nového vzhledu): plocha Domů z widgetů místo domovského tabu.
Android dělá jiná větev; model a soubor plochy jsou v jádře (`samar_core::dashboard`), aby je
převzal. Rozhodnutí v [ADR 0058](adr/0058-plocha-domu-z-widgetu.md) a doplňku ADR 0009.

- **Hotové a ověřené v okně** (headless Sway 1600×1000, izolovaný `HOME`/`XDG_*`, kopie
  `fixtures/vault`, snímky `screenshots/297-…`):
  - výchozí plocha (Denní poznámka, Úkoly dnes, Nedávné poznámky, Kalendář, Rychlý zápis)
    v tématech Default, Dark, Ocean, X, UFO a AMOLED; soubor plochy vznikne až při úpravě;
  - režim úprav: pruh nahoře, čárkované dlaždice, přesun myší za hlavičku (ostatní uhnou,
    vodítka sloupců), změna velikosti za roh s popiskem „3 sloupce × 7 řádků“, přidání
    z nabídky vpravo, odebrání křížkem, „Vrátit výchozí“, „Hotovo“; zápis do
    `.samar/dashboards/home.toml`; pravý panel se na dobu úprav schová a vrátí;
  - všechny druhy widgetů s daty na ukázkové ploše `fixtures/vault/.samar/dashboards/ukazka.toml`
    (výběr plochy v pruhu úprav), odškrtnutí úkolu z widgetu, rychlý zápis do zvolené poznámky,
    nastavení widgetu ozubeným kolem (graf 2 kroky), neznámý widget;
  - úzké okno 900 a 700 px: widgety pod sebou, režim úprav s pruhem na dva řádky;
  - vypnutý modul: widget ukáže „Zapnout modul“, nabídka místo „+“ nabízí zapnutí; zapnutí
    z nabídky;
  - „Při spuštění otevřít: Denní“ po restartu otevře dnešní denní poznámku;
  - poškozený `home.toml`: výchozí plocha a hláška, soubor se nezmění; po úpravě odložen jako
    `home.toml.poskozeny`;
  - pole „Hledat…“ v hlavičce otevře hledání v poznámkách.
- **Hotové, v okně neověřené:** plochy navíc přes „Nová plocha“ (jen v testech modelu), widget
  Blok s blokem `tasks` (ověřen jen mermaid), volby „Poslední“ a „Vybranou…“ po restartu (jen
  testy), prázdné stavy všech widgetů v okně (prázdný vault), téma Podle systému.
- **Známé mezery:** názvy v úzkých dlaždicích se ořízne bez „…“; nový widget se přidá na první
  volné místo a plocha k němu nesjede; plocha se vejde bez rolování až zhruba od 1440 × 900
  s pravým panelem schovaným. `wtype` v headless Swayi ztrácí první znak (známá past), proto je
  v rychlém zápisu „yšlenka“.

## Větev `issue-306-nastaveni-pc`

Počítačová část #306 (etapa 2 nového vzhledu): nové Nastavení se živým náhledem. Android
dělá jiná větev. Vykreslení je v `samar-app/src/app/settings_view.rs`, logika v `settings.rs`.

- **Hotové a ověřené v okně** (headless Sway, izolovaný `HOME`/`XDG_*`, kopie `fixtures/vault`):
  navigace v místě levého panelu (řada ikon, hledání, SAMAR: Obecné, Vzhled, Plocha Domů,
  Editor, Soubory a vault, Zkratky, Seznamy, O aplikaci; MODULY · N Z M ZAPNUTO s tečkami
  stavu a „Všechny moduly…“), řádky voleb generované ze schématu (přepínač, segmenty, výběr,
  krokování, barevné tečky, pole, dlaždice témat), „Změněno oproti výchozí hodnotě.“
  a „Vrátit výchozí“ (vrací z vrstvy, odkud hodnota platí), přepínač tento vault / všechny
  vaulty (zápis do `config.toml` vaultu nebo globálního), hledání podle názvu, popisu i klíče
  (Enter otevře první výsledek a zvýrazní ho), oddíl modulu s přepínačem a volbami (vypnutí
  sníží počet a ztlumí tečku), živý náhled u Vzhledu a Editoru (téma, písmo, velikost, režim,
  čísla řádků, šířka řádku), úzké okno (900 px bez náhledu, 700 px jeden sloupec s „‹ Oddíly“),
  témata Default, Dark, UFO a AMOLED, klávesnice (Ctrl+, otevře, ↑/↓ mění oddíl, Esc zavře),
  bubliny u přepínače a položky modulu. Snímky `screenshots/306-*.png`.
- **Neověřené v okně:** průběh animací (prolnutí podbarvení, přejetí přepínače, dojetí oddílu)
  je vidět jen v čase; „Omezit animace“ je zastaví podle kódu (`look.short()`), snímkem to
  doložit nejde. Bubliny všech ostatních nových prvků (segmenty, krokování, tečky barev)
  jdou přes stejného pomocníka `with_tip`, v okně zkoušené jen dvě. Varianta pro Iced na
  Androidu (`‹ Oddíly`) jen v úzkém okně na počítači.
- **Nehotové:** Tab mezi volbami neprochází (klávesnice jen ↑/↓ mezi oddíly). Oddíly
  Zkratky a Seznamy mají dál dosavadní editor (jen nový rámec). Přepínač rozsahu se ukazuje
  jen v oddílech, kde má smysl (téma jde vždy do `theme.toml` vaultu, volby jen globální vždy
  globálně, zapnutí modulu vždy do vaultu).

## Větev `issue-303-ufo-skin-pc`

Počítačová část #303 (kreslený skin tématu UFO), doplněk ADR 0057. Android dělá jiná větev.

- **Hotové a ověřené v okně** (headless Sway, izolovaný `HOME`/`XDG_*`, kopie `fixtures/vault`
  a malý vault se třemi poznámkami): skin jako data tématu (`[skin]`: `icons`, `illustrations`,
  jen předvolba `ufo`), ikony sekcí Phosphor v řadě ikon, u připnutých a u Nastavení,
  ilustrace v panelu pod stromem, obzor a malý talíř na Domů, talíř v prázdném domovském tabu,
  mimozemšťan v pravém panelu u poznámky, v hledání bez výsledků a v prázdném koši. V malém
  okně a pod dlouhým stromem ilustrace zmizí, obsah ani patička panelu se neořízne. Jiné téma
  (Dark) skin nemá. „Omezit animace“: hvězdy stojí (dva snímky po 2 s jsou shodné), ilustrace
  zůstanou. Snímky v `screenshots/303-*.png`.
- **Neověřené:** výběr dvojnásobné hustoty na skutečném HiDPI monitoru (headless Sway má
  měřítko 1; logika je v testu `art.rs`); skupina bez tabů (prázdný editor) v okně.
- **Nehotové:** vznášení talíře (ilustrace jsou statické, pohyb není). Hvězdy jsou dál jen na
  domovském tabu a vedle sloupce textu poznámky, ne v panelech.
- **Známé, nesouvisí s #303:** v úzkém levém panelu (okno pod ~950 px) se popisek „Koš“
  v patičce stlačí na nulu (stejně v ostatních tématech).

## Větev `issue-300-novy-vzhled-pc`

Počítačová část #300 (etapa 1 nového vzhledu), ADR 0057. Android dělá jiná větev.

- **Hotové a ověřené v okně** (headless Sway, izolovaný `HOME`/`XDG_*`, kopie `fixtures/vault`):
  sedm témat (Default výchozí, Dark, Ocean, X, UFO, AMOLED beze změny, Podle systému), výběr
  tématu z dlaždic s náhledem barev (Nastavení → Vzhled), prolnutí barev při změně, Figtree
  a ikony Lucide, levý panel (řada ikon, hlavička vaultu, filtr, připnuté, strom s počty,
  Koš, Otevřít složku vaultu, Nastavení dole), tlačítko skrytého panelu na začátku lišty tabů,
  vysouvání panelu (mezisnímek po 40 ms), bubliny se zkratkou písmem s pevnou šířkou, efekty
  UFO (záře, paprsek, hvězdy na domovském tabu) a „Omezit animace“ (panel zmizí hned, zůstane
  jen statická záře). Snímky jsou v `screenshots/300-*.png`.
- **Neověřené v okně:** dýchání záře (je vidět jen v čase), změna vzhledu systému za běhu
  (headless Sway hlásí tmavý vzhled, Podle systému tedy ukazuje Dark), čtení GNOME
  `enable-animations` (v sezení není GNOME), výběr vaultu z hlavičky s víc nedávnými vaulty
  (izolované prostředí zná jen jeden; filtr souborů a nabídka „Otevřít jinou složku…“ ověřené).
- **Nehotové:** animace zavření tabu a dialogu (prvek zmizí hned); export HTML/PDF má dál
  vlastní papírový vzhled. Zkratka skrytí panelu zůstala Ctrl+Shift+B (Ctrl+B je tučné písmo).
- **Pozor:** bez `preset` v `theme.toml` je teď téma Default, ne AMOLED.

## Větev `ux-desktop-zkratky`

Nález UX-05 z #288, z `main` po PR #295. Mění jen výchozí zkratky, které kolidují se systémem;
zvyklosti z Obsidianu (Ctrl+K, Ctrl+D, Ctrl+T, Ctrl+Shift+T, Ctrl+Shift+G) zůstaly. Zkratky
přepsané v `[keys]` se nemění.

- **Hotové:**
  - `tasks-view` Ctrl+Shift+U → Ctrl+Alt+U (Ctrl+Shift+U je zadávání Unicode v IBus a GTK);
  - `highlight-1…4` Alt+Shift+1…4 → Ctrl+Alt+1…4, `highlight-remove` Alt+Shift+- → Ctrl+Alt+-
    (Alt+Shift přepíná rozložení);
  - `fold-toggle` Alt+F → Ctrl+Alt+F (Alt+F otevírá menu); nové zkratky s žádnou výchozí
    nekolidují;
  - `app::keys::shortcut_key` (dřív `editor_view::format_key`): s Ctrl nebo Alt rozhoduje u řady
    číslic fyzická klávesa, u mínus a rovná se jen tehdy, když logická klávesa není znak ASCII.
    Platí pro zkratky aplikace, editor i nahrávání zkratky v Nastavení. AltGr zkratku nespustí;
  - doplněk ADR 0015, dokumentace a ukázky ve `fixtures/vault`.
- **Ověřeno v okně:** headless Sway v izolovaném HOME nad kopií `fixtures/vault`: Ctrl+Alt+U,
  Ctrl+Alt+1 a 3, Ctrl+Alt+F, Ctrl+2, přehled zkratek (F1). Na rozložení `cz` (virtuální
  klávesnice s mapou `cz`): Ctrl+ě (nadpis 2), Ctrl+Alt+š (zvýraznění 3), Ctrl+Alt+- (odebrání),
  Ctrl+= a Ctrl+é (zoom); AltGr+ě/š/ú/) dál píše `@#[]`. Snímky jsou mimo repozitář.
- **Zbývá:** na Windows se AltGr hlásí jako Ctrl+Alt a skutečné Ctrl+Alt od AltGr nejde odlišit,
  proto tam Ctrl+Alt+číslice na rozložení s AltGr zkratkou není; neověřeno (desktop je Linux).

## Větev `ux-desktop-davka-4`

Pátá dávka k #288, z `main` po PR #294 (čtvrtá dávka `ux-desktop-davka-3` je na `main`).
Opravuje zbylé nálezy druhého auditu UX-57 až UX-62 a bod z bezpečnostní revize PR #294.

- **Hotové:**
  - rozdíl verzí (UX-57): jen změněné řádky se třemi řádky okolí, nezměněné úseky sbalené
    a rozbalitelné, počet přidaných a odebraných řádků; rozdíl je nahoře v pohledu. Logika
    `samar_core::history::fold_diff` a `diff_stats` je stejná jako `DiffFolding.kt` na Androidu
    (testy převzaté z Kotlinu);
  - české systémové chyby (UX-58): `samar_core::io_message` / `io_text` podle `io::ErrorKind`,
    vlastní zprávy (`io::Error::other`) zůstávají, neznámé mají úvod „systémová chyba:“;
    použité ve `VaultError::Io` a ve všech `map_err` nad `std::fs`, procesy a klíčenkou
    v `samar-core` a `samar-app`;
  - chyby skriptů (UX-59): `ScriptError::kind_cs` dá český popis podle názvu chyby JS, původní
    text je na dalším řádku v uvozovkách za „Interpret hlásí:“ (dlouhá hláška se neořízne);
  - editační lišta (UX-60) stojí pořád na místě, bez možnosti psát má tlumená neaktivní tlačítka;
  - „Jira: obnovit bloky“ (UX-61) vždy ohlásí výsledek, i když poznámka blok `jira` nemá;
  - fokus stromu po obnovení z koše (UX-62) přejde podle cesty na obnovenou položku (nebo na
    její nejbližší viditelnou složku), stejně v pohledu „Smazané a historie“ i u „Zpět“;
  - SVG (bezpečnostní revize PR #294): strop 5 MB, 200 000 uzlů XML, 50 000 prvků po rozbalení
    `<use>` a `url(#…)` (počítáno s pamětí, takže exponenciální `use` se odmítne hned; odkazy
    z pravidel `<style>` smí mířit jen na existující přechody; nečitelný tvar `url(…)` (i v atributech), escape, komentář nebo `@import` ve stylu, duplicitní `id`, `id` se jmenným prostorem nebo odkaz na prvek mimo SVG vede k odmítnutí; celá kontrola má krokový rozpočet 1 000 000 kroků) i ve stromu `usvg` (včetně
    ořezů, masek, vzorů ve výplni a obrysu při každém použití a zploštělého textu), 32 filtrů,
    hloubka 128, SVGZ se nerozbaluje; nad limitem zůstane zdroj a chyba jde do logu.
    Rasterizace běží ve frontě na pozadí, nejvýš 2 SVG najednou; sazba se přepočítá po
    dokončení. Pixely SVG v cache plus rezerva 128 MiB na každé rozpracované mají strop
    384 MiB (nejstarší se zahodí). Panika při vykreslení nechá obrázek jako zdroj a frontu
    nezastaví (strážce `Drop`).
- **Zbývá:** chyby synchronizace (`samar-sync`) a spuštění agenta (`samar-integrations`) skládají
  text `io::Error` samy, crates na `samar-core` nezávisí; chyba koše systému (crate `trash`) má
  jen český úvod „přesun do koše selhal“. Chyba SVG nad limitem se v okně neukazuje (stejně
  jako u chybějícího obrázku zůstane zdroj), jen v logu.
- **Ověřeno v okně:** headless Sway v izolovaném HOME nad kopií `fixtures/vault`. Snímky jsou mimo
  repozitář.

## Větev `ux-desktop-davka-3`

Čtvrtá dávka k #288, z `main` po PR #293; sloučená v PR #294. Druhý audit (nálezy UX-41 až UX-62) prošel místa
z kapitoly 6 prvního auditu; nálezy UX-41 až UX-56 jsou opravené, UX-57 až UX-62 zapsané.

- **Hotové:**
  - SVG v Live Preview (UX-41): `samar-render::svg` nad `resvg` (bez nové závislosti), bez
    načítání souborů a adres z obrázku, jen vložené `data:` rastry; strop 8 MiB a 4096 px;
  - obrázky v buňkách tabulky (UX-42) v Live Preview zmenšené, v exportu HTML a PDF se cíl
    `x.svg\` (escapovaná svislice) už nebere jako odkaz; ukázka v `fixtures/vault/Tabulky.md`;
  - editor: `Home`/`End` s více kurzory (UX-43), paleta, dialog ani pole skriptu neodrolují
    editor na začátek (UX-44, kořen pohledu je vždy `Stack`);
  - soubory: „Přesunout do…“ s názvem a hláškou (UX-45), předvybraný název při přejmenování
    (UX-47), odkaz do složky šablon není „(neexistuje)“ (UX-49), pohled Smazané se obnoví
    (UX-50) a nezamrzne na nedostupném síťovém disku (UX-51, výpis koše systému s limitem 2 s),
    sloučení poznámky s BOM a CRLF (UX-52);
  - hlášky: linter (UX-46), tisk bez zombie `xdg-open` a bez slibu otevřeného okna (UX-48),
    titulky dialogů `fg` (UX-53), rada u poznámky jen ke čtení (UX-54);
  - světlé téma: kód v blocích ztmavený na kontrast WCAG AA jako tagy, paleta beze změny (UX-55,
    `docs/DESIGN.md`), popisky na mapě na pozadí tématu (UX-56).
- **Zbývá (zapsáno v auditu):** rozdíl verzí bez sbalení kontextu (UX-57), anglické systémové
  chyby v hláškách (UX-58), anglické chyby skriptů (UX-59), mizející editační lišta (UX-60),
  „Jira: obnovit bloky“ mimo poznámku (UX-61), fokus stromu po obnovení (UX-62).
- **Neprošlo:** odeslání zadání AI agentovi (spustilo by skutečný program se sítí), synchronizace
  a import médií se sítí, drag & drop, pravopis se slovníkem.
- **Ověřeno v okně:** headless Sway v izolovaném HOME nad kopií `fixtures/vault`; export obrázku
  z tabulky do HTML/PDF jen testem. Snímky jsou mimo repozitář.

## Větev `ux-desktop-davka-2`

Třetí dávka oprav z UX auditu desktopu (#288), z `main` po PR #292 (první dvě dávky jsou
na `main`). ID nálezů (UX-nn) jsou z auditu.

- **Hotové:**
  - obrázek uprostřed řádku v Live Preview (UX-08): `samar-md` hlásí obrázky v řádku
    (`LineMarks::images`), editor je kreslí stejným trikem jako inline vzorce (průhledný zdroj,
    šířka přes `letter_spacing`, řádek vysoký jako obrázek); chybějící obrázek a obrázek, který
    by se zalomil, zůstanou zdrojem. SVG editor nekreslí ani na samostatném řádku;
  - blok kódu (UX-15): rámeček kódu je 8 bodů vlevo od textu, sazba nechává vpravo místo pro
    posuvník, text ani tlačítko „Kopírovat“ pod posuvník nezajedou;
  - karty plátna (UX-36): Markdown bez značek podle rozboru Live Preview (`samar-canvas`
    `card_text`, závislost na `samar-md`), nadpisy větší a tučné, písmo 16, co se nevejde, utne „…“;
  - klávesnice v pravém panelu (UX-04): `Shift+F6` dokola editor → strom → panel → editor,
    orámovaná položka, šipky po odkazech a osnově, vlevo a vpravo záložky, `Enter`, `Esc`, `Tab`;
  - plovoucí lišta nad výběrem nezakryje výběr ani řádek nad ním, jinak je pod výběrem (UX-12);
  - drobnosti: lišta tabů se po změně velikosti okna znovu odroluje k aktivnímu tabu, pole
    zkratek v Nastavení jsou pod sebou i v řádku s „Výchozí“.
- **Neověřeno / nenalezeno:** „po `Esc` z hledání kurzor na jiné shodě, než ukazuje čítač“ se
  v okně nepodařilo zopakovat (lišta hledání s `Enter`, hledání z fulltextu s `F3`; kurzor vždy
  skončil za shodou z čítače). Kód zavření (`close_find`) i stepování pracují se stejnými
  znakovými indexy. Kdyby se chyba vrátila, je potřeba přesný postup.
- **Zbývá:** k rozhodnutí barva `muted` (UX-27), kolize zkratek (UX-05) a fulltext jako panel
  (UX-21); z kapitoly 6 auditu prošel jen výběr emoji (bez chyby), ostatní (Přesunout do…,
  export HTML, linter, zoom, více kurzorů) zůstává.
- **Ověřeno v okně:** headless Sway v izolovaném HOME nad kopií `fixtures/vault`. Snímky jsou
  mimo repozitář.

## Větev `ux-desktop-davka-1`

Dávky oprav z UX auditu desktopu (#288), z `main`, PR #292. ID nálezů (UX-nn)
jsou z auditu.

- **Hotové:**
  - poslední vault a taby i rozdělení se obnoví po startu, volba „Obnovit poslední vault“ (UX-01);
  - klávesnice ve stromu (šipky, Enter, F2, Delete, Esc), viditelný fokus, Enter v potvrzovacích
    dialozích, editor nedostane klávesy, dokud pracuje strom (UX-04);
  - ovládání uvítací obrazovky klávesnicí (UX-02);
  - prostý klik na vykreslený odkaz v Live Preview ho otevře, našeptávač jen při psaní (UX-07,
    doplněk ADR 0014);
  - hlášky podle typu: informace zmizí po 5 s, chyba zůstane s `×`, česká chyba slovníku
    (UX-23, UX-24);
  - skok na shodu po otevření výsledku fulltextu a `F3` (UX-21);
  - čára u přeškrtnutí, číslice s Ctrl podle fyzické klávesy;
  - menší opravy: tooltipy, menu stromu ve skupinách, titulky dialogů, vytvoření poznámky
    z `Ctrl+O`, nová poznámka v novém tabu, kurzor za frontmatterem, české řazení tagů, šablony
    s radou, složka exportu, panel u dokumentů, `#barva` v HTML není tag.
- **Druhá dávka (hotové):**
  - klik myší na poznámku ve stromu dá klávesnici editoru, strom ji drží jen při ovládání
    klávesnicí a po kliku na složku (UX-04);
  - zápisy do indexu v `BEGIN IMMEDIATE`, nestabilní test se skripty padal na „database is
    locked“;
  - „Zpět“ v hlášce o smazání a `Ctrl+Z` ve stromu (UX-17); `Shift+F6`, `Tab` a odrolování stromu
    k fokusu (UX-04);
  - nahrávání zkratky stiskem, seznam po skupinách (UX-06); tlumené odkazy na neexistující
    poznámky (UX-10); znak vlastního stavu úkolu v políčku (UX-11); odrolování tabů k aktivnímu
    (UX-31); Nastavení na celou výšku (UX-35); úzké okno bez dotyku má desktopovou lištu (UX-34,
    v souladu s ADR 0039); akce v prázdném Domů (UX-03); lišta hledání pod taby (UX-22);
    po zavření hledání bez výběru (UX-12); popis rozdílu u verzí v historii (UX-26); velká
    písmena měsíců a hlavičky Kanbanu bez `[ ]` (UX-30); PDF na šířku panelu (UX-37).
- **Zbývá:** odsazení textu v bloku kódu (UX-15), klávesnicový fokus pravého panelu (UX-04),
  UX-08 a UX-36, k rozhodnutí barva `muted` (UX-27), kolize zkratek (UX-05) a fulltext jako panel
  (UX-21).
- **Ověřeno v okně:** headless Sway v izolovaném HOME nad kopií `fixtures/vault`. Snímky jsou
  mimo repozitář.

## Větev `issue-272-vykon-editoru`

Zbylé dva body #272, z `main`, nepushnuto, PR není. Čísla a postup v
[PERFORMANCE.md](PERFORMANCE.md#rozpad-stisku-v-odstavci-o-20-000-znacích-272).

- **Stisk v odstavci o 20 000 znacích (~10 ms, cíl 8 ms) – nesplněno.** Rozpad: tvar
  a rozvržení řádku v cosmic-text ~7 ms (bidi, klíče cache slov s atributy zvýraznění,
  rozvržení), náš kód ~2 ms (atributy řádku 1,3 ms, rozbor 0,6 ms). Zbytečná práce v našem kódu
  se nenašla. Benchmark nově vypisuje tvar bez bidi a bez zvýraznění. Další zrychlení jen
  zásahem do cosmic-text (návrhy v PERFORMANCE.md), to je rozhodnutí pro uživatele.
- **Paměť v klidu:** vestavěná písma bez kopie na haldu a bez druhé databáze systémových písem
  (`fonts.rs`), VmRSS 114,6 → 111,0 MB v headless Swayi. Většinu zbytku tvoří softwarové
  OpenGL (llvmpipe, ~55 MB); s tiny-skia 52–54 MB. Cíl < 100 MB tedy platí bez softwarového
  OpenGL.
- **Ověřeno v okně:** snímky obrazovky před a po změně písem jsou pixelově shodné (otevřená
  poznámka i po psaní s diakritikou).

## Větev `issue-281-embedy-desktop`

Opravy chyb z ručního testu desktopu (#281), z `main`, nepushnuto, PR není.

- **Cyklus embedů v exportu:** `export_text` vede řetěz embedů (`ChainLink`, stejná kontrola
  `embeds::is_cycle` jako Live Preview) místo jen hloubky; embed, který vede zpátky, se v PDF
  a HTML ukáže jako citace s varováním `CYCLE_WARNING` (stejný text jako panel).
- **Zaškrtávátko úkolu v panelu embedu** přepne úkol ve zdrojové poznámce: `Excerpt` z indexu
  nese řádek souboru, kterým úryvek začíná, `embeds::preview_offset` počet řádků, které náhled
  vynechá (frontmatter, titulek). Klik (`EditorState::embed_task_at`, i ve vnořeném embedu)
  pošle `Action::QueryToggle`, tedy stejnou cestu jako blok `tasks`: jiná poznámka se upraví
  v souboru přes `Workspace::toggle_task_in_file` (rozpracované poznámky se nejdřív uloží,
  otevřené se znovu načtou), otevřená poznámka v editoru jako jedno undo. Panely se pak hned
  načtou znovu.
- **Vysoký panel embedu u spodního okraje:** `layout_runs` z cosmic-textu vynechá řádek podle
  polohy písma, a to je u sbaleného řádku bloku uprostřed jeho výšky. Dekorace bloků, obrázky
  a výška náhledu embedu proto berou řádky přes `visible_runs` (celá výška řádku). Týkalo se
  i obrázků, diagramů a vzorců, nahoře i dole; tabulky a bloky kódu jsou běžné řádky textu.
- **Hledání v poznámce:** aktuální shoda je plná barvou zvýraznění nad výběrem a její písmo je
  černé nebo bílé podle kontrastu (`SyntaxColors::text_on`, přebarvení v sazbě řádku); ostatní
  shody tlumeně žluté (průhlednost 0,2).
- **Rozdělení poznámky:** úroveň nadpisů, jejíž jediná část je celá poznámka, se nenabízí
  (`samar_md::split_parts` vrátí prázdný seznam).
- Ruční test (headless Sway, kopie vaultu v izolovaném HOME): tisk `Embedy.md` do PDF má
  2 strany a místo druhého vnoření varování; klik na úkol v panelu vlastní sekce i v panelu
  jiné poznámky (`Embed cyklus.md` → `Embedy.md`) změnil zdrojový soubor, panel se obnovil,
  kurzor a posun zůstaly; panely sekce a `![[Tabulky]]` přes spodní okraj se kreslí oříznuté;
  aktuální shoda hledání černě na zelené (i v nadpisu); rozdělení `Embedy.md` nabízí jen
  úroveň 2. Neověřeno v okně: úkol v embedu poznámky otevřené v jiném tabu s neuloženou
  změnou (řeší ho `Workspace::edit_file` jako u bloku `tasks`), světlé téma.

## Větev `issue-270-linter-podle-markdownlint`

- Linter (`samar_md::lint`, nově složka `lint/`) má 25 pravidel markdownlint s automatickou
  opravou a výchozími hodnotami markdownlint (ADR 0054): MD004, MD005, MD007, MD009, MD010,
  MD012, MD018–MD023, MD027, MD029–MD032, MD034, MD037–MD039, MD047, MD049, MD050, MD058.
  Tabulka `samar_md::RULES` generuje volby v Nastavení → Linter (kód v popisu).
- Každá úprava se ověří parserem (otisk událostí); co by změnilo význam, se nepoužije. Pravidla
  se opakují do ustálení (nejvýš 5 průchodů).
- Staré klíče `[linter]` platí dál; změna výchozího chování: `list-marker` je `consistent`
  (dřív neměnit), za frontmatterem se před nadpis nevkládá prázdný řádek, nová pravidla jsou
  zapnutá.
- Testy: každé pravidlo, syntaxe Obsidianu beze změny, idempotence a zachování nadpisů, odkazů,
  tagů, úkolů a ID bloků nad celým `fixtures/vault/`, ukázka v `fixtures/vault/Údržba.md`.
- Kresby Excalidraw a nástěnky Kanban (`excalidraw-plugin`, `kanban-plugin` ve frontmatteru,
  přípona `.excalidraw.md`) linter nemění (`samar_md::is_plugin_data`). MD018, MD020 a MD037 jsou
  ve výchozím stavu vypnuté (v Obsidianu by z textu udělaly nadpis nebo tučné písmo), doplněk
  ADR 0054.
- **#271:** obsah embedu sází vnořený `EditorState` v režimu čtení
  (`editor_view/state/embed_preview.rs`, `Decor::Embed`), limit 3 úrovní, cyklus s varováním,
  ukázka `fixtures/vault/Embedy.md`. Omezení: nejvýš 20 řádků, počítané bloky (`samar-js`, `query`, `dataview`…) zůstanou kódem. Cyklus se pozná podle cesty
  poznámky ve vaultu, odkazy a embedy v panelu se hledají od vložené poznámky.
- **#272:** odkazy pod myší se rozebírají po úsecích (`editor_view/links.rs`), cache tvarů slov
  cosmic-text (`shape-run-cache`), práh v `typing_frame_cost`, limit bloku `samar-script` až od
  spuštění skriptu. Myš po úpravě v 10 000 řádcích 217 → 6,7 ms; stisk v odstavci s 20 000 znaky
  zůstává ~23 ms (přetvarování celého řádku v cosmic-text), kroky psaní na řádcích nad 10 000 bajtů
  se proto nehlídají (čísla a důvod v `PERFORMANCE.md`).
- Ruční test (headless Sway, kopie vaultu v izolovaném HOME): Nastavení → Linter s kódy, Údržba
  před a po Ctrl+S (kurzor zůstal na řádku), kresba a nástěnka beze změny i příkazem, embedy
  s formátováním, obrázkem, tabulkou a varováním cyklu, klik na odkaz v embedu, psaní a myš ve
  velké poznámce. Nalezeno a opraveno: zaškrtávátko prvního úkolu u levého okraje panelu embedu
  se nekreslilo (`draw_embedded`), oprava v okně znovu neověřená.
- **Zbývá:** paměť velké poznámky (#272) se neřešila; v levém seznamu sekcí Nastavení není
  Linter vidět (seznam končí u Emoji), volby se najdou hledáním. MD060 (zarovnání tabulek) není.

## Větev `opravy-po-revizi`

Větev je přeložená, prošla `cargo fmt --check`, `clippy -D warnings` a `cargo test --workspace`
a ručním testem ve skutečném okně (headless Sway, snímky ve `screenshots/`). CI zatím neběželo
(větev není pushnutá).

Opraveno ve větvi (označeno *[opraveno ve větvi]* i v oddílech níže):

- volba `formatting.emoji-completion` už migrací nevypíná modul Emoji (`samar-core/src/settings.rs`);
- vypnutí modulu, na kterém závisí jiné zapnuté moduly, žádá v paletě i v Nastavení potvrzení
  v dialogu (`Prompt::ConfirmModuleOff`);
- vypnutý modul `tables` = tabulky jako prostý text: bez mřížky, Tab a Enter jako mimo tabulku,
  vložení TSV beze změny, příkazy a tlačítko „Vložit tabulku“ nic nedělají;
- osa grafu `ui.chart` se kreslí tlumenou barvou tématu, ne natvrdo šedou;
- #269: zaškrtávací pole úkolů ve sbalené sekci se nekreslí;
- nové testy: ukázka linteru ve `fixtures/vault/Údržba.md`, bloky Dataview z
  `fixtures/vault/Obsidian/Kompatibilita.md`, zmínky s Unicode v `samar-index`, viditelné
  přeskočení testů nečitelných souborů pod rootem v `samar-sync`;
- drobnosti: nápověda sekce Seznamy (`[[toolbar.item]]` s klíčem `action`), komentáře modulů
  `samar-editor`, `samar-query` a `app/settings.rs`, příkaz palety pro výběr vaultu se na
  Androidu nenabízí, lint `expect_used`.

Zbývá (drobnosti):

- náhled embedu poznámky ukazuje tabulku s buňkami oddělenými „│“ i s vypnutým modulem `tables`;
- hláška o přeskočení testů `samar-sync` pod rootem je vidět jen s `cargo test -- --nocapture`;
- založit PR (slučuje se před `desktop-mezery-editoru`).

## Větev `desktop-mezery-editoru`

Stojí na `opravy-po-revizi` (na ní pak stojí `issue-34-android-kotlin`), slučuje se v tomto pořadí.
Přeloženo, prošlo `cargo fmt --check`, `clippy -D warnings` a `cargo test --workspace`; CI zatím
neběželo (větev není pushnutá). Ve větvi:

- rozdělení poznámky podle nadpisů zvolené úrovně nebo v místě kurzoru („Poznámka: rozdělit…“,
  modul Note composer, `samar_md::split_parts`), jako hromadná operace s náhledem a vrácením;
- hledat a nahradit ve vaultu (`Ctrl+Shift+H`, `app/vault_replace.rs`) s náhledem a vrácením;
- čísla řádků (volba `editor.line-numbers`, `editor_view/gutter.rs`);
- zoom se ukládá do stavu okna (`samar_core::UiState`, `ui-state.toml` ve `$XDG_STATE_HOME/samar`);
- export vyhodnotí vlastní bloky a embedy poznámek jako v Live Preview; bloky vypnutých modulů
  zůstanou zdrojem s upozorněním, blok `jira` se nestahuje; s vypnutým modulem `tables` zůstanou
  tabulky poznámky i v exportu textem (`export::tables_as_text`);
- s vypnutým modulem Tabulky není na editační liště tlačítko „Vložit tabulku“ (příkazy palety
  a zkratky tabulek už modul hlídal) a dialog potvrzení vypnutí modulu neukazuje starší stavovou
  hlášku; obojí po ručním testu, ověřené testy, ne znovu v okně.

Ruční test ve skutečném okně (headless Sway, postup v `CONTRIBUTING.md`) obou větví prošel v deseti
bodech: sbalená sekce bez zaškrtávacího pole (#269), dialog vypnutí modulu, vypnuté Tabulky, osa
grafu, nápověda lišty, čísla řádků, nahrazování ve vaultu, rozdělení poznámky, zoom po restartu
a export do HTML s bloky. Snímky jsou ve `screenshots/`.

Neověřeno: export do PDF a tisk, odkaz „Nahradit ve vaultu…“ z hledání v poznámce.

Známá drobnost: poznámka zadaná argumentem z podsložky vaultu bez `.samar` otevře podsložku jako
vault.

## Větev `issue-34-android-kotlin`

Nová aplikace v Kotlinu (`android/`) nad jádrem `crates/samar-ffi` (ADR 0051). Stojí na
`main` (po PR #276).

Přeloženo a prošlo (naposledy 2026-12-18 se všemi commity větve včetně exportů 42–44 a voleb
nastavení; x86_64 Linux, JDK 17, NDK r28c, cargo-ndk 4.1):

- celý workspace Rustu: `cargo fmt --check`, `clippy --all-targets -D warnings` a
  `cargo test --workspace` (1303 testů prošlo, 11 ignorovaných);
- `samar-ffi` pro `aarch64-linux-android` přes `cargo ndk` (úloha Gradle `cargoNdk`);
- `./gradlew assembleDebug`: ladicí APK kolem 125 MB, obsahuje `lib/arm64-v8a/libsamar_ffi.so`.
  Knihovna exportuje 44 symbolů `Java_io_github_luquas95_samar_core_SamarCore_*`, přesně podle
  44 `external fun` v `SamarCore.kt` (jména i typy parametrů sedí s `exports.rs`).
- `./gradlew testDebugUnitTest`: 291 testů na JVM (28 tříd), všechny prošly.
- `./gradlew lintDebug`: bez chyb, 31 varování (hlavně `UseKtx`, `PluralsCandidate`,
  `targetSdk` 36 místo 37); deprecace Compose hlásí překladač Kotlinu.

Domovská poznámka (`homepage`) se otevře jen při skutečném otevření vaultu: strom si v uloženém
stavu (`SavedStateHandle`) pamatuje vault, pro který už rozhodl, takže když Android obnoví proces
se zásobníkem s editorem nahoře, návrat na strom ji neotevře (test
`restoredProcessDoesNotOpenTheHomepageAgain`; na zařízení neověřeno).

Opravy při prvním sestavení: `compileSdk` 37.1 (AndroidX navigation 2.10 a Compose foundation
1.13 ho vyžadují), testy kontrolérů hledání nečekaly na korutiny v `backgroundScope`
(`advanceUntilIdle` je přeskočí), dva doslovné znaky BOM v řetězcích, texty zpráv editoru
z `LocalResources` místo `LocalContext`.

**Ověřeno na telefonu (2026-12-18)**, Android 15 (HyperOS, arm64), ladicí APK nainstalované přes
starou zkušební verzi, testovací vault = kopie `fixtures/vault/`. Prošly všechny obrazovky: výběr
vaultu, strom, editor, odkazy, hledání, tagy, úkoly, kalendář, šablony, nastavení, obrazovka
synchronizace (jen validace, bez serveru), sdílený text. Podrobný seznam v
[`android/PLAN.md`](../android/PLAN.md#ověření-na-telefonu-2026-12-18), snímky
`screenshots/android-*.png`.

Opraveno po testu a znovu ověřeno na telefonu: vzorce a diagramy roztažené přes celou šířku,
zamrznutí editoru (100 % CPU) u poznámky s více velkými náhledy, nevyřešené přílohy
(`![[obr.png]]` bez náhledu, klepnutí nabízelo založit poznámku), matematika v řádku
`<!-- TBLFM -->`, tlačítko v panelu informací pod navigační lištou, výsledky hledání bez jména
souboru, přesun poznámky bez přípony `.md`, textová volba nastavení ztracená po klepnutí jinam.

Neověřeno nebo chybí: psaní diakritiky (přes `adb` nejde), skutečná synchronizace, otočení
obrazovky, emulátor (`x86_64`).

**Dávka 2026-12-18 (po testu na telefonu)**: koš a historie verzí, osnova, režim čtení
(WebView), moduly v Nastavení (manifesty modulů přesunuté do `samar_core::BUILTIN_MODULES`),
obnovení poslední poznámky, paleta příkazů, nepropojené zmínky, vložení přílohy ze systému,
sdílení HTML/PDF, callouty v editoru, opravy (Setext, opakování česky, zaškrtávátko bez
klávesnice, výchozí složka sdílení, vzorce na jednom řádku). Exporty JNI 45–61.

**Přeskládáno na `main`** (po PR #274 a #276, linter podle markdownlint). Konflikty: řádky
tabulky v tomto souboru (obě větve) a `samar-app/src/app/modules.rs`, kde `main` měnil registraci
linteru a popis jeho manifestu a větev seznam manifestů přesunula do jádra: registrace linteru
zůstala podle `main`, popis manifestu (`podle markdownlint`) je v `samar_core::BUILTIN_MODULES`.
Android volby linteru nemá (Nastavení na Androidu linter neregistruje), modul se jen přepíná.

**Druhý test na telefonu (2026-12-18 večer)** prošel jen nové a opravené funkce, podrobně
v [`android/PLAN.md`](../android/PLAN.md#druhý-test-na-telefonu-dávka-nových-funkcí-2026-12-18-večer).
Nalezené chyby jsou opravené a znovu ověřené na telefonu: čas smazání v koši (jádro, přesun do
`.samar/trash` nastaví čas souboru, týká se jen Androidu), písmo a tučný řez ve čtení,
`samar-mode: reading`, sbalitelné callouty a přeškrtnutí hotových úkolů ve čtení, sekundy u verzí,
obnova posunu poslední poznámky po `force-stop`, oříznutý řádkový zlomek (jádro: okraje řádku
vzorce podle obrysu, týká se i desktopu), předvybraná složka sdílení, štítek `[!druh]` v editoru,
záložky Odkazů. Sestaveno a otestováno: fmt, clippy `-D warnings`, `cargo test --workspace`
(1366 prošlo, 11 ignorovaných), `assembleDebug testDebugUnitTest lintDebug` (366 testů v Kotlinu,
lint bez chyb, 36 varování), 61 symbolů `Java_…` v `.so` = 61 `external fun` = 61 exportů.

Zbývá: vložení vybrané přílohy a odeslání exportu do jiné aplikace na telefonu (cizí okna se
v testu neovládala), psaní diakritiky, skutečná synchronizace, otočení obrazovky; syrové HTML
Highlightru ve čtení jako text (záměr jádra).

## Větev `android-opravy-po-hloubkovem-testu`

Hloubkový test na telefonu (vault s 2 000 poznámkami, poznámka s 10 000 řádky, odstavec
s 20 000 znaky) našel jednu kritickou chybu, dvě vysoké a asi třicet menších. Opraveno v jedné
dávce:

- **Editor u velkých poznámek (#277).** Pole Compose sází při každé změně celý text a kreslí
  všechny řádky, takže u 10 000 řádků trval snímek sekundy a psaní skončilo oknem „nereaguje“.
  Poznámky nad 25 000 znaků se proto otevírají ve zjednodušeném editoru nad platformním
  `EditText` (`LargeNoteField.kt`, rozhraní `EditorTextSource`): prostý text bez zvýraznění,
  náhledů, doplňování a klepnutí na odkaz. Měřeno na ladicím buildu: otevření 10 000 řádků
  jednou sazbou za 2,2 s, psaní p90 26 ms, rolování 3,6 % zpožděných snímků, žádný ztracený znak.
- **Jádro:** historie verzí se přesouvá s poznámkou, hledání nevrací soubory smazané mimo
  aplikaci, názvy se řadí podle češtiny (`samar-core/src/collate.rs`, i desktop), HTML z poznámky
  prochází filtrem (`samar-render/src/export/sanitize.rs`), značka bloku `^id` se ve výstupu
  skrývá, vlastní stavy úkolů mají ve čtení vlastní zaškrtávátko, `write_module` zapisuje jen
  odchylky.
- **Android:** zaškrtávátko nereaguje na sousední řádek, Zpět nezavírá neviditelnou lištu
  návrhů, odkaz jde otevřít opakovaně, Obnovit v hledání srovná index, VIEW na soubor z vaultu
  poznámku otevře, přečíslování seznamu, sbalený rozdíl verzí a drobnosti vzhledu.

Druhé kolo (větev `android-zbytky-po-hloubkovem-testu`, PR #280), ověřené na telefonu: velká
poznámka se do zjednodušeného editoru vkládá po částech (10 000 řádků za 4–5 s, nejdelší část
do 31 ms, i při návratu z jiné obrazovky), klepnutí na odkaz, tag a zaškrtávátko v něm funguje,
klávesnice se při odchodu z poznámky zavře, hláška po obnově z koše se ukáže, callouty v editoru
mají ikonu druhu, stavy `[?]` a `[!]` se liší barvou, export HTML má zaškrtávátka i u vlastních
stavů úkolů.

Zbývá: jedna sazba textu na znak trvá v běžném editoru na ladicím buildu 100–140 ms u odstavce
s 20 000 znaky (i krátká poznámka má p50 34–85 ms; v ostrém buildu neměřeno); zjednodušený
editor nemá zvýraznění; řádek bez zalamování se u extrémní délky zalomí; odsazení tabulátorem
je úzké. Cesta vaultu s malým písmenem složky není chyba (složka se tak na telefonu jmenuje).
Rozhodnutí o `EditText` pro velké poznámky nemá vlastní ADR.

## Otevřené issues

| Issue | Co přesně zbývá |
|---|---|
| #269 | Sbalená sekce nechá pod nadpisem kousek zaškrtávacího pole skrytého úkolu. *[opraveno ve větvi]* `opravy-po-revizi` (filtr skrytých řádků v `EditorState::task_boxes` a test), ověřeno ve skutečném okně na desktopu. Zbývá ověřit na tabletu. |
| #231 | Týden každodenního používání nad kopií skutečného vaultu (synchronizace vypnutá), zádrhele zapsat jako issues, `diff -r` kopie proti originálu, rozhodnutí, jestli Samar nahradí Obsidian na každodenní psaní. Dělá autor. Vyřazeno z milníku Revize, zůstává otevřené. |
| #203 | Lišty s tlačítky a schránka na Androidu jsou hotové a ověřené na tabletu; zbývá ověření na telefonu. |
| #147 | Logo je hotové; zbývá ruční kontrola ikony okna a ve spouštěči na ploše s nainstalovaným balíčkem (světlé i tmavé pozadí). Headless Sway ikonu nezobrazuje. |
| #117 | IME na Androidu (GameActivity) funguje: návrhy, diakritika, Backspace, Enter/Tab, emoji, šipky. Neověřené: diktování. Známé omezení: IME nevidí text před místem, kde psaní začalo (velké písmeno na začátku věty). Test #109 ze 17. 12. navíc ukázal, že rozepsané slovo (preedit) v editoru vidět není. |
| #111 | Na telefonu zbývá posoudit, jestli jsou lišta a tlačítka dost velká pro prst. |
| #110 | Druhý prst (vícedotyk přes `adb` poslat nejde, potřeba ruční test). Bod „šipka nadpisu“: šipka u nadpisu v editoru není, sekci sbalí příkaz palety a klepnutí na `⋯` ji rozbalí. |
| #109 | Preedit v editoru vidět není (po „d“ klávesnice nabízí slova, editor nic neukazuje); diktování neověřené; emoji z klávesnice neodškrtnuté (podle #117 se vloží i vykreslí). |
| #83 | Neověřeno: zpětné otevření upravené kresby Excalidraw v Obsidianu nebo Excalidrawu; tabulka bloku `jira` se skutečnou Jirou (bez přihlášení a s nedostupnou adresou ověřeno); body Androidu (SAF, start s vaultem, psaní, `.samar/trash`) patří pod #34. Plynulost grafu je změřená (release 55–63 snímků/s s 1000 poznámkami, headless Sway). |
| #34 | Souhrnné issue fáze 10. Podle ADR 0051 se přepíše na verzi v Kotlinu. Dnešní verze v Icedu: SAF chybí (vault jen v úložišti aplikace), IME na desktopu s fcitx5 neověřené (headless Sway nerozhodl, viz komentář v #34). |

## Nedodělky ze zavřených issues

Issues jsou zavřené, ale část práce v nich zůstala neodškrtnutá nebo omezená:

- **#220 synchronizace:** hesla jsou na Linuxu v klíčence (Secret Service přes `secret-tool`).
  Na Androidu klíčenka není a hesla zůstávají v `config.toml` aplikace; Android Keystore chybí
  (ADR 0047).
- **#225 koš a historie:** pohled „Smazané a historie“ nad `.samar/trash` na zařízení s Androidem
  neproběhl.
- **#227 moduly a Linter:** nová pravidla Linteru nepřibyla (vault autora nemá v pluginu Linter
  zapnuté žádné pravidlo, není z čeho vycházet). Z modulů bez voleb dostal novou volbu v Nastavení
  jen Emoji (`formatting.emoji-completion`); ostatní mají jen přepínač zapnutí. Ukázka změn
  linteru z PR #255 (odsazený kód, 3+ koncové mezery) ve `fixtures/vault/Údržba.md` s testem
  *[opraveno ve větvi]* `opravy-po-revizi`.
- **#215, #216 Android:** otevření odkazu přes `Intent.ACTION_VIEW` prošlo jen překladem.
  Vložení obrázku ze schránky a přetažení souboru na Androidu nejsou.
- **#217 embedy:** panel embedu je text s tučnými řádky, bez inline barev, kurzívy a obrázků.
- **#228 výkon:** známé limity, viz níže.
- **Testy:** bloky Dataview z `fixtures/vault/Obsidian/Kompatibilita.md` spouští test
  `dataview_blocks_of_the_fixture_vault_run` v `samar-script` *[opraveno ve větvi]*
  `opravy-po-revizi`.

## Neověřeno na zařízení (Android, verze v Icedu)

Ověřováno na tabletu s Androidem 13 a na telefonu. Neověřené:

- preedit a diktování (#109, #117), druhý prst (#110), velikost lišty pro prst na telefonu (#111),
  lišty a schránka na telefonu (#203);
- otevření webového odkazu v systému (#215), koš a historie (#225);
- opt-out vynuceného edge-to-edge na Androidu 15 (#162).

Na Androidu nefunguje výběr složky (vault je jen v úložišti aplikace), export, tisk, import
JSON/CSV, vložení obrázku ze schránky, přetažení souboru a klíčenka.

## Známé limity výkonu

Podrobně v [PERFORMANCE.md](PERFORMANCE.md) (#228, měřeno benchmarkem `typing_frame_cost`, release):

- první pohyb myši po úpravě v poznámce s 10 000 řádky stojí ~217 ms;
- stisk klávesy v odstavci s 20 000 znaky stojí ~16 ms (cosmic-text), cíl je 8 ms;
- paměť v klidu 96–100 MB, na hraně cíle 100 MB.

Výkonnostní cíle z ARCHITECTURE žádný test v CI nehlídá; benchmarky se pouštějí ručně.

## Upozornění

- **Historie Gitu byla 2026-12-17 přepsaná** (odstranění soukromých e-mailů z commitů). Hashe
  commitů před tímto datem se změnily; odkazy na staré hashe v issues a PR nemusí sedět.
- **GitHub Actions** mezi 2026-12-14 a obnovením neběžely, protože soukromému repozitáři došly
  minuty zdarma. Repozitář je teď veřejný a CI běží. PR #195 a #196 jsou zmergované bez CI.
- **Android** se dál vyvíjí jako nová aplikace v Kotlinu (ADR 0051, větev `issue-34-android-kotlin`).
  Verze v Icedu (GameActivity) dostává jen opravy.

## Způsob práce

- **Nejdřív kód, sestavení, testy a CI až na konci.** Změny se píšou a čtením ověřují v celku;
  `cargo fmt`, `clippy`, `test` a CI se pouštějí jednou na konci kroku, ne po každé drobnosti
  (sestavení na slabším stroji trvá desítky minut).
- Každý krok je samostatná větev a PR z aktuálního `main`; slučuje autor po zeleném CI.
- Dokument smí tvrdit jen to, co je v kódu. Co nikdo neověřil, se tak výslovně označí.

## Další kroky

1. Založit PR pro `opravy-po-revizi` a `desktop-mezery-editoru` (v tomto pořadí) a ověřit #269
   na tabletu.
2. Na desktopové větvi ručně ověřit export do PDF a tisk a odkaz „Nahradit ve vaultu…“ z hledání
   v poznámce.
3. Verze pro Android v Kotlinu (#34, ADR 0051): na telefonu ověřená; zbývá psaní diakritiky
   skutečnou klávesnicí, synchronizace se skutečným serverem, tablet a emulátor (oddíl
   [Větev `issue-34-android-kotlin`](#větev-issue-34-android-kotlin)).
4. Zbývající ruční testy: #83 (Jira se skutečným účtem, kresba v Obsidianu), #147 (ikona na ploše),
   #203 a #111 na telefonu, IME na desktopu s fcitx5 ve skutečném sezení (#34).
5. #231 dělá autor.
6. Zbytek z kontroly repozitáře (#180): zranitelné nepřímé závislosti bez kompatibilní opravy
   (`lru` z iced/cryoglyph, `quick-xml` z typst/citationberg, `rkyv` 0.7 z mitex) čekají na nové
   verze iced, typst a mitex.

## Praktické poznámky

- **Android build bez rustupu v systému:** izolovaný rustup s cílem `aarch64-linux-android`
  v `target/android-rustup` (`RUSTUP_HOME=target/android-rustup/rustup`, `PATH` na
  `target/android-rustup/cargo/bin`). Repo má `rust-toolchain.toml` na `stable`, cíl se přidává
  k `stable`. První `clippy` pro Android trvá na slabším stroji kolem 30 minut. Do stejného
  `CARGO_HOME` patří `cargo install cargo-ndk --locked` (aplikace v Kotlinu). Gradle potřebuje
  JDK 17 (`JAVA_HOME`) a platformu android-37.1; postup v `android/README.md`. Když je `/tmp`
  malý, dočasné soubory Gradle a Kotlinu jdou jinam přes
  `JAVA_TOOL_OPTIONS=-Djava.io.tmpdir=…` a `TMPDIR`.
- **Ruční test GUI bez rušení uživatele:** `tools/gui-test/headless.sh` (headless Sway + virtuální
  ukazatel), postup v `CONTRIBUTING.md`. Aplikaci ukončovat podle PID, ne `pkill -x samar`
  (ukončil by i nainstalovaný Samar).
- **Měření snímků:** release build, `WAYLAND_DEBUG=1`, tažení přes `vptr` s `VP_GAP=4`, počet
  `wl_surface.commit` (postup v `CONTRIBUTING.md`). Headless Sway na starším procesoru Intel má
  strop kolem 49 snímků/s; rozdíly proto ukazuje spíš čas CPU procesu.
- **Paměť:** na stroji s 8 GB RAM nespouštět dva buildy Rustu najednou, jeden (linker) vezme až
  5 GB. Release build celého workspace tam trvá přes hodinu, po změně v `samar-app` minuty.
- **Kontroly před commitem:** desktop `cargo fmt --all`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo test --workspace`; Android `packaging/android/android-cargo.sh clippy
  --lib -p samar-app -- -D warnings` (po změně ve `vendor/` přes půl hodiny).
- **`vendor/iced_winit`** je upravená kopie Iced (ADR 0041), **`vendor/winit`** kopie winitu
  s převodem IME na Androidu (ADR 0042) a přetažením souborů na Waylandu (ADR 0044). Úpravy jsou
  označené komentářem `Samar`.
- **Ikona okna na Waylandu:** winit 0.30 `set_window_icon` ignoruje, ikonu bere kompozitor
  z `app_id` `samar` → `samar.desktop` → `hicolor`. Ikony se generují z `assets/logo/*.svg`
  skriptem `assets/logo/export.sh`.
- **Push změn v `.github/workflows/`** potřebuje token s právem `workflow`. Autor commitu musí mít
  adresu noreply z GitHubu, jinak push odmítne ochrana soukromí e-mailu.
