# 0044: Přílohy: obrázek ze schránky přes `wl-paste`, přetažení souborů úpravou winitu na Waylandu

- **Stav:** Přijato (2026-12-17)
- **Datum:** 2026-12-16
- **Souvisí:** [0035](0035-bloky-sloupce-osa-statblock-a-mapy.md), [0042](0042-android-ime.md), issue #216

## Kontext

Do poznámky šlo přílohu dostat jen ručním zkopírováním souboru a napsáním odkazu (#216). Chybělo
vložení obrázku ze schránky a přetažení souboru z jiné aplikace.

Ověřený stav knihoven:

- Schránka Iced 0.14 (`window_clipboard` 0.5, na Waylandu `smithay-clipboard` 0.7) umí jen text:
  povolené typy MIME jsou `text/plain;charset=utf-8`, `UTF8_STRING` a `text/plain`.
- Wayland backend winitu 0.30.13 nemá `wl_data_device` pro přetahování: `WindowEvent::DroppedFile`
  posílá jen na X11, Windows a macOS. Iced událost `FileDropped` předává, na Waylandu ale nevznikne.

## Zvažované varianty

1. **Schránka:** vlastní kopie `smithay-clipboard` s čtením libovolného typu a průchod až do Iced
   (vlastní akce schránky ve `vendor/iced_winit`). Bez nového programu, ale další kopie knihovny
   a zásah do runtime Iced kvůli jedné funkci.
2. **Schránka:** knihovna `arboard` s `wayland-data-control`. Nová závislost, druhé spojení se
   serverem a protokol, který GNOME nemá.
3. **Schránka:** `wl-paste` (Wayland) a `xclip` (X11) mimo hlavní vlákno, jen když ve schránce není
   text. Žádný kód navíc v knihovnách; potřebuje balík `wl-clipboard` (na Waylandu běžný).
4. **Přetažení:** v kopii winitu (`vendor/winit`, už kvůli ADR 0042) přidat `wl_data_device`
   z `smithay-client-toolkit`, které winit už používá.

## Rozhodnutí

Varianta 3 pro schránku a varianta 4 pro přetažení. Úprava winitu je jeden nový soubor
(`platform_impl/linux/wayland/dnd.rs`) a tři řádky v `state.rs`, `seat/mod.rs` a `mod.rs`.
Nabídka s `text/uri-list` se přijme jako kopie, během tažení jde `CursorMoved` (ukazatel je v tu
chvíli zabraný a wl_pointer nic nehlásí), po puštění se seznam přečte v samostatném vlákně
a pošle se `DroppedFile` pro každý místní soubor (`file://` s prázdným hostem nebo `localhost`).

## Důsledky

- Bez `wl-paste`/`xclip` vložení obrázku ohlásí, který program chybí. Na Androidu zatím
  vložení obrázku ani přetažení není.
- Při povýšení winitu je potřeba úpravu přenést (nebo zahodit, až ji winit bude mít sám).
- Obrázky z internetu se stahují jen s výslovnou globální volbou `images.network` (jako dlaždice
  map, ADR 0035).

## Doplněk 2026-12-17

Rozhodnutí je implementované (#216, PR #245), proto stav **Přijato**: čtení obrázku ze schránky
`system::clipboard_image` v `samar-app/src/system.rs`, ukládání v `samar_core::attachments`,
přetažení v `vendor/winit/src/platform_impl/linux/wayland/dnd.rs`. Na Androidu vložení obrázku
ani přetažení dál není.
