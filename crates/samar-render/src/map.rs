//! Matematika map: projekce Web Mercator, výběr dlaždic OpenStreetMap a přizpůsobení pohledu
//! značkám. Nic tu nekreslí ani nestahuje; kreslí aplikace (`samar-app`).

/// Velikost dlaždice OSM v pixelech.
pub const TILE: f64 = 256.0;
/// Nejvyšší přiblížení, které OSM nabízí pro běžné dlaždice.
pub const MAX_ZOOM: u8 = 19;
/// Nejvíc dlaždic pro jeden pohled (ochrana proti zahlcení serveru i paměti).
pub const MAX_TILES: usize = 64;
/// Nejvyšší šířka zeměpisné šířky, kterou Mercator zvládne.
const MAX_LAT: f64 = 85.051_128_78;

/// Souřadnice zeměpisná šířka (`lat`) a délka (`lon`) ve stupních.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    /// Souřadnice, jsou-li platné (konečné a v mezích).
    pub fn new(lat: f64, lon: f64) -> Option<Self> {
        (lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0)
            .then_some(Self { lat, lon })
    }
}

/// Dlaždice pyramidy: přiblížení a sloupec s řádkem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileId {
    pub zoom: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    /// Adresa dlaždice na serveru OSM.
    pub fn url(&self) -> String {
        format!(
            "https://tile.openstreetmap.org/{}/{}/{}.png",
            self.zoom, self.x, self.y
        )
    }

    /// Cesta v cache: `zoom/x/y.png`.
    pub fn cache_path(&self) -> String {
        format!("{}/{}/{}.png", self.zoom, self.x, self.y)
    }
}

/// Pixely „světa“ při přiblížení `zoom` (celý svět je `TILE * 2^zoom` široký).
fn world(zoom: u8) -> f64 {
    TILE * f64::from(1u32 << zoom.min(MAX_ZOOM))
}

/// Souřadnice → pixel ve světě při přiblížení `zoom`.
pub fn project(point: LatLon, zoom: u8) -> (f64, f64) {
    let size = world(zoom);
    let lat = point.lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let x = (point.lon + 180.0) / 360.0 * size;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * size;
    (x, y)
}

/// Pohled na mapu: střed a přiblížení v plátně `width` × `height` pixelů.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub center: LatLon,
    pub zoom: u8,
    pub width: f64,
    pub height: f64,
}

impl View {
    /// Pixel plátna (od levého horního rohu) pro souřadnici.
    pub fn to_screen(&self, point: LatLon) -> (f64, f64) {
        let (cx, cy) = project(self.center, self.zoom);
        let (x, y) = project(point, self.zoom);
        (x - cx + self.width / 2.0, y - cy + self.height / 2.0)
    }

    /// Dlaždice, které pokrývají plátno, i s pozicí jejich levého horního rohu na plátně.
    /// Vrací nejvýš [`MAX_TILES`] dlaždic, od středu ven by se řadily jinde.
    pub fn tiles(&self) -> Vec<(TileId, f64, f64)> {
        let (cx, cy) = project(self.center, self.zoom);
        let left = cx - self.width / 2.0;
        let top = cy - self.height / 2.0;
        let count = 1u32 << self.zoom.min(MAX_ZOOM);
        let first_x = (left / TILE).floor() as i64;
        let last_x = ((left + self.width) / TILE).floor() as i64;
        let first_y = (top / TILE).floor().max(0.0) as i64;
        let last_y = (((top + self.height) / TILE).floor() as i64).min(i64::from(count) - 1);
        let mut out = Vec::new();
        for ty in first_y..=last_y {
            for tx in first_x..=last_x {
                if out.len() >= MAX_TILES {
                    return out;
                }
                // Svět se opakuje do stran.
                let wrapped = tx.rem_euclid(i64::from(count)) as u32;
                out.push((
                    TileId {
                        zoom: self.zoom.min(MAX_ZOOM),
                        x: wrapped,
                        y: ty as u32,
                    },
                    tx as f64 * TILE - left,
                    ty as f64 * TILE - top,
                ));
            }
        }
        out
    }
}

/// Střed a přiblížení, aby se všechny body vešly do plátna s okrajem `margin` pixelů.
/// Jeden bod (nebo žádný) dá přiblížení `single_zoom`.
pub fn fit(points: &[LatLon], width: f64, height: f64, margin: f64, single_zoom: u8) -> View {
    let Some(first) = points.first() else {
        return View {
            center: LatLon {
                lat: 20.0,
                lon: 0.0,
            },
            zoom: 2,
            width,
            height,
        };
    };
    let mut min = (first.lat, first.lon);
    let mut max = min;
    for p in points {
        min = (min.0.min(p.lat), min.1.min(p.lon));
        max = (max.0.max(p.lat), max.1.max(p.lon));
    }
    let center = LatLon {
        lat: (min.0 + max.0) / 2.0,
        lon: (min.1 + max.1) / 2.0,
    };
    let usable = (
        (width - 2.0 * margin).max(1.0),
        (height - 2.0 * margin).max(1.0),
    );
    let mut zoom = single_zoom.min(MAX_ZOOM);
    if points.len() > 1 {
        zoom = 0;
        for z in (0..=MAX_ZOOM).rev() {
            let (x0, y0) = project(
                LatLon {
                    lat: max.0,
                    lon: min.1,
                },
                z,
            );
            let (x1, y1) = project(
                LatLon {
                    lat: min.0,
                    lon: max.1,
                },
                z,
            );
            if (x1 - x0).abs() <= usable.0 && (y1 - y0).abs() <= usable.1 {
                zoom = z;
                break;
            }
        }
    }
    View {
        center,
        zoom,
        width,
        height,
    }
}

/// Souřadnice z textu `50.08, 14.43` (též se středníkem nebo mezerou).
pub fn parse_lat_lon(text: &str) -> Option<LatLon> {
    let parts: Vec<&str> = text
        .split([',', ';', ' '])
        .filter(|p| !p.trim().is_empty())
        .collect();
    let [lat, lon] = parts.as_slice() else {
        return None;
    };
    LatLon::new(lat.trim().parse().ok()?, lon.trim().parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRAGUE: LatLon = LatLon {
        lat: 50.0755,
        lon: 14.4378,
    };

    #[test]
    fn projection_matches_known_tile_coordinates() {
        // Praha při zoomu 10 leží v dlaždici 553/346.
        let (x, y) = project(PRAGUE, 10);
        assert_eq!(((x / TILE) as u32, (y / TILE) as u32), (553, 346));
        // Střed světa.
        let (x, y) = project(LatLon { lat: 0.0, lon: 0.0 }, 1);
        assert!((x - 256.0).abs() < 1e-6 && (y - 256.0).abs() < 1e-6);
    }

    #[test]
    fn view_covers_the_canvas_with_tiles_and_centers_the_point() {
        let view = View {
            center: PRAGUE,
            zoom: 10,
            width: 600.0,
            height: 300.0,
        };
        let (x, y) = view.to_screen(PRAGUE);
        assert!((x - 300.0).abs() < 1e-6 && (y - 150.0).abs() < 1e-6);
        let tiles = view.tiles();
        assert!(tiles.iter().any(|(t, _, _)| (t.x, t.y) == (553, 346)));
        // Pokrytí: nejlevější dlaždice začíná vlevo od plátna, nejpravější končí za ním.
        let min_x = tiles.iter().map(|t| t.1).fold(f64::MAX, f64::min);
        let max_x = tiles.iter().map(|t| t.1 + TILE).fold(f64::MIN, f64::max);
        assert!(min_x <= 0.0 && max_x >= 600.0);
        assert!(tiles.len() <= MAX_TILES);
    }

    #[test]
    fn tiles_wrap_around_the_antimeridian_and_stay_in_the_pyramid() {
        let view = View {
            center: LatLon {
                lat: 0.0,
                lon: 179.9,
            },
            zoom: 3,
            width: 800.0,
            height: 800.0,
        };
        let tiles = view.tiles();
        assert!(tiles.iter().all(|(t, _, _)| t.x < 8 && t.y < 8));
        assert!(tiles.iter().any(|(t, _, _)| t.x == 0), "svět se opakuje");
    }

    #[test]
    fn fit_picks_the_deepest_zoom_that_shows_all_points() {
        let brno = LatLon {
            lat: 49.1951,
            lon: 16.6068,
        };
        let view = fit(&[PRAGUE, brno], 600.0, 300.0, 20.0, 12);
        for p in [PRAGUE, brno] {
            let (x, y) = view.to_screen(p);
            assert!(
                (0.0..=600.0).contains(&x) && (0.0..=300.0).contains(&y),
                "{x} {y}"
            );
        }
        let deeper = View {
            zoom: view.zoom + 1,
            ..view
        };
        let (x, _) = deeper.to_screen(PRAGUE);
        let (x2, _) = deeper.to_screen(brno);
        assert!((x - x2).abs() > 600.0 - 40.0 || view.zoom == MAX_ZOOM);
        // Jeden bod = požadované přiblížení.
        assert_eq!(fit(&[PRAGUE], 600.0, 300.0, 20.0, 12).zoom, 12);
        assert_eq!(fit(&[], 600.0, 300.0, 20.0, 12).zoom, 2);
    }

    #[test]
    fn coordinates_are_parsed_and_validated() {
        assert_eq!(parse_lat_lon("50.08, 14.43"), LatLon::new(50.08, 14.43));
        assert_eq!(parse_lat_lon("50.08;14.43"), LatLon::new(50.08, 14.43));
        assert!(parse_lat_lon("91, 0").is_none());
        assert!(parse_lat_lon("1, 2, 3").is_none());
        assert!(parse_lat_lon("NaN, 1").is_none());
        assert!(parse_lat_lon("abc").is_none());
    }

    #[test]
    fn tile_urls_and_cache_paths() {
        let tile = TileId {
            zoom: 10,
            x: 550,
            y: 340,
        };
        assert_eq!(tile.url(), "https://tile.openstreetmap.org/10/550/340.png");
        assert_eq!(tile.cache_path(), "10/550/340.png");
    }
}
