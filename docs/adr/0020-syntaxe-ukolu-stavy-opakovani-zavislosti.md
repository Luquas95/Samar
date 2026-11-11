# 0020: Úkoly v syntaxi Tasks, stavy z `[tasks]`, opakování přes chrono, závislosti z indexu

- **Stav:** Přijato
- **Datum:** 2026-11-11

## Kontext

Issue 3.1 chce:
- úkoly `- [ ]`, `- [x]` a vlastní stavy (`- [/]`, `- [-]`…),
- metadata ve stylu pluginu Tasks: 📅 termín, ⏳ naplánováno, 🛫 začátek, ✅ hotovo, ➕ vytvořeno,
- prioritu (🔺 ⏫ 🔼 🔽 ⏬),
- opakování 🔁 (`every week`, `every month on the 1st`…) s novou instancí po dokončení,
- závislosti mezi úkoly.

Soubory jsou zdroj pravdy (ADR 0004) a vaulty z Obsidianu se mají otevřít beze změny, takže
syntaxe musí zůstat kompatibilní s pluginem Tasks. Parser metadat a tabulka `tasks` v indexu už
existovaly z fáze 1.

## Zvažované varianty

1. **Vlastní syntaxe** (např. `@due(2026-11-01)`), nebo **syntaxe Tasks** (emoji). Vlastní syntaxe
   je čitelnější, ale vaulty z Obsidianu by se musely převádět.
2. **Stavy pevně v kódu**, nebo **výchozí sada + vlastní stavy v `config.toml`**. Tasks má
   vlastní stavy v nastavení pluginu (symbol, název, další stav, druh).
3. **Datumová aritmetika vlastní**, nebo **crate `chrono`** (MIT OR Apache-2.0, už v `Cargo.lock`
   přes jiné závislosti). Pravidla „druhé úterý v měsíci“ a „poslední den měsíce“ potřebují
   kalendář.
4. **Blokované úkoly počítat v editoru z otevřené poznámky**, nebo **z indexu celého vaultu**.
   Závislost (`⛔ id`) může mířit do jiné poznámky.

## Rozhodnutí

- **Syntaxe Tasks** (varianta 1b). Parser (`samar_md::Task`) čte všechna metadata včetně `🆔`
  a `⛔`; `⛔` může mít víc ID oddělených čárkou.
- **Stavy:** výchozí sada podle Tasks (` ` → `x`, `x` → ` `, `/` rozpracováno → `x`, `-` zrušeno →
  ` `) doplněná o běžné stavy motivů Obsidianu (`>`, `<`, `?`, `!`, `"` = není úkol). Neznámý znak
  je otevřený úkol. Vlastní stavy přidá nebo přepíše `[[tasks.status]]` (`symbol`, `name`, `kind`
  = `todo`/`in-progress`/`done`/`cancelled`/`non-task`, `next`). Chybná položka se přeskočí
  s upozorněním.
- **Klik na zaškrtávátko** přepne stav na `next` (`samar_md::toggle_task`, čistá funkce nad
  řádkem). Dokončení doplní `✅ dnešní datum`, zrušení `❌ datum` (`[tasks] done-date`,
  `cancelled-date`), návrat z hotového je zase odebere. Změna je jedna úprava editoru (jedno undo),
  kurzor zůstane na stejném textu a zobrazení se neposune.
- **Opakování** (`samar_md::Recurrence`, `chrono::NaiveDate`): `every [N|other] day|week|month|year`,
  `every weekday`, `every week on Monday, Friday`, `every Tuesday`, `every month on the 1st|last|
  2nd Tuesday|last Friday`, `every year on January 5`, `when done`. Po dokončení se vloží nová
  instance: stav podle `next` hotového stavu (výchozí ` `), termín podle pravidla od 📅 (jinak ⏳,
  🛫, s `when done` od dneška), ostatní data posunutá o stejný počet dní, `➕` na dnešek, bez `✅`
  a `❌`. Nová instance je nad dokončeným úkolem jako v Tasks (`[tasks] recurrence-position =
  "below"` ji dá pod něj). Neplatné pravidlo novou instanci nevytvoří.
- **Závislosti z indexu** (varianta 4b). Index ukládá `🆔` a `⛔`, aplikace se po každé změně
  indexu zeptá na úkoly vaultu (`Lookup::Tasks`) a editoru předá ID otevřených úkolů. Otevřený
  úkol, jehož `⛔` míří na otevřený úkol, má orámování barvou varování.
- **Vzhled:** zaškrtávátko podle druhu stavu (prázdné, plné, z poloviny plné u rozpracovaného,
  s čárkou u zrušeného, s tečkou u jiných stavů). Metadata jsou tlumená (`Class::TaskMeta`),
  hotové a zrušené úkoly mají tlumený text.

## Důsledky

- Vaulty z Obsidianu s pluginem Tasks fungují beze změny a Samar zapisuje stejný formát.
- `samar-md` závisí na `chrono` (bez hodin), dnešní datum dodává až `samar-app`.
- Index se ptá na všechny úkoly po každé změně souboru. U vaultu s tisíci úkoly je to jeden dotaz
  na pozadí. Stejná data použijí pohledy na úkoly (3.2, 3.3).
- Druh stavu se v indexu neukládá (je v konfiguraci vaultu), filtry podle druhu běží v aplikaci.
