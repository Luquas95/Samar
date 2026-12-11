# Integrace

Fáze 9: AI agent, blok `jira` a import médií. Všechno, co spouští program nebo sahá na síť,
se zapíná **jen v globálním nastavení** (`~/.config/samar/config.toml`), nikdy ve vaultu.

## Blok Jira

Jeden úkol podle klíče:

```jira
key: PROJ-12
```

Výsledek dotazu JQL (nejvýš 50 úkolů):

```jira
jql: project = PROJ AND status != Done ORDER BY updated DESC
max: 10
```

Bez přihlášení v globálním nastavení (`[jira] url`, `email`, `token`) blok ukáže, co chybí.

## AI agent

Příkaz „AI agent: panel“ otevře tab Agent. „AI: upravit výběr agentem…“ pošle vybraný text
a odpověď jde vložit za kurzor, nebo místo výběru. Příkaz agenta se mění v nastavení
(`agent.command`, např. `claude -p --permission-mode acceptEdits {prompt}`).

## Média

Příkaz „Import médií“ hledá seriály (TVmaze), filmy (Wikidata), alba (iTunes) a hry (Steam) a vytvoří
poznámku, třeba `Média/Seriály/Dark.md`. Hledání se povoluje volbou `media-import.network`.

## Synchronizace

Příkaz „Synchronizovat vault (WebDAV) teď“ srovná vault s Nextcloudem. Adresa, uživatel a heslo
aplikace se zadávají **jen v globálním nastavení** (`[sync] url`, `user`, `password`). Při změně téhož
souboru na obou stranách se text sloučí po řádcích; když to nejde, vzdálená verze se uloží vedle jako
`název (konflikt datum).md`. Šifrování obsahu zapíná `sync.encrypt` s heslem `sync.passphrase`.
