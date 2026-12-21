# Plán práce: Android v Kotlinu (ADR 0051)

Základ je hotový:

- kontrakt `android/FFI.md` (61 funkcí);
- crate `crates/samar-ffi`: infrastruktura a všech 61 těl;
- obálky v Kotlinu (`core/`);
- kostra Gradle;
- téma, navigace a obrazovky balíků A–E.

## Stav (2026-12-18)

| Balík | Stav |
|---|---|
| R (Rust) | R1–R6 hotové, žádné tělo nevrací `not_implemented`; R0 hotové (fmt, clippy, testy na x86_64), R8 hotové (`cargo ndk` pro arm64-v8a, 61 exportů JNI v knihovně = 61 `external fun`) |
| A (ui/vault) | ověřený na telefonu (výběr vaultu, strom, nová poznámka a složka, přejmenování s přepisem odkazů, přesun, koš s obnovou, smazáním natrvalo a vysypáním) |
| B (ui/editor) | ověřený na telefonu (zvýraznění, lišta, zpět/znovu, ukládání, úkoly, odkazy, vlastnosti, hledání a nahrazení, šablona, mermaid, vzorce, obrázky, osnova, režim čtení, historie verzí, callouty, paleta, poslední poznámka); psaní diakritiky přes `adb` nejde ověřit |
| C (ui/search) | ověřený na telefonu (rychlé přepínání, fulltext, zpětné odkazy, nepropojené zmínky, vlastnosti, tagy) |
| D (ui/tasks) | ověřený na telefonu (pohledy, vlastní dotaz, dokončení i opakovaného úkolu, kalendář, denní poznámka se šablonou, vložení šablony s otázkou) |
| E (ui/settings, ui/render, sync) | ověřený na telefonu (témata, volby editoru, domovská poznámka, nové poznámky, denní poznámky, moduly; obrazovka synchronizace jen s validací, bez skutečného serveru) |
| Koordinace | dohody mezi balíky zapracované (viz níže), kontrola překladu čtením hotová |

Zapracované dohody mezi balíky (sdílené soubory):

- `FileProvider` `${applicationId}.files` (`res/xml/vault_file_paths.xml`); otevření přílohy
  v jiné aplikaci je jedna funkce `ui/common/ExternalFiles.kt` pro strom i editor.
- Výsledky mezi obrazovkami mají společné klíče `ui/navigation/NavResults.kt`
  (`TEMPLATE_TEXT`, `TEMPLATE_CURSOR`: Vložit šablonu → editor; `NOTE_CHANGED`: Odkazy →
  editor, ten poznámku načte znovu). Zapisuje se do `previousBackStackEntry`, čte z vlastního
  `entry.savedStateHandle`.
- Nová poznámka se šablonou vaultu: jedna funkce `ui/common/NewNotes.kt`
  (`createNoteWithTemplate`) pro strom, odkaz v editoru i Odkazy.
- `MainActivity`: příchozí intent mimo strom vrátí navigaci na `Route.Files`.
- `SamarApplication.onCreate` naplánuje synchronizaci (`SyncServices.reschedule`).
- Editor zapisuje otevřenou poznámku mezi nedávné (`ui/search/recordRecentNote`).
- Nastavení zapomíná poslední vault přes `ui/vault/forgetLastVault`.
- `PlaceholderScreen` je smazaný.

První sestavení proběhlo 2026-12-17, poslední 2026-12-18 (61 exportů, po přeskládání na `main`):
`./gradlew assembleDebug testDebugUnitTest lintDebug` projde (366 testů, lint bez chyb, 36 varování). Ruční testy na telefonu proběhly dva, viz oddíl níže. Návod je
v `README.md`.

## Ověření na telefonu (2026-12-18)

Ladicí APK ze špičky větve nainstalované přes starou zkušební verzi (stejné ID balíku, bez
odinstalace) na telefon s Androidem 15 (HyperOS, arm64). Testovací vault = kopie
`fixtures/vault/` ve sdíleném úložišti, oprávnění „Přístup ke všem souborům“ přes `appops`.
Snímky `screenshots/android-*.png`.

Ověřeno na vlastní oči (snímek nebo obsah souboru): načtení `libsamar_ffi.so` bez pádu,
studený start kolem 1,3–1,4 s (`am start -W`), výběr vaultu, strom (rozbalení, nová poznámka
a složka, přejmenování s přepisem odkazů v 5 poznámkách, přesun, smazání do `.samar/trash`),
editor (zvýraznění Markdownu, česká diakritika ve zobrazení, lišta B/I/H/odrážka/úkol/odkaz,
pokračování seznamu Enterem, zpět/znovu, automatické uložení na disk, zaškrtnutí úkolu
klepnutím s datem ✅, klepnutí na wikilink, odkaz na nadpis i neexistující poznámku s dialogem
založení), panel vlastností (přidání vlastnosti se zapíše do frontmatteru), informace
o poznámce, zpětné odkazy, rychlé přepínání, fulltext, hledání a nahrazení v poznámce, tagy,
úkoly (pohledy, vlastní dotaz, dokončení opakovaného úkolu vloží novou instanci), kalendář
a denní poznámka se šablonou, vložení šablony s otázkou, náhledy Mermaid, vzorců a obrázků,
témata AMOLED a světlé, volby `editor.wrap`, `editor.autosave-delay`, `homepage`,
`new-notes.location`/`folder` a složka denních poznámek (zápis do `config.toml`), validace
adresy synchronizace (`http://` bez povolení odmítnuto, heslo mimo `config.toml`), tlačítko
Zpět na všech obrazovkách, sdílený text (`ACTION_SEND`) připojený k denní poznámce,
plynulost rolování poznámky s 1100 řádky (90. percentil 8 ms na snímek).

Opraveno po testu: vzorce a diagramy roztažené na celou šířku (`DiagramView`), zamrznutí
editoru u poznámky s více velkými náhledy (poměr výšky řádku pro každé místo zvlášť,
`SlotRatios`), přílohy ve vloženém obrázku a odkazu (`linkAt` hledá soubor ve vaultu),
matematika v řádku `<!-- TBLFM -->`, tlačítko „Zobrazit odkazy“ pod navigační lištou,
výsledky hledání se jménem souboru, přesun poznámky bez přípony `.md`, uložení textové volby
při odchodu z pole.

Neověřeno nebo chybí: psaní diakritiky (`adb shell input text` ji neumí), skutečná
synchronizace se serverem, obnovení procesu systémem, otočení obrazovky.

### Druhý test na telefonu: dávka nových funkcí (2026-12-18 večer)

Ladicí APK ze špičky větve po přeskládání na `main` (PR #274, #276), stejný telefon a testovací
vault. Testovaly se jen nové a opravené funkce, ne celá aplikace. Snímky
`screenshots/android-*.png` (kos, historie-*, osnova, rezim-cteni, cteni-callout-rozbaleny,
moduly-*, editor-callouty, dva-vzorce-na-radku, paleta, odkazy-zalozky*, sdileni-vychozi-slozka,
opakovani-cesky).

Ověřeno na vlastní oči (snímek nebo obsah souboru):

- **Koš**: smazání do `.samar/trash`, obnova (soubor zpět, otevře se), smazání natrvalo, vysypání
  koše; čas smazání odpovídá skutečnému smazání.
- **Historie verzí**: první uložení zapíše stav před úpravou a novou verzi, další po intervalu
  5 minut; seznam se sekundami, náhled, rozdíl (−/+), obnova s potvrzením (soubor = stará verze)
  a vrácení obnovy tlačítkem ↶ v editoru.
- **Osnova**: skok na nadpis ve zdroji i ve čtení, klávesnice se neotevře.
- **Režim čtení** (Liberation Sans jako aplikace): zaškrtnutí a zrušení úkolu se zapíše do
  souboru (`✅ datum`), hotový úkol přeškrtnutý, wikilink otevře poznámku, tag přehled tagu,
  callouty barevně (vnořené i sbalitelné `[!druh]-`, klepnutím se rozbalí), tabulky, kód se
  zvýrazněním, vzorce, mermaid, obrázek PNG i SVG, embed poznámky, nadpisu i bloku; poznámka
  s `samar-mode: reading` se otevře ke čtení. Webový odkaz jde podle kódu do prohlížeče
  (`uriHandler.openUri`), na telefonu neotevřen.
- **Moduly**: vypnutí Denních poznámek se ptá i na Kalendář, záložka Kalendář zmizí; vypnutá
  Matematika = vzorce jako text ve zdroji i ve čtení; znovu zapnuto; seznam drží posun.
- **Poslední poznámka**: po `force-stop` se otevře stejná poznámka na stejném místě; nastavená
  domovská poznámka má přednost.
- **Drobnosti**: Setext nadpis zvýrazněný, `🔁 every week on Monday, Friday` → „každý týden
  v pondělí a pátek“, zaškrtávátko v editoru neotevře klávesnici, dva řádkové vzorce na jednom
  řádku včetně jmenovatele zlomku.
- **Sdílený text**: předvybraná a viditelná složka podle `new-notes.folder`, uložení vytvoří
  poznámku.
- **Callouty v editoru**: pruh a podklad podle druhu, štítek `[!druh]` čitelný.
- **Paleta příkazů**: příkazy poznámky, filtr. **Export HTML/PDF**: soubor v `cache/shared`
  (HTML 4 kB, PDF 37 kB s textem poznámky) a otevře se systémový výběr sdílení (dál neovládán).
  **Vložení přílohy**: otevře se systémový výběr souborů (dál neovládán).
- **Odkazy**: karta Zmínky, čtyři záložky na šířku bez zkrácení (počet pod názvem).
- **Regrese B1–B8** z prvního testu drží (panel informací, výsledky hledání se jménem, uložení
  textové volby při přesunu fokusu, velikost vzorců, náhled přílohy, řádek TBLFM, bez zamrznutí,
  přesun s příponou).

Opraveno po tomto testu (a znovu ověřeno na telefonu): čas smazání v koši (byl čas poslední
úpravy, přesun ho nemění), písmo ve čtení (systémové písmo motivu místo Liberation Sans, bez
tučného řezu), `samar-mode: reading` se nebral v úvahu, sbalitelné callouty ve čtení nešly sbalit,
hotový úkol ve čtení nebyl přeškrtnutý, verze ve stejné minutě nešly rozlišit, obnova posunu
poslední poznámky (kotva se četla dřív, než ji načtení zapsalo), oříznutý jmenovatel řádkového
zlomku (okraje řádku vzorce podle obrysu), předvybraná složka sdílení mimo viditelnou část,
nečitelný štítek `[!druh]` v editoru (podklad místo barvy textu), zkrácené záložky Odkazů.
Seznam modulů drží posun i při krátkém znovunačtení po přepnutí.

Neověřeno: vložení vybraného souboru a odeslání exportu do jiné aplikace (cizí okna se
neovládala), psaní diakritiky, skutečná synchronizace, otočení obrazovky. Známé drobnosti:
syrové HTML Highlightru (`<mark style>`) se ve čtení ukáže jako text (jádro syrové HTML záměrně
nepouští, PDF ho vykreslí); zaškrtávátka ve čtení se po některých překresleních kreslí jako
emoji ✅ (příčina nenalezena, funkčně bez vlivu); sbalitelný callout se po překreslení stránky
(např. zaškrtnutí úkolu) zase sbalí.

### Třetí test na telefonu: hloubkový test (2026-12-18 v noci), opravy v Kotlinu

Opraveno v kódu, **na telefonu zatím neověřeno** (sestavení a ověření proběhne najednou):

- **A1 zamrzání velké poznámky (#277, kritické).** První pokus (pole s výškou okna a vlastním
  posunem) na telefonu selhal a rolování zhoršil (10 000 řádků: v klidu s kurzorem snímky
  1,6–4,4 s, psaní 6–15 s na znak a ANR, rolování p50 650 ms; 110 kB pole „zamrzlo“ ve výšce
  s klávesnicí). Skutečné příčiny podle kódu knihoven (foundation a ui-text 1.13.1):
  - `TextAndroidCanvas.getClipBounds` vrací výšku `Int.MAX_VALUE`, takže `Layout.draw` kreslí
    **vždy všechny řádky** textu. Každé překreslení vrstvy pole (bliknutí kurzoru, výběr, znak, a
    u vnitřního posunu každý krok posunu) tak stojí čas úměrný celé poznámce.
  - Vnitřní `Box` pole má `propagateMinConstraints = true` a `measureVerticalScroll` mění jen
    `maxHeight`, takže výška pole (`Modifier.height(výška okna)`) šla jako `minHeight` až do
    `TextFieldLayoutStateCache`, která porovnává celé `Constraints`. Každá změna výšky okna
    (animace klávesnice přes `safeDrawingPadding`, lišty) znamenala novou sazbu celého textu.
  - Compose při každé změně textu sází celý text jedním `StaticLayout` (551 kB ~3 s).

  Oprava: pole je zase vysoké jako text uvnitř `verticalScroll` (posun jen posouvá vrstvu,
  omezení sazby nezávisí na výšce okna), nad 5 000 znaků kurzor nebliká (bliknutí kreslí celý
  text) a náhledy čtou rozložení, jen když nějaké jsou. Poznámka nad 25 000 znaků
  (`LARGE_NOTE_CHARS`, odhad z měření ~3,5 ms na 1 000 znaků) se otevře v **režimu velké
  poznámky**: platformní `EditText` (`DynamicLayout` přesazuje jen změněný odstavec a kreslí jen
  viditelné řádky) nad `Editable` ve ViewModelu (`PlatformTextSource`, rozhraní
  `EditorTextSource` s implementací pro pole Compose). Text se do pole nastaví jednou, změny hlásí
  sledovač v textu (jen počítadlo a změněný úsek pro vlastní historii Zpět/Znovu), celý text se
  kopíruje jen při uložení a akcích. Lišta upravuje výřez kolem výběru (`applyToolInWindow`, 200
  řádků před a 3 za výběrem), Enter v seznamu pokračuje stejně. Funguje: ukládání a konflikt,
  Zpět/Znovu (vlastní historie, psaní ve slově jako jeden krok), hledání a nahrazení (počet
  výskytů mimo hlavní vlákno), skok z osnovy a hledání, obnovení pozice a posunu, informace
  (počty mimo hlavní vlákno), čtení. Nefunguje (záměrně, prostý text): zvýraznění, náhledy,
  callouty, klepnutí na odkaz, tag a zaškrtávátko, doplňování, panel vlastností. Systémová
  kontrola pravopisu je v poli vypnutá (tisíce rozpětí), návrhy klávesnice zůstávají. Při
  otevření se ukáže hláška „Velká poznámka: zjednodušený editor“. Ověřeno na telefonu (2. kolo):
  psaní, klid a posun bez sekundových snímků (p90 ~20 ms), bez ztráty znaků.
  Zbývalo: otevření 10 000 řádků zamrzlo hlavní vlákno ~15 s (sazba `DynamicLayout` ~2 s se
  opakovala), návrat ze čtení totéž. Opraveno (**na telefonu neověřeno**): vlastnosti ovlivňující
  sazbu se nastaví na prázdné pole, text se vloží až po jeho rozvržení v konečné šířce (pole má
  rozměr rodiče, takže výška ani klávesnice sazbu nevyvolají), rychlejší lámání řádků (`SIMPLE`,
  bez dělení slov), vzhled se nastavuje znovu jen při skutečné změně; mezitím je vidět „Načítá se“.
  Pole zůstává při čtení skryté (návrat bez nové sazby, pozice zůstane). Každou sazbu zapíše
  logcat (`SamarLargeNote`). Dále: pojistka prvního klepnutí (fokus a klávesnice), posun prstem
  už nepřesouvá kurzor na viditelný řádek, aktuální výskyt hledání má jedno zvýrazňující rozpětí.
- **A2 ztráta znaku** při psaní do velké poznámky: vzniká, když hlavní vlákno stojí sekundy
  (klávesnice posílá úpravy proti staršímu stavu, část skončí v okně ANR). V režimu velké poznámky
  ověřeno na telefonu: beze ztráty.
- **B1** zaškrtávátko v editoru reaguje jen na klepnutí ve vlastním řádku (plocha svisle bez
  přesahu, do stran 12 dp).
- **E1** zdrojová poznámka dvakrát v historii Zpět: příčina nepotvrzená; přidány pojistky
  (otevírání odkazu neběží dvakrát souběžně, poznámka, která už je nahoře, se znovu nepřidá).
- **E2** odkaz jde po návratu Zpět znovu otevřít, i když v něm zůstal kurzor.
- **C1** smazaná poznámka ve fulltextu: klepnutí ji odebere z výsledků s českou hláškou, další
  hledání ji neukáže; chybějící soubor v editoru česky místo „No such file or directory“.
- **B2** číslovaný seznam se po Odsadit/Zmenšit odsazení a po Enteru na prázdné vnořené položce
  přečísluje podle úrovně.
- Drobnosti: „Prvních 100 výsledků“ na limitu hledání; odkaz a tag z lišty uprostřed slova obalí
  slovo; neexistující odkaz `[[…]]` je v editoru tlumený; nový soubor z odkazu podle umístění
  nových poznámek (`newNoteFolder`); vlastní stavy `[/] [-] [?]` mají v editoru vlastní barvu;
  světlá barva textu (`#f9e2af`) se ve světlém tématu ztmaví; neotevřená poznámka ukazuje
  „Neotevřeno“ a skryje akce; závoj spodního panelu „Zavřít panel“; J1 soubor uvnitř vaultu
  z `VIEW` se otevře (porovnání cest bez ohledu na velikost písmen pod `/storage`); skutečná
  velikost písmen cesty vaultu; chybová hláška Nastavení se posune nad klávesnici; čipy Kalendáře
  se zalomí; rozdíl verzí sbalí nezměněné úseky (kontext 3 řádky); obnova z koše pod jiným jménem
  to ohlásí; text úkolů v přehledu bez syrového Markdownu; zaškrtávátka ve čtení kreslí CSS (ne
  systémový checkbox, který vypadal jako emoji); rozbalený callout ve čtení zůstane rozbalený po
  překreslení; řádky stromu a přehledu úkolů s `contentType` a bez zbytečných výpočtů.

Zbývá (nejde opravit jen v Kotlinu nebo bez větší práce):

- Bez zalamování se řádek s 20 000 znaky stejně zalomí: Compose omezuje šířku rozvržení
  (`Constraints`), řádek širší než asi 262 000 px se zalomí.
- Odsazení tabulátorem je úzké: Android má pevné zarážky tabulátoru (20 px) a Compose je nedovolí
  změnit; náprava by chtěla nahradit tabulátor ve výstupu pole širším místem s převodem pozic.
- Callouty v editoru: ikona druhu se kreslí na řádku titulku u pravého okraje pole (dávka 6),
  ne před titulkem: v okraji pole na ni místo není.
- Značka bloku `^id` ve vložené poznámce a syrové HTML ve čtení: HTML sestavuje jádro
  (`readingHtml`), řeší se v balíku R.
- E3 (`[[Odkazy]]` vede na kořenovou poznámku místo stejné složky) a řazení stromu podle češtiny
  jsou v jádře.

### Dávka 6: zbytky po ověření na telefonu (2026-12-19), #277 a #278

Opraveno v kódu, **na telefonu zatím neověřeno**:

- **Otevření velké poznámky bez zamrznutí.** Text se do `EditText` vkládá po částech (celé řádky
  na konec, rozpočet 8 ms na snímek, velikost části podle naměřené rychlosti), `DynamicLayout`
  sází jen nové řádky. „Načítá se poznámka… N %“ ukazuje průběh, Zpět funguje. Dlouhý odstavec
  bez konce řádku jde celý najednou (jinak by se sázel znovu s každou částí). `PrecomputedText`
  nepomůže: `TextView.setText` s `BufferType.EDITABLE` ho převede přes `Editable.Factory` na nový
  `Editable` a `DynamicLayout` předměření nečte. Do vložení celého textu vrací zdroj textu celý
  text (vložená část + zbytek) a úprava zbytek nejdřív vloží. Logcat `SamarLargeNote`: celkový čas,
  počet částí, nejdelší část. Pole má vypnuté zachytávání obsahu systému (Android 11+).
- **Zjednodušený editor: klepnutí na odkaz, adresu, tag a zaškrtávátko.** Bez rozpětí přes text:
  při klepnutí se vezme jen řádek pod prstem. Zaškrtávátko podle obdélníku `[ ]` (do stran 12 dp)
  přepne jádro na samotném řádku (datum dokončení, opakování). Odkaz `[[…]]`, `[text](cíl)`
  a vložení otevře jádro (`linkAt` na řádku), holou adresu prohlížeč, tag přehled tagu. Pravidlo
  jako v běžném editoru: odkaz se otevře, když se nepíše, nebo když v něm kurzor není.
- **Hláška obnovy z koše** se neukázala vůbec: převzetí zprávy měnilo klíč efektu, který snackbar
  ukazoval, a tím ho hned zrušilo. Snackbar teď běží ve vlastní korutině obrazovky.
- **Cesta vaultu s malým `documents` není chyba**: složka na testovacím telefonu se opravdu
  jmenuje `documents` (malé „d“), cesta v Nastavení je tedy správná. Oprava velikosti písmen
  (`realCasePath`) zůstává jako pojistka: opravuje cestu, jak je uložená (i `/sdcard/…`), bez
  spoléhání na `canonicalPath` (na úložišti FUSE může vrátit cestu mimo kořen úložiště), a při
  startu i uložené nedávné vaulty a procházenou složku.
- **Callouty v editoru**: ikona podle druhu na řádku titulku vpravo (když tam titulek nesahá).
- **Ladění sazby pole Compose**: `adb shell setprop log.tag.SamarEditorLayout DEBUG` a znovu
  otevřít poznámku; logcat zapíše každou sazbu a kolikátá je od poslední změny textu.

Po druhém ověření na telefonu opraveno v kódu, **na telefonu zatím neověřeno**:

- **Návrat k velké poznámce bez zamrznutí.** Nové pole (návrat z odkazu nebo přehledu tagu,
  otočení) dřív dostalo celý text najednou (`setText` 2,1 s, 254 vynechaných snímků). Teď se text
  z pole vyjme a vloží po částech jako při otevření (`PlatformTextSource.prepareRefill`): bez
  změny počítadla úprav (žádné „neuloženo“ ani automatické uložení), historie Zpět/Znovu, kurzor,
  posun i zvýraznění výskytu hledání zůstanou. Pole se mezi obrazovkami nedrží: `AndroidView`
  zaniká s cílem navigace a držet pohled mimo složení by obcházelo jeho životní cyklus.
- **Studený start s velkou poznámkou**: vynechané snímky před připojením pole (63+32+31+32) nejsou
  práce úměrná délce textu: stejná řada (68+34+33+35) je i při startu, který velkou poznámku
  neotevírá. Čtení souboru i převod jsou mimo hlavní vlákno, `load` jen vyprázdní pole
  a zapamatuje si text. Patří ke startu aplikace (vault, strom, první složení), řeší se zvlášť.
- **Zaškrtávátko ve zjednodušeném editoru** svisle přesně na svém řádku (horní a dolní hranice
  řádku sazby, bez rezervy) a podle místa dotyku, ne zvednutí prstu.
- **`[?]` a `[!]` v běžném editoru**: otázka žlutá jako ve čtení (`#e5c07b`, na bílé ztmavená),
  důležitý barvou chyby.
- **Vnořený callout** (`> > [!question]`) má na řádku hlavičky vlastní ikonu (pozadí a pruh kreslí
  vnější callout).
- **Akce hlášek** („Otevřít“ po obnově z koše a všechny ostatní): barva `inversePrimary` = barva
  pozadí, stejně kontrastní jako text hlášky na zelené (dřív výchozí barva Material).
- **Ladění sazby**: pořadí sazby od změny textu se pozná z textu sazby; oddělené počítadlo změn
  mohlo doběhnout až po snímku s novou sazbou, a ta se pak hlásila jako „2.“.

Po třetím ověření (návrat k velké poznámce) opraveno v kódu, **na telefonu zatím neověřeno**:

- **Klávesnice bez cíle po návratu.** Pole při odchodu z obrazovky (odkaz, tag, nabídka) ztratilo
  fokus, ale klávesnice zůstala otevřená, napojená na zaniklé pole; nové pole fokus nedostalo,
  psaní se ztrácelo a systémové Zpět zavřelo editor. Teď: ztráta fokusu pole, kterému klávesnice
  patří, ji zavře; otevření odkazu, adresy nebo tagu z pole ji zavře hned; během vkládání po
  částech pole fokus přijmout nemůže. Po návratu (i po otočení a při čerstvém otevření) je pole
  bez fokusu a klávesnice zavřená, kurzor na původním místě (jako běžný editor).
- **Zpět vrátil jen část psaní** (`S5abc` → zůstalo `S`): klávesnice skládá celé slovo i se znaky
  před kurzorem (`pisS` → `pisS5`), takový krok začínal před předchozím a nesloučil se. Historie
  teď u každé úpravy odřízne společný začátek a konec, krok je jen skutečná změna.

Psaní v odstavci 20 000 znaků (`Odstavec.md`, pole Compose): rozbor bez měření, viz zpráva dávky.
Na znak jedna sazba (`TextFieldLayoutStateCache` porovná text i styly, nové zvýraznění se stejnými
styly znovu nesází). Měření „před“ (p50 57 ms) a „po“ (p50 93–129 ms) nejsou srovnatelná: před
dávkou se psalo 10 znaků a blikal kurzor (27 snímků, část jen překreslení), teď 40 znaků bez
blikání (~1 snímek na znak). Delší odstavec do zjednodušeného editoru nepřepínat: `DynamicLayout`
přesazuje celý změněný odstavec a blok kreslení končí jen na konci řádku, takže jeden obří
odstavec by sázel i kreslil celý stejně jako Compose.

### Výkonnostní sestavení (`perf`): cena snímku běžného editoru a první klepnutí (2026-12-19)

Měřeno na výkonnostním sestavení (Redmi Note 13 5G, HyperOS, 120 Hz), `dumpsys gfxinfo` s rozpadem
`framestats` na fáze a profil `simpleperf record --app` (vzorkovací, s voláními).

- **Pevná cena ~30 ms na snímek v poli Compose (#277).** Profil klidu s blikajícím kurzorem
  (`Základy.md`, 1 400 znaků): 93 % hlavního vlákna je `TextFieldCoreModifierNode.draw →
  Layout.draw → TextLine.drawRun`, tedy nové nahrání **celého textu** při každém bliknutí (kurzor
  kreslí Compose ve stejném uzlu jako text a `TextAndroidCanvas` kreslí všechny řádky). Každý úsek
  textu (řádek × rozpětí) navíc platí háčky písma HyperOS (`TextPaint.set → checkMiuiFont`,
  `Paint.setTypeface → useMiuiVarFont`, čtení systémových vlastností), ~42 % času kreslení.
  Snímek bliknutí: fáze draw 23,5 ms (UI vlákno 24,5 ms), GPU 6,5 ms. Druhý zdroj: kreslení
  calloutů (`drawBehind` na poli) četlo plán, takže každé nové zvýraznění po znaku nahrálo celý
  text ještě jednou (2 snímky na znak i v odstavci, kde kurzor nebliká).

  Oprava (`MarkdownEditorField`): pole má vlastní vrstvu; kurzor kreslí `CursorLayer` ve vlastní
  vrstvě (pole dostane nespecifikovaný štětec, takže kurzor nekreslí ani nebliká; bliká jako
  Compose, 500 ms), callouty jsou ve vlastní vrstvě za textem. Bliknutí ani nové zvýraznění text
  znovu nenahrávají. Kurzor tak může blikat u každé délky (mez `CURSOR_BLINK_MAX_CHARS` zrušena).

  | Měření (p50 celého snímku; UI vlákno) | před | po |
  |---|---|---|
  | `Základy` klid s kurzorem, 10 s | 20 sn., 34 ms; UI 24,5 ms | 20 sn., 12 ms; UI 2,5 ms |
  | `Základy` psaní 20 znaků po jednom | 43 sn., 30 ms (2 na znak) | 27 sn., 53 ms (1 na znak) |
  | `Základy` 40 znaků naráz | 57 sn., 32 ms | 52 sn., 38 ms |
  | `Základy` rolování | 5 ms | 5 ms |
  | `Odstavec` (20 000 znaků) klid | 0 sn. (nebliká) | 20 sn., 14 ms; UI 4,3 ms |
  | `Odstavec` psaní 20 po jednom | 42 sn., 53 ms | 26 sn., 61 ms |
  | `Odstavec` 40 naráz | 45 sn., 81 ms | 48 sn., 53 ms |
  | `Formátování` klid | 21 sn., 34 ms; UI 23,8 ms | 20 sn., 12 ms; UI 2,3 ms |
  | `Formátování` psaní 20 po jednom | 45 sn., 32 ms | 25 sn., 40 ms |
  | `Formátování` 40 naráz | 53 sn., 36 ms | 49 sn., 34 ms |
  | `Formátování` rolování | 5 ms | 5 ms |

  Bliknutí stojí na UI vlákně tolik co krok rolování (2,5 vs. 2–3 ms). Celý snímek bliknutí
  (~12 ms) je delší kvůli vykreslení okna na RenderThread v klidu (bez dotyku nízké takty: všechny
  jeho fáze 2–6× pomalejší než při rolování), ne kvůli práci aplikace. **Psaní cíl (< 12 ms)
  nesplňuje:** znak dál stojí sazbu celého textu (`StaticLayout`, ~35 % cyklů na znak) a nahrání
  celého textu (~31 %), obojí v Compose vždy pro celý text a s háčky písma HyperOS na každý úsek.
  Zmizel jen zbytečný druhý snímek na znak (cykly hlavního vlákna na znak −22 %); delší hlavní
  snímek v tabulce je stejná práce, dřív ředěná levnými druhými snímky. Další zrychlení psaní
  znamená jiné pole pro běžný editor (sazba jen změněného odstavce a kreslení jen viditelných
  řádků, jako `EditText` velké poznámky, psaní p50 8 ms), to je rozhodnutí pro ADR.
- **Zjednodušený editor: první klepnutí dalo kurzor na začátek souboru.** Při klepnutí, které
  pole zaostří, `Editor.onFocusChanged` vrátí předchozí výběr (obnovenou pozici, u nové poznámky 0)
  a v tu chvíli vzniká `EditorInfo` pro klávesnici; kurzor na místo klepnutí dá pole až potom
  (`onTouchUpEvent`). Klávesnice si po připojení kurzor srovnala podle své představy
  (`InputConnection.setSelection(1)`, pak `(0)`, ~0,5 s po klepnutí, zachyceno zásobníkem
  v logcatu) a psaní skončilo na začátku. Nastávalo jen někdy (ve 2 ze 6 pokusů, po předchozím
  psaní v jiném poli). Oprava: posluchač dotyku dá u nezaostřeného pole kurzor na místo klepnutí
  ještě před zaostřením; klávesnice pak srovnává na místo klepnutí. Bez klepnutí se nic nemění
  (obnovená pozice zůstává).

Ověřeno na telefonu (výkonnostní sestavení): první klepnutí 3 ze 3 na místě klepnutí (Deset tisíc
po psaní v jiném poli, Dva tisíce a Deset tisíc hluboko po rolování), bez klepnutí obnovená pozice.
Běžný editor bez regrese: zaškrtávátko (klávesnice se neotevře), odkaz při psaní, kurzor na místo
klepnutí, callouty s ikonami, náhled vzorce, doplňování `[[`.

Práce se dělí na **balík R** (Rust) a **balíky A–E** (Kotlin). Balíky vlastní **disjunktní
soubory**, takže mohou běžet souběžně a jejich kód do sebe zapadne.

### Editor nad `EditText` pro všechny poznámky (2026-12-19, ADR 0055, #284)

Pole Compose (`BasicTextField`) je pryč; každou poznámku edituje platformní `EditText`
(`ui/editor/EditorField.kt`). Práh velké poznámky a hláška o zjednodušeném editoru zmizely.

- **Zvýraznění jen viditelné části.** Rozbor z jádra se mimo hlavní vlákno převede na úseky
  s indexem (`DecorData`, `EditorDecor.kt`). `FieldDecorator` dává rozpětí jen pro viditelné řádky
  ± jednu obrazovku, pamatuje si, co sám vložil, a mění jen rozdíl. Úpravy během rozboru posune
  značka úprav (`EditMark`).
- **Sazba vs. kreslení.** `EditText` při každém znaku pošle změnu všem posunutým rozpětím
  a rozpětí měnící sazbu (`MetricAffectingSpan`) přesází text. Proto barvy, tučné a kurzíva jen
  překreslí (umělé tučné a sklon). Sazbu mění jen nadpisy a sloučené úseky písma kódu
  (`splitMetric`).
- **Bloky textu.** `Editor` posune kreslené bloky jen při změně počtu řádků. Po změně výšky
  řádku (nadpis, náhled, panel vlastností) je pole označí k překreslení (`RefreshSpan`), jinak by
  se text pod změnou kreslil na staré pozici.
- **Dekorace a náhledy.** Callouty (pruh, pozadí, ikona, vnořené) a bloky kódu kreslí
  `LineBackgroundSpan`. Náhledy obrázků, vzorců a diagramů kreslí pole za textem do místa, které
  vyhradí `LineHeightSpan`. Panel vlastností leží nad prvním řádkem a posouvá se s textem.
- **Interakce.** Doplňování, nástroje lišty, úkoly a odkazy pracují s výřezem textu kolem kurzoru,
  ne s celým textem.

Ověřeno na telefonu (výkonnostní sestavení hned po instalaci, tedy interpretované; čísla jsou
spíš horší): psaní, klepnutí na úkol, tag a wikiodkaz, doplnění `[[`, Enter v seznamu, tučné,
Zpět a Znovu, hledání se zvýrazněním, skok z osnovy, režim čtení a zpět, náhledy vzorců,
mermaidu a obrázků, callouty, panel vlastností. Žádný ztracený znak na disku.

| Poznámka | psaní po znaku p50 | naráz p50 | klid p50 | rolování p50 / janky |
|---|---|---|---|---|
| Základy | 10 ms (UI 4,3) | 9 ms | 7 ms | – |
| Formátování | 16 ms (UI 8,0) | 8 ms | 12 ms | 5 ms / 0 % |
| Odstavec (20 000 znaků v jednom odstavci) | 40 ms (UI 31) | 29 ms | 12 ms | 5 ms / 0,7 % |
| Deset tisíc (10 000 řádků) | 13 ms (UI 6,1) | 13 ms | 11 ms | 5 ms / 0,7 % |

Před změnou (pole Compose): Základy 53 / 38 ms, Formátování 40 / 34 ms, Odstavec 61 / 53 ms.
Deset tisíc: od klepnutí po zmizení „Načítá se“ ~8 s (měřeno výpisy obrazovky, hrubě); samotné
vložení textu po částech 3,1 s, nejdelší část 15 ms, takže hlavní vlákno nestojí.

Dodělávky (2026-12-19, druhé kolo):

- **Posun rozpětí bez sazby (`ShiftFilter`).** Po každé úpravě posílá text změnu všem posunutým
  rozpětím a `DynamicLayout` pak u každého rozpětí měnícího sazbu dvakrát přesází jeho odstavec
  (v Odstavci 48 % cyklů), `TextView` k tomu zneplatní kreslené bloky pod ním. Pole obalí oba
  sledovače filtrem, který čisté posuny vlastních rozpětí (`FieldSpan`) zahodí; sazbu změněného
  místa řeší dál `onTextChanged`.
- **Přístupnost.** `AndroidView` schová obal pole před službami přístupnosti, a tím i celé pole.
  Pole obal znovu zviditelní, když neběží průzkum dotykem (TalkBack si viditelnost řeší sám).
  Popis pole je nápověda (`hintText`), ne `contentDescription`, takže čtečka čte text.
  Ve výpisu uiautomatoru je pole `android.widget.EditText`, editovatelné; TalkBack nezkoušen.
- **Posuvník.** Proužek vlevo nebyl posuvník pole, ale překryvné okno HyperOS (rychlý panel
  aplikací u okraje). Pole vytvořené v kódu posuvník nemělo vůbec; teď má tlumený proužek
  u pravého okraje, který se při posunu ukáže a zmizí.
- **Bez zalamování** se celý text sázel při každém měření (nový řádek, vkládání po částech),
  u 500 kB přes sekundu. Pole při stejné šířce sazbu přeskočí. Na telefonu neověřeno (telefon se
  odpojil), ověřena jen příčina (výpis „sazba při měření“ 1 057 ms při Enteru).
- **Kontrola kódu.** Prázdný úsek dekorace (smazaný blok) už nevloží rozpětí nulové délky
  a obnovení bloků na prázdném textu nespadne; uvolnění pole maže jen svou zprávu, ne všechny
  zprávy okna.

| Poznámka | psaní po znaku p50 | naráz p50 | klid p50 |
|---|---|---|---|
| Formátování | 11–14 ms (UI 5,4–6,5) | 8 ms | 14 ms |
| Základy | 13 ms (UI 5,6–6,4) | 7 ms | – |
| Odstavec (20 000 znaků s tučným a kódem) | 38 ms (UI 31) | 30 ms | 14 ms |

Odstavec před filtrem posunů měřený stejným souborem: 69 ms (UI 60). Klid 11–14 ms je strop
GPU a vykreslovacího vlákna (`gpu_issue` ~7 ms), psaní Formátování se k němu blíží.

Ověřeno na telefonu: konflikt s diskem (neuložená změna + zápis přes adb → nabídka „Poznámka se
změnila jinde“, „Načíst znovu“ načte verzi z disku), vypnuté zalamování (vodorovný posun, kurzor
na konci dlouhého řádku), přístupnost a posuvník. První klepnutí po studeném startu fungovalo
pokaždé (~20 pokusů na krátké poznámce, 4 na velké); ztratí se jen klepnutí dřív, než se
poznámka načte (pole ještě neexistuje, u velké poznámky během „Načítá se“).

Otevřené:

- **Dlouhý odstavec** 14–15 ms nad cílem 12 ms (dřív 38 ms, viz „Dodělky editoru“). Zbývá
  sazba změněného odstavce v `DynamicLayout` (p50 13 ms na znak, změřeno kolem
  `onTextChanged` jeho sledovače): přesází celý odstavec a u každého řádku měří přesah písma.
  Bez dělení odstavce to levně nejde.
- Na telefonu neověřeno: světlé téma (telefon se odpojil), přílohy a sdílení (systémové okno),
  diakritika (adb ji neumí poslat), TalkBack.

## Dodělky editoru (2026-12-19)

Výkonnostní sestavení (`perf`), stejný telefon a skripty jako výše; „před“ je sestavení
z `main` měřené ve stejném sezení.

| Měření | před | po |
|---|---|---|
| Odstavec 20 000 znaků, psaní po znaku p50 | 29–40 ms (UI 19–31) | 14–15 ms (UI 6–7) |
| Odstavec, psaní naráz p50 | 30 ms | 13 ms |
| Odstavec, klid s kurzorem p50 | 13 ms | 13 ms |
| Odstavec, rolování p50 / zpožděné snímky | 5–6 ms / 1,3–1,5 % | 5–6 ms / 1,3–1,5 % |
| Deset tisíc řádků: vložení textu | 2,9 s (466 částí) | 1,8–2,0 s (290–300 částí) |
| Deset tisíc řádků: text vidět od klepnutí | ~3,1 s (po vložení) | ~0,25 s (první obrazovka) |
| Deset tisíc řádků: nejdelší snímek při otevření | 38 ms | 34–50 ms |
| Formátování, psaní po znaku p50 | 11–14 ms | 10–12 ms |

- **Obří odstavec**: `Editor` nahrával při každém znaku celý blok (odstavec ~450 řádků) do
  seznamu kreslení (`drawHardwareAcceleratedInner` 39 % cyklů). Pole teď 1,5 s po změně textu
  kreslí odstavec delší než tři obrazovky přes `Picture` jen ve viditelných řádcích; v klidu
  a při rolování bez psaní kreslí bloky jako dřív (nahrávat okno s každým snímkem rolování by
  bylo dražší).
- **Načtení velké poznámky**: sledovač `TextView` kopíroval při každé části celý dosavadní text
  pro událost přístupnosti (běží-li jakákoli služba přístupnosti; 20 % času načtení). Během
  vkládání po částech mu filtr posunů `beforeTextChanged` nepošle. Text je vidět, jakmile
  pokryje první obrazovky (20 000 znaků za oknem), a zbytek se dosype pod ukazatelem průběhu.
  Plnění změny poznámky a sledovače historie během vkládání nevolá.
- **Klávesnice až na druhé klepnutí**: 12 pokusů v různých stavech (zalamování zapnuté
  i vypnuté, po otevření, po Zpět, po posunu, po čtení) ukázalo klávesnici napoprvé. Ztratilo
  se jen klepnutí během vkládání velké poznámky; pole si ho teď pamatuje a po vložení dá
  fokus, kurzor na místo klepnutí a klávesnici (ověřeno 4×).
- **Tabulátor**: zarážky po šířce 4 mezer (jako desktop) jen na odstavcích s tabulátorem
  v okně (`TabSpan`, řada 16 zarážek), ne rozpětím přes celý text.
- **Zvýraznění** (`==…==`, `<mark>`): barva textu černá nebo bílá podle kontrastu s výplní
  smíchanou s pozadím (desktop `SyntaxColors::text_on`), v editoru i v režimu čtení.
- **Moduly**: Android volá stejné jádro jako desktop (`set_module`): vypnutí Denních poznámek
  nabídne i vypnutí Kalendáře, `config.toml` vaultu dostane `false` u obou; zapnutí zapíše
  jen odchylky od výchozího stavu (výchozí klíč zmizí). Ověřeno na telefonu.
- Bez zalamování: řádek s 5 000 znaky bez mezer i s mezerami, kurzor na konec, vodorovný
  posun; ověřeno na telefonu.
- Formátování v klidu bez klávesnice: 14 ms p50, UI 2,9 ms, kreslení 1,0 ms; navíc se nic
  nekreslí (stejné jako s klávesnicí).

## Nálezy auditu UI a UX, dávka 1 (2026-12-19, #289)

Opravy v kódu bez telefonu (nic z toho není ověřené na zařízení). Přehled podle ID nálezů
z auditu; co zbývá, je v issue #289.

- **Navigace (STR-1, STR-2, STR-5, STR-7, STR-8)**: kořenové cíle Soubory, Hledat, Úkoly
  a Kalendář mají společnou lištu záložek (`ui/vault/RootTabs.kt`, kreslí ji `MainActivity`:
  dole na telefonu, vlevo od 600 dp), aktivní záložka je zvýrazněná, Zpět ze záložky vede na
  strom. Tagy, Paleta příkazů a Nastavení jsou v nabídce ⋮ stromu. Rychlé otevření má ikonu
  dokumentu se šipkou (lupa patří hledání), index má ikonu klíče, paleta ikonu příkazové řádky.
  Nabídka poznámky ve stromu má Historii verzí; název vaultu nabízí přepnutí vaultu.
- **Strom (STR-3, STR-6, GLOB-3)**: naposledy otevřená poznámka je zvýrazněná a strom na ni
  po návratu odroluje. Smazání do koše a přesun mají ve snackbaru „Vrátit“ (obnova z koše
  přes `restoreTrashed`, zpětný přesun). Tlačítko Nová poznámka je černé s obrysem `accent`;
  téma mapuje `surfaceTint` na `bg` (tónová šeď Material zmizí i z nabídek a dialogů).
- **Téma (GLOB-2)**: `outline` = `muted` (obrys polí 3,6:1), `outlineVariant` = `border`.
- **Editor (ED-1 až ED-6, GLOB-4)**: ikony Material místo emoji a znaků na liště formátování
  (`ui/editor/EditorIcons.kt`), přechod na okraji přetékající lišty, Osnova v horní liště
  a Informace v ⋮, skupiny v nabídce ⋮, stav uložení barvou `fg`, bezpečnější hlavní volba
  v dialogu konfliktu, „Vrátit úpravu“ místo dvojznačného „Zpět“.
- **Nastavení (NAS-1 až NAS-4, NAS-6, MOD-1 až MOD-4, SYN-1, SYN-2)**: rozcestník oddílů
  a podstránky (`Route.SettingsPage`), rozsah volby jednou v záhlaví oddílu, předvolby pro
  automatické uložení a odsazení, náhled názvu u formátů data, „Vrátit výchozí“ jen u změněné
  hodnoty, popisy modulů pro Android (`ModuleTexts`), počet zapnutých jen z modulů Androidu.
- **Ostatní (UKL-1, UKL-2, KAL-1, KAL-2, HLE-1, UDR-1, UDR-2, SAB-1, CT-1, GLOB-5 až
  GLOB-7, VLT-1, VLT-2)**: tah dolů místo tlačítka Obnovit, sloupec týdnů 48 dp, „Vrátit“ po
  vymazání historie, barevná legenda rozdílu, cesty v aplikaci místo klíčů konfigurace,
  kontrast citací a tabulek ve čtení, jednotné pojmy (glosář) a neosobní načítací texty.

`./gradlew assembleDebug testDebugUnitTest lintDebug` projde (481 testů bez selhání, lint bez
chyb, 45 varování). Na telefonu zatím neověřeno.

### Kontrola dávky 1 bez telefonu (2026-12-20)

Revize kódu celé dávky (bez zařízení). Opraveno:

- **Ztráta stavu obrazovek při otočení**: `MainActivity` skládal `NavHost` jednou v `Row`
  (šířka ≥ 600 dp, tedy i telefon na šířku) a jednou v `Column`. Po otočení byl na jiném místě
  stromu složení a `rememberSaveable` všech obrazovek (posun, rozepsané texty, otevřené dialogy)
  se neobnovil. `NavHost` je teď vždy na stejném místě; šířka se bere z `LocalWindowInfo`.
- **Lišta záložek nad klávesnicí**: na záložkách s polem (Hledat, vlastní dotaz Úkolů, dialogy
  stromu) vyjela spodní lišta nad klávesnici a brala 80 dp obsahu. S otevřenou klávesnicí se
  schová (boční lišta na šířku zůstává).
- **Odrolování stromu na poslední poznámku** se spouštělo před prvním rozvržením seznamu
  (prázdný seznam viditelných řádků), takže strom poskočil i tehdy, když poznámka byla vidět.
  Teď počká na rozvržení a roluje, jen když řádek není celý vidět.
- **„Vrátit“ po smazání složky**: jádro po obnově zapíše do indexu jen cestu složky, poznámky
  uvnitř by hledání, tagy a úkoly neviděly. Po obnově se index srovná (chyba srovnání obnovu
  nezruší).
- **Moduly**: dvě stejná varování jádra by měla v seznamu stejný klíč a seznam by spadl.
- Nepoužité texty `settings_sync_open`, `settings_modules_open`.

Plná kontrola `assembleDebug testDebugUnitTest lintDebug` projde (495 testů bez selhání, lint bez
chyb, 43 varování).

Zbytek nálezů bez telefonu (2026-12-20):

- **STR-4**: strom má spodní odsazení 88 dp, tlačítko Nová poznámka nezakryje poslední řádky;
  odrolování na poslední poznámku bere odsazení v úvahu.
- **VLT-1**: vysvětlení, co je vault, je jedna věta pod záložkami (na šířku nad oběma panely);
  v prohlížeči úložiště je vedle „Otevřít … jako vault“ tlačítko s textem „Nová složka“
  (místo ikony v řádku cesty).
- **NAS-5**: cesta vaultu v Nastavení a v Naposledy otevřených se ukazuje bez předpony
  sdíleného úložiště („Documents/SamarTest“, `VaultPaths.storageDisplayPath`, jen zobrazení).
  Malá písmena pocházela z uložené cesty naposledy otevřeného vaultu: výběr vaultu ji už
  srovnával se skutečnou (`realPath`), ale znovuotevření při startu ze stromu ne. Teď ji srovná
  i strom a převezme pod ní historii (nedávné, rozbalené složky).
- **GLOB-8**: světlé téma má barvy předvolby `light` z `docs/DESIGN.md` (i diagramy).
- **ED-3**: přechod na okraji lišty formátování (do `bg`, jen když je co posouvat) už v kódu je.
- Beze změny: **GLOB-1** (barva `muted` čeká na návrh uživatele), **GLOB-9** a **HLE-2** jsou
  jen poznámky auditu (systémový prvek HyperOS, rozdíl proti Obsidianu), ne chyby.

Nové testy bez zařízení: každý `R.string`/`R.plurals` v kódu existuje a volání předává tolik
argumentů, kolik má text zástupných znaků; žádný text nemíchá `%1$s` a `%s`; `values-cs/` jen
opravuje texty knihoven; každá volba schématu je na některé podstránce Nastavení (každý oddíl
právě jedna podstránka); výchozí hodnoty předvoleb jsou mezi předvolbami a hodnota mimo
předvolby se čte beze změny; id modulů Androidu existují v jádře (`samar-core/src/module.rs`)
a každý modul Androidu má popis; všechny vlastní ikony (cesty SVG) se sestaví; „Vrátit“
smazání srovná index i při chybě indexu. Robolectric ani testy UI Compose na JVM projekt nemá
(žádná závislost), kouřový test složení obrazovek tedy chybí.

Záměrně beze změny: záložky si stav nepamatují (přepnutí vrátí zásobník ke stromu a záložka
začne znovu; dotaz hledání se tím ztratí). Uložení stavu záložek (`saveState`/`restoreState`)
by po přepnutí vaultu obnovilo obrazovky starého vaultu, chtělo by mazat uložené zásobníky.
Hledání v Nastavení neexistovalo ani předtím.

#### Ráno zkontrolovat na telefonu

1. **Záložky**: Soubory → Hledat → Úkoly → Kalendář a zpět; aktivní záložka zvýrazněná, žádná
   obrazovka dvakrát (Zpět ze záložky vede na strom, Zpět ze stromu ukončí aplikaci). Z Úkolů
   tlačítkem Kalendář: lišta ukazuje Kalendář, Zpět vede na Úkoly (ne na strom).
2. **Klávesnice na záložce Hledat**: lišta záložek zmizí, pole a výsledky nad klávesnicí, po
   zavření klávesnice se lišta vrátí bez skoku obsahu pod ni. Totéž dialog Nová poznámka ve stromu.
3. **Otočení** (na tabletu nebo telefonu na šířku): lišta vlevo, editor bez lišty; po otočení
   zůstane posun stromu, rozepsaný dotaz a otevřený dialog. Pozor: telefon na šířku má už lištu
   vlevo (šířka ≥ 600 dp).
4. **Spodní okraj**: lišta záložek nad systémovou navigační lištou bez dvojí mezery (gesta
   i tři tlačítka), tlačítko Nová poznámka a hláška nad lištou záložek.
5. **Vrátit po smazání**: poznámky i složky s obsahem; po „Vrátit“ je složka v hledání. Hláška
   s „Vrátit“ se po odchodu ze stromu (otevření poznámky) a návratu ukáže znovu: ověřit, že to
   nepůsobí zmateně.
6. **Vrátit po přesunu** do jiné složky (s přepisem odkazů): odkazy se vrátí; když se mezitím na
   původní místo vytvoří soubor stejného jména, hláška chyby, nic se nepřepíše.
7. **Strom po návratu z editoru**: naposledy otevřená poznámka zvýrazněná a strom na ni odroluje
   jen tehdy, když není vidět.
8. **Nastavení**: rozcestník → každá podstránka → Zpět vede na rozcestník; „Zapnuto N z M“
   u Modulů; z Vložení šablony „Otevřít Nastavení“ → podstránka Šablony → Zpět do Vložení.
   Automatické uložení a odsazení jako výběr; ruční hodnota v `config.toml` (např. 1500) se
   ukáže jako „Vlastní: 1500“ a výběr jiné hodnoty ji změní, zavření dialogu ne.
9. **Editor**: ikony lišty formátování, přechod na okraji při posunu lišty, Osnova v horní
   liště, nabídka ⋮ se skupinami, „Vrátit úpravu“ po „Načíst z disku“ v dialogu konfliktu.
10. **Světlé téma**: lišta záložek, aktivní řádek stromu, obrysy polí a tlačítko Nová poznámka
    čitelné; tah dolů pro obnovení v Úkolech, Kalendáři a Hledání.
11. **Světlé téma podle DESIGN.md**: aplikace má nově barvy předvolby `light` z `docs/DESIGN.md`;
    zkontrolovat čitelnost v Nastavení, editoru (zvýraznění, callouty), čtení a diagramech.
12. **Výběr vaultu**: titulek „Vyberte vault“, věta o vaultu pod záložkami na jednom řádku;
    v Procházet úložiště tlačítka „Nová složka“ a „Otevřít … jako vault“ vedle sebe, dlouhý název
    složky se zkrátí jen u hlavního tlačítka. Na šířku věta nad oběma panely.
13. **Cesta vaultu**: Nastavení → Vault a Naposledy otevřené ukazují „Documents/…“ se skutečnou
    velikostí písmen (i po restartu aplikace, kdy se vault otevře rovnou ze stromu).
14. **Konec stromu**: poslední řádek dlouhého stromu jde odrolovat nad tlačítko Nová poznámka.

#### Opravy po testu na tabletu (2026-12-20)

Ověřeno na tabletu (Lenovo TB-Q706F, AMOLED; logcat procesu bez chyb):

1. **„Vrátit“ po smazání složky**: hláška psala „… v koši není“, protože výpis `.samar/trash`
   zná jen soubory. Jádro (`deleted::find`) teď najde i smazanou složku (při více smazáních tu
   poslední) a obnoví ji celou. Když na jejím místě mezitím něco vzniklo, nic se nepřepíše:
   složka se obnoví pod volným názvem („Složka 1“) a hláška to řekne. **Ověřeno**: složka
   s podsložkou a dvěma soubory v `Hloubka/` je po „Vrátit“ celá zpět; v koši byla starší
   smazaná složka téhož jména a vrátila se ta novější. Obnova pod volným názvem jen v testech.
2. **Tabulka za položkou seznamu**: na prázdném řádku hned pod textem se teď před tabulku vloží
   prázdný řádek (za ní už byl). Desktop neodděloval ani text pod tabulkou, opraveno taky.
   **Ověřeno**: úkol, Enter dvakrát, Tabulka; ve čtení je tabulka samostatně.
3. **„Nová složka“ ve výběru vaultu**: obrys v barvě akcentu jako text (obrys `muted` vypadal
   neaktivně). Na tabletu neověřeno (výběr vaultu = opustit vault).
4. **Hláška „Vrátit“ po přesunu**: skutečná příčina zpoždění byla fronta oznámení: hláška
   „Odkazy přepsány…“ (krátká, asi 4 s) šla před hláškou s „Vrátit“. U přesunu se teď ukáže
   jen hláška s „Vrátit“ (dotčené poznámky ukázal dialog). Navíc přesun neprovádí druhé čtení
   celého vaultu (provede plán z náhledu, jako desktop). **Ověřeno**: hláška do 1,3–1,5 s po
   potvrzení (předtím 5–7,5 s).
5. Navíc ověřeno: Vložit šablonu → Otevřít Nastavení → Šablony → Zpět vede do Vložit šablonu.
   „Vlastní: 1500“ u automatického uložení neověřeno (chtělo by ruční zápis do nastavení
   mimo testovací složky).

## Nový vzhled, etapa 1 (2026-12-21, #300)

Android část issue #300 (desktop řeší samostatná větev; ADR píše ona).

- **Témata**: Default (výchozí), Dark, Ocean, X, UFO, AMOLED (dosavadní tmavé barvy beze změny)
  a Systém (světlý Default, tmavý Dark). Barvy podle tabulky v issue (`ui/theme/Color.kt`),
  varování a chyba dopočtené na kontrast aspoň 4,5 : 1. Volba se ukládá na zařízení
  (`ThemeStore`, SharedPreferences `ui`, klíč `theme.preset` s hodnotami `default`, `dark`,
  `ocean`, `x`, `ufo`, `amoled`, `system`); stará hodnota klíče `theme` se převede (`dark` →
  `amoled`, `light` → `default`). Dynamické barvy tapety jsou vypnuté, Material 3 je jen
  stavebnice. Stejné barvy má režim čtení (CSS proměnné včetně `--heading`) a diagramy Mermaid
  (`renderMermaid`/`readingHtml` berou `DiagramTheme`, kontrakt FFI 2).
- **Písmo a ikony**: Figtree (OFL 1.1) místo Liberation Sans v UI, editoru i čtení; ikony Lucide
  (ISC) jako `ImageVector` (`ui/theme/Lucide.kt`, generuje `android/tools/lucide_icons.py`
  z balíku `lucide-static`), knihovna ikon Material je pryč. Licence jsou v Nastavení → O aplikaci.
- **Jeden panel**: spodní lišta a boční lišta záložek zmizely. Vlevo je výsuvný panel
  (`ui/shell/SidePanel.kt`): řada ikon (skrýt panel, Domů, Hledat, Úkoly, Kalendář, Moduly),
  hlavička vaultu (název s nabídkou, nová poznámka, nová složka), pole „Filtrovat soubory…“,
  strom s počty poznámek ve složkách, Koš, „Otevřít složku vaultu“ a Nastavení úplně dole.
  Od 600 dp je panel vedle obsahu, na telefonu se vysune přes obsah se scrimem (klepnutí nebo
  Zpět ho zavře). Ikona panelu je vždy vlevo nahoře (Ctrl+B z klávesnice). Strom, dialogy
  a příchozí intenty obsluhuje jeden `FilesViewModel` vázaný na cíl Domů (`VaultHost`).
  Domů je zatím jednoduchá obrazovka (plocha s dlaždicemi je etapa 3).
- **Animace**: 120–220 ms (`ui/theme/Motion.kt`), přechod tématu, vysunutí panelu, rozbalení
  stromu, přechody obrazovek. Volba „Omezit animace“ (`appearance.reduce-motion`) i systémové
  „Odstranit animace“ je vypnou.
- **UFO**: záře zvýraznění (dýchá), tažný paprsek pod ikonou panelu a hvězdy na prázdné ploše
  Domů; s omezenými animacemi zůstane jen statická záře.
- **Bubliny s popisem** (ADR 0056): ikonová tlačítka mají `Hint` (dlouhý stisk) a stejný text
  jako `contentDescription`.
- Chybí: Připnuté poznámky (Android ani jádro je nemají) a Graf (na Androidu není).

## Kreslený skin UFO (2026-12-21, #303)

Android část issue #303 (desktop a doplněk ADR 0057 řeší samostatná větev).

- **Skin jako data**: `SamarPalette.skin` (`ui/theme/Skin.kt`) = sada ikon (`SkinIcon`) a ilustrací
  (`SkinSpot`); má ho jen UFO (`UfoSkin`). Obrazovky se ptají na místo (`skinIcon`, `skinArt`),
  ne na téma; bez skinu se kreslí jako dřív.
- **Ikony sekcí** v UFO ze sady Phosphor 2.1.1 (MIT, váha regular): Domů `planet`, Hledat
  `binoculars`, Úkoly `rocket-launch`, Kalendář `moon-stars`, Moduly `flying-saucer`, Nastavení
  `gear-six`. Vector drawables `res/drawable/ic_phosphor_*.xml` vyrábí `android/tools/phosphor_icons.py`
  ze souborů `assets/regular` repozitáře `phosphor-icons/core`. Graf a připnuté poznámky na Androidu
  nejsou, proto `atom` a `sparkle` chybí.
- **Ilustrace** (WebP v `res/drawable-nodpi`, celkem asi 150 kB): panel dole pod stromem
  (`ufo_krajina_panel`), Domů talíř nad textem (`ufo_talir`, vznáší se) a krajina dole
  (`ufo_krajina_pas` od šířky 600 dp, jinak `ufo_krajina_panel`), hledání bez výsledků
  (`ufo_lupa`) a prázdný koš (`ufo_kos`), u obou prázdných stavů i hvězdy.
- **Pravidlo místa** (`ui/theme/SkinViews.kt`): obsah se změří první, ilustrace dostane jen zbytek
  (`planArt`, obrázek 96–220 dp, má přednost před pásem dole); v panelu je krajina jen tehdy,
  když je pod poslední položkou stromu volné místo (`ListFootArt`). Co se nevejde, se ani nesloží.
- „Omezit animace“ zastaví vznášení talíře, obrázky zůstanou.
- Malý talíř u data v hlavičce Domů (`talir-maly`) a mimozemšťan v pravém panelu editoru nejsou:
  Domů na Androidu zatím hlavičku s datem nemá (plocha je etapa 3) a editor pravý panel nemá.

## Funkce desktopu × Android

Stav kódu na větvi k 2026-12-18. **Hotovo** = funkce je v aplikaci pro Android; položky
označené * přibyly v dávce 2026-12-18 a jsou ověřené na telefonu (viz „Druhý test na telefonu“
výše; vložení vybrané přílohy a odeslání exportu jen po otevření systémového okna). **Částečně** = jen část funkce desktopu. **Chybí** = na Androidu není, s důvodem.
Vypnutý modul (Nastavení → Moduly*) se na Androidu nevykresluje ani nenabízí.

| Funkce desktopu (modul) | Android | Poznámka |
|---|---|---|
| Strom souborů, nová poznámka/složka, přejmenování s odkazy, přesun, koš | hotovo | |
| Koš: seznam, obnova, smazání natrvalo | hotovo* | jen `.samar/trash`, koš systému Android nemá |
| Historie verzí (`history`): seznam, náhled, rozdíl, obnova, historie smazaných | hotovo* | verze se zapisuje po uložení z aplikace |
| Editor Live Preview: zvýraznění, nadpisy (i Setext*), seznamy, úkoly, odkazy, obrázky | hotovo | Setext doplněn* |
| Callouty v editoru | částečně* | pruh, podklad a barevný titulek podle typu; bez sbalování a ikon |
| Režim čtení (přepínač zdroj/čtení) | hotovo* | WebView s HTML z jádra; klikací úkoly, odkazy, wikilinky, tagy |
| Osnova (`outline`) se skokem na nadpis | hotovo* | v editoru i ve čtení |
| Obsah (`toc`) | částečně | blok se vykreslí ve čtení*, v editoru zůstává zdroj |
| Vzorce (`math`), diagramy (`mermaid`) | hotovo | dva řádkové vzorce na řádku vedle sebe* |
| Tabulky (`tables`) | částečně | zvýraznění a vložení tabulky; bez editoru buněk a vzorců TBLFM |
| Vlastnosti (`properties`) | hotovo | |
| Tagy (`tags`): přehled a poznámky s tagem | hotovo | |
| Zpětné odkazy, odchozí odkazy, nepropojené zmínky | hotovo | zmínky* |
| Rychlé přepínání, fulltext | hotovo | |
| Paleta příkazů | hotovo* | jen příkazy, které Android má |
| Úkoly (`tasks`, `task-views`): přepnutí, dotazy, pohledy | hotovo | opakování česky* |
| Denní a periodické poznámky (`daily-notes`), kalendář (`calendar`) | hotovo | |
| Šablony (`templates`) včetně otázek a `{{js:}}` | hotovo | |
| Vložení obrázku nebo přílohy | hotovo* | ze systémového výběru souborů; vložení ze schránky chybí |
| Export a sdílení (`export`): text, HTML, PDF | hotovo* | sdílení přes systém; tisk chybí |
| Synchronizace (`sync`) | hotovo | proti skutečnému serveru na telefonu neověřené |
| Nastavení podle schématu, moduly | hotovo | moduly* |
| Domovská poznámka, poslední poznámka po spuštění | hotovo | poslední poznámka a pozice* |
| Lišta úprav (`edit-toolbar`) | hotovo | |
| Počet slov (`word-count`) | hotovo | v informacích o poznámce |
| Zvýrazňovač (`highlightr`) | částečně | zvýraznění `==…==` a barvy; bez palety barev |
| Náhled odkazu (`link-preview`) | chybí | na dotykovém displeji není najetí myší; nahrazuje ho otevření odkazu |
| Plátno (`canvas`), Excalidraw, draw.io | chybí | vlastní kreslicí plochy, velký samostatný úkol |
| Mapa (`map`), časová osa, sloupce, statblock, Kanban | chybí | bloky vyžadují vlastní vykreslení nebo skripty; v režimu čtení se ukáže upozornění se zdrojem |
| Graf (`graph`) | chybí | vyžaduje vlastní vykreslení grafu a gesta |
| Skripty, deklarativní bloky, rozšíření, Jira | chybí | běh skriptů s UI na Androidu není navržený |
| Agent (`agent`) | chybí | integrace s nástroji desktopu |
| Import médií, importer | chybí | importy z jiných aplikací jsou navázané na desktop |
| Čtečka (`reader`) | chybí | samostatný prohlížeč dokumentů |
| Linter, úpravy metadat, skladatel poznámek, poznámky složek | chybí | nízká priorita, každá je samostatná obrazovka |
| Lupa, sbalování, kontrola pravopisu, výběrová a poznámková lišta, emoji | chybí | na Androidu je řeší systém (gesta, klávesnice) nebo nejsou potřeba |

## Pravidla pro všechny balíky

### Vlastnictví souborů

- Každý balík mění jen soubory, které vlastní (tabulky níže). Nové soubory zakládá jen ve
  svých adresářích.
- **Sdílené soubory** mění jen koordinátor. Potřebuje-li balík změnu sdíleného souboru
  (nový cíl navigace, nová služba v `SamarApplication`, nové pole kontraktu), napíše ji do
  svého výstupu jako požadavek a nemění ji sám.

| Sdílený soubor | Obsah |
|---|---|
| `android/FFI.md`, `core/*` | kontrakt a obálky jádra |
| `MainActivity.kt`, `SamarApplication.kt`, `IncomingIntent.kt` | aktivita, služby, příchozí intenty |
| `ui/navigation/Routes.kt` | všechny cíle navigace |
| `ui/theme/*` | barvy, téma, písmo, ikony Lucide, animace, `ThemeStore` |
| `ui/common/*` | `hintOf` (chybové rady), `openExternally`, `createNoteWithTemplate` |
| `ui/navigation/NavResults.kt` | klíče výsledků mezi obrazovkami |
| `res/values/strings.xml`, `themes.xml`, `colors.xml`, `AndroidManifest.xml` | sdílené zdroje |
| `build.gradle.kts`, `app/build.gradle.kts`, `gradle/libs.versions.toml` | sestavení a závislosti |

### Navigace

- Každý balík má svou funkci `NavGraphBuilder.<x>Graph(navController)` v souboru
  `ui/<x>/<X>Navigation.kt`. Funkce jsou už zaregistrované v `MainActivity`.
- Balík mění jen tělo své funkce.
- Na cizí obrazovku se jde přes `navController.navigate(Route.X(...))`. Parametry se čtou
  přes `entry.toRoute<Route.X>()`.

### Texty

- Každý balík má vlastní `res/values/strings_<balík>.xml` a jména s předponou balíku
  (`vault_`, `editor_`, `search_`, `tasks_`, `settings_`).
- Společné texty (`action_*`, `error_*`) jsou v `strings.xml`.
- Vše česky. Žádné texty natvrdo v kódu.

### Jádro

- Volá se jen přes `VaultRepository` (z `samarApp().vaultManager.current`) a `CoreTools`.
  `SamarCore` se přímo nevolá.
- Chyby jsou vždy `SamarException`. Ukazuje se `message`, k ní případně rada `hintOf(e)`.
  Funkce, které vracejí `not_implemented`, se v UI zobrazí, ale ohlásí „zatím není hotové“.

### Stav, téma, kvalita

- Stav obrazovky drží `ViewModel` (`lifecycle-viewmodel-compose`) se `StateFlow`. Služby se
  berou z `SamarApplication` (bez knihovny DI).
- Téma: barvy přes `MaterialTheme.colorScheme` a `LocalSamarPalette` (syntaxe, čáry). Žádné
  šedé plochy: panely se oddělují čarou `palette.border` (`docs/DESIGN.md`).
- Dotykové cíle nejméně 48 dp (ADR 0039).
- Žádné nové závislosti bez koordinátora. Jen licence Apache-2.0.
- Testy: čistá logika (převody, stav ViewModelu s falešným repozitářem) v `src/test/`,
  v adresáři balíku (`src/test/java/io/github/luquas95/samar/ui/<x>/`).
- Na slabém stroji se nesestavuje paralelně. Sestavení a ruční test na zařízení dělá
  koordinátor, ne balíky.

## Balík R: jádro v Rustu (`crates/samar-ffi` a přesuny v jádru)

Vlastní: `crates/samar-ffi/**`. V dohodnutém rozsahu (R1–R3) také přesuny ze `samar-app` do
`samar-core`, `samar-template` a `samar-sync`, a to tak, aby desktop jen volal přesunutou
funkci a choval se stejně.

| Úkol | Obsah |
|---|---|
| **R0** | První sestavení a oprava překladu: `cargo build -p samar-ffi`, `cargo clippy -p samar-ffi --all-targets -- -D warnings`, `cargo test -p samar-ffi`, `cargo fmt --all`. Rizika jsou v oddílu „Rizika překladu“ níže. |
| **R1** | Periodické poznámky. Přesunout `period_start` a `periodic_path` ze `crates/samar-app/src/app/daily.rs` do jádra (`samar_core::Period::start`, `samar_core::periodic_path`, případně do `samar-template`, pokud cesta používá `format_date`). Doplnit těla `periodicNote` a `periodicMonth` (`api/templates.rs`). Kalendář = existující soubory dnů, týdnů a měsíce. |
| **R2** | Šablony. Přesunout `template_names` a `read_template` z `crates/samar-app/src/workspace.rs` do `samar-core` (složka šablon z `VaultConfig`). Doplnit těla `listTemplates`, `templateQuestions` (`samar_template::questions`, `Question::key`) a `renderTemplate` (`samar_template::render`, `Context { path, now }`, kurzor z bajtů na UTF-16 přes `text::utf16_at`). |
| **R3** | Synchronizace. Přesunout `remote_id` (prvních 8 bajtů SHA-256 oříznuté URL, hex) z `crates/samar-app/src/app/sync.rs` do `samar-sync`. Doplnit `syncRun` (`api/sync.rs`) postupem jako `app/sync.rs::run`: `WebDav::new(url, user, password, allow_http)`, `Cipher::new` při `passphrase`, `engine::is_first_run`. Při prvním běhu bez `firstApproved` vynutit `dry_run`. `engine::sync(...)` → `SyncReportDto`. Chyba `String` → `ErrorCode::Sync`. |
| **R4** | Zvážit feature `js` v `samar-template`, aby šlo QuickJS (`samar-script`) vynechat, pokud zvětší `.so` nebo komplikuje cargo-ndk. Výchozí stav je QuickJS zapnutý: šablony s JS mají fungovat i na Androidu. |
| **R5** | `highlight`: bloky `$$…$$` přes víc řádků do `blocks` (`kind: "math"`). Teď se hlásí jen ohrazené bloky ```` ```math ````. |
| **R6** | Sjednotit `api/tasks.rs::statuses_of` s desktopem (`samar-app/src/app/tasks.rs::settings_of`). Teď je to kopie: přesunout do `samar-core` a volat z obou. |
| **R7** | Dodatek k ADR 0051 o `unsafe` na hranici JNI (text v `FFI.md`, oddíl „Výjimka z pravidla `unsafe_code`“) a záznam crate `samar-ffi` do `docs/ARCHITECTURE.md`. Dokumentace je mimo `android/`, takže je potřeba souhlas koordinátora. |
| **R8** | Sestavení pro Android: `cargo install cargo-ndk` a `rustup target add aarch64-linux-android` (na stroji zatím chybí), `./gradlew :app:cargoNdk` → `app/src/main/jniLibs/arm64-v8a/libsamar_ffi.so`. Ověřit, že `rusqlite` (bundled), `syntect` a `rquickjs` se přeloží s NDK 28. |

Hotovo, když:

- projde fmt, clippy (`-D warnings`) a testy celého workspace;
- desktop se chová stejně;
- žádné tělo nevrací `not_implemented`;
- tvary JSON odpovídají `FFI.md` (změnu tvaru hlásit koordinátorovi, ne měnit potichu).

Dotčené funkce kontraktu: všechny. Hlavně 18 (R5), 32–36 (R1, R2) a 39 (R3).

## Balík A: vault, oprávnění, strom souborů (`ui/vault`)

Vlastní:

- `ui/vault/**` (včetně `VaultNavigation.kt`);
- `res/values/strings_vault.xml`;
- `src/test/java/io/github/luquas95/samar/ui/vault/**`.

Cíle: `Route.VaultPicker`, `Route.Files`.

Funkce: `VaultManager.open/close`, `vaultInfo`, `syncIndex`, `tree`, `listFolders`,
`createNote`, `createFolder`, `planRename`, `renameEntry`, `trashEntry`, `checkExternal`.

Obsah:

- **Oprávnění**: na API 30+ `Environment.isExternalStorageManager()`, jinak výzva přes
  `Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION`. Na API 26–29 runtime oprávnění
  `READ/WRITE_EXTERNAL_STORAGE`. Bez oprávnění je vysvětlující obrazovka.
- **Výběr vaultu**: naposledy otevřené vaulty (SharedPreferences `vaults`), výběr složky
  (procházení `Environment.getExternalStorageDirectory()` přímými cestami), založení nové
  složky. Po otevření `navigate(Route.Files) { popUpTo(Route.VaultPicker) { inclusive = true } }`.
  Při startu se otevře naposledy použitý vault.
- **Strom**: rozbalování (`expanded` drží ViewModel a ukládá ho), řazení, ikony podle `kind`.
  Klepnutí na poznámku → `Route.Editor(path)`. Dlouhé podržení → menu (nová poznámka nebo
  složka, přejmenovat nebo přesunout s dialogem z `planRename`, smazat do koše). Panel s cestou
  ke Hledání, Úkolům, Kalendáři a Nastavení (navigace na cíle balíků C, D, E).
- **Návrat do aplikace** (`ON_RESUME`): `syncIndex()` a obnovení stromu.
- **Příchozí intenty** (`IncomingIntents.pending`):
  - `OpenFile` s `file://` nebo cestou uvnitř vaultu → `Route.Editor`;
  - `content://` → zkopírovat do vaultu (dialog cíle) a otevřít;
  - `SharedText` → nová poznámka s textem (dialog: nová poznámka, nebo připojit k denní poznámce
    přes `periodicNote`).
  - Po zpracování `IncomingIntents.consume()`.

Hotovo, když:

- vault jde vybrat, otevřít a po restartu se znovu otevře;
- strom odpovídá disku, operace se soubory fungují včetně přepisu odkazů;
- bez oprávnění aplikace nespadne;
- sdílený text a soubor `.md` z jiné aplikace se otevřou.

## Balík B: editor (`ui/editor`)

Vlastní:

- `ui/editor/**` (včetně `EditorNavigation.kt`);
- `res/values/strings_editor.xml`;
- testy `…/ui/editor/**`.

Cíl: `Route.Editor(path, line)`.

Funkce:

- `readNote`, `saveNote`, `checkExternal`;
- `CoreTools.highlight`, `completionAt`, `properties`, `setProperty`;
- `suggestLinks`, `suggestTags`, `linkAt`, `toggleTask`;
- z balíku E komponenty `MermaidImage` a `MathImage` (`ui/render/DiagramImage.kt`, signatury
  jsou pevné).

Obsah:

- **Editor textu**: platformní `EditText` (ADR 0055, dříve `BasicTextField`), rozpětí ze
  `spans`, `fills`, `tints`, `tags` a `lines` (velikost nadpisů, tlumené značky, barvy tagů)
  jen pro viditelnou část. Zvýraznění na `Dispatchers.Default` s debounce (~150 ms). Pozice
  jsou UTF-16, takže se na `AnnotatedString` mapují přímo.
- **Ukládání**: automaticky po pauze v psaní a při `ON_PAUSE`. Konflikt (`saved = false`) →
  dialog „Přepsat / Načíst znovu“. `checkExternal` při `ON_RESUME`.
- **Panel nástrojů nad klávesnicí**: tučné, kurzíva, odkaz `[[`, tag, úkol, nadpis, odsazení.
  Úpravy jsou čistě v Kotlinu, nebo přes `TextEdit`.
- **Doplňování**: `completionAt` po každé změně kurzoru, seznam návrhů nad klávesnicí, vložení
  přes `replaceStart..replaceEnd`.
- **Zaškrtávání úkolů**: klepnutí na `lines[].task` (rozsah) → `toggleTask` → použít `TextEdit`.
- **Odkazy**: klepnutí na odkaz (`linkAt`):
  - `resolved` → `Route.Editor(resolved)`;
  - `external` → prohlížeč;
  - neexistující cíl → nabídnout založení (`createNote`).
- **Vlastnosti**: panel nad textem z `properties` (editace podle `kind`, `setProperty`). Při
  `valid = false` ukázat frontmatter jako text.
- **Obrázky**: `blocks` (mermaid, math) a `math` (řádkové) přes `MermaidImage`/`MathImage`
  pod blokem nebo místo něj, mimo řádek s kurzorem. Embed obrázku `![[obr.png]]` jako náhled
  (`BitmapFactory` z cesty ve vaultu).
- Menu poznámky: Odkazy (`Route.Links(path)`), Vložit šablonu (`Route.InsertTemplate(path)`).
  Po návratu z `InsertTemplate` se text načte znovu (výsledek přes `savedStateHandle`, klíč
  `template_text`; dohoda s balíkem D).
- `Route.Editor.line` → posun na řádek.

Hotovo, když:

- poznámka se otevře, zvýrazní, upraví a uloží bez ztráty dat;
- konflikt se ohlásí;
- doplňování, zaškrtávání, odkazy a vlastnosti fungují;
- diagramy se ukážou (s balíkem E);
- psaní je plynulé u poznámky s 2000 řádky.

## Balík C: hledání, odkazy, tagy (`ui/search`)

Vlastní:

- `ui/search/**` (včetně `SearchNavigation.kt`);
- `res/values/strings_search.xml`;
- testy `…/ui/search/**`.

Cíle: `Route.QuickSwitch`, `Route.Search`, `Route.Links(path)`, `Route.Tags(tag)`.

Funkce: `quickSwitch`, `search`, `backlinks`, `outgoingLinks`, `tags`, `notesWithTag`.

Obsah:

- **Rychlé přepínání**: pole s okamžitými výsledky (debounce ~80 ms). Zvýraznění znaků podle
  `positions`. Enter nebo klepnutí → `Route.Editor`. Prázdný dotaz → naposledy otevřené
  poznámky (vlastní seznam v SharedPreferences `recent`; zapisuje ho balík C, když se z něj
  otevírá).
- **Hledání**: fulltext, úryvek se zvýrazněním `[…]` (převést na `AnnotatedString`). Klepnutí
  → `Route.Editor(path)`.
- **Odkazy**: dvě karty (zpětné, odchozí). Zpětné s úryvkem → `Route.Editor(path, line)`.
  Neexistující cíle odchozích odkazů jsou označené. Přílohy jsou odlišené.
- **Tagy**: strom tagů (`a/b` vnořeně) s počty. Klepnutí → seznam poznámek (`notesWithTag`).
  `Route.Tags(tag)` otevře rovnou seznam.

Hotovo, když:

- všechna čtyři zobrazení fungují nad skutečným vaultem;
- hledání nezasekne UI;
- prázdné stavy mají text.

## Balík D: úkoly, kalendář, šablony (`ui/tasks`)

Vlastní:

- `ui/tasks/**` (včetně `TasksNavigation.kt`);
- `res/values/strings_tasks.xml`;
- testy `…/ui/tasks/**`.

Cíle: `Route.Tasks`, `Route.Calendar`, `Route.InsertTemplate(path)`.

Funkce:

- `runTaskQuery`, `toggleTaskInFile`, `vaultInfo` (`taskStatuses`);
- `periodicNote`, `periodicMonth`;
- `listTemplates`, `templateQuestions`, `renderTemplate`;
- `createNote`, `readNote`, `saveNote`.

Obsah:

- **Úkoly**: přednastavené pohledy jako dotazy (Dnes, Nadcházející, Bez data, Vše nehotové)
  plus vlastní dotaz. Skupiny (`groups[].names`), úkol s termíny a prioritou. Zaškrtnutí →
  `toggleTaskInFile(path, line, task.text)`. Při `changed` dotaz obnovit. Klepnutí na úkol →
  `Route.Editor(path, line)`. Chyby dotazu (`errors`) ukázat.
- **Kalendář**: měsíc s tečkami dnů (`periodicMonth`), týdny a měsíc. Klepnutí na den →
  `periodicNote(DAY, date)`:
  - existuje → `Route.Editor(path)`;
  - neexistuje → `createNote` + šablona (`renderTemplate`, otázky přes dialog) + `saveNote`
    → editor.
  - Tlačítka „Dnešní / tento týden / tento měsíc“.
- **Vložit šablonu**: seznam šablon → otázky (`templateQuestions`: prompt = textové pole,
  select = výběr) → `renderTemplate` → výsledek zpět editoru přes
  `navController.previousBackStackEntry?.savedStateHandle["template_text"] = text` (a
  `template_cursor`), pak `popBackStack()`.
- `not_implemented` (do R1/R2) → obrazovka ukáže hlášku, nepadá.

Hotovo, když:

- úkoly z celého vaultu jdou filtrovat a zaškrtávat;
- kalendář otevírá a zakládá denní poznámky se šablonou;
- šablona s otázkami se vloží do editoru.

## Balík E: nastavení, synchronizace, vykreslení (`ui/settings`, `ui/render`, `sync`)

Vlastní:

- `ui/settings/**` (včetně `SettingsNavigation.kt`);
- `ui/render/**` (včetně `DiagramImage.kt`, signatury `MermaidImage`/`MathImage` se nemění);
- `sync/**` (balík `io.github.luquas95.samar.sync`);
- `res/values/strings_settings.xml`;
- testy `…/ui/settings/**`, `…/sync/**`.

Cíle: `Route.Settings`, `Route.Sync`.

Funkce:

- `readConfig`, `writeSetting`, `vaultInfo` (`warnings`);
- `CoreTools.syncRun`, `renderMermaid`, `renderMath`;
- po synchronizaci `syncIndex` u otevřeného vaultu.

Obsah:

- **Nastavení**: schéma voleb pro mobil v Kotlinu (seznam `SettingSpec(key, scope, typ,
  popisek, výchozí)`; podle ADR 0010 se UI generuje ze schématu).
  - Volby: téma a omezení animací (`ThemeStore`, ne config), úkoly (`tasks.done-date`, `tasks.created-date`,
    …), denní poznámky (`daily.*`), šablony (`templates.folder`), synchronizace.
  - Hodnoty se čtou z `readConfig(MERGED)` a zapisují do `VAULT` nebo `GLOBAL` podle schématu.
  - Varování z `writeSetting` se ukáží.
  - Přesná jména klíčů jsou v `crates/samar-core/src/settings.rs` a
    `crates/samar-app/src/app/modules.rs` (jen čtení).
- **Synchronizace**:
  - Údaje: URL a uživatel v `GLOBAL` (`sync.url`, `sync.user`, `sync.allow-http`,
    `sync.encrypt`, `interval`). Heslo a heslo šifrování v Android Keystore (AES-GCM klíč
    v `AndroidKeyStore`, šifrovaný text v SharedPreferences `sync_secrets`). Nikdy ne
    v config.toml.
  - `SyncWorker` (`CoroutineWorker`, `NetworkType.CONNECTED`), periodicky podle intervalu
    (minimum WorkManageru 15 min) a ručně „Synchronizovat teď“.
  - První běh: `dryRun` → ukázat plán → potvrzení → `firstApproved = true`.
  - `heldDeletes` → dotaz → `confirmedDeletes`.
  - Výsledek a konflikty ukázat (notifikace, bez nového oprávnění jen v aplikaci).
  - Po běhu `vaultManager.current.value?.syncIndex()`.
- **Vykreslení**: `MermaidImage`/`MathImage` v `ui/render/DiagramImage.kt`:
  - `CoreTools.render*` na pozadí, PNG → `ImageBitmap` (`BitmapFactory.decodeByteArray`);
  - LRU cache v paměti podle (zdroj, téma, měřítko, barva);
  - chyba `render` → zdroj se zprávou;
  - barvy podle `LocalSamarPalette` (`isDark`, `fg.toArgb()`).

Hotovo, když:

- nastavení se uloží do správné vrstvy a projeví se (např. datum dokončení úkolu);
- synchronizace proti testovacímu serveru WebDAV proběhne včetně prvního potvrzení;
- heslo není v žádném souboru v čitelné podobě;
- diagram i vzorec se vykreslí v obou tématech.

## Pořadí a závislosti

- A–E mohou začít hned. Obrazovky jdou psát proti kontraktu: dokud chybí `.so`, ohlásí
  `coreCall` chybu `INTERNAL` „Knihovna jádra chybí“, nepadají.
- R0 a R8 jsou první předpoklad pro test na zařízení.
- D potřebuje R1 a R2. E (synchronizace) potřebuje R3.
- B používá komponenty z E. Do jejich dokončení ukazují zdroj jako text.

## Rizika překladu (historické, před prvním sestavením 2026-12-17)

Rust (`crates/samar-ffi`), řeší R0:

- **API `jni` 0.22.4** v `src/bridge.rs` (ověřené čtením zdrojů v registru, ne překladem):
  - `EnvUnowned::with_env(...).resolve::<ThrowRuntimeExAndDefault>()`: meze `T: Default`
    a `E: std::error::Error`, životnosti `'local` v uzávěrech;
  - `throw_new(jni_str!(…), JNIString)`;
  - `JString::from_str`, `byte_array_from_slice`;
  - import traitu `jni::refs::Reference` kvůli `is_null()`.
- Uzávěry v `exports.rs` (`|_env|` / `|env|`) a předávání `&mut Env` do pomocníků, které berou
  `&Env`.
- `let`-chains (edice 2024) v `api/notes.rs`.
- Předpoklady v testech: pozice fuzzy hledání (`[9,10,11,12]`), přesný text z `set_property`,
  skupiny dotazu úkolů, rozsah úpravy v testu `toggle_task`.
- `rustfmt` se ještě nespouštěl.
- Lint `missing_debug_implementations` u veřejných typů a `unused_qualifications`.

Kotlin a Gradle, ověří koordinátor prvním `./gradlew :app:assembleDebug -Psamar.skipCargo=true`:

- **DSL AGP 9.5** (vestavěný Kotlin bez pluginu `kotlin-android`):
  - `compileSdk { version = release(36) }`;
  - `tasks.withType<KotlinCompile>` s `compilerOptions.jvmTarget`;
  - úloha `Exec` `cargoNdk` (konfigurační cache).
- **Zdroje**:
  - `res/font/*.ttf` (jména souborů jen malá písmena a podtržítka);
  - `mipmap-anydpi-v26/ic_launcher.xml` odkazuje na `@mipmap/ic_launcher_popredi` jen
    v `xxxhdpi` (pro minSdk 26 chybí fallback pro hustoty bez adaptivní ikony, je to jen
    varování).
- **Manifest**: `tools:ignore="ScopedStorage"`, `pathPattern` u intent filtrů.
- **Kotlin**:
  - `Models.kt`: `PropertyKind` je výčet s parametrem konstruktoru a `@SerialName`;
  - `Task.display` má výchozí hodnotu `= title`;
  - `SamarException`: sekundární konstruktor deleguje přes soukromý konstruktor.
- Navigation 2.10 type-safe `composable<Route.X>` s `sealed interface` a `data object`.
