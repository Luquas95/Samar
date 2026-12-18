# 0025: Schéma nastavení v Rustu, dvě vrstvy `config.toml`, migrace přejmenovaných klíčů

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

ADR 0010 rozhodl: `config.toml` je zdroj pravdy, okno Nastavení se generuje ze schématu, které
registruje jádro i moduly, zápis zachovává komentáře, ruční úprava se projeví živě, globální
a vaultová vrstva (vault má přednost), editor zkratek s kolizemi a migrace při změně schématu.
Issue 1.6 to má zavést. Volby se zatím čtou typovanými getry `VaultConfig` (serde) a moduly
existují (ADR 0024).

## Zvažované varianty

1. **Schéma jako data v Rustu** (`Setting`: klíč, sekce, popisek, popis, typ, výchozí), nebo
   **odvozené ze serde struktur** (makro nad `VaultConfig`). Makro by schovalo popisky a sekce
   do atributů a moduly by nemohly registrovat volby samy.
2. **Čtení voleb přes schéma všude**, nebo **schéma pro okno a kontrolu, čtení dál přes
   `VaultConfig`** nad sloučenou konfigurací.
3. **Migrace s číslem verze v souboru**, nebo **tabulka přejmenovaných klíčů** aplikovaná při
   načtení (idempotentní: dělá se, jen když starý klíč v souboru je).

## Rozhodnutí

- **Schéma jako data** (varianta 1a, `samar_core::settings`): typy `Bool`, `Int {min, max}`,
  `Text`, `Choice`. Jádro má volby v `app/settings.rs` (`homepage`, `editor.mode`,
  `formatting.colored-tags`, `formatting.default-highlight`), moduly přes `ModuleCtx::setting`
  (úkoly, Čas/Pomodoro, náhled odkazu, poznámky složek). Okno ukazuje volby zapnutých modulů.
- **Čtení přes `VaultConfig`** (varianta 2b) nad sloučenými vrstvami: globální
  `$XDG_CONFIG_HOME/samar/config.toml` a `vault/.samar/config.toml`, tabulky se slučují do
  hloubky, vault vyhrává. Schéma slouží oknu (hodnota a odkud je: výchozí, globální, vault)
  a kontrole: neplatná hodnota = varování ve stavovém řádku, platí výchozí.
- **Zápis** (`settings::write_value`, `toml_edit`): změna z okna se zapíše hned do zvolené
  vrstvy (vault nebo globální), „Výchozí“ klíč odebere. Komentáře zůstanou u svých tabulek.
- **Živé přenačtení:** aplikace sleduje oba soubory (`samar_core::watch_files`); po změně
  přenačte konfiguraci a promítne ji všude (moduly, zkratky, lišty, úkoly, formátování,
  náhledy, Pomodoro).
- **Migrace** (varianta 3b, `settings::migrate`): volby, které se staly moduly, se přepíšou do
  `[modules]` (`status.word-count`, `toolbar.selection`, `links.preview`,
  `folder-notes.enabled`, `formatting.emoji-completion`). Nová hodnota, je-li už nastavená,
  má přednost; vyprázdněná tabulka zmizí a její komentáře přejdou na další tabulku. Provedená
  migrace se ohlásí ve stavovém řádku.
- **Okno Nastavení** (Ctrl+,, `settings`): sekce Obecné, Editor, Vzhled, Zkratky, Moduly,
  Šablony, Soubory a sekce zapnutých modulů s volbami; hledání v popiscích, popisech a klíčích.
  **Zkratky:** pole u každé akce zapnutých modulů a jádra, Enter uloží do `[keys]`, prázdné
  pole akci odpojí, neplatný zápis se neuloží, kolize jsou červeně u obou akcí. **Moduly:**
  přepínač, popis, „Závisí na“ a „Potřebují ho“.

## Důsledky

- Nová volba = záznam `Setting` (v jádru nebo v `register` modulu) a getter ve `VaultConfig`;
  okno vznikne samo.
- Testy aplikace globální vrstvu nečtou (`global_config: None`), takže nezávisí na nastavení
  uživatele.
- Přejmenování volby = řádek v tabulce migrací.

## Doplněk 2026-12-17

Okno Nastavení má dnes sekce Obecné, Editor, Vzhled, Zkratky, Moduly, Šablony, Soubory,
**Seznamy** a **O aplikaci** a sekce zapnutých modulů (`SECTIONS` v `samar-app/src/app/settings.rs`).
Tabulka migrací (`MIGRATIONS` v `samar-core/src/settings.rs`) převádí jen klíče funkcí, které se
staly moduly (`status.word-count`, `toolbar.selection`, `links.preview`, `folder-notes.enabled`).
Platná volba schématu v ní být nesmí, protože migrace běží při každém načtení:
`formatting.emoji-completion` je samostatná volba modulu Emoji. Volby, které spouštějí programy,
povolují síť nebo nesou hesla, platí jen z globální vrstvy (`modules::global_only`).
