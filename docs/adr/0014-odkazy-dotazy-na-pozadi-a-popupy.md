# 0014: Odkazy se rozpoznávají v indexu na pozadí, nabídky a náhledy jsou popupy přes editor

- **Stav:** Přijato
- **Datum:** 2026-11-07

## Kontext

Issue 2.4 žádá doplňování `[[`, aliasy, embedy poznámek a sekcí, náhled po najetí, panel zpětných a
odchozích odkazů, nepropojené zmínky a Ctrl+klik. Cíl odkazu se řídí pravidly indexu (přesná cesta,
krátký název, alias z frontmatteru, ADR 0004), takže ho UI nesmí rozpoznávat po svém. Index běží na
vlastním vlákně a UI vlákno na něj nesmí čekat. Editor (ADR 0005, 0012) kreslí jedním `Bufferem` a
nemá vestavěné překryvy.

## Zvažované varianty

1. **Rozpoznání cíle v UI**: seznam poznámek z `Workspace` a vlastní pravidla. Rychlé, ale dvě sady
   pravidel (aliasy by UI neznalo) a při změně pravidel indexu by se rozešly.
2. **Synchronní dotazy do indexu z UI vlákna**: jedno místo pravdy, ale první synchronizace nebo
   dlouhý fulltext (nepropojené zmínky) by zamrzly okno.
3. **Dotazy přes vlákno indexu s odpovědí jako událostí**: jedno místo pravdy a UI neblokuje; odpověď
   je asynchronní.

## Rozhodnutí

Varianta 3.

- `Indexer::lookup(id, Lookup)` pošle dotaz (odchozí odkazy, zpětné odkazy, nepropojené zmínky,
  návrhy cílů, nadpisy a bloky, úryvek, rozpoznání cíle) a odpověď se vrátí jako
  `IndexEvent::Answered { id, answer }`. Dotazy se vyřizují v pořadí a před případnou synchronizací
  ve frontě. Aplikace si k `id` pamatuje, co s odpovědí (`Pending`); odpověď na zastaralý dotaz
  (jiné `id`) zahodí.
- Dotazy nad odkazy jsou v `samar-index` (`links.rs`) a pomocné čtení textu (odkaz na pozici,
  kontext doplňování, rozsah sekce a bloku) v `samar-md` (`links.rs`). Obsah úryvků, nadpisy a bloky
  se čtou ze souboru, index je neukládá, takže se schéma nemění.
- Ctrl+klik na odkaz otevře cíl v novém tabu, v režimu čtení otevře odkaz i prostý klik; Ctrl+klik
  mimo odkaz dál přidává kurzor. Editor jen ohlásí `LinkRequest`, otevírání poznámky řídí aplikace.
- Doplňování, náhled a embedy nepotřebují nový typ widgetu: nabídka a náhled jsou obyčejné prvky
  Icedu ve `stack!` nad editorem, umístěné podle `EditorState::cursor_rect` (nabídka) a bodu
  najetí (náhled). Dokud je nabídka vidět, editor nechá šipky, Enter, Tab a Escape aplikaci
  (`EditorState::set_intercepts_keys`).
- Embed poznámky (`![[Poznámka#Nadpis]]` samostatně na řádku) se vykreslí jako panel: zdrojový
  řádek je skrytý a rezervuje výšku podle počtu řádků obsahu (`Styler::embed_view`), obsah dodá
  index. Panel je zjednodušený text (nadpisy tučně, bez značek, zalomený, nejvýš 14 řádků), ne plně
  vykreslený Markdown.
- Náhled po najetí se časuje ve widgetu (`Shell::request_redraw_at`) a řídí ho `[links] preview`
  a `preview-delay` v `config.toml`.

## Důsledky

- Doplňování, náhled a embedy se mírně opozdí o dobu dotazu; dokud odpověď nepřijde, ukáže se
  předchozí nabídka, resp. panel s názvem.
- Embed vloží do panelu zjednodušený text. Plné vykreslení Markdownu (tabulky, kód, obrázky,
  vnořené embedy) v embedu je budoucí práce, nová syntaxe se v embedu zatím ukáže jako text.
- Panel odkazů se po každé změně indexu ptá znovu; u velkých vaultů je nejdražší hledání zmínek
  (omezeno na 200 kandidátů z fulltextu).
- Nepropojené zmínky hledají celá slova bez ohledu na velikost písmen a přeskakují zmínky uvnitř
  odkazů a poznámky, které už na cíl odkazují.

## Doplněk (2026-12, UX-07)

- V Live Preview otevře vykreslený odkaz i prostý klik, ne jen Ctrl+klik. Platí jen mimo řádek
  s kurzorem (tam je vidět zdroj a klik patří úpravám) a jen na vykresleném textu odkazu, ne na
  prázdném místě vedle. Úprava zdroje odkazu jde kurzorem z klávesnice nebo klikem vedle odkazu.
  Ctrl+klik dál otevírá v novém tabu, Ctrl+klik mimo odkaz přidává kurzor.
- Nabídka doplňování `[[` se otevře jen po úpravě textu, ne po přesunu kurzoru klikem nebo
  šipkami do existujícího odkazu. Otevřenou nabídku pohyb kurzoru dál přepočítá nebo zavře.
