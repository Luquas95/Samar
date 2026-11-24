//! Radar: poznámky podle témat (výseče) a priority (kruhy). Čím vyšší priorita, tím blíž ke
//! středu; poznámky bez priority leží na vnějším kruhu.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// Počet kruhů radaru (poslední je „bez priority“).
pub const RINGS: usize = 4;

/// Poznámka na radaru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadarItem {
    pub path: String,
    pub title: String,
    /// Téma (výseč); prázdné = „Bez tématu“.
    pub topic: String,
    /// Priorita z vlastnosti poznámky: `1`–`3`, `high`/`medium`/`low`, `vysoká`/`střední`/`nízká`.
    pub priority: String,
}

/// Bod radaru v jednotkovém kruhu (střed `[0, 0]`, poloměr 1).
#[derive(Debug, Clone, PartialEq)]
pub struct RadarPoint {
    /// Index položky ve vstupu.
    pub item: usize,
    pub x: f32,
    pub y: f32,
    /// Index tématu v seznamu výseček.
    pub topic: usize,
    /// Kruh: 0 = nejvyšší priorita … [`RINGS`] − 1 = bez priority.
    pub ring: usize,
}

/// Kruh podle priority; neznámá hodnota padá do posledního kruhu.
pub fn ring_of(priority: &str) -> usize {
    match priority.trim().to_lowercase().as_str() {
        "1" | "high" | "vysoká" | "vysoka" | "urgent" | "vysoké" => 0,
        "2" | "medium" | "střední" | "stredni" | "normal" => 1,
        "3" | "low" | "nízká" | "nizka" | "nízké" => 2,
        _ => RINGS - 1,
    }
}

/// Rozloží položky na radar. Vrací názvy témat (abecedně, „Bez tématu“ na konci) a body.
pub fn radar(items: &[RadarItem]) -> (Vec<String>, Vec<RadarPoint>) {
    let none = "Bez tématu".to_owned();
    let mut topics: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        let topic = if item.topic.trim().is_empty() {
            none.clone()
        } else {
            item.topic.trim().to_owned()
        };
        topics.entry(topic).or_default().push(i);
    }
    // „Bez tématu“ vždy poslední.
    let mut names: Vec<String> = topics.keys().filter(|t| **t != none).cloned().collect();
    if topics.contains_key(&none) {
        names.push(none);
    }
    let sectors = names.len().max(1) as f32;
    let mut points = Vec::with_capacity(items.len());
    for (topic, name) in names.iter().enumerate() {
        let members = &topics[name];
        // V každém kruhu se položky rozdělí po výseči rovnoměrně.
        let mut by_ring: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &i in members {
            by_ring
                .entry(ring_of(&items[i].priority))
                .or_default()
                .push(i);
        }
        for (ring, list) in by_ring {
            let inner = (ring as f32 + 0.15) / RINGS as f32;
            let outer = (ring as f32 + 0.85) / RINGS as f32;
            for (slot, &i) in list.iter().enumerate() {
                let t = (slot as f32 + 0.5) / list.len() as f32;
                let angle = (topic as f32 + 0.1 + 0.8 * t) / sectors * TAU;
                // Střídavý poloměr uvnitř kruhu, aby se body ve stejném úhlu nepřekrývaly.
                let radius = inner + (outer - inner) * [0.25, 0.75, 0.5][slot % 3];
                points.push(RadarPoint {
                    item: i,
                    x: radius * angle.cos(),
                    y: radius * angle.sin(),
                    topic,
                    ring,
                });
            }
        }
    }
    (names, points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, topic: &str, priority: &str) -> RadarItem {
        RadarItem {
            path: path.into(),
            title: path.into(),
            topic: topic.into(),
            priority: priority.into(),
        }
    }

    #[test]
    fn priorities_map_to_rings() {
        assert_eq!(ring_of("High"), 0);
        assert_eq!(ring_of("2"), 1);
        assert_eq!(ring_of(" nízká "), 2);
        assert_eq!(ring_of(""), RINGS - 1);
        assert_eq!(ring_of("cokoli"), RINGS - 1);
    }

    #[test]
    fn items_land_in_their_topic_sector_and_ring() {
        let items = [
            item("a", "web", "1"),
            item("b", "web", "3"),
            item("c", "hudba", "high"),
            item("d", "", ""),
            item("e", "web", ""),
        ];
        let (topics, points) = radar(&items);
        assert_eq!(topics, ["hudba", "web", "Bez tématu"]);
        assert_eq!(points.len(), 5);
        let sector = TAU / 3.0;
        for point in &points {
            let angle = point.y.atan2(point.x).rem_euclid(TAU);
            let expected = point.topic as f32;
            assert!(
                angle >= expected * sector && angle <= (expected + 1.0) * sector,
                "{point:?}"
            );
            let radius = (point.x * point.x + point.y * point.y).sqrt();
            let ring = point.ring as f32;
            assert!(
                radius >= ring / RINGS as f32 && radius <= (ring + 1.0) / RINGS as f32,
                "{point:?} {radius}"
            );
            assert!(radius <= 1.0);
        }
        let ring_of_item = |path: &str| {
            let i = items
                .iter()
                .position(|it| it.path == path)
                .expect("položka");
            points.iter().find(|p| p.item == i).expect("bod").ring
        };
        assert!(ring_of_item("a") < ring_of_item("b"));
        assert_eq!(ring_of_item("e"), RINGS - 1);
    }

    #[test]
    fn empty_input_is_an_empty_radar() {
        let (topics, points) = radar(&[]);
        assert!(topics.is_empty() && points.is_empty());
    }
}
