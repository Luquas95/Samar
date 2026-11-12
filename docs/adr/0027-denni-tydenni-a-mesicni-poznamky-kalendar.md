# 0027: Denní, týdenní a měsíční poznámky = složka + datum ve formátu moment.js + šablona; kalendář v pravém panelu

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

Issue 4.2 chce denní, týdenní a měsíční poznámky (cesta s datem + šablona, jako Daily notes
a Periodic Notes v Obsidianu) a kalendář denních poznámek v bočním panelu (plugin Calendar).
Šablony a formát data už existují (ADR 0026).

## Zvažované varianty

1. **Jak poznat poznámku dne:** vlastnost `date` ve frontmatteru (dotaz do indexu), nebo
   **cesta spočítaná z data** (složka + formát).
2. **Kalendář:** vlastní tab, nebo **záložka pravého panelu** vedle Odkazů, Osnovy…
3. **Které poznámky v měsíci existují:** dotaz do indexu, nebo **kontrola souborů** pro
   zobrazený měsíc.

## Rozhodnutí

- **Cesta z data** (varianta 1b): `[daily-notes]`, `[weekly-notes]`, `[monthly-notes]` mají
  `folder` (výchozí kořen), `format` (moment.js, výchozí `YYYY-MM-DD`, `GGGG-[W]WW`, `YYYY-MM`;
  smí obsahovat `/`) a `template`. Formát se použije na první den období (týden od pondělí,
  ISO číslo týdne). Kompatibilní s Obsidianem: existující denní poznámky se najdou bez úprav.
- Neexistující poznámka se při otevření založí (i se složkami) a vyplní šablonou; šablona dostane
  datum začátku období a aktuální čas, takže `{{date}}` je den poznámky, ne dnešek. Šablona se
  použije, jen když je zapnutý modul Šablony.
- **Moduly** (ADR 0009): `daily-notes` (příkazy `daily-note`, `weekly-note`, `monthly-note`,
  volby v sekci Denní poznámky) a `calendar` (záložka Kalendář, závisí na `daily-notes`).
- **Záložka pravého panelu** (varianta 2b): měsíc s čísly týdnů; klik na den, číslo týdne nebo
  název měsíce otevře (založí) příslušnou poznámku. Den s poznámkou má tečku a barvu zvýraznění,
  dnešek rámeček, otevřená denní poznámka plné pozadí. Řádek záložek panelu se zalamuje.
- **Kontrola souborů** (varianta 3b): 42 dnů, 6 týdnů a měsíc mřížky se zkontrolují jen při
  zobrazení kalendáře, posunu měsíce a změně souborů ve vaultu; výsledek se drží v paměti.
  Nezávisí na indexu, takže funguje hned po otevření vaultu.

## Důsledky

- Změna `format` nepřejmenuje existující poznámky; kalendář je pak nenajde (jako v Obsidianu).
- Poznámka, která má datum jen ve frontmatteru a jiný název, se jako denní nepočítá.
