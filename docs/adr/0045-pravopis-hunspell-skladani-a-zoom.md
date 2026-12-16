# 0045: Kontrola pravopisu přes systémový Hunspell, skládání nadpisů a seznamů, zoom textu

- **Stav:** Přijato (2026-12-16)
- **Datum:** 2026-12-16
- **Souvisí:** [0009](0009-vestavene-moduly.md), [0012](0012-live-preview-atributy-radku.md), issue #218

## Kontext

Obsidian umí tři věci, které Samaru chyběly (#218): kontrolu pravopisu, skládání nadpisů
a položek seznamu a zoom textu. Podle ADR 0009 má být každá z nich vypínatelný modul.

U pravopisu rozhoduje licence. Knihovny pro Rust:

- `hunspell-rs` a `hunspell-sys` linkují Hunspell (MPL/LGPL/GPL, tři licence).
- `spellbook` (čistý Rust, formát Hunspellu) má MPL-2.0.
- `zspell` má GPL.

Slovníky (cs_CZ, en_US z LibreOffice) mají GPL, LGPL nebo MPL. Podle CLAUDE.md jde nic z toho
přibalit jen po konzultaci.

## Rozhodnutí

1. **Pravopis:** Samar spustí `hunspell -a` nainstalovaný v systému jako samostatný proces, jako
   `wl-paste` v ADR 0044. Pošle mu text poznámky a z protokolu Ispellu přečte neznámá slova
   s návrhy. Nic se nelinkuje ani nepřibaluje, licence programu a slovníků se Samaru netýkají.
   - Jazyky jsou volba `spellcheck.languages` (výchozí `cs_CZ, en_US`): slovo je správně, když
     ho zná kterýkoli slovník.
   - Vlastní slova jsou v osobním slovníku `.samar/slovnik.txt` (`-p`, slovo na řádek).
   - Kontroluje se jen viditelný text: kód, odkazy, tagy, značky, komentáře, frontmatter a bloky
     kódu se nahradí mezerami se stejným počtem bajtů, takže pozice z Hunspellu sedí na řádky
     editoru.
   - Kontrola běží na pozadí, hned po otevření poznámky a pak vždy, když se text přestane měnit
     (po automatickém uložení). Výsledek pro jiný text se zahodí.
   - Mezitím se kreslí jen podtržení, jejichž slovo na místě pořád je.
   - Návrhy a „Přidat do slovníku“ jsou v kontextovém menu.
   - Bez Hunspellu nebo slovníku se jednou ukáže hláška, co nainstalovat. Na Androidu Hunspell
     není a modul nic nedělá.
2. **Skládání:**
   - Sbalit jde nadpis (do dalšího nadpisu stejné nebo vyšší úrovně) a položku seznamu (víc
     odsazené řádky pod ní).
   - Skryté řádky mají v sazbě skoro nulovou výšku (jako sbalený callout, ADR 0012). Funguje to
     ve všech režimech.
   - Ovládání:
     - příkaz `fold-toggle` (Alt+F) sbalí nebo rozbalí nadpis či položku na řádku kurzoru, nebo
       sekci, ve které kurzor je;
     - `fold-all` a `unfold-all`;
     - položka v kontextovém menu;
     - klik na `⋯` za sbaleným řádkem.
   - Kurzor nebo výběr ve skrytém řádku sbalení zruší.
   - Sbalení platí do zavření poznámky a neukládá se.
3. **Zoom:**
   - Ctrl+kolečko nad editorem, Ctrl+= (i Ctrl++), Ctrl+- a Ctrl+0 mění velikost písma všech
     editorů jako násobek velikosti z tématu (0,5–3,0, krok 0,1).
   - Rozhraní aplikace se nemění.
   - Zoom platí do konce běhu; trvalá velikost je v tématu.
4. Všechno jsou moduly `spellcheck`, `folding` a `zoom` se stejnojmennými Cargo features.

## Důsledky

- Pravopis potřebuje balíky `hunspell` a slovníky (`hunspell-cs`, `hunspell-en_us`). Bez nich
  modul jen ohlásí, co chybí.
- Spuštění Hunspellu stojí čas načtení slovníku (desítky až stovky ms). Proto se nekontroluje
  při každém stisku, ale po uložení.
- Odkazy (i text Markdown odkazu) a tagy se nekontrolují, aby názvy poznámek nebyly chybou.
- Skládání se neukládá do souboru ani mezi spuštěními (Obsidian si ho pamatuje). To je
  navazující práce, pokud bude potřeba.
