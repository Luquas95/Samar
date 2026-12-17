# 0050: Kompatibilita s vaultem z Obsidianu a cache mimo vault

- **Stav:** Přijato (2026-12-16)
- **Datum:** 2026-12-16
- **Souvisí:** [0004](0004-soubory-jako-zdroj-pravdy.md), issue #223, návrh podpory Dataview a Templateru #226

## Kontext

Vault z Obsidianu se v Samaru otevřel, ale:

- Samar nečetl volby pro nové poznámky a odkazy z `.obsidian/app.json` (jen složku příloh);
- relativní odkazy (`[x](../složka/x.md)`) se nerozpoznaly, takže je přesun neopravil;
- index (SQLite s WAL) ležel ve `.samar/cache/` uvnitř vaultu. Syncthing nebo Nextcloud ho
  pak synchronizovaly mezi zařízeními a vznikaly konfliktní kopie databáze;
- bloky Dataview a příkazy Templateru vypadaly jako obyčejný text nebo kód bez vysvětlení.

## Rozhodnutí

1. **`.obsidian/app.json` se jen čte** (`samar_core::obsidian::read`, symbolický odkaz se
   ignoruje). Samar převezme tyto volby, když nemá vlastní v `config.toml`:
   - `attachmentFolderPath`;
   - `newFileLocation` a `newFileFolderPath`;
   - `useMarkdownLinks`;
   - `newLinkFormat` (`shortest`, `relative`, `absolute`).

   K tomu přibyla volba `[new-notes] link-path` se stejnými hodnotami. Do `.obsidian/` Samar
   nezapisuje nikdy.
2. **Relativní odkazy:**
   - Cíl s `./` nebo `../` se bere od složky zdrojové poznámky.
   - Cíl se složkou nejdřív od kořene vaultu, pak od složky zdroje, pak podle dosavadních
     pravidel (název, nejkratší cesta, alias).
   - Index proto odkazy se složkou řeší podle zdroje (`Resolver::resolve_from`).
   - Přesun a sloučení přepíší relativní odkaz zase na relativní cestu.
   - Markdown odkaz vkládaný v režimu „nejkratší“ nese cestu od kořene, aby fungoval i mimo
     Obsidian.
3. **Cache mimo vault:**
   - Aplikace drží index a nedávné poznámky v `$XDG_CACHE_HOME/samar/vaults/<název>-<otisk>/`.
     Otisk je FNV-1a kanonické cesty: stálý mezi verzemi a odliší vaulty se stejným názvem.
   - Starou `.samar/cache/` při otevření vyprázdní (nedávné poznámky převezme).
   - `Vault::open` bez aplikace (knihovny, testy) nechává cache ve vaultu.
   - Kontrola symbolických odkazů u databáze platí jen pro cache uvnitř vaultu.
4. **Bloky pluginů:**
   - ` ```dataview ` a ` ```dataviewjs ` zůstanou kódem; u názvu jazyka je poznámka, že je
     Samar nevykonává;
   - `<% … %>` z Templateru se zvýrazní jako kód.

   Podporu obou řeší návrh #226. **Doplněk:** bloky Dataview se od ADR 0052 vykreslují,
   Templater zůstává nepodporovaný.
5. Dokumentace (ARCHITECTURE) uvádí vzory pro vyloučení `.samar/history` a `.samar/rescue` ze
   Syncthingu a Nextcloudu. Konfigurace a šablony se synchronizují dál.

## Důsledky

- Na každém zařízení se index sestaví sám; synchronizace přenáší jen poznámky a konfiguraci.
- Smazání vaultu nechá jeho cache v `~/.cache/samar/vaults/`; je smazatelná kdykoli.
- Výchozí vložený odkaz na nejednoznačný název je teď celá cesta (`[[Projekty/Samar]]`),
  dřív jen název, který mířil jinam.
