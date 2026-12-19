# 0055: Android: editor nad platformním `EditText` se zvýrazněním jen viditelné části

- **Stav:** Navrženo
- **Datum:** 2026-12-19
- **Souvisí:** [0051](0051-android-kotlin-nad-jadrem-v-rustu.md), issue #284, #277

## Kontext

Editor aplikace pro Android (ADR 0051) byl pole Compose (`BasicTextField` s `TextFieldState`),
zvýraznění ze `highlight` jádra se do něj dostávalo výstupní transformací přes celý text
a náhledy obrázků, vzorců a diagramů jako vložená místa ve vykresleném textu. Poznámky nad
25 000 znaků se otevíraly ve zjednodušeném editoru nad platformním `EditText` bez zvýraznění.

Měření na telefonu (Redmi Note 13 5G, HyperOS, 120 Hz; #277, `android/PLAN.md`) ukázalo, že pole
Compose má pevnou cenu úměrnou celému textu:

- Compose při každé změně textu sází **celý** text jedním `StaticLayout` a kreslí **všechny**
  řádky (`TextAndroidCanvas.getClipBounds` vrací neomezenou výšku). Každý úsek textu navíc platí
  háčky písma HyperOS (`checkMiuiFont`, `useMiuiVarFont`), ~42 % času kreslení.
- Psaní na neladicím sestavení (`perf`): p50 38–53 ms na snímek bez ohledu na délku poznámky
  (`Základy.md` 1 400 znaků 53 ms, `Formátování.md` 40 ms, odstavec 20 000 znaků 61 ms po jednom
  znaku). Cíl je pod 12 ms (120 Hz má rozpočet 8,3 ms).
- Kurzor a callouty už jsou ve vlastních vrstvách (bliknutí UI vlákno 2,5 ms místo 24,5 ms),
  zbylá cena psaní je sazba a nahrání celého textu, obojí uvnitř Compose a bez možnosti
  omezit je na změněnou část.
- Zjednodušený editor nad `EditText` (`DynamicLayout` přesazuje jen změněný odstavec, kreslí
  jen viditelné řádky po blocích) má psaní p50 8 ms a otevře 10 000 řádků po částech za 2,7 s.

## Zvažované varianty

1. **Zůstat u pole Compose** a dál ho ladit. Sazba a kreslení celého textu jsou uvnitř
   `foundation` a `ui-text` (`TextFieldLayoutStateCache`, `TextAndroidCanvas`), zvenku je
   omezit nejde. Cíl pod 12 ms nesplní ani krátká poznámka.
2. **Bloky jako Notion**: každý odstavec samostatné pole Compose v `LazyColumn`, sází a kreslí
   se jen změněný a viditelný blok. Výběr textu a kurzor přes hranice bloků, schránka
   s více bloky, IME (skládání slova přes konec odstavce, Backspace na začátku bloku) a hledání
   by se musely psát ručně; přesně to, co ADR 0051 chtěl od systému dostat zadarmo.
3. **WebView s CodeMirror** (jako Obsidian). Zvýraznění jen viditelné části a úprava jen
   změněného řádku jsou hotové, ale je to v rozporu se zásadou „žádný Electron ani WebView“
   pro editor (README, ADR 0002, 0051 varianta 4), klávesnice a výběr by šly přes WebView
   místo nativního `EditText` a logika zvýraznění by vznikla podruhé v JavaScriptu.
4. **Jeden editor nad platformním `EditText`** pro všechny poznámky se stejným principem jako
   CodeMirror: `DynamicLayout` přesazuje jen změněný odstavec a kreslí jen viditelné bloky,
   zvýraznění z jádra se jako rozpětí (spany) aplikuje jen na viditelné řádky s rezervou.

## Rozhodnutí

Varianta 4. Pole Compose i práh velké poznámky zmizí, všechny poznámky edituje `EditText` nad
`Editable` ve ViewModelu (`PlatformTextSource`): stejný vstup, výběr, schránka a IME jako
ostatní aplikace systému.

- **Zvýraznění jen ve viditelném rozsahu.** Jádro dál zvýrazňuje celý text mimo hlavní vlákno
  (s prodlevou po psaní). Výsledek se převede na úseky s indexem pro dotaz na rozsah
  (seřazené podle začátku s průběžným maximem konce) a na pole se aplikují jen úseky
  viditelných řádků ± jedna obrazovka. Úpravy textu, které přijdou mezi kopií textu pro
  jádro a výsledkem, se sčítají do jednoho rozdílu (`TextDelta`) a úseky se jím posunou.
  Rozsah se obnovuje při posunu (s omezením četnosti), při novém zvýraznění a při změně tématu.
  Rozpětí v textu si pole eviduje; nové rozložení porovná s aplikovaným (rozdíl podle stylu
  a rozsahu) a mění jen rozdíl, takže nové zvýraznění se stejnými úseky pole nepřesází.
  Při psaní se rozpětí posouvají s textem sama (`SpannableStringBuilder`).
- **Rozpětí podle ceny.** Barva, podbarvení, podtržení a přeškrtnutí jsou rozpětí bez vlivu na
  sazbu (jen překreslení). Tučné, kurzíva, písmo s pevnou šířkou a velikost nadpisu mění sazbu
  (`MetricAffectingSpan`), `DynamicLayout` pak přesází jen odstavec s rozpětím. Jeden úsek
  zvýraznění = jedno rozpětí (sloučený styl), pořadí vrstev drží priorita rozpětí.
- **Stálá výška řádků.** Nadpisy (velikost písma) a náhledy (rezervované místo) se aplikují na
  celý text, ne jen na viditelnou část, aby se výška obsahu při posunu neměnila. Změnu sazby
  nad oknem (tučné a písmo kódu mimo rezervu) vyrovná posun o rozdíl výšky (kotva horního
  řádku), takže text v okně neposkočí.
- **Dekorace na pozadí** (callouty s pruhem, podkladem a ikonou druhu, orámování bloků kódu)
  jsou `LineBackgroundSpan`: kreslí je `Layout.drawBackground` jen pro viditelné řádky.
- **Náhledy** (obrázky, vzorce, diagramy) rezervují místo pod řádkem rozpětím
  `LineHeightSpan` (zvětší spodní okraj posledního řádku odstavce) a obrázek kreslí pole
  v `onDraw` jen pro viditelné řádky. Náhled se posouvá s textem, kurzor ani výběr nemění
  (text poznámky zůstává beze změny). Řádek s kurzorem náhled nemá (jako dosud).
- **Panel vlastností** nad textem je prvek Compose nad polem, posunutý o posun pole; místo pro
  něj rezervuje `LineHeightSpan` na prvním řádku (změna výšky panelu přesází jen první
  odstavec, ne celý text jako změna okraje pole).
- **Plnění po částech** zůstává jen nad prahem; krátká poznámka se vloží najednou.

## Důsledky

- Psaní stojí sazbu jen změněného odstavce a kreslení jen viditelných bloků, nezávisle na
  délce poznámky. Rozdělení na běžný a zjednodušený editor zmizí, velké poznámky mají
  zvýraznění, náhledy i klepnutí na odkazy.
- Znovu se dělá v pohledech Androidu, co dělalo Compose: styly (`MarkdownSpans`), kreslení
  calloutů a ikon, rezervace místa a kreslení náhledů, kurzor, posun na pozici, panel
  vlastností nad textem. Zaniká mapování pozic kolem vložených míst náhledů (`PreviewOffsets`)
  a odhad poměru výšky řádku (`SlotRatios`).
- IME, výběr, schránka, úchyty a lupa jsou systémové (`EditText`), včetně chování klávesnic
  HyperOS; pole Compose měla vlastní implementaci. Pokračování seznamu Enterem, historie
  Zpět/Znovu a doplňování jsou vlastní (sledovač změn v textu, výřez kolem kurzoru).
- Jeden obří odstavec (desítky tisíc znaků bez konce řádku) přesází `DynamicLayout` celý při
  každém znaku a `Editor` ho celý znovu nahraje ke kreslení, protože je to jeden blok; to je
  cena `EditText` i Obsidianu bez virtualizace řádku. Nahrávání obchází pole: krátce po změně
  textu kreslí obří odstavec přes `Picture`, takže `Editor` kreslí jen viditelné řádky.
  Sazba zůstává: odstavec o 20 000 znacích píše za 14–15 ms na znak (dřív 38 ms, cíl 12 ms),
  z toho sazba ~13 ms. Odstavec se kvůli tomu nedělí; známé omezení.
- Velká poznámka se vkládá po částech; sledovač `TextView` při tom nedostává
  `beforeTextChanged` (jinak kopíruje celý text pro přístupnost) a text se ukáže, jakmile
  pokryje první obrazovky.
- Posunutá rozpětí nesmí přesázet text: `TextView` i `DynamicLayout` reagují na každou změnu
  rozpětí, takže pole jejich sledovače obaluje filtrem, který čisté posuny vlastních rozpětí
  zahodí (`ShiftFilter`). Závisí na názvech tříd sledovačů platformy; když je nenajde, pole
  funguje dál, jen pomaleji.
- `AndroidView` skrývá vložené pohledy před službami přístupnosti; pole se zviditelňuje samo.
- Náhledy kreslené do plátna nemají vlastní uzly přístupnosti (pole Compose je mělo); popis
  pole zůstává, obrázky čtečka obrazovky nepřečte.

## Ověření

Na telefonu na výkonnostním sestavení (`perf`): psaní 40 znaků po jednom a naráz a klid
s kurzorem na `Základy.md`, `Formátování.md`, `Odstavec.md` (20 000 znaků) a poznámce
s 10 000 řádky, rolování a otevření; srovnání s čísly Compose z #277. Výsledky jsou
v `android/PLAN.md` a v issue #284.
