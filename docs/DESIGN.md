# Vzhled: AMOLED téma

Výchozí téma vychází z barev, které autor používá v celém systému (foot, alacritty, waybar):
zelený text na čistě černém pozadí.

## Barvy

`bg`, `fg`, `accent`, `warning` a `error` jsou převzaté ze systému.
`border`, `muted` a `selection` jsou odvozené od zelené (schváleno).

| Token | Hodnota | Použití |
|---|---|---|
| `bg` | `#000000` | pozadí všeho: editor, panely, dialogy |
| `fg` | `#00aa00` | běžný text |
| `accent` | `#00ff00` | aktivní prvek, kurzor, výběr v seznamech, odkazy pod myší |
| `border` | `#0f2a0f` | tenké oddělovače panelů (místo šedých ploch) |
| `muted` | `#007700` | méně důležitý text: cesty, data, metadata |
| `warning` | `#f9e2af` | varování |
| `error` | `#f38ba8` | chyby |
| `selection` | `#003300` | výběr textu |

Pravidla:

- **Žádné šedé plochy.** Panely se odlišují čarou, ne barvou pozadí, protože na OLED tak zůstávají
  pixely vypnuté.
- **Výjimka: obsah dokumentů.** Stránky PDF a kresby Excalidraw a draw.io mají své pozadí (obvykle bílé),
  protože je součástí obsahu: kresba s černými tahy by na černém pozadí zmizela a soubor musí v Obsidianu
  i jinde vypadat stejně. Bílá je jen plocha stránky nebo kresby, okolí, lišty a panely zůstávají černé.
  Nová kresba Excalidraw vzniká s bílým pozadím jako v Obsidianu; plátna `.canvas` a diagramy Mermaid
  používají pozadí tématu.
- Nadpisy, tučné písmo a odkazy se liší jasem a řezem zelené, ne jinými barvami.
- Zvýraznění syntaxe ve zdrojovém režimu používá jen barvy z tabulky: značky (`#`, `**`, `-`, `>`), citace,
  komentáře a frontmatter jsou `muted`, nadpisy, odkazy a poznámky pod čarou `accent` (nadpisy tučně),
  kód `warning`. `==zvýraznění==` a `<mark>` mají podbarvení z `[highlight]` (výchozí `yellow`) a písmo
  černé nebo bílé podle kontrastu; tagy mají každý svou barvu z názvu (kontrast WCAG AA proti `bg`).
- Zvýrazněný kód v blocích s jazykem bere barvy z `[highlight]`: klíčová slova `purple`, funkce `blue`,
  typy `cyan`, čísla a konstanty `orange`, řetězce `green`, klíče a vlastnosti `yellow`, proměnné `pink`;
  komentáře a operátory jsou `muted`, ostatní text má barvu `fg`. Blok bez jazyka zůstává `warning`.
- Live Preview používá jen barvy z tabulky: zaškrtávátka a callouty typu poznámka jsou `accent`,
  varování `warning`, nebezpečí a chyby `error`, citace `muted`; čára je `muted`, orámování bloku
  kódu `border`. Bloky se odlišují čarou a pruhem, ne plochou (žádné šedé pozadí).
- Barevné zvýraznění (`==text==` a barvy 1–4), barevné tagy a zvýrazněný kód jsou jediné místo,
  kde se objevují další barvy.

## Fonty

- Editor i UI: Liberation Sans (SIL OFL), je součástí aplikace, takže funguje na každém systému (včetně Androidu). Velikost je nastavitelná. V `theme.toml` jde nahradit libovolným nainstalovaným fontem, nenalezený font se nahradí Liberation Sans.
- Volitelně proporcionální font pro režim čtení.

## `theme.toml`

```toml
[colors]
bg        = "#000000"
fg        = "#00aa00"
accent    = "#00ff00"
border    = "#0f2a0f"
muted     = "#007700"
warning   = "#f9e2af"
error     = "#f38ba8"
selection = "#003300"

[highlight]          # převzato z Highlightru; Alt+Shift+1..4 = green, orange, red, purple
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
ui     = "Liberation Sans"
editor = "Liberation Sans"
size   = 13
```

Téma se při uložení souboru živě přenačte.
