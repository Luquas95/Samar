# Architecture Decision Records

Zásadní rozhodnutí o architektuře Samaru. Formát vychází z [MADR](https://adr.github.io/madr/).

| # | Rozhodnutí | Stav |
|---|---|---|
| [0001](0001-zaznamenavat-rozhodnuti-v-adr.md) | Zaznamenávat rozhodnutí v ADR | Přijato |
| [0002](0002-rust-a-nativni-aplikace.md) | Rust a nativní aplikace | Přijato |
| [0003](0003-iced-jako-ui-framework.md) | Iced jako UI framework | Přijato |
| [0004](0004-soubory-jako-zdroj-pravdy.md) | Soubory `.md` jako zdroj pravdy, SQLite jen jako cache | Přijato |
| [0005](0005-vlastni-editor.md) | Vlastní editor místo hotové komponenty | Přijato |
| [0006](0006-quickjs-a-wasm.md) | QuickJS pro skripty, Wasm pro rozšíření | Přijato |
| [0007](0007-nativni-mermaid.md) | Nativní renderer mermaid | Přijato |
| [0008](0008-licence.md) | Licence MIT OR Apache-2.0 | Přijato |
| [0009](0009-vestavene-moduly.md) | Vestavěné vypínatelné moduly místo pluginů | Přijato |
| [0010](0010-nastaveni.md) | Nastavení: `config.toml` + generovaný panel | Přijato |
| [0011](0011-ikony-a-barvy-ve-stromu.md) | Ikony a barvy ve stromu souborů v `.samar/tree.toml` | Přijato |
| [0012](0012-live-preview-atributy-radku.md) | Live Preview skrývá syntaxi atributy řádku v jedné sazbě | Přijato |
| [0013](0013-rezim-poznamky-cteni-a-current-view.md) | Režim je vlastnost poznámky; čtení je Live Preview bez zdroje a bez psaní | Přijato |
| [0014](0014-odkazy-dotazy-na-pozadi-a-popupy.md) | Odkazy se rozpoznávají v indexu na pozadí, nabídky a náhledy jsou popupy přes editor | Přijato |
| [0015](0015-formatovani-html-znacky-barvy-tagu-a-emoji.md) | Barvy se v poznámce ukládají jako HTML značky, barvu tagu počítá aplikace, emoji jsou vestavěná data | Přijato |
| [0016](0016-zvyrazneni-kodu-syntect.md) | Zvýraznění kódu přes syntect po řádcích, barvy z palety motivu, ini/toml/env vlastním lexerem | Přijato |
| [0017](0017-tabulky-v-sazbe-a-advanced-tables.md) | Tabulky zůstávají textem v sazbě, sloupce zarovnává mezera za svislicí; úpravy a vzorce jako Advanced Tables | Přijato |
| [0018](0018-listy-osnova-a-obsah.md) | Lišta nad výběrem jako popup, lišta poznámky v `config.toml`, osnova a blok `toc` z rozboru řádků | Přijato |
| [0019](0019-vlastnosti-tagy-a-poznamky-slozek.md) | Editor vlastností přepisuje jen řádky klíče, typy v `types.toml`, tagy se přejmenovávají v souborech, poznámka složky uvnitř složky | Přijato |
| [0020](0020-syntaxe-ukolu-stavy-opakovani-zavislosti.md) | Úkoly v syntaxi Tasks, stavy z `[tasks]`, opakování přes chrono, závislosti z indexu | Přijato |
| [0021](0021-dotazy-na-ukoly-a-dialog-ukolu.md) | Dotazy na úkoly v `samar-query` nad úkoly z indexu v paměti, dialog úkolu přepisuje celý řádek | Přijato |
| [0022](0022-pohledy-na-ukoly-a-nastenka-kanban.md) | Pohledy na úkoly v tabu „Úkoly“ nad úkoly z indexu, nástěnka Kanban jako zobrazení poznámky | Přijato |
| [0023](0023-pomodoro-a-mereni-casu.md) | Pomodoro v aplikaci, měření času u úkolů v `.samar/timelog.toml` | Přijato |
| [0024](0024-registr-modulu.md) | Registr modulů: čistá registrace, zapnutí v `[modules]`, Cargo feature na modul | Přijato |
| [0025](0025-schema-nastaveni-vrstvy-a-migrace.md) | Schéma nastavení v Rustu, dvě vrstvy `config.toml`, migrace přejmenovaných klíčů | Přijato |
| [0026](0026-sablony-dvoufazove-vyplneni-a-quickjs.md) | Šablony se vyplňují ve dvou fázích, JS v šabloně běží v QuickJS, šablona podle složky v `[[templates.rule]]` | Přijato |
| [0027](0027-denni-tydenni-a-mesicni-poznamky-kalendar.md) | Denní, týdenní a měsíční poznámky = složka + datum ve formátu moment.js + šablona; kalendář v pravém panelu | Přijato |
| [0028](0028-udrzba-linter-historie-skladani-vlastnosti-import.md) | Údržba: Linter při Ctrl+S, historie verzí v `.samar/history`, skládání poznámek, hromadné vlastnosti a import přes šablony | Přijato |
| [0029](0029-bloky-samar-js-quickjs.md) | Bloky `samar-js`: ES modul v QuickJS nad snímkem dat z indexu, výsledky počítá aplikace | Přijato |
| [0030](0030-ui-prvky-skriptu.md) | UI prvky skriptů: popis uzlů z JS, pevné výšky, kresba dekoracemi editoru, grafy přes tiny-skia, tlačítka znovuspuštěním skriptu | Přijato |
| [0031](0031-deklarativni-bloky.md) | Deklarativní bloky se překládají na JS a běží jako `samar-js`; výrazy jsou JS-like | Přijato |
| [0032](0032-wasm-rozsireni.md) | Wasm rozšíření: komponenty podle WIT `samar:api` ve wasmtime, oprávnění v `config.toml`, bloky vracejí uzly jako `samar-js` | Přijato |
| [0033](0033-matematika-typst-a-mitex.md) | Matematika: LaTeX se převádí `mitex` na typst, sází ho `typst` a vykreslí se do obrázku | Přijato |
| [0034](0034-mermaid-scena-a-iced-canvas.md) | Mermaid: vlastní parser a layout, scéna kreslená přes Iced canvas, export SVG a PNG | Přijato |
| [0035](0035-bloky-sloupce-osa-statblock-a-mapy.md) | Bloky `columns`, `timeline`, `statblock` a `map`; dlaždice OSM jen se svolením a přes `ureq` | Přijato |
| [0036](0036-graf-odkazu-a-radar.md) | Graf odkazů a radar: čistá crate `samar-graph`, silové rozložení s mřížkou, kreslení přes Iced canvas | Přijato |
| [0037](0037-platno-kresby-diagramy-a-ctecka.md) | Plátno, kresby a diagramy jako dokumenty ve vaultu; čtečka PDF a EPUB s anotacemi v Markdownu | Přijato |
| [0038](0038-integrace-agent-jira-media.md) | Integrace: AI agent jako podproces, blok Jira a import médií, vše jen s globálním povolením | Přijato |
| [0039](0039-android-dotyk-a-kompaktni-rozlozeni.md) | Android: dotykové ovládání editoru a kompaktní rozložení; stav sestavení pro telefon | Přijato (sestavení APK tehdy ne; vyřešilo 0041, viz doplněk) |
| [0040](0040-synchronizace-webdav.md) | Synchronizace vaultu přes WebDAV: plán podle hashů, 3-way merge, vlastní klient HTTP, šifrování | Přijato |
| [0041](0041-android-sestaveni.md) | Android: sestavení APK, úpravy závislostí a omezení | Přijato (`NativeActivity` nahradila GameActivity podle 0042; po vydání verze v Kotlinu ji nahradí 0051) |
| [0042](0042-android-ime.md) | Android: vstup přes IME (diakritika, návrhy, diktování) | Přijato (po vydání verze v Kotlinu ji nahradí 0051) |
| [0043](0043-konce-radku-a-bom.md) | Konce řádků CRLF a BOM: normalizace při čtení, zachování při uložení | Přijato |
| [0044](0044-prilohy-schranka-a-pretazeni.md) | Přílohy: obrázek ze schránky přes `wl-paste`, přetažení souborů úpravou winitu na Waylandu | Přijato |
| [0045](0045-pravopis-hunspell-skladani-a-zoom.md) | Kontrola pravopisu přes systémový Hunspell, skládání nadpisů a seznamů, zoom textu | Přijato |
| [0046](0046-export-pdf-html-a-tisk.md) | Export poznámky do PDF a HTML přes typst a pulldown-cmark, tisk přes PDF | Přijato |
| [0047](0047-bezpecnost-synchronizace-a-klicenka.md) | Bezpečnost synchronizace: nečitelné soubory, potvrzení mazání, plán a hesla v klíčence | Přijato |
| [0048](0048-hromadne-operace-nahled-a-vraceni.md) | Hromadné operace: plán, náhled, atomický zápis a vrácení | Přijato |
| [0049](0049-zachranne-kopie-a-ukonceni.md) | Záchranné kopie neuloženého textu, ukončení signálem a pád | Přijato |
| [0050](0050-kompatibilita-s-obsidianem-a-cache-mimo-vault.md) | Kompatibilita s vaultem z Obsidianu a cache mimo vault | Přijato |
| [0051](0051-android-kotlin-nad-jadrem-v-rustu.md) | Android: rozhraní v Kotlinu nad jádrem v Rustu | Přijato |
| [0052](0052-bloky-dataview-a-templater.md) | Bloky Dataview z Obsidianu a Templater | Přijato |
| [0053](0053-vodorovny-posun-tabulek-a-kodu.md) | Vodorovný posun jednotlivých tabulek a bloků kódu | Přijato |
| [0054](0054-linter-podle-markdownlint.md) | Linter podle markdownlint | Přijato |
| [0055](0055-android-editor-nad-edittext.md) | Android: editor nad platformním `EditText` se zvýrazněním jen viditelné části | Navrženo |
| [0056](0056-bubliny-s-popisem.md) | Bublina s popisem u každého ovládacího prvku | Přijato |
| [0057](0057-temata-jako-data-pismo-ikony-pohyb.md) | Témata jako data, přibalené písmo a ikony, zásady pohybu | Navrženo |
| [0058](0058-plocha-domu-z-widgetu.md) | Plocha Domů z widgetů: soubor ve vaultu, mřížka a rozhraní widgetu | Navrženo |

## Jak přidat ADR

1. Zkopíruj [šablonu](0000-sablona.md) jako `NNNN-kratky-nazev.md` (další volné číslo).
2. Vyplň kontext, varianty, rozhodnutí a důsledky. Stav nastav na **Navrženo**.
3. Přidej řádek do tabulky výše a pošli v PR spolu se změnou, které se týká.
4. Po schválení změň stav na **Přijato**.

Přijaté ADR se nepřepisují. Když se rozhodnutí změní, vznikne nové ADR a staré dostane stav
**Nahrazeno [NNNN]**. Když se změní jen detail (cesta, počet, název) nebo rozhodnutí předběhl
kód, dostane ADR na konci datovaný oddíl **Doplněk RRRR-MM-DD** s tím, co dnes platí.
