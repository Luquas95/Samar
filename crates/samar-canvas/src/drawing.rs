//! Společné rozhraní kreseb: aplikace s Canvasem, Excalidrawem i draw.io pracuje stejně.

use crate::scene::Scene;

/// Nástroj kreslení.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    /// Výběr a přesun prvků.
    Select,
    /// Obdélník (na plátně karta).
    Rect,
    Ellipse,
    Diamond,
    /// Čára bez šipky.
    Line,
    /// Šipka (na plátně hrana mezi kartami).
    Arrow,
    /// Volná kresba tužkou.
    Draw,
    Text,
    /// Skupina (jen plátno).
    Group,
}

impl Tool {
    /// Jak se nástroj jmenuje v liště.
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Výběr",
            Tool::Rect => "Obdélník",
            Tool::Ellipse => "Elipsa",
            Tool::Diamond => "Kosočtverec",
            Tool::Line => "Čára",
            Tool::Arrow => "Šipka",
            Tool::Draw => "Tužka",
            Tool::Text => "Text",
            Tool::Group => "Skupina",
        }
    }
}

/// Kresba, kterou jde zobrazit, upravit a uložit zpět do zdrojového formátu.
pub trait Drawing {
    /// Scéna k vykreslení. `preview` vrátí úryvek poznámky pro kartu souboru (nebo `None`).
    fn scene(&self, preview: &dyn Fn(&str) -> Option<String>) -> Scene;

    /// Nástroje, které formát umí.
    fn tools(&self) -> &'static [Tool];

    /// Posune prvek `id` o `delta` (u skupiny i s jejím obsahem). Vrací, zda se něco změnilo.
    fn move_by(&mut self, id: &str, delta: [f32; 2]) -> bool;

    /// Změní velikost prvku (levý horní roh zůstává).
    fn resize(&mut self, _id: &str, _size: [f32; 2]) -> bool {
        false
    }

    /// Smaže prvek (a co na něm závisí).
    fn delete(&mut self, id: &str) -> bool;

    /// Text prvku, jde-li upravit.
    fn text_of(&self, id: &str) -> Option<String>;

    /// Přepíše text prvku.
    fn set_text(&mut self, id: &str, text: &str) -> bool;

    /// Soubor, který prvek odkazuje (karta souboru na plátně); dvojklik ho otevře.
    fn open_target(&self, _id: &str) -> Option<String> {
        None
    }

    /// Přidá kartu souboru (jen plátno) s levým horním rohem v `at`.
    fn add_file_card(&mut self, _path: &str, _at: [f32; 2]) -> Option<String> {
        None
    }

    /// Přidá prvek nástrojem `tool`: `points` jsou body tažení (u tvarů první a poslední),
    /// `text` je obsah pro textové nástroje. Vrací id nového prvku.
    fn add(&mut self, tool: Tool, points: &[[f32; 2]], text: &str) -> Option<String>;

    /// Zdrojový text souboru po úpravách.
    fn serialize(&self) -> String;
}

/// Nové id prvku: 16 hex znaků ze systémového času a čítače.
pub(crate) fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = nanos ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    format!("{mixed:016x}")
}

/// Pole pod `key` v objektu `root` (JSON dokumentu). Kořen, který není objekt, a hodnota, která
/// není pole, se nahradí prázdnými, takže to nikdy nepanikaří.
pub(crate) fn json_array<'a>(
    root: &'a mut serde_json::Value,
    key: &str,
) -> &'a mut Vec<serde_json::Value> {
    use serde_json::Value;
    match root {
        Value::Object(object) => {
            let entry = object
                .entry(key.to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
            as_array(entry)
        }
        other => {
            *other = Value::Object(serde_json::Map::new());
            json_array(other, key)
        }
    }
}

/// Hodnota jako pole; co pole není, se nahradí prázdným.
fn as_array(value: &mut serde_json::Value) -> &mut Vec<serde_json::Value> {
    match value {
        serde_json::Value::Array(array) => array,
        other => {
            *other = serde_json::Value::Array(Vec::new());
            as_array(other)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let ids: std::collections::HashSet<String> = (0..100).map(|_| new_id()).collect();
        assert_eq!(ids.len(), 100);
        assert!(ids.iter().all(|id| id.len() == 16));
    }
}
