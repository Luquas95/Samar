# 0001: Zaznamenávat rozhodnutí v ADR

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Samar je dlouhodobý projekt a vyvíjí se na více počítačích. Bez záznamu se ztrácí, proč se
něco rozhodlo, a stejné otázky se otevírají znovu.

## Zvažované varianty

1. Rozhodnutí jen v issues a PR
2. Jeden dokument `ARCHITECTURE.md`
3. ADR: jeden soubor na rozhodnutí v `docs/adr/`

## Rozhodnutí

Varianta 3 ve formátu vycházejícím z MADR. `ARCHITECTURE.md` popisuje aktuální stav,
ADR vysvětlují, proč je takový.

## Důsledky

- Každé zásadní rozhodnutí (technologie, datový formát, veřejné API, licence) má ADR.
- ADR jsou neměnné, změna rozhodnutí = nové ADR.
- Drobná rozhodnutí na úrovni implementace ADR nepotřebují.
