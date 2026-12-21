# 0008: Licence MIT OR Apache-2.0

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Repozitář je veřejný a potřebuje licenci.

## Zvažované varianty

1. MIT OR Apache-2.0 (standard v Rust ekosystému)
2. GPL-3.0 (jako Notesnook)
3. AGPL-3.0 (jako Joplin)
4. Bez licence

## Rozhodnutí

Varianta 1, podle volby autora.

## Důsledky

- Kód lze volně použít i v uzavřených projektech, stačí zachovat copyright.
- Kompatibilní se závislostmi z crates.io. Závislosti s copyleft licencí (GPL) je potřeba
  před přidáním posoudit.

## Doplněk 2026-12-12: licence závislostí

Kontrola `cargo metadata` (2026-12-12) našla kromě MIT a Apache-2.0 tyto licence. Všechny jsou
permisivní, nebo mají permisivní variantu, a s MIT OR Apache-2.0 jsou slučitelné:

- BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, BSL-1.0, Unicode-3.0, Unlicense, CC0-1.0, MIT-0,
  Apache-2.0 WITH LLVM-exception;
- **CDLA-Permissive-2.0** (`webpki-roots`): licence pro data, tady seznam kořenových certifikátů
  z Mozilly. Dovoluje užití i šíření bez dalších podmínek kromě zachování textu licence;
- **MPL-2.0** (`option-ext`): copyleft jen na úrovni souboru. Upravené soubory té knihovny by musely
  zůstat pod MPL, náš kód ne;
- dvojí licence s GPL/LGPL (`self_cell`: Apache-2.0 OR GPL-2.0-only, `r-efi`: … OR LGPL) se
  používají ve variantě Apache-2.0 nebo MIT.

Nová závislost s jinou licencí se posuzuje předem (viz `CLAUDE.md`).

## Doplněk 2026-12-21: přibalená písma a ikony

Aplikace přibaluje soubory s vlastní licencí; text licence leží vždy vedle nich:

- **Liberation Sans** (SIL OFL 1.1), `crates/samar-app/assets/fonts/LICENSE-Liberation.txt`.
- **Figtree** (SIL OFL 1.1), `crates/samar-app/assets/fonts/LICENSE-Figtree.txt` (ADR 0057).
- **Lucide** (ISC, ikony odvozené z Feather pod MIT),
  `crates/samar-app/assets/icons/lucide/LICENSE-Lucide.txt` (ADR 0057).

OFL dovoluje písmo přibalit k aplikaci pod jinou licencí, pokud se písmo samo neprodává a jeho
licence se šíří s ním. ISC a MIT jsou s licencí projektu slučitelné.

## Doplněk 2026-12-21: skin tématu UFO (#303)

- **Phosphor** (MIT), jen osm použitých ikon sekcí (řez regular) z oficiálního repozitáře
  `phosphor-icons/core`, `crates/samar-app/assets/icons/phosphor/LICENSE-Phosphor.txt`.
- **Ilustrace UFO** (`crates/samar-app/assets/art/ufo/`, PNG v běžné a dvojnásobné hustotě):
  vygenerováno nástrojem pro návrh rozhraní, pozadí odstraněno skriptem. Jsou součástí
  projektu a šíří se pod jeho licencí (MIT OR Apache-2.0).
