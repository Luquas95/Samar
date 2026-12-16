# 0048: Hromadné operace: plán, náhled, atomický zápis a vrácení

- **Stav:** Přijato (2026-12-16)
- **Datum:** 2026-12-16
- **Souvisí:** [0004](0004-soubory-jako-zdroj-pravdy.md), issue #221

## Kontext

Přejmenování nebo přesun s přepisem odkazů, přesun tažením ve stromu, přejmenování tagu,
hromadná úprava vlastností a sloučení poznámek zapisovaly rovnou do mnoha souborů. Neměly
náhled ani cestu zpět a historie verzí se zapisovala jen při uložení z editoru. Přejmenování
nebylo atomické: nejdřív se přesunul soubor a pak se po jedné přepisovaly poznámky. Chyba
uprostřed nechala odkazy přepsané napůl. Přesun navíc mohl tiše změnit cíl krátkého odkazu
`[[Název]]` na jinou poznámku stejného jména.

## Rozhodnutí

1. Každá hromadná operace má dvě fáze (`samar-index::rename`):
   - **plán** (`plan_rename`, `plan_rename_tag`, `plan_retarget`, `plan_merge`; vlastnosti staví
     plán v `samar-app`) je `BulkPlan`: volitelný přesun a seznam `FileChange { path, before,
     after }`. Na disku nic nemění;
   - **provedení** (`apply_plan`) nejdřív ověří, že každá poznámka má na disku pořád obsah
     `before`. Jinak odmítne (`IndexError::Changed`) a nic nezmění. Pak přesune a zapíše (každý
     soubor atomicky). Když zápis selže, vrátí už zapsané poznámky i přesun.
2. Před provedením aplikace ukáže **náhled** (`Prompt::ConfirmBulk`): kolik a které poznámky se
   přepíšou a které odkazy by změnily cíl. Přesun nebo přejmenování bez přepisu odkazů proběhne
   hned, bez dotazu.
3. Odkaz, který mířil na nepřesouvanou poznámku a po přesunu by se rozpoznal jinak, plán přepíše
   na cestu původního cíle a v náhledu ho ukáže (`BulkPlan::ambiguous`).
4. Každá přepsaná poznámka dostane verzi v historii (stav před i po, bez ohledu na interval),
   pokud je zapnutý modul historie.
5. Workspace si pamatuje **poslední** hromadnou operaci (`BulkUndo`, jen v paměti, do zavření
   aplikace). Příkaz „Vrátit poslední hromadnou operaci“ (`undo-bulk`):
   - obrátí přesun;
   - vrátí obsah `before`, ale poznámku změněnou až po operaci nepřepíše a ohlásí ji;
   - poznámku smazanou sloučením založí znovu.

## Důsledky

- Atomicita platí pro jeden proces: zápis není transakce systému souborů. Při pádu aplikace
  uprostřed zápisu se vrácení neprovede, jednotlivé soubory jsou ale vždy celé.
- Vrátit jde jen poslední operaci a jen do zavření aplikace. Trvalou zálohu dává historie verzí.
- Sloučení smaže zdroj do koše systému. Vrácení ho založí znovu z obsahu před operací, kopie
  v koši zůstane.
