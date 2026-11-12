# 0021: Dotazy na úkoly v `samar-query` nad úkoly z indexu v paměti, dialog úkolu přepisuje celý řádek

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

Issue 3.2 chce:
- index úkolů napříč vaultem,
- dialog pro vytvoření a úpravu úkolu s výběrem data z kalendáře,
- odložení úkolu a rychlé změny priority,
- blok `tasks` s dotazem (filtr, řazení, seskupení).

Úkoly už index ukládá (ADR 0020) a aplikace je po každé změně indexu drží v paměti kvůli
závislostem. Vaulty z Obsidianu používají bloky `tasks` pluginu Tasks a mají fungovat beze změny.

## Zvažované varianty

1. **Dotaz překládat do SQL** nad tabulkou `tasks`, nebo **vyhodnocovat v Rustu** nad úkoly,
   které aplikace už má v paměti. SQL nezná druh vlastního stavu (je v konfiguraci vaultu),
   relativní data ani blokování a každý blok by byl další dotaz na pozadí.
2. **Vlastní jazyk dotazu**, nebo **jazyk pluginu Tasks** (`not done`, `due before tomorrow`,
   `group by filename`…).
3. **Výsledek bloku jako vložený text** (jako embed), nebo **kreslený widgetem** jako blok `toc`
   s klikatelnými položkami.
4. **Dialog upravuje jen změněná pole v textu**, nebo **přepíše celý řádek** ze struktury polí.

## Rozhodnutí

- **Varianta 1b.** `samar_query::tasks` je čistá logika: `TaskQuery::parse` rozebere text bloku,
  `run` vrátí skupiny s indexy úkolů. Běží synchronně při sazbě nad `Arc<Vec<IndexedTask>>`
  z aplikace; po každé změně indexu se výsledky přepočítají.
- **Jazyk Tasks** (varianta 2b), anglicky: filtry `done`/`not done`, data (`due|scheduled|starts|
  done|created|cancelled|happens` + `before|after|on|on or before|on or after` + datum, `today`,
  `in two weeks`, `3 days ago`, `this|next|last week|month|year`, `next monday`), `has/no … date`,
  `priority is [above|below|not] …`, `description|path|filename|folder|root|heading|tag|status.name
  includes|does not include`, `is [not] recurring|blocked|blocking`, `has tags`, `has id`,
  `status.type is …`, `exclude sub-items`, spojování `AND`/`OR`/`NOT` se závorkami (nejvýše 64
  úrovní). Dále `sort by … [reverse]`, `group by … [reverse]`, `limit`, `limit groups`,
  `short mode`, `hide|show backlink|task count|<pole>`, `explain` a `{{query.file.path}}`.
  Neznámý řádek se ukáže jako chyba v bloku, ostatní pokyny platí. Volby vzhledu Tasks, které
  Samar nemá (`hide edit button`…), se tiše přijmou. Výchozí řazení: druh stavu, termín,
  priorita, cesta, řádek. Text se řadí podle české abecedy.
- **Kreslený výsledek** (varianta 3b): úvodní ohrada si rezervuje výšku, řádky dotazu se sbalí,
  widget kreslí skupiny, zaškrtávátka a text úkolu s odkazem (poznámka › nadpis). Klik na
  zaškrtávátko přepne úkol: ve stejné poznámce v editoru (jedno undo), v jiné přímo v souboru
  (rozpracované poznámky se nejdřív uloží, otevřené se znovu načtou), vždy jen když řádek pořád
  obsahuje stejný úkol. Klik na text otevře poznámku na řádku úkolu. Ve zdrojovém režimu je blok
  obyčejný kód.
- **Index** ukládá k úkolu nadpis sekce (`heading`, verze schématu 4) pro `group by heading`.
- **Dialog úkolu** (varianta 4b, `samar_md::TaskFields`): řádek se rozebere na pole a uloží se
  znovu v pořadí Tasks (popis, 🆔, ⛔, priorita, 🔁, ➕, 🛫, ⏳, 📅, ❌, ✅, `^blok`). Text za
  metadaty (typicky tagy) se přesune do popisu, aby se neztratil. Data jdou napsat nebo vybrat
  v měsíčním kalendáři (pondělí první, dnešek orámovaný), neplatné datum nebo pravidlo opakování
  se neuloží. Na řádku bez úkolu dialog vytvoří nový úkol (prázdný řádek nahradí, jinak vloží
  pod něj se stejným odsazením). Zkratka `task-edit` (Ctrl+Shift+T).
- **Odložení a priorita** jsou příkazy v paletě a `[keys]`: `task-postpone-day`,
  `task-postpone-week` posunou termín (jinak naplánování, jinak začátek) od pozdějšího z dneška
  a současného data; `task-priority-up`/`-down` posunou prioritu po stupních ⏬ 🔽 (žádná) 🔼 ⏫ 🔺;
  `task-toggle` (Ctrl+L) přepne stav úkolu na řádku kurzoru.

## Důsledky

- Bloky `tasks` z Obsidianu se zobrazí bez úprav; méně používané části jazyka Tasks (regulární
  výrazy, `urgency`, `filter by function`, globální dotaz) zatím chybí a ukážou se jako chyba.
- Dotaz běží při každé změně textu poznámky s blokem `tasks` nad všemi úkoly vaultu; u tisíců
  úkolů je to zlomek milisekundy na blok.
- Dialog normalizuje pořadí metadat v řádku, který uloží.
- Přepnutí úkolu v jiné poznámce je zápis souboru, ne undo v editoru.
