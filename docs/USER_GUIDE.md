# Uživatelská příručka

Samar je nativní Markdown poznámkový nástroj. Poznámky jsou obyčejné soubory `.md` ve složce (vaultu);
Samar je jen čte, hledá v nich a upravuje. Nic se neukládá do uzavřené databáze.

## První spuštění

```sh
cargo run --release -p samar-app            # nebo nainstalovaná binárka `samar`
```

Bez otevřeného vaultu ukáže Samar uvítací obrazovku:

- **Vytvořit nový vault** založí složku `~/samar` s poznámkou `Vítej.md` (základy a zkratky)
  a otevře ji. Existující složku nepřepíše, jen ji otevře.
- **Vytvořit vault jinde…** totéž ve složce podle výběru.
- **Otevřít existující složku…** pro složku s poznámkami, například vault z Obsidianu.
- **Prohlédnout ukázkový vault** rozbalí ukázky všech syntaxí do `~/.local/share/samar/ukazka`
  (upravené soubory při dalším otevření nepřepíše).
- **Vaulty z Obsidianu** (z `~/.config/obsidian/obsidian.json`, i Flatpak) a **nedávné** vaulty
  jdou otevřít jedním klikem.

Složka `.samar/` ve vaultu drží nastavení vaultu, šablony, historii verzí a záchranné kopie.
Index je mimo vault (`~/.cache/samar/vaults/`), takže ho synchronizace složky nepřenáší.
Ze Syncthingu nebo Nextcloudu jde vynechat ještě `.samar/history` a `.samar/rescue`.

Vault z Obsidianu se otevře beze změny. Ze souboru `.obsidian/app.json` se převezme složka příloh,
umístění nových poznámek a tvar nových odkazů (Nastavení → Soubory má přednost). Relativní
odkazy `[x](../složka/x.md)` fungují a přesun je opraví. Bloky Dataview se vykreslí bez přepsání
souboru (modul Deklarativní bloky): ` ```dataview ` umí `TABLE`/`LIST` (i `WITHOUT ID`), `FROM`,
`WHERE`, `SORT`, `GROUP BY` (s `key` a `rows`, např. `rows.file.link`), `FLATTEN` a `LIMIT`
v pořadí zápisu, ` ```dataviewjs ` funkce `dv.pages`, `dv.current`, `dv.page`, `dv.el`,
`dv.header`, `dv.paragraph`, `dv.list`, `dv.table`, `dv.fileLink` a `dv.container`. Co Samar
nemá (`TASK`, `CALENDAR`, jiné `dv.*`), ohlásí v bloku chybou. Příkazy Templateru
`<% … %>` Samar nevykonává, ukáže je jako kód.

## Základy

- **Horní lišta:** levý panel, zpět a vpřed, nová poznámka, hledání, příkazy, přepínač režimu
  (Zdroj / Live / Čtení, aktivní je zvýrazněný), rozdělení editoru, pravý panel a nastavení. Každé
  tlačítko má nápovědu se zkratkou.
- **Editační lišta** pod editorem: vrátit, znovu, tučně, kurzíva, nadpis, odrážka, úkol, odkaz, kód
  a tabulka. Obě lišty i plovoucí lišta nad výběrem jdou vypnout v Nastavení → Moduly.
- **Panely:** levý `Ctrl+Shift+B`, pravý `Ctrl+Shift+R`; rozdělení vpravo a dolů a zavření panelu
  jsou v liště a v paletě.
- **Nová poznámka** `Ctrl+N` nebo „+“ v hlavičce stromu: název se zadá v dialogu uprostřed okna
  (stejně přejmenování a potvrzení smazání). Kam se zakládá (kořen, složka aktivní poznámky, pevná
  složka), určuje Nastavení → Soubory.
- **Kontextové menu** pravým tlačítkem:
  - v editoru: schránka, „vložit jako prostý text“, vybrat vše, formátování;
  - na odkazu: otevřít, otevřít v novém tabu, kopírovat cíl;
  - na úkolu: upravit a přepnout stav;
  - v tabulce: řádky a sloupce;
  - ve stromu: nová poznámka a složka, přejmenovat, duplikovat, přesunout do…, kopírovat cestu,
    ukázat ve správci souborů, smazat.

  Menu zavře klik mimo nebo `Esc`.
- **Posuvník** vpravo v editoru jde táhnout i kliknout do dráhy; při tažení výběru k okraji se roluje.
- **Příkazová paleta** `Ctrl+P`: všechny příkazy, i ty bez zkratky. **Otevřít poznámku** `Ctrl+O`,
  **hledat v poznámkách** `Ctrl+Shift+F`, **nastavení** `Ctrl+,`.
- **Taby** (`Ctrl+Tab`, `Ctrl+W`, domovský tab `Ctrl+T`), **zpět a vpřed** v historii (`Alt+←`, `Alt+→`,
  boční tlačítka myši), **druhý panel** (`F6`). Každý tab si pamatuje kurzor, rolování a historii úprav.
- **Režimy editoru:** Live Preview (formátování se ukáže, značky zmizí mimo kurzor) a zdrojový režim,
  přepíná `Ctrl+E`; **režim čtení** `Ctrl+Shift+E`.
- **Hledat v poznámce** `Ctrl+F`, **nahradit** `Ctrl+H` (včetně regulárních výrazů).
- Poznámka se ukládá sama; změnu z jiného programu Samar zachytí, a při souběžné úpravě nabídne volbu.

## Psaní

- Formátování: `Ctrl+B` tučně, `Ctrl+I` kurzívou, zvýraznění `Alt+Shift+1…4`, tabulky, úkoly `- [ ]`,
  callouty `> [!note]`, kód v ohradách, `$$ vzorce $$`, diagramy ` ```mermaid `.
- **Odkazy** `[[Poznámka]]`, `[[Poznámka#Nadpis]]`, `[[Poznámka|popisek]]`; našeptávač při psaní `[[`.
  Přejmenování a přesun souboru aktualizují odkazy. **Embedy** `![[Poznámka]]` a obrázky.
- **Tagy** `#tag`, `#projekt/podtag` a **vlastnosti** ve frontmatteru (YAML); panely Osnova, Vlastnosti
  a Tagy jsou v pravém panelu.
- **Šablony**, **denní, týdenní a měsíční poznámky**, linter, historie verzí, sloučení a extrakce poznámek:
  v paletě příkazů.
- **Smazané a historie** (paleta): co je v koši z tohoto vaultu (na Androidu `.samar/trash`) jde
  obnovit nebo smazat natrvalo, „Vysypat…“ po potvrzení smaže vše. Smazanou poznámku jde obnovit
  i z historie verzí a u verzí poznámky ukázat rozdíl proti aktuálnímu textu. Historie jde
  s poznámkou při přejmenování; historie smazaných poznámek zmizí po „Držet dní“, celá historie
  má strop velikosti (Nastavení → Historie verzí).

## Úkoly

Řádky `- [ ] text 📅 2026-12-01 ⏫` jsou úkoly (termín, priorita, opakování). Příkaz „Úkoly“ otevře
seznam, kanban, kalendář a agendu; blok ` ```tasks ` v poznámce ukáže výsledek dotazu. Pomodoro a měření
času najdeš v pohledu „Čas“.

## Bloky v poznámkách

| Blok | K čemu |
|---|---|
| ` ```mermaid ` | diagramy (vývojový, sekvenční, třídní, ER, stavový, Gantt…), export do SVG a PNG |
| ` ```columns `, ` ```timeline `, ` ```statblock ` | sloupce, osa událostí, karta příšery |
| ` ```map ` | mapa poznámek se souřadnicemi (OpenStreetMap vyžaduje `map.network` v globálním nastavení) |
| ` ```samar-js ` | skript v JavaScriptu (QuickJS) s přístupem k poznámkám |
| ` ```jira ` | stav úkolů z Jiry (viz Integrace) |

Příklady všech bloků jsou ve `fixtures/vault/`.

## Pohledy

- **Graf** (`Ctrl+Shift+G`): graf odkazů, lokální graf a radar podle témat a priority.
- **Plátno, kresby, diagramy:** soubory `.canvas`, `.excalidraw(.md)` a `.drawio(.svg)` se otevřou
  jako taby; kreslí se nástroji v liště (výběr, obdélník, elipsa, čára, šipka, tužka, text), změny
  se ukládají hned a jdou vrátit. „Nové plátno“ a podobně: paleta příkazů.
- **Čtečka:** `.pdf` a `.epub`; anotace se ukládají do poznámky `<soubor>.anotace.md`.

## Integrace

Vše, co spouští program nebo sahá na internet, se zapíná **jen v globálním nastavení**
(`~/.config/samar/config.toml`), nikdy ve vaultu (cizí vault tak nemůže nic spustit):

- **AI agent:** panel „AI agent“ spustí Claude Code, Codex nebo OpenCode s vaultem jako pracovním adresářem;
  „AI: upravit výběr agentem…“ pošle vybraný text. Příkaz jde změnit (`agent.command`).
- **Jira:** `[jira] url`, `email`, `token`; blok ` ```jira ` s `key: PROJ-1` nebo `jql: …`.
- **Import médií:** tab „Média“, hledání seriálů, filmů, alb a her (`media-import.network`).
- **Synchronizace (WebDAV/Nextcloud):** `[sync] url`, `user`, `password`; „Synchronizovat vault teď“
  nebo po minutách. Konflikty se slučují po řádcích, jinak vznikne kopie „(konflikt …)“; obsah jde šifrovat.

## Nastavení a zkratky

- **Nastavení** (`Ctrl+,`) generuje UI ze schématu voleb; každý modul má svou sekci a jde vypnout.
- Dvě vrstvy: **globální** (`~/.config/samar/config.toml`, platí všude) a **vault** (`.samar/config.toml`).
  Volby, které spouští programy, sahají na síť nebo obsahují hesla, berou jen globální vrstvu.
- **Zkratky** se mění v sekci `[keys]` (název akce = zkratka, např. `graph-view = "Ctrl+Shift+G"`).
- **Téma:** AMOLED černá a zelená nebo Světlé, písma a barvy v sekci Vzhled (zapisuje se do
  `.samar/theme.toml`); ruční úprava souboru se projeví živě.
- **Editor:** odsazení Tabem (tabulátor nebo 2–8 mezer), šířka řádku, zalamování řádků a zpoždění
  automatického uložení. Po vypnutí **Zalamování řádků** (`[editor] wrap = false`) zůstanou dlouhé
  řádky, tabulky a bloky kódu na jednom řádku a editor roluje do strany: Shift+kolečko, vodorovný
  pohyb na touchpadu nebo posuvník u spodního okraje; kurzor se drží v zorném poli. Se zapnutým
  zalamováním se nezalamují jen tabulky a bloky kódu: širší než editor se posouvají do strany
  každý zvlášť (Shift+kolečko nebo vodorovný pohyb touchpadu nad nimi, tenký ukazatel polohy dole),
  ostatní text se zalamuje dál.
- **Seznamy** (lišta, pravidla editoru a šablon, stavy úkolů, rozšíření) se upravují jako TOML přímo v okně.
- **Vzhled, Editor a Soubory** v Nastavení: písmo a velikost UI i editoru, barvy a téma, šířka řádku,
  odsazení, interval ukládání, umístění nových poznámek a tvar odkazů (wikilink / Markdown).
- **Nápověda:** F1 otevře přehled zkratek, příkaz „Nápověda: uživatelská příručka“ tento text; „O aplikaci“ ukáže
  verzi, licenci a cesty ke konfiguraci.

## Když něco nefunguje

- Index poznámek je jen cache: příkaz palety „Sestavit index znovu“ ho zahodí a sestaví od nuly
  (stejně jako smazání `~/.cache/samar/vaults/<název vaultu>-…/`).
- Index vynechává složku šablon, složky `node_modules` a složky z volby „Vynechat z indexu“
  (Nastavení → Soubory, v `config.toml` `[index] exclude = "Export, Archiv/Staré"`). Z obří poznámky čte
  prvních 8 MiB. Graf pojmenovává uzly názvem souboru jako strom.
- Poznámka se neuloží: stavový řádek ukáže důvod (konflikt s diskem, práva).
- Hlášení a nápady: issues na GitHubu (`Luquas95/Samar`).
