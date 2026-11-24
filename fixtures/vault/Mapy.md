---
tags: [mapy, fáze-6]
---

# Mapy

Blok `map` kreslí dlaždice OpenStreetMap, nebo vlastní obrázek jako podklad. Dlaždice se
stahují jen po zapnutí volby v Nastavení › Mapa (jinak se ukážou jen už stažené).

## Značky zapsané ručně

Souřadnice jsou `šířka, délka`.

```map
zoom: 7
marker: 50.0755, 14.4378 | Praha | [[Základy]]
marker: 49.1951, 16.6068 | Brno
marker: 49.8175, 15.4730 | Střed republiky
```

## Mapa poznámek

Poznámky s vlastností `location: [50.08, 14.43]` (nebo `location: 50.08, 14.43`) se zobrazí
jako značky; `property:` mění název vlastnosti.

```map
tag: místo
height: 360
```

## Vlastní obrázek jako podklad

U obrázku jsou souřadnice pixely `x, y`.

```map
image: Přílohy/mapa.png
marker: 120, 80 | Hrad
marker: 300, 200 | Přístav | [[Základy]]
```
