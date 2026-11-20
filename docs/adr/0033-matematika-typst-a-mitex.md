# 0033: Matematika: LaTeX se převádí `mitex` na typst, sází ho `typst` a vykreslí se do obrázku

- **Stav:** Přijato
- **Datum:** 2026-11-20

## Kontext

Issue 6.1 chce inline `$…$` a blokové `$$…$$` vzorce vykreslit nativně, bez KaTeXu a prohlížeče.
`docs/ARCHITECTURE.md` počítá se sazbou z projektu typst. Vault ale používá LaTeX (`\frac`,
`\begin{pmatrix}`, `\begin{aligned}`), zatímco typst má vlastní syntaxi vzorců.

## Zvažované varianty

1. **Převod LaTeX → typst crate `mitex`** (Apache-2.0) a sazba knihovnou `typst`.
2. **Vlastní převodník** LaTeX → typst.
3. **Sázet jen typst syntaxi** (vzorce z Obsidianu by se nevykreslily).

## Rozhodnutí

Varianta 1. Chování v `samar-render::math`:

- `mitex::convert_math` převede LaTeX na typst. Výstup používá pomocné funkce typst balíčku
  `mitex` (`mitexsqrt`, `mitexdisplay`, `pmatrix`…), které v crate nejsou. Krátký úvod s jejich
  definicemi je součástí zdroje každého vzorce. `aligned(…)` není funkce typstu, proto se obal
  odstraní a zarovnání (`&`, `\`) zpracuje sama rovnice.
- `typst` vysází jednostránkový dokument s automatickou velikostí stránky bez okrajů a bez
  pozadí, `typst-render` ho vykreslí do RGBA obrázku. Barva a velikost písma se berou z tématu.
- Fonty jsou vestavěné (`typst-assets`, New Computer Modern Math), takže nezáleží na fontech
  systému a vzorec vypadá všude stejně. Nic se nestahuje (žádné balíčky typstu ze sítě).
- Vzorec, který se nepodaří vysázet, zůstane ve zdrojové podobě.

## Důsledky

- Nativní sazba vzorců včetně matic a zarovnaných rovnic, bez webového runtimu.
- Velká závislost (typst přidá desítky crates a zhruba 10 MB fontů do binárky). Proto je math
  vypínatelný modul (ADR 0009).
- Pokrytí LaTeXu je dané `mitexem`. Nepodporované příkazy se zobrazí jako zdroj.
- Pomocné definice z balíčku `mitex` se musí udržovat ručně, když `mitex` přidá další.
