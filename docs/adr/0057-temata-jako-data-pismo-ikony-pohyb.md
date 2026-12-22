# 0057: Témata jako data, přibalené písmo a ikony, zásady pohybu

- **Stav:** Navrženo
- **Datum:** 2026-12-21
- **Souvisí:** [0008](0008-licence.md), [0009](0009-vestavene-moduly.md), [0010](0010-nastaveni.md), [0056](0056-bubliny-s-popisem.md), issue #300

## Kontext

Nový vzhled (issue #300) přináší sedm témat (Default, Dark, Ocean, X, UFO, AMOLED, Podle
systému), jeden levý panel s řadou ikon a animace. Dosud byla dvě témata (AMOLED a světlé)
s osmi barvami, písmo Liberation Sans a ikony kreslené ručně v kódu. Téma UFO má navíc efekty
(záře, tažný paprsek, hvězdy), které ostatní témata nemají. Animace v aplikaci dosud nebyly.

Stejná témata bude mít i aplikace pro Android (ADR 0051), proto musí být popsaná tak, aby je
šlo převzít bez kódu z `samar-app`.

## Zvažované varianty

1. **Téma jako kód**: každé téma vlastní funkce stylů. Pružné, ale každé téma by se psalo
   znovu a Android by je musel přepisovat.
2. **Téma jako data**: paleta pojmenovaných rolí barev a sada volitelných efektů. Kód kreslí
   z rolí, nikdy z konkrétního tématu.

Pro písmo a ikony: spoléhat na systém (na každém stroji jinak, na Androidu nic), nebo
přibalit soubory do aplikace.

Pro animace: knihovna animací (žádná pro Iced 0.14 nesplňuje licenci a údržbu), nebo vlastní
malé prvky, které si snímky řídí samy.

## Rozhodnutí

**Témata jsou data** (`samar-theme`):

- Deset rolí barev: `bg`, `bars`, `surface`, `border`, `fg`, `heading`, `muted`, `accent`,
  `on_accent`, `selection`; k tomu `warning` a `error`, které se pro každé téma dopočítají na
  kontrast aspoň 4,5 : 1 proti `bg`. Hodnoty jsou v `docs/DESIGN.md`.
- Efekty `[effects]`: `glow`, `breathe`, `beam`, `stars` (zapíná je jen UFO). V `theme.toml`
  je jde přepsat jako barvy.
- `preset` vybírá téma (`default`, `dark`, `ocean`, `x`, `ufo`, `amoled`, `system`; `light`
  zůstává jako starý název `default`). Bez `preset` platí `default`. AMOLED má beze změny
  dosavadní barvy.
- `system` volí Default nebo Dark podle vzhledu systému (Iced `system::theme` a jeho změny).

**Písmo a ikony jsou přibalené** (ADR 0008, licence kompatibilní s MIT OR Apache-2.0):

- Figtree (SIL OFL 1.1) ze zdroje autora, šest řezů; Liberation Sans zůstává jako záloha
  pro znaky, které Figtree nemá.
- Lucide (ISC; ikony odvozené z Feather MIT) jako SVG soubory z oficiálního vydání. Kreslí se
  jako obrysy na plátně v barvě textu; SVG se čte knihovnou `usvg` z `resvg`, která už je
  v projektu (ne funkce `svg` Icedu, která by přidala druhou verzi `resvg`).
- Licence jsou vedle souborů (`LICENSE-Figtree.txt`, `LICENSE-Lucide.txt`).

**Zásady pohybu:**

- Délka 120–220 ms, náběh i doběh (ease-in-out). Bublina má vlastní prodlevu (ADR 0056).
- **V klidu se nic nepřekresluje.** Prvek, který se hýbe sám (podbarvení aktivní položky,
  přepínač, objevení prvku, bublina, hvězdy, paprsek), si o snímek řekne jen během animace.
  Aplikace se k odběru snímků přihlásí jen při animaci stavu (vysunutí panelu, prolnutí tématu).
- **Omezit animace** (`appearance.reduce-motion`) a vypnutý pohyb v systému všechno zastaví:
  změny jsou okamžité, efekty UFO kromě statické záře se vypnou.
- Hvězdy nikdy nejsou pod textem poznámky.

## Důsledky

- Nové téma = nová paleta v `palettes.rs` (a řádek v `docs/DESIGN.md`), žádný kód stylů.
- Android převezme stejné role, názvy předvoleb a klíče `theme.toml`.
- Výchozí téma se mění z AMOLED na Default: kdo neměl `preset` v `theme.toml`, uvidí Default;
  AMOLED se vrátí volbou v Nastavení.
- Aplikace je větší o písmo (asi 0,35 MB) a SVG ikon (desítky kB).
- Zavírání tabů a dialogů zatím animaci nemá (prvek zmizí hned); doplní se později (doplněno
  2026-12-22, viz druhý doplněk).

## Doplněk 2026-12-21: skin tématu (sada ikon a ilustrace, #303)

### Kontext doplňku

Téma UFO dostává kreslený skin: vlastní ikony sekcí (sada Phosphor) a ilustrace v prázdných
místech rozhraní. Ostatní témata nic z toho nemají. Skin nesmí vést k výjimkám typu „když je
téma UFO“ roztroušeným po kódu a Android ho musí převzít bez kódu z `samar-app`.

### Rozhodnutí doplňku

**Téma = paleta + efekty + skin.** Skin je třetí část dat tématu, tabulka `[skin]`
v `theme.toml` (`samar_theme::Skin`):

- `icons`: sada ikon sekcí, `lucide` (výchozí) nebo `space`. Sada říká pro každé místo
  (`SectionIcon`: `Home`, `Search`, `Tasks`, `Calendar`, `Graph`, `Modules`, `Pinned`,
  `Settings`) název ikony Phosphor (`IconSet::phosphor`); `lucide` nemění nic. Ostatní ikony
  jsou vždy Lucide.
- `illustrations`: sada ilustrací, `none` (výchozí) nebo `ufo`. Sada říká pro každé místo
  (`ArtSlot`: `PanelBottom`, `HomeHorizon`, `HomeBadge`, `SidePanel`, `EmptyHome`,
  `EmptySearch`, `EmptyTrash`) název obrázku (`Illustrations::file`); obrázky jsou
  `<název>.png` a `<název>@2x.png`.
- Předvolba `ufo` má `icons = "space"` a `illustrations = "ufo"`, ostatní předvolby výchozí
  hodnoty. Obojí jde v `theme.toml` přepsat jako barvy a efekty. Při prolnutí témat se skin
  nemísí, platí hned skin nového tématu.

Aplikace se ptá jen „má téma pro toto místo ikonu nebo obrázek?“, nikdy na název tématu.

**Ilustrace jen ve volném místě.** Obrázek je v prvku, který dostane jen zbytek plochy po
obsahu, a ukáže se, jen když se do něj vejde celý; jinak není vidět. Nikdy neubere místo
obsahu, nikdy se neořízne a nikdy není pod textem poznámky. Ilustrace jsou rastry PNG
s průhledným pozadím ve dvou hustotách (výběr podle měřítka okna a zobrazené šířky).

**Pohyb:** ilustrace se nehýbou. „Omezit animace“ nově hvězdy nevypíná, jen zastaví jejich
blikání (issue #303: „vypne pohyb, obrázky zůstanou“). Ostatní efekty se chovají jako dřív.

**Licence (ADR 0008):** Phosphor je MIT, přibaluje se jen osm použitých SVG s licencí vedle
nich. Ilustrace jsou vygenerované nástrojem pro návrh rozhraní, pozadí odstraněno skriptem.

### Důsledky doplňku

- Nové téma se skinem = nová sada ikon nebo ilustrací v `samar-theme` (názvy) a soubory
  v `assets/`, žádný kód vykreslení.
- Android převezme stejné klíče `[skin]`, hodnoty sad, názvy míst a souborů.
- Aplikace je větší o PNG ilustrací (asi 0,25 MB) a SVG Phosphor (asi 8 kB).

## Doplněk 2026-12-22: doběh zavírání, vznášení talíře, HTML v barvách tématu

### Kontext druhého doplňku

Po první etapě (#300, #303) zůstalo otevřené: zavírání tabu, dialogů a nabídek bez animace,
statický talíř (issue #303 chce, aby se vznášel) a export, o kterém issue #300 říká „stejná
témata platí i pro vykreslené poznámky (režim čtení, export náhledu)“.

### Rozhodnutí druhého doplňku

- **Doběh zavírání.** Stav zavřeného okna v aplikaci už není, proto se před každou zprávou
  vezme kopie právě otevřeného překryvného okna (jen když nějaké je; u palety bez seznamu
  kandidátů) a seznam tabů. Když po zprávě okno nebo jeden tab zmizí, kopie se ještě 160 ms
  kreslí v prvku, který na vstup nereaguje a operace (fokus) se ho netýkají: okno odjede
  o 8 px nahoru a sroluje se odspodu (`motion::Vanish`, Iced nemá průhlednost vrstvy), tab se
  na svém místě zúží na nulu (`motion::Collapse`). Zavřené je okno hned, doběh je jen obraz.
  „Omezit animace“ kopii nebere vůbec.
- **Vznášení talíře** je nový efekt `float` v `[effects]` (zapnutý jen u UFO). Které místo se
  vznáší, říká skin (`Illustrations::floats`: malý talíř u data na ploše Domů a velký na prázdné
  ploše Domů), ne kód podle tématu. Obrázek má v místě rezervu na rozkmit (2 × 3 px), takže
  se kvůli pohybu neořízne; když se i s rezervou nevejde, není vidět. Snímky si prvek říká jen
  tehdy, když je ve viditelné části okna, asi 15 za sekundu. „Omezit animace“ ho zastaví.
  Tím se mění věta prvního doplňku „ilustrace se nehýbou“: hýbe se jen talíř.
- **Export.** Režim čtení a Live Preview témata respektují (stejné `Theme`). PDF a tisk zůstávají
  papírové (tisk na bílý papír). Export do HTML dostal volbu `export.html-theme` (výchozí
  vypnuto, chování se nemění): zapnutá použije barvy aktuálního tématu včetně diagramů
  a vzorců. Kopírování jako HTML do schránky zůstává bez stylu.

### Důsledky druhého doplňku

- Každá zpráva s otevřeným dialogem udělá jednu malou kopii jeho stavu (bez seznamů
  kandidátů palety).
- Android `float` zatím nečte (vlastní téma v Kotlinu) a tlumený text AMOLED má dál `#007700`.
