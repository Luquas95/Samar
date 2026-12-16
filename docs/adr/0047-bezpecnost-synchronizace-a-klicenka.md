# 0047: Bezpečnost synchronizace: nečitelné soubory, potvrzení mazání, plán a hesla v klíčence

- **Stav:** Přijato (2026-12-16)
- **Datum:** 2026-12-16
- **Souvisí:** [0040](0040-synchronizace-webdav.md) (doplňuje pojistky), [0045](0045-pravopis-hunspell-skladani-a-zoom.md) (systémový program místo knihovny), issue #220

## Kontext

Revize synchronizace (#220) našla v ADR 0040 místa, kde hrozí ztráta dat:

- Soubor nebo složka, které nejde přečíst (práva, soubor nad 100 MB), ve skenu chyběly. Plán je
  pak bral jako místně smazané a smazal je na serveru.
- Pojistka proti hromadnému mazání zabrala až nad 10 smazání a zároveň nad polovinu souborů.
- Stahování zapisovalo podle skenu ze začátku běhu, takže úprava uložená během běhu se přepsala.
- První běh s novým úložištěm proběhl hned, bez možnosti zkontrolovat, co se stane.
- `.samar/sync-trash` se nikdy nečistil.
- Heslo WebDAV a šifrovací heslo ležely v `config.toml` jako prostý text.

## Rozhodnutí

1. **Nečitelné cesty se z běhu vyřadí.** Pro soubor nebo složku (s `/` na konci), kterou nejde
   přečíst, plán nevytvoří žádnou akci: nic se nesmaže, nestáhne ani nenahraje. Chyba jde do
   hlášení. Nečitelný kořen vaultu zastaví celý běh.
2. **Mazání nad limit čeká na potvrzení.** Bez potvrzení projdou nejvýš 3 smazání a zároveň
   nejvýš čtvrtina známých souborů. Nad limitem proběhne zbytek běhu, ale mazání se jen ohlásí
   (`Report::held_deletes`) a stav souborů zůstane. Aplikace se zeptá v dialogu. Potvrzená mazání
   (`Options::confirmed_deletes`, jen jmenovitě uvedené cesty) proběhnou v dalším běhu.
   Odmítnutá mazání automatický běh znovu nenabízí, ruční ano.
3. **Před zápisem se znovu ověří místní soubor.** Stažení i smazání v zařízení přepočítají hash
   souboru těsně před zápisem. Když se soubor od skenu změnil, stažení přejde na sloučení
   (3-way merge, jinak kopie při konfliktu) a smazání se odloží do dalšího běhu.
4. **Běh nanečisto.** `Options::dry_run` jen sestaví plán (`Report::plan`), nic nepřenese a stav
   nezapíše. Aplikace ho použije u prvního běhu s úložištěm (`engine::is_first_run`) a ukáže
   dialog s plánem: co se nahraje, stáhne, sloučí a smaže. Automatická synchronizace podle
   intervalu první běh nespouští.
5. **Koš synchronizace se čistí.** Kopie v `.samar/sync-trash` starší než 30 dní se smažou na
   začátku běhu.
6. **Hesla jsou v systémové klíčence** (Secret Service: GNOME Keyring, KeePassXC, KWallet) přes
   program `secret-tool` z libsecret. Nepřibude žádná závislost a heslo jde programu jen přes
   standardní vstup, nikdy v argumentech.
   - Nastavení uloží heslo do klíčenky a z globálního `config.toml` ho odebere. Pole je maskované.
   - Heslo, které v `config.toml` zůstalo ze starších verzí, se při synchronizaci přesune do
     klíčenky.
   - Bez klíčenky zůstane heslo v `config.toml` jako dřív a Nastavení to oznámí.

## Důsledky

- Na Linuxu je klíčenka volitelná závislost (`libsecret`, balíček s `secret-tool`).
- Android Keystore zatím chybí: na Androidu hesla zůstávají v `config.toml` (navazující úkol).
- Velký úklid vaultu (víc než 3 smazané soubory najednou) se při synchronizaci jednou potvrdí.
- Testy používají falešný `secret-tool` a nikdy se nedotknou skutečné klíčenky.
