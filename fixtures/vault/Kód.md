# Kód

Inline `kód` a ``kód s ` backtickem``.

```bash
# Komentář
sudo pacman -Syu
cargo build --release && ./target/release/samar
```

Dlouhý řádek kódu se při zalamování nezalomí, blok se posouvá do strany sám:

```rust
let vysledek = poznamky.iter().filter(|p| p.tagy.contains("projekt")).map(|p| (p.nazev.clone(), p.upraveno, p.velikost)).collect::<Vec<_>>();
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
; Komentář
[sekce]
klic = hodnota
port = 8080
```

```toml
[balicek]
nazev = "samar"
verze = "0.1.0"
zapnuto = true
tagy = ["a", "b"]
```

```env
# Komentář
API_KEY=nikdy-necommitovat
export PORT=3000
```

```php
$jmeno = "Samar";
echo strlen($jmeno); // délka
```

```typescript
interface Poznamka { nazev: string }
const p: Poznamka = { nazev: "Úvod" };
```

```json
{ "klic": [1, true, null], "text": "hodnota" }
```

```sql
SELECT nazev FROM poznamky WHERE id = 1; -- jedna poznámka
```

```rust
/* Víceřádkový
   komentář */
let ok = true;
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
