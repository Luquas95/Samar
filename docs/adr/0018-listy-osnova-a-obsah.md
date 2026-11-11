# 0018: Lišta nad výběrem jako popup, lišta poznámky v `config.toml`, osnova a blok `toc` z rozboru řádků

- **Stav:** Přijato
- **Datum:** 2026-11-11

## Kontext

Issue 2.8 chce plovoucí formátovací lištu nad výběrem (plugin cMenu), konfigurovatelnou lištu
poznámky (Note Toolbar), osnovu a blok `toc` (Table of Contents) a počet slov a znaků ve stavovém
řádku. Editor drží rozbor každého řádku (`LineMarks`, ADR 0012), takže nadpisy poznámky zná bez
indexu a bez nového parsování. Okno Nastavení (ADR 0010) zatím neexistuje, volby jsou v
`config.toml` vaultu.

## Zvažované varianty

1. **Lišta nad výběrem jako kresba widgetu editoru** (jako tlačítko „Kopírovat“), nebo **jako popup
   aplikace** nad editorem (jako nabídka doplňování). Popup používá běžná tlačítka Icedu, takže
   má hover, klik a téma bez další práce. Widget editoru by musel tlačítka kreslit a trefovat sám.
2. **Lišta poznámky z vlastností ve frontmatteru**, nebo **z `config.toml`**. Frontmatter by lištu
   nesl v každé poznámce zvlášť. Plugin Note Toolbar ji má v nastavení s pravidly podle složky.
3. **Obsah (`toc`) a osnova z indexu**, nebo **z rozboru řádků editoru**. Index má nadpisy jen
   uložené poznámky a odpovídá se zpožděním. Rozbor řádků je aktuální po každém stisku klávesy.

## Rozhodnutí

- **Plovoucí lišta** je popup aplikace (`app/bars.rs`) nad prvním obdélníkem výběru (nebo pod
  výběrem, když nahoře není místo). Je vidět jen při psaní, s jedním neprázdným výběrem a s fokusem
  v editoru. Tlačítka B, I, S, H, `</>` a `[[ ]]` volají `samar_md::toggle_wrap`. Je to čistá funkce,
  která značku přidá, nebo ji odebere, když výběr obklopuje (vně i jako první a poslední znaky).
  `*` uvnitř `**` je kurzíva navíc, ne konec tučného. Stejné úpravy jsou v paletě („Formát: …“)
  a na zkratkách `format-*` (Ctrl+B, Ctrl+I, ostatní bez výchozí). Vypíná se
  `[toolbar] selection = false`.
- **Lišta poznámky** je v `config.toml`:

  ```toml
  [[toolbar.item]]
  label = "Úkol"
  insert = "- [ ] "          # nebo action = "table-insert", nebo open = "Poznámka#Nadpis"
  folder = "Projekty"        # volitelné: jen pro poznámky v této složce
  ```

  `action` jsou jména akcí z `[keys]`. Neznámá akce nebo chybná položka (žádný nebo víc příkazů,
  chybí `label`) se ohlásí ve stavovém řádku a přeskočí. Lišta je nad aktivním editorem. Bez
  položek není vidět.
- **Osnova** je druhý pohled pravého panelu (přepínač Odkazy | Osnova). Nadpisy dodá
  `Styler::headings` z `LineMarks::heading` a textu řádku bez skrytých značek (tedy jak je ukáže
  Live Preview). Aktuální sekce je zvýrazněná, klik přesune kurzor (`Action::GotoLine`).
- **Blok `toc`** má volby pluginů Table of Contents a Automatic Table of Contents: `title`,
  `minLevel`, `maxLevel` (0 = bez omezení) a `style: nestedList | nestedOrderedList`. V Live Preview
  a ve čtení si úvodní ohrada rezervuje výšku seznamu, ostatní řádky bloku se sbalí. Položky
  kreslí widget (`Decor::TocEntry`) a klik skočí na nadpis. Obsah se přepočítá po každém
  přebarvení. Hledání bloků i nadpisů je jeden průchod rozborem řádků a bez bloku `toc` se nic
  nepočítá.
- **Počet slov a znaků** (`samar_md::text_stats`) počítá slova podle Unicode (UAX #29) a znaky bez
  konců řádků, frontmatter se nepočítá. Výsledek se drží pro revizi textu. S výběrem stavový řádek
  ukazuje počty výběru. Vypíná se `[status] word-count = false`.

## Důsledky

- Lišta nad výběrem se při tažení myší ukáže už během výběru, protože aplikace neví, kdy tah
  skončí. Leží nad textem, takže výběr neruší.
- Obsah a osnova reagují okamžitě, ale vidí jen otevřenou poznámku. Obsah z jiné poznámky
  (embed `toc`) neumí.
- Lišta poznámky se v okně Nastavení objeví, až vznikne (ADR 0010). Formát v `config.toml` zůstane.
