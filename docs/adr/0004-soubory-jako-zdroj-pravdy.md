# 0004: Soubory `.md` jako zdroj pravdy, SQLite jen jako cache

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Poznámky musí být čitelné i bez Samaru a upravitelné jinými nástroji (editor, git, sync).
Zároveň potřebujeme rychlé hledání, backlinky a dotazy nad celým vaultem.

## Zvažované varianty

1. Databáze jako úložiště poznámek (Joplin, Notion)
2. Soubory `.md` + YAML frontmatter, bez indexu
3. Soubory `.md` + YAML frontmatter, SQLite index jako cache

## Rozhodnutí

Varianta 3. Index leží ve `vault/.samar/cache/index.sqlite` a dá se kdykoli smazat a znovu sestavit.

## Důsledky

- Žádný lock-in, vault funguje s Obsidianem, gitem i obyčejným editorem.
- Změny z jiných programů zachytí watcher a index se aktualizuje.
- Indexace musí být inkrementální (mtime + velikost), aby start zůstal rychlý.
- Data, která nejsou v souborech (např. stav UI), nesmí být nenahraditelná.
