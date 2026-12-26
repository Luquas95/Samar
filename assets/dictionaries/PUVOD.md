# Přibalené slovníky pravopisu

Slovníky ve formátu Hunspellu pro modul Kontrola pravopisu. Jsou to samostatné datové soubory:
aplikace je čte za běhu, nejsou součástí binárky a mají vlastní licence. Soubory jsou převzaté
beze změny.

Zdroj: <https://github.com/LibreOffice/dictionaries>, commit
`79195b017e6d70151337856c59e7d13d311d6630`.

| Soubory zde | Soubory ve zdroji | Licence |
|---|---|---|
| `cs_CZ.aff`, `cs_CZ.dic` | `cs_CZ/cs_CZ.aff`, `cs_CZ/cs_CZ.dic` | GNU GPL, autoři a text licence (verze 2) v `README_cs.txt` (`cs_CZ/README_cs.txt`), příloha A |
| `en_US.aff`, `en_US.dic` | `en/en_US.aff`, `en/en_US.dic` | svobodné licence slovníku SCOWL (typu MIT a BSD), autoři a plné texty v `README_en_US.txt` (`en/README_en_US.txt`) |

`README_cs.txt` popisuje i slovník synonym a dělení slov, ty tu přibalené nejsou.

Aktualizace: stáhni stejné soubory z novějšího commitu, přepiš tu jeho číslo a spusť
`cargo test -p samar-app spell`.
