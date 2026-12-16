# 0049: Záchranné kopie neuloženého textu, ukončení signálem a pád

- **Stav:** Přijato (2026-12-16)
- **Datum:** 2026-12-16
- **Souvisí:** [0004](0004-soubory-jako-zdroj-pravdy.md), [0048](0048-hromadne-operace-nahled-a-vraceni.md), issue #222

## Kontext

Běžné ukládání je atomické a hlídá konflikty. Okrajové cesty ale ztrácely text:

- ukončení procesu (SIGTERM při odhlášení, Ctrl+C v terminálu) a pád;
- konflikt s diskem, kdy automatické ukládání stojí;
- druhé zavření okna při konfliktu;
- „Přepsat disk“, které zahodilo cizí verzi;
- akce ve stromu, které zrušily odpočet automatického ukládání.

## Rozhodnutí

1. **Záchranná kopie** je soubor `.samar/rescue/<cesta poznámky>` s neuloženým textem
   (`samar_core::rescue`). Po úspěšném uložení poznámky se smaže. Po otevření vaultu aplikace
   nabídne obnovu:
   - „Obnovit“ vloží text do poznámky, uloží ho automatické ukládání;
   - „Zahodit“ uloží kopii do historie verzí a smaže ji;
   - „Později“ ji nechá na příští start.
2. Kopie vzniká:
   - při konfliktu, s každou změnou textu (tiknutí);
   - při zavření okna, když poznámku nejde uložit. Okno se pak zeptá a druhé zavření nic
     nezahodí;
   - při ukončení signálem SIGTERM, SIGINT nebo SIGHUP. Vlákno `signal-hook` nejdřív zapíše
     poslední známý text (slot) a pošle `Message::Terminate`, aplikace poznámku uloží a skončí;
   - při pádu: panic hook zapíše slot a pak nechá proběhnout výchozí výpis.
3. Slot je statický `Mutex` s poslední neuloženou verzí otevřené poznámky, obnovuje se
   s tiknutím. Otrávený zámek po pádu se čte dál, data v něm jsou celá.
4. „Přepsat disk“ nejdřív uloží verzi z disku do historie verzí. Když to nejde, disk nepřepíše.
5. Akce, které dřív zahodily odpočet automatického ukládání (`autosave.clear()`), poznámku uloží
   (`settle_autosave`). Ztráta fokusu uloží rozpracovanou poznámku i bez běžícího odpočtu.

Nová závislost `signal-hook` 0.3 (MIT OR Apache-2.0) jen pro `cfg(unix)`: bezpečné API pro
signály bez `unsafe` v Samaru.

## Důsledky

- SIGKILL a výpadek napájení se zachytit nedají. Ztratí se nanejvýš text od posledního uložení
  (automatické ukládání po krátké pauze), při konfliktu od posledního tiknutí.
- Slot drží jen otevřenou poznámku aktivního panelu. Rozpracovaná poznámka v druhém panelu se
  ukládá jako dřív, při přepnutí.
