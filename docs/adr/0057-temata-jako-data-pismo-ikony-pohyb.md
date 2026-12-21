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
- Zavírání tabů a dialogů zatím animaci nemá (prvek zmizí hned); doplní se později.
