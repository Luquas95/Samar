# Lišty a osnova

Ukázka pro osnovu v pravém panelu (přepínač „Osnova“), blok obsahu, počet slov ve stavovém
řádku a plovoucí lištu nad výběrem: vyberte **tohle slovo** a klikněte na B, I, S, H, `</>` nebo `[[ ]]`.

```toc
title: Obsah
minLevel: 2
style: nestedOrderedList
```

## První kapitola

Text první kapitoly.

### Podkapitola

Text podkapitoly s *kurzívou*.

## Druhá kapitola

Lišta poznámky se nastavuje v `.samar/config.toml`:

```toml
[toolbar]
selection = true          # plovoucí lišta nad výběrem

[[toolbar.item]]
label = "Úkol"
insert = "- [ ] "

[[toolbar.item]]
label = "Tabulka"
action = "table-insert"

[[toolbar.item]]
label = "Domů"
open = "README"

[status]
word-count = true
```

## Bez obsahu

```toc
minLevel: 5
```
