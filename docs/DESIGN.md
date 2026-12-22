# Vzhled: témata, písmo, ikony a pohyb

Samar má sedm vestavěných témat; výchozí je **Default** (teplé světlé). Témata jsou data:
paleta barev a volitelné efekty, žádný kód navíc pro každé téma (ADR 0057). Téma se vybírá
v Nastavení → Vzhled → Téma z dlaždic s náhledem barev a zapisuje se do `theme.toml` vaultu.

## Témata a barvy

Každé téma má deset rolí barev. Hodnoty z issue #300:

| Role (`[colors]`) | Default | Dark | Ocean | X | UFO |
|---|---|---|---|---|---|
| pozadí `bg` | `#FBF7F0` | `#0B0F0E` | `#0A1B26` | `#000000` | `#07060F` |
| lišty `bars` | `#F3ECE0` | `#111816` | `#0F2633` | `#151515` | `#0C0A1A` |
| plochy `surface` | `#FFFFFF` | `#111816` | `#0F2633` | `#1B1B1B` | `#110E24` |
| linky `border` | `#E2D8C7` | `#1F2A26` | `#1D3C4C` | `#2E2E2E` | `#2A2452` |
| text `fg` | `#4A4038` | `#B7C4BE` | `#B4CBD6` | `#C6C6C6` | `#BDB8E0` |
| nadpisy `heading` | `#2B2622` | `#E9F2EE` | `#EAF6FA` | `#FFFFFF` | `#F2F0FF` |
| tlumený `muted` | `#8F8272` | `#74857D` | `#6F8E9C` | `#8A8A8A` | `#7A74A8` |
| zvýraznění `accent` | `#C2552D` | `#3DDC97` | `#35C6D9` | `#FF9000` | `#A6FF3D` |
| text na zvýraznění `on_accent` | `#FFF8F0` | `#04140D` | `#03202A` | `#000000` | `#0B1500` |
| výběr `selection` | `#F6E3D6` | `#14261F` | `#133645` | `#2B1F0A` | `#221B47` |

- **`warning` a `error`** se nezadávají ručně: z výchozí žluté a červené (u světlého tématu
  tmavší odstíny) se pro každé téma dopočítají tak, aby proti pozadí měly kontrast aspoň
  4,5 : 1 (WCAG AA, `samar_theme::ensure_contrast`).
- **AMOLED** zůstává beze změny: zelený text `#00aa00` na čistě černém `#000000`, zvýraznění
  `#00ff00`, linky `#0f2a0f`, výběr `#003300`, varování `#f9e2af`, chyby `#f38ba8`. Lišty
  a plochy jsou také černé, nadpisy mají barvu zvýraznění, text na zvýraznění je černý. Panely
  se tu odlišují čarou, ne plochou, aby pixely OLED zůstaly vypnuté.
- **Výjimka v AMOLED: tlumený text `#008f00`** (dřív `#007700`). Starý odstín měl na černé
  kontrast jen 3,64 : 1, nový 4,9 : 1 (WCAG AA, #288 UX-27). Týká se stavového řádku, cest,
  počtů, vysvětlivek a placeholderů; ostatní barvy AMOLED se nemění. Android má zatím dál
  `#007700`.
- **Podle systému** (`system`) střídá Default a Dark podle světlého nebo tmavého vzhledu
  systému a při jeho změně se přepne samo.
- Kde se která role používá: `bg` editor a okolí obsahu; `bars` lišta tabů, lišta úprav;
  `surface` levý a pravý panel, rozbalovací nabídky; `border` oddělovače a rámečky; `fg`
  běžný text; `heading` nadpisy v poznámce, název vaultu, aktivní řádek stromu, bublina;
  `muted` cesty, počty, šipky stromu, ikony souborů; `accent` aktivní ikona, kurzor, odkazy,
  čára pod aktivním tabem, zapnutý přepínač; `on_accent` jezdec zapnutého přepínače;
  `selection` výběr textu a podbarvení aktivní položky.
- Témata platí i pro vykreslenou poznámku v aplikaci (Live Preview, režim čtení, náhled odkazu),
  protože ta bere barvy ze stejného `Theme`.
- **Export:** PDF a tisk mají vždy papírový vzhled (černý text na bílé). Export do HTML je ve
  výchozím stavu také papírový; volba `export.html-theme` (Nastavení → Moduly → Export, „HTML
  v barvách tématu“) ho přepne na barvy aktuálního tématu: pozadí `bg`, text `fg`, nadpisy
  `heading`, odkazy `accent`, citace `muted`, čáry `border`, kód a záhlaví tabulek `surface`;
  diagramy a vzorce ve stejných barvách. Kopírování jako HTML (schránka) je bez stylu.

Pravidla, která platí dál:

- **Výjimka: obsah dokumentů.** Stránky PDF a kresby Excalidraw a draw.io mají své pozadí (obvykle
  bílé), protože je součástí obsahu. Nová kresba Excalidraw vzniká s bílým pozadím jako v Obsidianu;
  plátna `.canvas` a diagramy Mermaid používají pozadí tématu.
- Zvýraznění syntaxe ve zdrojovém režimu používá jen barvy tématu: značky (`#`, `**`, `-`, `>`),
  citace, komentáře a frontmatter jsou `muted`, nadpisy `heading` (tučně), odkazy a poznámky pod
  čarou `accent`, kód `warning`. `==zvýraznění==` a `<mark>` mají podbarvení z `[highlight]` (výchozí
  `yellow`) a písmo černé nebo bílé podle kontrastu; tagy mají každý svou barvu z názvu (kontrast
  WCAG AA proti `bg`).
- Zvýrazněný kód v blocích s jazykem bere barvy z `[highlight]`: klíčová slova `purple`, funkce `blue`,
  typy `cyan`, čísla a konstanty `orange`, řetězce `green`, klíče a vlastnosti `yellow`, proměnné `pink`;
  komentáře a operátory jsou `muted`, ostatní text má barvu `fg`. Blok bez jazyka zůstává `warning`.
  Kde by barva palety neměla proti pozadí kontrast WCAG AA (světlá témata), text kódu se ztmaví.
- Live Preview: zaškrtávátka a callouty typu poznámka jsou `accent`, varování `warning`, nebezpečí
  a chyby `error`, citace `muted`; čára je `muted`, orámování bloku kódu `border`.
- Barevné zvýraznění (`==text==` a barvy 1–4), barevné tagy a zvýrazněný kód jsou jediné místo,
  kde se objevují další barvy. Výjimkou je logo aplikace, které je záměrně barevné (#147).

## Tvary

- Zaoblení: dlaždice 14 px, tlačítka a pole 8 px, řádky 6 px (`style::RADIUS_TILE`,
  `RADIUS_CONTROL`, `RADIUS_ROW`).
- Aktivní položka (ikona sekce, řádek stromu) má podbarvení `selection`, aktivní tab plochu
  barvy `bg` a čáru `accent` dole.

## Efekty tématu (`[effects]`)

Efekty má zapnuté jen UFO; v `theme.toml` jdou zapnout nebo vypnout u každého tématu.

| Klíč | Co dělá | S „Omezit animace“ |
|---|---|---|
| `glow` | zelená záře kolem aktivní ikony sekce, hlavních tlačítek, bublin a zapnutých přepínačů | zůstane (statická) |
| `breathe` | záře aktivní ikony pomalu „dýchá“ | vypnuto |
| `beam` | tažný paprsek: krátký kužel světla pod ikonou sekce při najetí a při vysunutí panelu; zůstane v pásu řady ikon, na hlavičku vaultu, filtr ani strom nedosáhne | vypnuto |
| `stars` | hvězdy blikající v prázdných plochách (plocha Domů, okraje vedle sloupce textu poznámky s omezenou šířkou řádku, volné místo v levém a pravém panelu pod posledním řádkem); nikdy pod textem poznámky ani pod řádky panelů | zůstanou, neblikají |
| `float` | talíř (malý u data na ploše Domů, velký na prázdné ploše Domů) se pomalu vznáší o 3 px nahoru a dolů, perioda 4,2 s; snímky jen když je vidět, asi 15 za sekundu | vypnuto (talíř stojí) |

## Plocha Domů (#297, ADR 0058)

- Hlavička: datum velkým tučným písmem („Pondělí 21. prosince“, barva `heading`), pod ním
  souhrn barvou `muted` („3 úkoly na dnešek · 2 poznámky upravené včera“). Vpravo pole
  Hledat…, „Upravit plochu“ (obrys) a „Nová poznámka“ (plná `accent`, text `on_accent`, záře).
- Dlaždice: `surface`, rámeček `border`, zaoblení 14 px (`RADIUS_TILE`), okraj 16 px. Hlavička
  dlaždice: ikona druhu v zaobleném čtverci s 14% `accent`, název tučně, vpravo údaj (`muted`)
  a ozubené kolo. Dlaždice se objeví krátkým vysunutím (`Appear`, s „Omezit animace“ bez pohybu).
- Mřížka 12 sloupců, řádek 72 px, mezera 16 px (10 px v režimu úprav a v užším okně). Pod 720 px
  plochy jsou widgety pod sebou na celou šířku.
- Režim úprav: pruh nahoře s 10% `accent`, dlaždice s čárkovaným rámečkem `muted` (tažená plná
  `accent` se září), úchyt v hlavičce, čtverečky v rozích (`accent` obrys), popisek
  „4 sloupce × 3 řádky“ během změny velikosti, slabé pruhy sloupců a čárkované místo pro nový
  widget pod posledním řádkem. Nabídka „Přidat widget“ je panel vpravo (300 px, `surface`)
  se skupinami „Z MODULŮ“ a „VLASTNÍ OBSAH“ a stavem „Na ploše“ / „+“ / „Zapnout modul“.
- Ilustrace UFO (`HomeHorizon`, `EmptyHome`) jen ve volném místě pod mřížkou, nikdy přes dlaždice.
- Hlavička dlaždice se nezalomí: v úzké dlaždici zmizí nejdřív údaj vpravo a název se zkrátí
  s výpustkou „…“; popisek velikosti („3 × 5“) zůstane na jednom řádku. Stejně řádky Nedávných:
  nejdřív zmizí složka, název se zkrátí s výpustkou.
- Na ploše Domů (a v ostatních tabech, které nejsou poznámka) lišta formátování není.

## Skin tématu (`[skin]`, #303)

Skin má zapnutý jen UFO: vlastní ikony sekcí a kreslené ilustrace. Obojí jsou data tématu
(`samar_theme::Skin`), kód kreslí podle místa, nikdy podle názvu tématu.

| Klíč | Hodnoty | UFO | Ostatní |
|---|---|---|---|
| `icons` | `lucide`, `space` | `space` | `lucide` |
| `illustrations` | `none`, `ufo` | `ufo` | `none` |

**Ikony sekcí** (`icons = "space"`, sada Phosphor, řez regular, vyplněné obrysy v barvě textu):
Domů `planet`, Hledat `binoculars`, Úkoly `rocket-launch`, Kalendář `moon-stars`, Graf `atom`,
Moduly `flying-saucer`, připnuté `sparkle`, Nastavení `gear-six`. Ostatní ikony jsou dál
Lucide; význam drží bublina s popisem (ADR 0056).

**Ilustrace** (`illustrations = "ufo"`, PNG s průhledným pozadím v `assets/art/ufo/`, běžná
a dvojnásobná hustota podle měřítka okna):

| Místo (`ArtSlot`) | Obrázek | Kde |
|---|---|---|
| `PanelBottom` | `krajina-panel` | levý panel dole nad košem, na šířku panelu |
| `HomeHorizon` | `krajina-pas` | plocha Domů dole pod mřížkou, jen když pod ní zbude místo (mimo režim úprav) |
| `HomeBadge` | `talir-maly` | vedle data v hlavičce plochy Domů, výška řádku nadpisu |
| `SidePanel` | `lupa` | pravý panel pod obsahem, jen u poznámky |
| `EmptyHome` | `talir` | plocha Domů bez widgetů, pod mřížkou |
| `EmptySearch` | `lupa` | hledání a rychlé otevření bez výsledků |
| `EmptyTrash` | `kos` | prázdný koš (ani historie smazaných poznámek) |

Pravidla:

- Ilustrace je jen ve volném místě. Obsah dostane místo první a obrázek se ukáže, jen když se
  do zbytku vejde celý; jinak není vidět (malé okno, dlouhý strom, dlouhý seznam). Nikdy se
  neořezává, nezmenšuje pod svou velikost ani nekreslí pod text poznámky.
- Hýbe se jen talíř (efekt `float`, místa podle `Illustrations::floats`): v místě má rezervu
  na rozkmit, takže se kvůli pohybu nic neořízne ani neposune. „Omezit animace“ ilustrace
  nechá, talíř zastaví a hvězdy přestanou blikat.

## Nastavení (#306)

Nastavení zakryje celé okno a má tři sloupce:

- **Navigace** v místě levého panelu (plocha `surface`, šířka panelu): nahoře stejná řada ikon
  jako v panelu, pod ní pole „Hledat v nastavení…“ s lupou, skupina **SAMAR** (Obecné, Vzhled,
  Plocha Domů, Editor, Soubory a vault, Zkratky, Seznamy, O aplikaci) a skupina
  **MODULY · N Z M ZAPNUTO** (nadpisy skupin malými verzálkami barvou `muted`). Položka má
  ikonu Lucide a název; aktivní má podbarvení `selection`, ikonu `accent` a text `heading`.
  Modul má vpravo tečku stavu: zapnutý `accent` (u UFO se září), vypnutý `border`. Na konci
  „Všechny moduly…“. Dole pod čarou zvýrazněná ikona Nastavení (zavře ho).
- **Sloupec voleb** (nejvýš 820 px, okraj 32 px): nadpis oddílu tučně barvou `heading`, pod
  ním „Změny se projeví hned. Nic se neukládá tlačítkem.“ barvou `muted`, vpravo segmentový
  přepínač **tento vault / všechny vaulty**. Volby jsou řádky oddělené linkou `border`: vlevo
  název (`heading`, řez Medium) a popis (`muted`, drobné písmo), vpravo prvek. Změněná volba
  má pod popisem „Změněno oproti výchozí hodnotě.“ a vlevo od prvku odkaz **Vrátit výchozí**
  barvou `accent`. Volba otevřená z hledání má podbarvení `selection` a rámeček `accent`.
- **Živý náhled** (u Vzhledu a Editoru): nadpis ŽIVÝ NÁHLED a karta s ukázkovou poznámkou
  (plocha `bg`, rámeček `border`, zaoblení 14 px), vykreslená editorem aplikace. Pod ní
  písmo, velikost a šířka řádku.

Prvky: přepínač s jezdcem (`accent`, jezdec `on_accent`), segmenty (aktivní plocha `accent`,
text `on_accent`), výběr, krokování − číslo + (tlačítko na mezi je tlumené), barevné tečky
(vybraná má rámeček `heading`) s polem pro #rrggbb, dlaždice témat. Podbarvení položek
a segmentů se prolne, přepínač přejede a nový oddíl krátce dojede na místo; „Omezit animace“
vše zastaví. Každý prvek bez popisku má bublinu (ADR 0056), název volby má v bublině klíč.

Úzké okno: náhled se ukáže, jen když vedle něj zbude sloupci voleb aspoň 480 px; pod šířkou
obsahu 540 px jde prvek pod název volby a „Vrátit výchozí“ pod popis. Nic se neořízne.

## Písmo a ikony

- Rozhraní i editor: **Figtree** (SIL OFL 1.1), součást aplikace (řezy Regular, Italic, Medium,
  SemiBold, Bold, BoldItalic). Znaky, které Figtree nemá, doplní přibalená Liberation Sans.
  V `theme.toml` jde nahradit libovolným nainstalovaným fontem; nenalezený font se nahradí
  Figtree. Bloky kódu a zkratky v bublinách mají neproporcionální písmo.
- Ikony: **Lucide** (ISC) jako SVG v `crates/samar-app/assets/icons/lucide/`, kreslené obrysem
  v barvě textu. Tučné, kurzíva a nadpis v liště úprav jsou písmena B, I, H. Téma se skinem
  (UFO) má ikony sekcí ze sady **Phosphor** (MIT, `assets/icons/phosphor/`), viz výše.
- Přehled licencí přibalených souborů (písma, ikony, původ ilustrací) je v
  [ADR 0008](adr/0008-licence.md).

## Pohyb (ADR 0057)

- Animace trvají 120–220 ms s náběhem i doběhem (ease-in-out): vysunutí a zasunutí panelu,
  prolnutí barev při změně tématu, podbarvení aktivní položky, přepínač, rozbalení složky,
  nový tab, otevření nabídky a dialogu, bublina.
- **Zavření** má doběh 160 ms: zavřená nabídka nebo dialog odjede o 8 px nahoru a sroluje se
  odspodu, zavřený tab se na svém místě zúží na nulu, výběr vaultu se sroluje. Doběh je jen
  obraz (na myš ani klávesnici nereaguje); okno nebo tab je zavřené hned.
- Když se nic nehýbe, nic se nepřekresluje: snímky běží jen během animace.
- **Omezit animace** (`appearance.reduce-motion`) vše vypne, změny jsou okamžité; stejně se chová
  vypnutý pohyb v systému (GNOME `enable-animations = false`). Statická záře, hvězdy (bez
  blikání) a ilustrace zůstanou.
- Bublina s popisem (ADR 0056) se objeví po `appearance.tooltip-delay` ms (výchozí 450), zkratku
  ukazuje, dokud není vypnutá volba `appearance.tooltip-shortcuts`.

## Bubliny (ADR 0056)

- Plocha barvy `heading`, text barvou `bg`, zaoblení 6 px; u UFO záře. Zkratka je za popisem
  písmem s pevnou šířkou a bere se z registru zkratek (`keys::tip`), neopisuje se.
- Ikona bez popisku (`icons::glyph`) musí být v prvku s bublinou; ozdobná ikona vedle
  viditelného popisku se kreslí přes `icons::decor`. Hlídá to test `tip_audit`: projde rozhraní
  v několika stavech a selže, když ikona nebo tlačítko jen se symbolem (×, ▲, +) bublinu nemá.
- Zkrácený text má v bublině celé znění: tab celou cestu, řádek stromu celou cestu od kořene
  vaultu, výsledek hledání v panelu cestu poznámky.

## `theme.toml`

```toml
preset = "ufo"

[colors]
accent = "#A6FF3D"   # přepíše jen tuto barvu předvolby

[effects]
stars = false        # UFO bez hvězd
float = false        # talíř stojí

[skin]
illustrations = "none"   # UFO bez ilustrací, ikony sekcí zůstanou vesmírné

[highlight]          # převzato z Highlightru; Ctrl+Alt+1..4 = green, orange, red, purple
pink   = "#FFB8EBA6"
red    = "#FF5582A6"
orange = "#FFB86CA6"
yellow = "#FFF3A3A6"
green  = "#BBFABBA6"
cyan   = "#ABF7F7A6"
blue   = "#ADCCFFA6"
purple = "#D2B3FFA6"
grey   = "#CACFD9A6"

[font]
ui     = "Figtree"
editor = "Figtree"
size   = 13
```

Klíč `preset` vybere téma (`samar_theme::PRESETS`: `default`, `dark`, `ocean`, `x`, `ufo`,
`amoled`, `system`; `light` je starý název pro `default`). Chybí-li, platí `default`. Hodnoty
v `[colors]`, `[effects]` a `[skin]` předvolbu přepíšou. Téma se při uložení souboru živě přenačte a barvy
se do nového tématu prolnou.

## Android

Aplikace pro Android (`android/`) má od #300 vlastní sadu témat: Default (výchozí), Dark, Ocean,
X, UFO, AMOLED (barvy z tabulky výše) a Systém. Barvy jsou v `ui/theme/Color.kt`, popis
v `android/PLAN.md`, oddíl „Nový vzhled, etapa 1“. Písmo je Figtree, ikony Lucide.

Téma UFO má na Androidu kreslený skin (#303): ikony sekcí Phosphor (MIT) a ilustrace v panelu,
na Domů a v prázdných stavech hledání a koše. Ilustrace dostanou jen místo, které obsah
nepotřebuje, jinak se nezobrazí; popis v `android/PLAN.md`, oddíl „Kreslený skin UFO“.
