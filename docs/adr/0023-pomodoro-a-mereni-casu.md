# 0023: Pomodoro v aplikaci, měření času u úkolů v `.samar/timelog.toml`

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

Issue 3.4 chce Pomodoro časovač a měření času u úkolu se souhrny za den a týden (jako plugin
TaskNotes). Úkoly jsou řádky v poznámkách (syntaxe Tasks, ADR 0020) a soubory jsou zdroj
pravdy (ADR 0004).

## Zvažované varianty

1. **Kam ukládat změřený čas:** do řádku úkolu (další emoji), do frontmatteru poznámky
   (TaskNotes ukládá `timeEntries` k úkolu-poznámce), nebo **do samostatného souboru vaultu**.
   Řádek úkolu by se po každém měření měnil a rostl; frontmatter patří poznámce, ne jednomu
   z jejích úkolů.
2. **Jak poznat úkol:** podle čísla řádku (mění se při psaní), nebo **podle poznámky a textu
   úkolu bez metadat**.
3. **Pomodoro:** samostatný modul s vlastním oknem, nebo **stav aplikace** ukázaný ve stavovém
   řádku a v tabu Úkoly.

## Rozhodnutí

- **Záznamy v `.samar/timelog.toml`** (varianta 1c, `samar_core::TimeLog`): `[[entry]]` s `note`,
  `task`, `start` a `end` (místní čas `RRRR-MM-DDTHH:MM:SS`). Běžící měření nemá `end`, takže
  přežije restart. Měří se vždy jen jeden úkol; spuštění dalšího běžící ukončí. Rozbitý soubor
  se nepřepíše (chyba v pohledu). Přejmenování a přesun poznámky převede záznamy na novou cestu.
- **Úkol = poznámka + text bez metadat** (varianta 2b). Změna textu úkolu začne nový součet,
  starý zůstane v souhrnech pod původním textem.
- **Souhrny** za den a týden (pondělí až neděle) dělí záznamy přes půlnoc na dny a počítají
  i běžící měření.
- **Pomodoro** (varianta 3b, `app/time.rs`): fáze Práce → krátká přestávka, po každých
  `long-break-every` dokončených pomodorech dlouhá; délky v `[pomodoro]` (`work = 25`,
  `short-break = 5`, `long-break = 15`, `long-break-every = 4`, minuty). Fáze jde spustit,
  pozastavit, přeskočit (pomodoro se nezapočte) a vrátit na začátek. Konec fáze se ohlásí ve
  stavovém řádku a další fáze čeká na spuštění.
- **UI:** pohled „Čas“ v tabu Úkoly (Pomodoro, běžící měření, Dnes, Týden s posunem), tlačítko ⏱
  na kartách pohledů, příkazy `task-track` (měřit úkol na řádku kurzoru) a `time-view`, stavový
  řádek s 🍅 zbývajícím časem (klik otevře pohled Čas) a ⏱ běžícím měřením (klik ho zastaví).
  Aplikace tiká jednou za sekundu, jen když Pomodoro nebo měření běží.

## Důsledky

- Změřený čas nemění poznámky; `.samar/timelog.toml` jde verzovat a číst i bez Samaru.
- Úkol přejmenovaný během měření se změří pod starým textem.
- Pomodoro se mezi spuštěními aplikace nepamatuje (je to časovač, ne záznam).
