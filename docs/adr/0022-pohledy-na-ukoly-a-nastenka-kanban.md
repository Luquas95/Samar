# 0022: Pohledy na úkoly v tabu „Úkoly“ nad úkoly z indexu, nástěnka Kanban jako zobrazení poznámky

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

Issue 3.3 chce pohledy na úkoly celého vaultu: seznam, kanban (sloupce podle stavu, tagu nebo
nadpisu) s přetahováním, kanban nad `.md` souborem (plugin Kanban), kalendář (měsíc a týden)
a agendu (dnes, zítra, týden, po termínu). Cíl fáze 3: všechny úkoly vidět na jednom místě
a spravovat je v kanbanu i v kalendáři.

Úkoly vaultu už aplikace drží v paměti (ADR 0020, 0021) a umí je dotazovat (`samar-query`).
Soubory jsou zdroj pravdy (ADR 0004) a nástěnky z Obsidianu mají fungovat beze změny.

## Zvažované varianty

1. **Kde pohledy žijí:** vlastní okno, pravý panel, nebo **tab v editoru** vedle poznámek.
2. **Co mění přetažení v kanbanu úkolů:** jen pořadí (uložené mimo poznámky), nebo **vlastnost
   úkolu podle sloupce** (stav, tag, nadpis sekce) zapsaná do poznámky.
3. **Nástěnka nad souborem:** vlastní formát, nebo **formát pluginu Kanban** (sloupce `##`, karty
   `- [ ]`, `**Complete**`, archiv za `***`, nastavení v `%% kanban:settings %%`); úpravy
   **serializací celé nástěnky**, nebo **po řádcích**.

## Rozhodnutí

- **Tab „Úkoly“** (varianta 1c): pseudo-cesta `:úkoly` jako domovský tab, otevírá ho paleta
  „Úkoly: seznam, kanban, kalendář a agenda“ a zkratka `tasks-view` (Ctrl+Shift+U). Přepínač
  Seznam | Kanban | Kalendář | Agenda a filtr v jazyce dotazů Tasks (pokyny oddělené `;`,
  výchozí `not done`). Data jsou úkoly z indexu, úpravy se zapisují přímo do poznámek
  (`Workspace::edit_task_in_file`: kontrola, že řádek pořád obsahuje stejný úkol, uložení
  rozpracovaných a znovunačtení otevřených poznámek). Pohled se obnoví po přeindexování.
- **Karty:** zaškrtávátko přepne stav, klik na text otevře poznámku na řádku úkolu, tažení
  přesune kartu. Seznam respektuje `group by` a `sort by` z filtru.
- **Kanban úkolů** (varianta 2b): sloupce podle stavu (k udělání, rozpracováno, hotovo, zrušeno
  + další stavy úkolů), podle tagu (úkol s více tagy je ve více sloupcích; přetažení vymění tag
  sloupce, ze kterého karta jde) nebo podle nadpisu (přetažení přesune úkol i s podřízenými řádky
  na konec sekce stejnojmenného nadpisu ve stejné poznámce; jinde nadpis není = upozornění).
- **Kalendář:** měsíc (6 × 7 dní, kompaktní karty) a týden; úkol leží u termínu, jinak
  naplánování, jinak začátku. Přetažení na jiný den nastaví termín (`📅`).
- **Agenda:** otevřené úkoly v sekcích Po termínu, Dnes, Zítra a Příštích 7 dní podle termínu,
  jinak naplánování (naplánované v minulosti patří na dnešek, začátek do agendy nepatří).
- **Nástěnka Kanban** (varianta 3b, po řádcích): poznámka s `kanban-plugin` ve frontmatteru se
  v aktivním panelu ukáže jako nástěnka místo editoru. Karty jde přetáhnout mezi sloupci i v rámci
  sloupce (čára ukazuje místo vložení), zaškrtnout, přidat; sloupce přidat. Přesun do sloupce
  `**Complete**` kartu zaškrtne, ven z něj odškrtne. `samar_md::kanban` mění jen dotčené řádky,
  archiv a nastavení pluginu zůstávají. Každá úprava je jedna změna textu editoru (undo,
  automatické uložení). „Zobrazit Markdown“ ukáže zdroj, lišta nad ním vrátí nástěnku.

## Důsledky

- Všechny úkoly vaultu jsou na jednom místě a jdou spravovat v kanbanu i v kalendáři.
- Pořadí karet v kanbanu úkolů se neukládá (řadí filtr); pořadí na nástěnce nad souborem ano.
- Přetažení v pohledech je zápis souboru, ne undo v editoru.
- Nástěnka se ukazuje jen v aktivním panelu; druhý panel ukazuje zdroj.
