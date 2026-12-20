# 0015: Barvy se v poznámce ukládají jako HTML značky, barvu tagu počítá aplikace, emoji jsou vestavěná data

- **Stav:** Přijato
- **Datum:** 2026-11-08

## Kontext

Issue 2.5 žádá barevné zvýraznění (Alt+Shift+1–4, jako Highlightr), barevný text (Colored Text),
barevné tagy s mícháním barev u vnořených (Colored Tags), poznámky pod čarou, komentáře `%% %%` a
emoji (výběr a doplňování po `:`). Zdrojem pravdy jsou `.md` soubory (ADR 0004) a vault se má dát
otevřít i v Obsidianu. Editor (ADR 0005, 0012) kreslí jeden `Buffer`, takže barva pozadí textu
v něm není atribut písma, ale překryv.

## Zvažované varianty

**Jak uložit barvu zvýraznění a textu**

1. **Vlastní syntaxe** (`{red}text{/red}`, `==red:text==`): krátká, ale nečitelná jinde a nekompatibilní
   s Highlightrem a Colored Text, které autor v Obsidianu už používá.
2. **HTML značky** `<mark style="background: #RRGGBBAA;">`, `<span style="color: #RRGGBB">`,
   `<font color="#RRGGBB">`: přesně to, co píší Highlightr a Colored Text; poznámky zůstanou čitelné
   v Obsidianu i na GitHubu.

**Jak určit barvu tagu**

1. **Tabulka tag → barva v `config.toml`**: uživatel musí každý tag obarvit ručně a tabulka zastarává.
2. **Barva z názvu**: stabilní otisk názvu dá odstín, každá úroveň vnořeného tagu přidá svůj podíl,
   výsledek se posune k bílé (tmavé pozadí) nebo černé (světlé) na kontrast WCAG AA (4,5 : 1).

**Odkud vzít emoji**

1. **Systémové písmo a seznam v kódu**: seznam by se musel psát a udržovat ručně.
2. **Crate `emojis`** (MIT OR Apache-2.0, data z Unicode CLDR a gemoji): úplný seznam, krátké názvy
   (`:smile:`), popisy, bez sítě.

## Rozhodnutí

- **HTML značky** pro barevné zvýraznění a barevný text. `==zvýraznění==` zůstává a má barvu
  `[formatting] default-highlight` z `[highlight]` v `theme.toml` (výchozí `yellow`). Rozbor je v
  `samar-md` (`LineMarks::fills` a `tints`), úprava výběru je čistá funkce `samar_md::decorate`,
  která vrací jednu úpravu textu (jedno undo). Značky musí být celé na jednom řádku; výběr přes víc
  řádků se obalí po řádcích.
- **Podbarvení kreslí widget** jako překryv pod sazbou podle poloh glyfů (`EditorState::fill_rects`),
  stejně jako výběr a shody hledání. Barva písma na podbarvení se volí černá nebo bílá podle
  kontrastu proti podbarvení smíchanému s pozadím.
- **Zkratky** Alt+Shift+1–4 (zelená, oranžová, červená, fialová) a Alt+Shift+- jsou akce
  `highlight-1` až `highlight-4` a `highlight-remove` v `[keys]`. Číslice se na českém rozložení píší
  přes Shift, takže se klávesa pozná podle fyzické klávesy (`editor_view::format_key`).
- **Barva tagu** se počítá v `samar-theme` (`tag_color`): FNV-1a otisk cesty každé úrovně, vážený
  průměr (hlubší úrovně mají větší váhu), pak `ensure_contrast`. Vypíná se `[formatting] colored-tags`.
- **Poznámky pod čarou**: odkaz `[^id]` se v Live Preview zobrazí jako malé `id` barvou odkazů,
  Ctrl+klik (ve čtení prostý klik) skočí na definici a z definice na první odkaz. Číslování ani
  sazba pod čarou se nedělá, definice zůstávají tam, kde jsou napsané.
- **Komentáře** `%% %% ` jsou ve zdroji a Live Preview tlumené, v režimu čtení zmizí (i řádek, který
  je celý komentář). Index ignoruje odkazy a tagy uvnitř komentářů.
- **Emoji** z crate `emojis`: doplňování po `:` a dvou znacích (`:smi`) a příkaz „Vložit emoji…“ v
  paletě (Ctrl+Shift+J). Vkládá se znak, ne `:kód:`. Hledá se anglicky. Vypíná se
  `[formatting] emoji-completion`.

## Důsledky

- Poznámky s barvami jsou přenositelné; nevýhodou je delší zápis. V Live Preview se značky skryjí,
  takže to autor nevidí.
- Vnořené stejné značky (`<mark>` v `<mark>`) se při úpravě berou jako jedna, nejvnější.
- Barvy tagů se mění s pozadím tématu, ale ne s pořadím tagů ve vaultu, takže zůstávají stabilní.
- Seznam emoji roste s verzemi Unicode jen aktualizací crate; české názvy nejsou.
- Závislost `emojis` přidává asi 300 kB do binárky.

## Doplněk 2026-12-20

Výchozí zkratky zvýraznění jsou **Ctrl+Alt+1–4** a **Ctrl+Alt+-** (dříve Alt+Shift+1–4
a Alt+Shift+-, issue #288, nález UX-05). Alt+Shift na Linuxu běžně přepíná rozložení klávesnice,
takže stisk zkratky zároveň přepnul jazyk. Ze stejného důvodu se změnily i jiné výchozí zkratky
kolidující se systémem: `tasks-view` je Ctrl+Alt+U (Ctrl+Shift+U je v IBus a GTK zadávání znaku
Unicode) a `fold-toggle` Ctrl+Alt+F (Alt+F otevírá menu). Zkratky převzaté z Obsidianu zůstaly.
Kdo má zkratku přepsanou v `[keys]`, toho se změna netýká. Fyzickou klávesu určuje
`app::keys::shortcut_key` pro každou zkratku s Ctrl nebo Alt, nejen pro Alt+Shift; AltGr
zkratku nespustí.
