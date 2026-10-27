---
tags: [test/live-preview]
---

# Live Preview

Mimo řádek s kurzorem se skrývá syntaxe: **tučné**, *kurzíva*, ***obojí***, ==zvýraznění==,
~~přeškrtnuté~~ a `kód v řádku`.

## Odkazy

Wikilink [[Základy]], s aliasem [[Základy|text místo názvu]] a [odkaz na web](https://example.com).

## Úkoly

- [ ] Klikatelné zaškrtávátko
- [x] Hotový úkol
- [ ] Další úkol s **tučným** textem

## Obrázky

Obrázek na celém řádku se vykreslí na místě, na klik se rozbalí do zdroje:

![[ukazka.png]]

Zmenšený na 100 bodů:

![[ukazka.png|100]]

A Markdown zápis s popiskem:

![Ukázkový obrázek](Přílohy/ukazka.png)

Chybějící soubor zůstane jako text: ![[neexistuje.png]]

## Čára a kód

---

```rust
fn main() {
    println!("Ahoj");
}
```

## Callouty

> [!note]
> Poznámka.

> [!warning]- Sbalený callout
> Obsah je ve výchozím stavu sbalený.

> [!tip]+ Rozbalený callout
> Obsah je ve výchozím stavu rozbalený.
