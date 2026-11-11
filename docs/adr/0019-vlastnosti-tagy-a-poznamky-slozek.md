# 0019: Editor vlastností přepisuje jen řádky klíče, typy v `types.toml`, tagy se přejmenovávají v souborech, poznámka složky uvnitř složky

- **Stav:** Přijato
- **Datum:** 2026-11-11

## Kontext

Issue 2.9 chce:
- editor frontmatteru s typy (text, číslo, datum, seznam, zaškrtávátko), jako Properties v Obsidianu,
- panel tagů se stromem vnořených tagů,
- přejmenování a sloučení tagů napříč vaultem (Tag Wrangler),
- poznámky složek (Folder Note).

Soubory jsou zdroj pravdy (ADR 0004), takže každá úprava musí skončit v `.md` souboru čitelném i bez Samaru.

## Zvažované varianty

1. **Zápis frontmatteru serializací celého YAML** (načíst, změnit, zapsat). Ztratí komentáře,
   pořadí a styl ostatních klíčů.
2. **Přepis jen řádků měněného klíče** (řádek `klíč:` a jeho odsazené pokračování). Zbytek
   frontmatteru zůstane beze změny.
3. **Typ vlastnosti v poznámce** (např. komentář nebo zvláštní klíč), nebo **pro celý vault
   v `.samar/types.toml`**. Obsidian má typy pro celý vault v `types.json`.
4. **Přejmenování tagu přes index**, nebo **průchodem soubory na disku**. Index je jen cache
   a nemusí být aktuální, přepis musí být spolehlivý.

## Rozhodnutí

- **Varianta 2.** `samar_md::set_property`, `remove_property` a `rename_property` vracejí
  `TextEdit` jen pro řádky klíče. Hodnoty se zapisují ve stylu Obsidianu: seznam jako blok
  `  - položka`, prázdný seznam `[]`, datum `RRRR-MM-DD`, zaškrtávátko `true`/`false`. Text, který
  by YAML přečetl jinak (číslo, `true`, `: `, `#`…), dostane uvozovky. Bez frontmatteru se založí.
  Editor vlastností (pravý panel, záložka „Vlastnosti“) zapisuje každou změnu jako jednu úpravu
  editoru (jedno undo) a kurzor nechává na místě. Textová pole se uloží Enterem,
  zaškrtávátko a změna typu hned. Ve čtení se vlastnosti jen ukazují.
- **Typy pro celý vault** v `.samar/types.toml` (`[types] termín = "date"`), jinak se typ odhadne
  z hodnoty (bool → zaškrtávátko, číslo, `RRRR-MM-DD` → datum, seznam, jinak text). Změna typu
  hodnotu převede, pokud to jde (`a, b` ↔ seznam), jinak ji vyprázdní. Neplatné číslo nebo
  datum se nezapíše a ukáže se upozornění.
- **Panel tagů** (záložka „Tagy“) staví strom z `Index::tags`. Každá úroveň vnoření je uzel
  a počet u rodiče je součet podtagů. Velikost písmen se nerozlišuje. Klik na tag ukáže poznámky
  s tagem i podtagy (`Lookup::TaggedFiles`). Filtr velikosti písmen je v Rustu, protože
  `lower()` v SQLite převádí jen ASCII.
- **Přejmenování tagu** (`samar_index::rename_tag`) projde všechny poznámky na disku a v každé
  použije `samar_md::rename_tag`: přepíše `#tag` v textu a položky vlastnosti `tags`/`tag`
  ve frontmatteru, podtagy s rodičem (`#a/b` → `#c/b`). Kód (`` `#tag` ``) zůstane beze změny.
  Přejmenování na existující tag je sloučení a duplicity v seznamu `tags` zmizí. Rozpracovaná
  poznámka se nejdřív uloží, otevřené poznámky se po přepisu znovu načtou.
- **Poznámka složky** je výchozí `Složka/Složka.md` (`[folder-notes] location = "inside"`), nebo
  `Složka.md` vedle složky (`"outside"`). Klik na složku ji rozbalí a otevře její poznámku, je-li.
  Ve stromu je poznámka skrytá (`hide = true`). Menu složky má „Poznámka složky“ (otevře, nebo
  založí s nadpisem). Vypíná se `[folder-notes] enabled = false`.

## Důsledky

- Komentáře, pořadí a styl ostatních klíčů frontmatteru se úpravou vlastnosti nezmění. Měněný
  klíč se ale zapíše ve stylu Obsidianu: `tags: [a, b]` se po úpravě stane blokovým seznamem.
- Přejmenování tagu je jedna operace nad soubory, ne jedno undo. Index ji zachytí přes watcher.
- Strom tagů počítá u rodiče součet podtagů, takže poznámka s více podtagy se počítá vícekrát.
