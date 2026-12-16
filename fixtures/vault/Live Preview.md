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

## Seznamy a citace

- Odrážka se vykreslí jako tečka
* i hvězdička
+ i plus
  - vnořená položka

> Obyčejná citace má pruh místo `>`.
>
> > Vnořená citace má dva pruhy.

Setext nadpis první úrovně
==========================

Setext nadpis druhé úrovně
--------------------------

## Odkazy bez hranatých závorek

Autolink <https://example.org>, e-mail <user@user.abc> a holá adresa https://example.org/stranka.
Závorka v adrese neukončí odkaz: [Rust](https://cs.wikipedia.org/wiki/Rust_(programovací_jazyk)).

Odkaz přes definici: [dokumentace][docs] a zkrácený [docs][].

[docs]: https://example.org/docs "Dokumentace"

## Odsazený kód a escapy

Za prázdným řádkem je odsazený blok kódu:

    fn odsazeny() {
        println!("kód");
    }

Escapované znaky \*nejsou kurzíva\*, \[nejsou odkaz\] a \# není tag.

## HTML

Podporované značky na jednom řádku: <b>tučně</b>, <i>kurzíva</i>, <s>přeškrtnuté</s>,
<kbd>Ctrl</kbd>+<kbd>S</kbd>, <mark style="background: #ffd700">podbarvení</mark>, zlom<br>řádku.
Ostatní HTML (`<div>`, `<details>`, `<table>`) se ukazuje jako zdroj.
