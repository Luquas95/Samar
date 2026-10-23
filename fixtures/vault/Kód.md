# Kód

Inline `kód` a ``kód s ` backtickem``.

```bash
# Komentář
sudo pacman -Syu
cargo build --release && ./target/release/samar
```

```yaml
klic: hodnota
seznam:
  - a
  - b
```

```javascript
const x = [1, 2, 3].map(n => n * 2);
console.log(`výsledek: ${x}`);
```

```rust
fn main() {
    println!("Ahoj, Samare!");
}
```

```html
<div class="karta">Ahoj</div>
```

```ini
[sekce]
klic = hodnota
```

```env
API_KEY=nikdy-necommitovat
```

```
Blok bez jazyka.
```

~~~python
print("Blok ohraničený vlnovkami")
~~~

    Odsazený blok kódu
    (4 mezery).

````markdown
```bash
vnořený blok kódu
```
````
