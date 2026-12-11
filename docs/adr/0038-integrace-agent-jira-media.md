# 0038: Integrace: AI agent jako podproces, blok Jira a import médií, vše jen s globálním povolením

- **Stav:** Přijato
- **Datum:** 2026-11-26

## Kontext

Fáze 9 nahrazuje pluginy Claudian, Copilot, Text Generator, Jira Issue a Media DB. Všechny se dotýkají
vnějšího světa: spouští programy, posílají přihlašovací údaje nebo se připojují k internetu. Vault přitom
může být cizí nebo synchronizovaný, jeho `config.toml` proto není důvěryhodný (ADR 0035).

## Zvažované varianty

1. **Agent:** vestavěný klient API (klíč v aplikaci), nebo **spuštění nainstalovaného CLI** (Claude Code,
   Codex, OpenCode) s vaultem jako pracovním adresářem. CLI už má vlastní přihlášení, nástroje a oprávnění.
2. **Spuštění:** přes shell, nebo **přímo s argumenty** (prompt je jeden argument, žádná injekce příkazů).
3. **Jira:** vestavěný blok, nebo Wasm rozšíření (ADR 0013). Zvoleno vestavěné (jednodušší nasazení, jeden dotaz).
4. **Média:** TMDB, OMDb, RAWG (potřebují klíč), nebo služby **bez klíče**: TVmaze, iTunes Search, Steam.

## Rozhodnutí

- **`samar-integrations`** (bez UI): `agent` (šablona příkazu → `Invocation`, `Run` s výstupem sbíraným na pozadí,
  zastavení, čištění odpovědi), `jira` (blok `key`/`jql`/`max`, adresy, parsování, `fetch` s Basic auth),
  `media` (adresy a parsery TVmaze, Wikidata, iTunes, Steam, zápis poznámky s frontmatterem), společné `http`
  (jen `https`, limit 2 MB, 15 s, tajné hodnoty se z chyb maskují).
- **Globální povolení:** příkaz agenta (`agent.command`), přihlášení k Jiře (`jira.url`, `jira.email`,
  `jira.token`) a síť médií (`media-import.network`) se berou **jen z globálního nastavení**; hodnota z `config.toml`
  vaultu se ignoruje. Bez nich se nic nespustí ani nestáhne a uživatel dostane vysvětlení.
- **Důvěra ve vault:** agent spuštěný ve vaultu načte jeho konfiguraci (hooky, MCP). Obsahuje-li vault
  `.claude`, `.codex`, `.opencode`, `opencode.json(c)` nebo `.mcp.json`, agent se **nespustí**, dokud uživatel
  globálně nezapne `agent.trust-vault-config`. Soubory s pokyny (`AGENTS.md`, `CLAUDE.md`) se nehlídají.
- **Agent v aplikaci** (`app/integrations.rs`, `integrations_view.rs`): tab `:agent` s historií zadání a odpovědí,
  výběrem agenta, zastavením, vložením odpovědi za kurzor a „Nahradit výběr“. Příkaz „AI: upravit výběr agentem…“
  (Text Generator) předá agentovi vybraný text a pokyn. Výstup se čte časovačem 150 ms jen při běhu.
  Výchozí příkazy: `claude -p {prompt}`, `codex exec {prompt}`, `opencode run {prompt}`.
- **Jira:** blok ` ```jira ` je jazyk modulu `jira` (závisí na `scripts`); dotaz běží na pozadí, výsledek je tabulka
  (klíč, shrnutí, stav, řešitel, priorita) v paměti do příkazu „Jira: obnovit bloky“. Chyba nebo chybějící přihlášení
  se ukáže pod blokem. Token se nikdy nevypisuje (ani v `Debug`).
- **Média:** tab `:média`, druh (seriál, film, album, hra), hledání a „Importovat“ vytvoří `Média/<druh>/<název>.md`
  s frontmatterem (`type`, `title`, `year`, `creator`, `genres`, `url`, `cover`, `status`, `tags`); existující
  poznámka se nepřepíše (přidá se číslo). Hodnoty z API se do frontmatteru čistí od řídicích znaků a název souboru
  od `..`, lomítek a počáteční tečky.
- Moduly `agent`, `jira` a `media-import` (ADR 0009).

## Důsledky

- Agent s právem upravovat soubory může změnit vault; Samar to nehlídá (řídí to jeho vlastní nastavení, např.
  `--permission-mode`). Změny vidí watcher jako úpravy z jiného programu.
- Výstup agenta se ukazuje jako prostý text po dokončení řádků, bez Markdownu a bez proudových událostí agenta.
- Jira Cloud (API v3, `search/jql`); Jira Server a Data Center nejsou ověřené. Výsledek se neobnovuje sám.
- Hry ze Steamu nemají rok ani popis; hudba z iTunes je ve výchozím obchodě (bez volby země).
- *Změněno 2026-12-11 (#146):* iTunes Search přestal vracet filmy (`resultCount: 0` pro každý dotaz). Filmy
  se hledají ve Wikidatech (dotaz SPARQL na `query.wikidata.org`, fulltext s `haswbstatement:P31=Q11424`):
  bez klíče, názvy a popisy česky, jinak anglicky, rok premiéry, režisér, žánry a obrázek z Commons.
- Skutečné spuštění agentů, dotazy na Jiru a internetové služby je třeba ověřit ručně (issue se štítkem `Test`).
