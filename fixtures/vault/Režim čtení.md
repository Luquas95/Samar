---
tags: [test/rezim-cteni]
samar-mode: reading
---

# Režim čtení

Tahle poznámka se otevře **ke čtení**, protože frontmatter má `samar-mode: reading`. Nic se
nerozbaluje do zdroje, ani když na řádek klikneš, a psát do ní nejde. Přepnout se dá příkazem
*Přepnout režim čtení* (Ctrl+Shift+E) nebo Ctrl+E (Live Preview).

## Co se vykreslí

Wikilink [[Základy]], [odkaz na web](https://example.com), ==zvýraznění==, ~~přeškrtnuté~~
a `kód v řádku`.

- [ ] Úkol se dá odškrtnout i ve čtení
- [x] Hotový úkol

> [!note]- Sbalený callout
> Ve čtení se dá rozbalit klikem na hlavičku.

```rust
fn main() {
    println!("Blok kódu jako panel");
}
```

---

Obrázek:

![[ukazka.png|200]]
