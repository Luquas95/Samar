# 0040: Synchronizace vaultu přes WebDAV: plán podle hashů, 3-way merge, vlastní klient HTTP, šifrování

- **Stav:** Přijato
- **Datum:** 2026-11-26

## Kontext

Fáze 11 nahrazuje plugin Remotely Save: vault se synchronizuje s Nextcloudem (WebDAV), na mobil i desktop.
Vault je složka souborů (ADR 0004), takže se synchronizují soubory, ne databáze. Servery i vaulty jsou
nedůvěryhodné vstupy; ztráta dat je horší než nesynchronizace.

## Zvažované varianty

1. **Poznání změn:** jen časy úprav (křehké při různých hodinách), nebo **hash obsahu + etag serveru proti stavu
   po minulé synchronizaci** (základ).
2. **Konflikt:** vyhrává novější (ztráta dat), nebo **3-way merge textu, jinak obě verze**.
3. **Klient HTTP:** `ureq` (už v projektu), nebo vlastní. `ureq` 3 odmítá rozšiřující metody (`PROPFIND`, `MKCOL`),
   zjištěno při implementaci, proto **vlastní minimální klient HTTP/1.1 nad `rustls`**.
4. **Šifrování:** vlastní schéma, nebo hotové AEAD (**ChaCha20-Poly1305**) s klíčem z hesla (PBKDF2-HMAC-SHA256).

## Rozhodnutí

- **`samar-sync`** (bez UI), moduly: `plan` (čistá funkce: pro každou cestu Upload, Download, DeleteLocal,
  DeleteRemote, Merge, Compare nebo Forget podle místního hashe, etagu serveru a základu), `merge` (3-way slučování
  po řádcích přes LCS, střet = `None`), `crypto`, `webdav` + `http1`, `engine` (běh nad trait `Remote`, v testech paměť).
- **Základ a stav:** `.samar/sync-state.json` (hash, etag, velikost, čas po každém souboru) a `.samar/sync-base/` (kopie
  malých textových souborů pro 3-way merge). Místní hash se přepočítává jen při změně velikosti nebo času úpravy a jen
  u souborů starších 2 s (jinak by úprava hned po zápisu mohla mít stejnou velikost i čas). Jiné úložiště (`remote_id`)
  = čistý stav, nic se nesmaže.
- **Konflikty:** změna na obou stranách: text se sloučí a nahraje; střet (nebo binární soubor, nebo soubor bez základu
  s jiným obsahem) = **vyhrává místní verze a vzdálená se uloží vedle** jako `název (konflikt RRRR-MM-DD HH-MM).přípona`.
  Úprava vítězí nad smazáním na druhé straně. Smazané místní soubory jdou do `.samar/sync-trash/`.
- **Pojistky:** hromadné mazání (nad 10 souborů a nad polovinou známých) zastaví běh (zpřísněno v [ADR 0047](0047-bezpecnost-synchronizace-a-klicenka.md)); selhání výpisu serveru zastaví běh
  (nikdy se prázdný výpis nebere jako „vše smazáno“); chyby jednotlivých souborů jdou do hlášení a běh pokračuje.
- **Nedůvěryhodné cesty:** ze serveru se odmítají `..`, absolutní, s `\`, prázdné a řídicí části; skryté (`.trashbin`)
  se přeskakují; zápis nejde přes symbolický odkaz (žádný existující předek ani cíl). Soubory nad 100 MB se přeskakují.
- **Šifrování (volitelné):** obsah `SAMARENC1 | sůl | nonce | ChaCha20-Poly1305`, klíč PBKDF2 (200 000 kroků) jednou
  na běh; názvy a velikosti souborů zůstávají vidět. Špatné heslo = chyba souboru, nic se nepřepíše. Heslo min. 8 znaků.
- **Síť a přihlášení:** jen `https://` (volba `sync.allow-http` pro důvěryhodnou síť, např. Tailscale); Basic auth
  (u Nextcloudu heslo aplikace); **bez sledování přesměrování**, aby údaje neodešly jinam; hlavičky s koncem řádku se
  odmítají. Adresa, uživatel, heslo, šifrování a `allow-http` platí **jen z globálního nastavení**, hodnota z `config.toml`
  vaultu se ignoruje (ADR 0035, 0038).
- **Aplikace** (`app/sync.rs`, modul `sync`): příkaz „Synchronizovat vault (WebDAV) teď“, běh na vlákně pozadí
  (před startem se uloží rozepsané; rozepsaná poznámka, kterou nejde uložit, se přeskočí), volitelně po minutách
  (`sync.interval`), stav ve stavovém řádku („Sync 14:05: 2 nahráno, 1 staženo“ nebo chyba). Stažené soubory vidí
  watcher jako změny z jiného programu.

## Důsledky

- Skutečný Nextcloud jsem nezkoušel; klient je ověřen proti vlastnímu paměťovému serveru WebDAV v testech
  (PROPFIND, GET, PUT, MKCOL, DELETE, etagy, kódování názvů). Zvláštnosti serverů (chybějící etag po `PUT`, chunked
  odpovědi) jsou ošetřené, ale ověřit je třeba ručně (issue se štítkem `Test`).
- Přejmenování souboru je smazání a nový soubor (bez detekce přesunu); velké soubory se čtou celé do paměti.
- Základ se drží jen pro text do 1 MB; větší textové soubory při změně na obou stranách skončí kopií, ne sloučením.
- Zámky ani více zařízení najednou: dvě zařízení, která synchronizují ve stejnou chvíli, se řeší až dalším během.
