//! Excalidraw: `.excalidraw` (čisté JSON) a `.excalidraw.md` (formát pluginu Excalidraw pro
//! Obsidian, kresba v bloku `compressed-json` nebo `json`).
//!
//! Dokument se drží jako `serde_json::Value`, aby se při uložení neztratilo nic, co Samar
//! nezná. Kresba se vždy ukládá jako čitelný blok `json` (plugin čte oba bloky). Kreslí se
//! čistě (bez „ručního“ vzhledu `roughness`).

use serde_json::{Value, json};

use crate::color::{self, Rgba};
use crate::drawing::{Drawing, Tool, new_id};
use crate::scene::{Align, Geometry, Scene, Shape};

/// Chyba čtení kresby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawingError(pub String);

impl std::fmt::Display for DrawingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DrawingError {}

const HEAD: &str = "---\n\nexcalidraw-plugin: parsed\ntags: [excalidraw]\n\n---\n\
==⚠  Switch to EXCALIDRAW VIEW in the MORE OPTIONS menu of this document. ⚠== \
You can decompress Drawing data with the command palette: 'Decompress current Excalidraw file'. \
For more info check in plugin settings under 'Saving'\n\n\n# Excalidraw Data\n\n";
const TEXT_ELEMENTS: &str = "## Text Elements";
const EMBEDDED: &str = "## Embedded Files";
const DRAWING: &str = "## Drawing";
const DEFAULT_STROKE: &str = "#1e1e1e";
const DEFAULT_FONT: f32 = 20.0;
/// Nejvíc znaků rozbalené kresby (ochrana před archivní bombou).
const MAX_DRAWING_UNITS: usize = 32 * 1024 * 1024;

/// Je soubor kresba Excalidrawu (podle názvu)?
pub fn is_excalidraw_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".excalidraw") || lower.ends_with(".excalidraw.md")
}

#[derive(Debug, Clone, PartialEq)]
enum Container {
    /// Čisté JSON.
    Json,
    /// Markdown pluginu: hlavička před `## Text Elements` a sekce Embedded Files.
    Markdown {
        head: String,
        embedded: Option<String>,
    },
}

/// Kresba Excalidraw.
#[derive(Debug, Clone, PartialEq)]
pub struct ExcalidrawDoc {
    root: Value,
    container: Container,
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn number(value: &Value, key: &str, default: f32) -> f32 {
    value
        .get(key)
        .and_then(Value::as_f64)
        .map_or(default, |n| n as f32)
}

fn is_deleted(element: &Value) -> bool {
    element.get("isDeleted").and_then(Value::as_bool) == Some(true)
}

/// Text mezi řádkem `## Text Elements` a dalším nadpisem nebo `%%`, rozdělený na `(id, text)`.
fn parse_text_elements(section: &str) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in section.lines() {
        // Prvek končí kotvou `^id` na konci řádku.
        if let Some((text, id)) = line.rsplit_once(" ^")
            && !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            current.push(text);
            result.push((id.to_owned(), current.join("\n")));
            current.clear();
        } else if let Some(id) = line.strip_prefix('^').filter(|id| !id.is_empty()) {
            result.push((id.to_owned(), current.join("\n")));
            current.clear();
        } else if !line.trim().is_empty() || !current.is_empty() {
            current.push(line);
        }
    }
    result
}

/// Vybere z textu `.excalidraw.md` JSON kresby (a rozloží zbytek na hlavičku a přílohy).
fn parse_markdown(text: &str) -> Result<(Value, Container), DrawingError> {
    let drawing_at = text.find(DRAWING).unwrap_or(0);
    let fence_start = text[drawing_at..]
        .find("```")
        .map(|i| drawing_at + i)
        .ok_or_else(|| DrawingError("V souboru chybí blok s kresbou (```json).".into()))?;
    let after_fence = &text[fence_start + 3..];
    let (info, rest) = after_fence.split_once('\n').unwrap_or((after_fence, ""));
    let body = rest
        .split_once("```")
        .map(|(body, _)| body)
        .ok_or_else(|| DrawingError("Blok s kresbou není ukončený.".into()))?;
    let json_text = match info.trim() {
        "compressed-json" => {
            let packed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
            let units = crate::lzdecode::decompress_base64(&packed, MAX_DRAWING_UNITS).ok_or_else(
                || {
                    DrawingError(
                        "Stlačenou kresbu se nepodařilo rozbalit (poškozená, nebo příliš velká)."
                            .into(),
                    )
                },
            )?;
            String::from_utf16(&units)
                .map_err(|_| DrawingError("Rozbalená kresba není platný text.".into()))?
        }
        "json" | "" => body.to_owned(),
        other => return Err(DrawingError(format!("Neznámý blok kresby „{other}“."))),
    };
    let mut root: Value = serde_json::from_str(json_text.trim())
        .map_err(|e| DrawingError(format!("Kresba není platný JSON: {e}")))?;

    let section_end = |from: usize| text[from..].find("\n%%").map_or(text.len(), |i| from + i);
    let text_at = text.find(TEXT_ELEMENTS);
    if let Some(at) = text_at {
        let body_start = at + TEXT_ELEMENTS.len();
        let end = text[body_start..]
            .find(EMBEDDED)
            .map_or_else(|| section_end(body_start), |i| body_start + i);
        let restored = parse_text_elements(&text[body_start..end]);
        if let Some(elements) = root.get_mut("elements").and_then(Value::as_array_mut) {
            for element in elements {
                let missing = string(element, "text").is_none_or(str::is_empty);
                let id = string(element, "id").map(str::to_owned);
                if string(element, "type") == Some("text")
                    && missing
                    && let Some((_, restored)) = restored
                        .iter()
                        .find(|(rid, _)| Some(rid.as_str()) == id.as_deref())
                    && let Some(object) = element.as_object_mut()
                {
                    object.insert("text".into(), json!(restored));
                    object.insert("originalText".into(), json!(restored));
                }
            }
        }
    }
    let head = match text_at.or_else(|| text.find(DRAWING)) {
        Some(at) => text[..at].to_owned(),
        None => HEAD.to_owned(),
    };
    let embedded = text.find(EMBEDDED).map(|at| {
        let body_start = at + EMBEDDED.len();
        text[body_start..section_end(body_start)]
            .trim_matches('\n')
            .to_owned()
    });
    Ok((root, Container::Markdown { head, embedded }))
}

impl ExcalidrawDoc {
    /// Prázdná kresba ve formátu `.excalidraw.md` (`markdown`) nebo `.excalidraw`.
    pub fn empty(markdown: bool) -> Self {
        Self {
            root: json!({
                "type": "excalidraw", "version": 2, "source": "https://github.com/Luquas95/Samar",
                "elements": [],
                "appState": { "gridSize": null, "viewBackgroundColor": "#ffffff" },
                "files": {},
            }),
            container: if markdown {
                Container::Markdown {
                    head: HEAD.to_owned(),
                    embedded: None,
                }
            } else {
                Container::Json
            },
        }
    }

    /// Přečte kresbu; `markdown` říká, že jde o `.excalidraw.md`. Prázdný soubor je prázdná kresba.
    pub fn parse(text: &str, markdown: bool) -> Result<Self, DrawingError> {
        if text.trim().is_empty() {
            return Ok(Self::empty(markdown));
        }
        let (root, container) = if markdown && !text.trim_start().starts_with('{') {
            parse_markdown(text)?
        } else {
            let root: Value = serde_json::from_str(text)
                .map_err(|e| DrawingError(format!("Kresba není platný JSON: {e}")))?;
            (root, Container::Json)
        };
        if !root.is_object() {
            return Err(DrawingError("Kresba musí být objekt JSON.".into()));
        }
        Ok(Self { root, container })
    }

    fn elements(&self) -> &[Value] {
        self.root
            .get("elements")
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn elements_mut(&mut self) -> &mut Vec<Value> {
        crate::drawing::json_array(&mut self.root, "elements")
    }

    /// Počet živých (nesmazaných) prvků.
    pub fn len(&self) -> usize {
        self.elements().iter().filter(|e| !is_deleted(e)).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn element(&self, id: &str) -> Option<&Value> {
        self.elements()
            .iter()
            .find(|e| string(e, "id") == Some(id) && !is_deleted(e))
    }

    fn element_mut(&mut self, id: &str) -> Option<&mut Value> {
        self.elements_mut()
            .iter_mut()
            .find(|e| string(e, "id") == Some(id) && !is_deleted(e))
    }

    fn background(&self) -> Option<Rgba> {
        self.root
            .get("appState")
            .and_then(|a| string(a, "viewBackgroundColor"))
            .and_then(color::parse)
            .or(Some([255, 255, 255, 255]))
    }

    /// Prvky, které se mají hýbat spolu s `id`: skupina (nejvnější `groupIds`) a text uvnitř.
    fn together(&self, id: &str) -> Vec<String> {
        let Some(target) = self.element(id) else {
            return Vec::new();
        };
        let group = target
            .get("groupIds")
            .and_then(Value::as_array)
            .and_then(|ids| ids.last())
            .and_then(Value::as_str)
            .map(str::to_owned);
        let mut result: Vec<String> = vec![id.to_owned()];
        for element in self.elements().iter().filter(|e| !is_deleted(e)) {
            let Some(other) = string(element, "id") else {
                continue;
            };
            let in_group = group.as_deref().is_some_and(|g| {
                element
                    .get("groupIds")
                    .and_then(Value::as_array)
                    .is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(g)))
            });
            let bound = string(element, "containerId") == Some(id);
            if (in_group || bound) && !result.iter().any(|r| r == other) {
                result.push(other.to_owned());
            }
        }
        result
    }

    /// Šipky a čáry připojené k posunutým prvkům (`startBinding`/`endBinding`) posunou připojený
    /// konec, druhý zůstane na místě. Připojené oběma konci se posunou celé.
    fn follow_bindings(&mut self, moved: &[String], delta: [f32; 2]) {
        let is_moved = |element: &Value, key: &str| {
            element
                .get(key)
                .and_then(|b| string(b, "elementId"))
                .is_some_and(|i| moved.iter().any(|m| m == i))
        };
        for element in self.elements_mut().iter_mut() {
            if is_deleted(element)
                || string(element, "id").is_some_and(|i| moved.iter().any(|m| m == i))
            {
                continue;
            }
            let (start, end) = (
                is_moved(element, "startBinding"),
                is_moved(element, "endBinding"),
            );
            let Some(object) = element.as_object_mut() else {
                continue;
            };
            if start && end {
                shift(object, delta);
                continue;
            }
            if !start && !end {
                continue;
            }
            move_end(object, start, delta);
        }
    }

    /// Absolutní poloha začátku (`start`) nebo konce šipky či čáry.
    fn end_point(element: &Value, start: bool) -> Option<[f32; 2]> {
        let points = element.get("points")?.as_array()?;
        let point = if start {
            points.first()?
        } else {
            points.last()?
        }
        .as_array()?;
        let coord = |axis: usize| point.get(axis).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        Some([
            number(element, "x", 0.0) + coord(0),
            number(element, "y", 0.0) + coord(1),
        ])
    }

    /// Po změně velikosti tvaru `id` z obdélníku `old` posune připojené konce šipek tak, aby
    /// zůstaly na stejném poměrném místě tvaru.
    fn follow_resize(&mut self, id: &str, old: [f32; 4], new: [f32; 4]) {
        for element in self.elements_mut().iter_mut() {
            if is_deleted(element) {
                continue;
            }
            for (key, start) in [("startBinding", true), ("endBinding", false)] {
                let bound = element
                    .get(key)
                    .and_then(|b| string(b, "elementId"))
                    .is_some_and(|i| i == id);
                if !bound {
                    continue;
                }
                let Some(at) = Self::end_point(element, start) else {
                    continue;
                };
                let mut delta = [0.0; 2];
                for axis in 0..2 {
                    let fraction = (at[axis] - old[axis]) / old[axis + 2].max(1.0);
                    delta[axis] = new[axis] + fraction * new[axis + 2] - at[axis];
                }
                if let Some(object) = element.as_object_mut() {
                    move_end(object, start, delta);
                }
            }
        }
    }

    fn shape_of(&self, element: &Value) -> Option<Shape> {
        let id = string(element, "id")?.to_owned();
        let kind = string(element, "type")?;
        let (x, y) = (number(element, "x", 0.0), number(element, "y", 0.0));
        let (w, h) = (
            number(element, "width", 0.0),
            number(element, "height", 0.0),
        );
        let stroke = string(element, "strokeColor")
            .and_then(color::parse)
            .or(Some([30, 30, 30, 255]));
        let fill = string(element, "backgroundColor").and_then(color::parse);
        let geometry = match kind {
            "rectangle" | "image" | "frame" | "magicframe" | "embeddable" | "iframe" => {
                let radius = if element.get("roundness").is_some_and(|r| !r.is_null()) {
                    (w.abs().min(h.abs()) * 0.25).min(32.0)
                } else {
                    0.0
                };
                Geometry::Rect { x, y, w, h, radius }
            }
            "ellipse" => Geometry::Ellipse { x, y, w, h },
            "diamond" => Geometry::Diamond { x, y, w, h },
            "line" | "arrow" | "freedraw" => {
                let points: Vec<[f32; 2]> = element
                    .get("points")?
                    .as_array()?
                    .iter()
                    .filter_map(|p| {
                        let p = p.as_array()?;
                        Some([
                            x + p.first()?.as_f64()? as f32,
                            y + p.get(1)?.as_f64()? as f32,
                        ])
                    })
                    .collect();
                if points.is_empty() {
                    return None;
                }
                Geometry::Path {
                    points,
                    closed: element.get("polygon").and_then(Value::as_bool) == Some(true),
                    smooth: kind == "freedraw",
                }
            }
            "text" => {
                let align = match string(element, "textAlign") {
                    Some("center") => Align::Center,
                    Some("right") => Align::Right,
                    _ => Align::Left,
                };
                Geometry::Text {
                    x,
                    y,
                    w: if align == Align::Left { 0.0 } else { w },
                    text: string(element, "text").unwrap_or_default().to_owned(),
                    size: number(element, "fontSize", DEFAULT_FONT),
                    align,
                }
            }
            _ => return None,
        };
        let mut shape = Shape::new(id, geometry);
        shape.angle = number(element, "angle", 0.0);
        shape.opacity = (number(element, "opacity", 100.0) / 100.0).clamp(0.0, 1.0);
        shape.width = number(element, "strokeWidth", 2.0).max(1.0);
        shape.dashed = matches!(string(element, "strokeStyle"), Some("dashed" | "dotted"))
            || matches!(kind, "image" | "frame" | "embeddable" | "iframe");
        match kind {
            "text" => {
                shape.stroke = stroke;
                // Vázaný text patří ke kontejneru: klik vybere tvar a text se hýbe s ním,
                // upravuje se dvojklikem na tvar (#142).
                if string(element, "containerId").is_some_and(|c| !c.is_empty()) {
                    shape.selectable = false;
                }
            }
            "freedraw" => {
                shape.stroke = stroke;
            }
            _ => {
                shape.stroke = if string(element, "strokeColor") == Some("transparent") {
                    None
                } else {
                    stroke
                };
                shape.fill = fill;
            }
        }
        if kind == "arrow" {
            let head = |key: &str, default: bool| match element.get(key) {
                Some(Value::Null) => false,
                Some(Value::String(_)) => true,
                _ => default,
            };
            shape.arrow_end = head("endArrowhead", true);
            shape.arrow_start = head("startArrowhead", false);
        }
        Some(shape)
    }

    fn base(kind: &str, x: f32, y: f32, w: f32, h: f32) -> Value {
        let id = new_id();
        let seed = u32::from_str_radix(&id[8..], 16).unwrap_or(1) & 0x7fff_ffff;
        let updated = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        json!({
            "id": id, "type": kind,
            "x": x, "y": y, "width": w, "height": h, "angle": 0,
            "strokeColor": DEFAULT_STROKE, "backgroundColor": "transparent",
            "fillStyle": "solid", "strokeWidth": 2, "strokeStyle": "solid",
            "roughness": 0, "opacity": 100, "groupIds": [], "frameId": null,
            "roundness": null, "seed": seed, "version": 1, "versionNonce": seed ^ 0x5bd1_e995,
            "isDeleted": false, "boundElements": null, "updated": updated,
            "link": null, "locked": false,
        })
    }

    fn text_element(x: f32, y: f32, text: &str, container: Option<&str>) -> Value {
        let (w, h) = text_size(text, DEFAULT_FONT);
        let mut element = Self::base("text", x, y, w, h);
        // `base` vrací vždy objekt.
        if let Some(object) = element.as_object_mut() {
            object.insert("text".into(), json!(text));
            object.insert("originalText".into(), json!(text));
            object.insert("fontSize".into(), json!(DEFAULT_FONT));
            object.insert("fontFamily".into(), json!(5));
            object.insert(
                "textAlign".into(),
                json!(if container.is_some() {
                    "center"
                } else {
                    "left"
                }),
            );
            object.insert(
                "verticalAlign".into(),
                json!(if container.is_some() { "middle" } else { "top" }),
            );
            object.insert("containerId".into(), json!(container));
            object.insert("autoResize".into(), json!(true));
            object.insert("lineHeight".into(), json!(1.25));
        }
        element
    }
}

/// Posune začátek (`start`) nebo konec šipky či čáry o `delta`; druhý konec zůstane na místě.
/// Body jsou relativní k (x, y) = první bod, takže posun začátku = posun počátku a odečtení
/// posunu od ostatních bodů. Přepočte `width`/`height`.
fn move_end(object: &mut serde_json::Map<String, Value>, start: bool, delta: [f32; 2]) {
    let Some(points) = object.get_mut("points").and_then(Value::as_array_mut) else {
        return;
    };
    let count = points.len();
    if count < 2 {
        return;
    }
    let moved: Vec<usize> = if start {
        (1..count).collect()
    } else {
        vec![count - 1]
    };
    let sign = if start { -1.0 } else { 1.0 };
    for index in moved {
        if let Some(point) = points[index].as_array_mut() {
            for (axis, d) in delta.iter().enumerate() {
                if let Some(value) = point.get_mut(axis) {
                    let current = value.as_f64().unwrap_or(0.0);
                    *value = json!(current + sign * f64::from(*d));
                }
            }
        }
    }
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for point in points.iter().filter_map(Value::as_array) {
        for axis in 0..2 {
            let value = point.get(axis).and_then(Value::as_f64).unwrap_or(0.0);
            lo[axis] = lo[axis].min(value);
            hi[axis] = hi[axis].max(value);
        }
    }
    if start {
        shift(object, delta);
    }
    object.insert("width".into(), json!(hi[0] - lo[0]));
    object.insert("height".into(), json!(hi[1] - lo[1]));
}

/// Posune `x` a `y` prvku o `delta`.
fn shift(object: &mut serde_json::Map<String, Value>, delta: [f32; 2]) {
    for (key, d) in [("x", delta[0]), ("y", delta[1])] {
        let current = object.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        object.insert(key.to_owned(), json!(current + f64::from(d)));
    }
}

/// Odhad rozměrů textu (Excalidraw si je při otevření přepočítá sám).
fn text_size(text: &str, font: f32) -> (f32, f32) {
    let lines = text.lines().count().max(1) as f32;
    let widest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f32;
    ((widest * font * 0.6).max(font), lines * font * 1.25)
}

/// Odsazení textu od okraje kontejneru (`BOUND_TEXT_PADDING` v Excalidraw).
const TEXT_PADDING: f32 = 5.0;

/// Zalomí text po slovech na šířku `max_width` podle odhadu z [`text_size`]. Slovo delší
/// než řádek se rozdělí po znacích. Ruční zalomení řádků zůstanou.
fn wrap_text(text: &str, max_width: f32, font: f32) -> String {
    let per_line = ((max_width / (font * 0.6)).floor() as usize).max(1);
    let mut out: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let mut word: Vec<char> = word.chars().collect();
            let used = line.chars().count();
            if used > 0 && used + 1 + word.len() <= per_line {
                line.push(' ');
                line.extend(word);
                continue;
            }
            if used > 0 {
                out.push(std::mem::take(&mut line));
            }
            while word.len() > per_line {
                out.push(word.drain(..per_line).collect());
            }
            line.extend(word);
        }
        out.push(line);
    }
    out.join("\n")
}

impl ExcalidrawDoc {
    /// Zalomí text vázaný na kontejner `id` na jeho šířku, vystředí ho a kontejner zvýší,
    /// když se text nevejde (jako Excalidraw).
    fn fit_bound_text(&mut self, id: &str) {
        let Some(container) = self.element(id) else {
            return;
        };
        let kind = string(container, "type").unwrap_or_default().to_owned();
        let [x, y, w, h] = ["x", "y", "width", "height"].map(|k| number(container, k, 0.0));
        let Some(text_id) = self
            .elements()
            .iter()
            .find(|e| string(e, "containerId") == Some(id) && !is_deleted(e))
            .and_then(|e| string(e, "id"))
            .map(str::to_owned)
        else {
            return;
        };
        // Vnitřní šířka: elipsa a kosočtverec mají pro text menší obdélník.
        let inner = match kind.as_str() {
            "ellipse" => w / std::f32::consts::SQRT_2,
            "diamond" => w / 2.0,
            _ => w,
        };
        let max_width = (inner - 2.0 * TEXT_PADDING).max(1.0);
        let Some(element) = self.element_mut(&text_id) else {
            return;
        };
        let font = number(element, "fontSize", DEFAULT_FONT);
        let original = string(element, "originalText")
            .or_else(|| string(element, "text"))
            .unwrap_or_default()
            .to_owned();
        let wrapped = wrap_text(&original, max_width, font);
        let (tw, th) = text_size(&wrapped, font);
        let tw = tw.min(max_width);
        let needed = match kind.as_str() {
            "ellipse" => th * std::f32::consts::SQRT_2,
            "diamond" => th * 2.0,
            _ => th,
        } + 2.0 * TEXT_PADDING;
        let height = h.max(needed);
        if let Some(object) = element.as_object_mut() {
            object.insert("text".into(), json!(wrapped));
            object.insert("width".into(), json!(tw));
            object.insert("height".into(), json!(th));
            object.insert("x".into(), json!(x + w / 2.0 - tw / 2.0));
            object.insert("y".into(), json!(y + height / 2.0 - th / 2.0));
        }
        if height > h {
            if let Some(object) = self.element_mut(id).and_then(Value::as_object_mut) {
                object.insert("height".into(), json!(height));
            }
            self.follow_resize(id, [x, y, w, h], [x, y, w, height]);
        }
    }
}

impl Drawing for ExcalidrawDoc {
    fn scene(&self, _preview: &dyn Fn(&str) -> Option<String>) -> Scene {
        Scene {
            shapes: self
                .elements()
                .iter()
                .filter(|e| !is_deleted(e))
                .filter_map(|e| self.shape_of(e))
                .collect(),
            background: self.background(),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        &[
            Tool::Select,
            Tool::Rect,
            Tool::Ellipse,
            Tool::Diamond,
            Tool::Line,
            Tool::Arrow,
            Tool::Draw,
            Tool::Text,
        ]
    }

    fn move_by(&mut self, id: &str, delta: [f32; 2]) -> bool {
        let ids = self.together(id);
        if ids.is_empty() {
            return false;
        }
        for target in &ids {
            if let Some(element) = self.element_mut(target)
                && let Some(object) = element.as_object_mut()
            {
                shift(object, delta);
            }
        }
        self.follow_bindings(&ids, delta);
        true
    }

    fn resize(&mut self, id: &str, size: [f32; 2]) -> bool {
        let Some(element) = self.element_mut(id) else {
            return false;
        };
        if !matches!(
            string(element, "type"),
            Some("rectangle" | "ellipse" | "diamond" | "image" | "frame")
        ) {
            return false;
        }
        let (x, y) = (number(element, "x", 0.0), number(element, "y", 0.0));
        let old = [
            x,
            y,
            number(element, "width", 0.0),
            number(element, "height", 0.0),
        ];
        let new = [x, y, size[0].max(10.0), size[1].max(10.0)];
        if let Some(object) = element.as_object_mut() {
            object.insert("width".into(), json!(new[2]));
            object.insert("height".into(), json!(new[3]));
        }
        self.follow_resize(id, old, new);
        // Text uvnitř tvaru se znovu zalomí a zůstane uprostřed.
        self.fit_bound_text(id);
        true
    }

    fn delete(&mut self, id: &str) -> bool {
        if self.element(id).is_none() {
            return false;
        }
        let removed: Vec<String> = self
            .elements()
            .iter()
            .filter(|e| string(e, "id") == Some(id) || string(e, "containerId") == Some(id))
            .filter_map(|e| string(e, "id").map(str::to_owned))
            .collect();
        let elements = self.elements_mut();
        elements.retain(|e| !string(e, "id").is_some_and(|i| removed.iter().any(|r| r == i)));
        for element in elements.iter_mut() {
            let Some(object) = element.as_object_mut() else {
                continue;
            };
            if let Some(Value::Array(bound)) = object.get_mut("boundElements") {
                bound.retain(|b| !string(b, "id").is_some_and(|i| removed.iter().any(|r| r == i)));
            }
            for key in ["startBinding", "endBinding"] {
                let points_at_removed = object
                    .get(key)
                    .and_then(|b| string(b, "elementId"))
                    .is_some_and(|i| removed.iter().any(|r| r == i));
                if points_at_removed {
                    object.insert(key.into(), Value::Null);
                }
            }
        }
        true
    }

    fn text_of(&self, id: &str) -> Option<String> {
        let element = self.element(id)?;
        match string(element, "type")? {
            "text" => Some(string(element, "text").unwrap_or_default().to_owned()),
            "rectangle" | "ellipse" | "diamond" | "arrow" => Some(
                self.elements()
                    .iter()
                    .find(|e| string(e, "containerId") == Some(id) && !is_deleted(e))
                    .and_then(|e| string(e, "text"))
                    .unwrap_or_default()
                    .to_owned(),
            ),
            _ => None,
        }
    }

    fn set_text(&mut self, id: &str, text: &str) -> bool {
        let Some(element) = self.element(id) else {
            return false;
        };
        let kind = string(element, "type").unwrap_or_default().to_owned();
        let (cx, cy) = (
            number(element, "x", 0.0) + number(element, "width", 0.0) / 2.0,
            number(element, "y", 0.0) + number(element, "height", 0.0) / 2.0,
        );
        let apply = |element: &mut Value| {
            let (w, h) = text_size(text, number(element, "fontSize", DEFAULT_FONT));
            if let Some(object) = element.as_object_mut() {
                object.insert("text".into(), json!(text));
                object.insert("originalText".into(), json!(text));
                // Plugin pro Obsidian má přednost `rawText` (text i se značkami odkazů); starý
                // by po úpravě v Samaru přebil nový text.
                if object.contains_key("rawText") {
                    object.insert("rawText".into(), json!(text));
                }
                object.insert("width".into(), json!(w));
                object.insert("height".into(), json!(h));
            }
        };
        match kind.as_str() {
            "text" => {
                if let Some(element) = self.element_mut(id) {
                    apply(element);
                }
                true
            }
            "rectangle" | "ellipse" | "diamond" => {
                let bound = self
                    .elements()
                    .iter()
                    .find(|e| string(e, "containerId") == Some(id) && !is_deleted(e))
                    .and_then(|e| string(e, "id"))
                    .map(str::to_owned);
                match bound {
                    Some(text_id) if text.is_empty() => self.delete(&text_id),
                    Some(text_id) => {
                        if let Some(element) = self.element_mut(&text_id) {
                            apply(element);
                        }
                        self.fit_bound_text(id);
                        true
                    }
                    None if text.is_empty() => true,
                    None => {
                        let (w, h) = text_size(text, DEFAULT_FONT);
                        let created =
                            Self::text_element(cx - w / 2.0, cy - h / 2.0, text, Some(id));
                        let created_id = string(&created, "id").unwrap_or_default().to_owned();
                        self.elements_mut().push(created);
                        if let Some(container) = self.element_mut(id)
                            && let Some(object) = container.as_object_mut()
                        {
                            let entry = object.entry("boundElements").or_insert(Value::Null);
                            if !entry.is_array() {
                                *entry = json!([]);
                            }
                            if let Some(list) = entry.as_array_mut() {
                                list.push(json!({ "type": "text", "id": created_id }));
                            }
                        }
                        self.fit_bound_text(id);
                        true
                    }
                }
            }
            _ => false,
        }
    }

    fn add(&mut self, tool: Tool, points: &[[f32; 2]], text: &str) -> Option<String> {
        let first = *points.first()?;
        let last = *points.last()?;
        let (min_x, min_y) = (first[0].min(last[0]), first[1].min(last[1]));
        let (w, h) = ((last[0] - first[0]).abs(), (last[1] - first[1]).abs());
        let mut element = match tool {
            Tool::Rect | Tool::Ellipse | Tool::Diamond => {
                if w < 2.0 && h < 2.0 {
                    return None;
                }
                let kind = match tool {
                    Tool::Rect => "rectangle",
                    Tool::Ellipse => "ellipse",
                    _ => "diamond",
                };
                let mut element = Self::base(kind, min_x, min_y, w, h);
                if tool == Tool::Rect
                    && let Some(object) = element.as_object_mut()
                {
                    object.insert("roundness".into(), json!({ "type": 3 }));
                }
                element
            }
            Tool::Line | Tool::Arrow => {
                if points.len() < 2 || (w < 2.0 && h < 2.0 && points.len() == 2) {
                    return None;
                }
                let mut element = Self::base(
                    if tool == Tool::Arrow { "arrow" } else { "line" },
                    first[0],
                    first[1],
                    w,
                    h,
                );
                let relative: Vec<[f32; 2]> = points
                    .iter()
                    .map(|p| [p[0] - first[0], p[1] - first[1]])
                    .collect();
                if let Some(object) = element.as_object_mut() {
                    object.insert("points".into(), json!(relative));
                    object.insert("lastCommittedPoint".into(), Value::Null);
                    object.insert("startBinding".into(), Value::Null);
                    object.insert("endBinding".into(), Value::Null);
                    object.insert("startArrowhead".into(), Value::Null);
                    object.insert(
                        "endArrowhead".into(),
                        if tool == Tool::Arrow {
                            json!("arrow")
                        } else {
                            Value::Null
                        },
                    );
                }
                element
            }
            Tool::Draw => {
                if points.len() < 2 {
                    return None;
                }
                let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
                for p in points {
                    for axis in 0..2 {
                        lo[axis] = lo[axis].min(p[axis]);
                        hi[axis] = hi[axis].max(p[axis]);
                    }
                }
                let mut element =
                    Self::base("freedraw", first[0], first[1], hi[0] - lo[0], hi[1] - lo[1]);
                let relative: Vec<[f32; 2]> = points
                    .iter()
                    .map(|p| [p[0] - first[0], p[1] - first[1]])
                    .collect();
                if let Some(object) = element.as_object_mut() {
                    object.insert("points".into(), json!(relative));
                    object.insert("pressures".into(), json!([]));
                    object.insert("simulatePressure".into(), json!(true));
                    object.insert("lastCommittedPoint".into(), Value::Null);
                }
                element
            }
            Tool::Text => {
                if text.is_empty() {
                    return None;
                }
                Self::text_element(first[0], first[1], text, None)
            }
            Tool::Select | Tool::Group => return None,
        };
        let id = string(&element, "id")?.to_owned();
        if let Some(object) = element.as_object_mut() {
            object.entry("index").or_insert(Value::Null);
        }
        self.elements_mut().push(element);
        Some(id)
    }

    fn serialize(&self) -> String {
        match &self.container {
            Container::Json => {
                let mut text = serde_json::to_string_pretty(&self.root).unwrap_or_default();
                text.push('\n');
                text
            }
            Container::Markdown { head, embedded } => {
                let mut out = head.clone();
                if !out.ends_with("\n\n") && !out.ends_with("Excalidraw Data\n\n") {
                    out.push('\n');
                }
                out.push_str(TEXT_ELEMENTS);
                out.push('\n');
                for element in self.elements().iter().filter(|e| !is_deleted(e)) {
                    // Sekce nese text bez zalomení na šířku tvaru (`rawText`, jinak
                    // `originalText`): plugin ho při otevření vezme jako původní text a zalomí
                    // si ho sám. Zalomený `text` by z měkkých zalomení udělal konce řádků.
                    let raw = ["rawText", "originalText", "text"]
                        .into_iter()
                        .find_map(|key| string(element, key).filter(|t| !t.is_empty()));
                    if string(element, "type") == Some("text")
                        && let (Some(id), Some(text)) = (string(element, "id"), raw)
                    {
                        out.push_str(&format!("{text} ^{id}\n\n"));
                    }
                }
                if let Some(embedded) = embedded {
                    out.push_str(EMBEDDED);
                    out.push('\n');
                    out.push_str(embedded);
                    out.push_str("\n\n");
                }
                out.push_str("%%\n");
                out.push_str(DRAWING);
                out.push_str("\n```json\n");
                out.push_str(&serde_json::to_string(&self.root).unwrap_or_default());
                out.push_str("\n```\n%%\n");
                out
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_preview(_: &str) -> Option<String> {
        None
    }

    fn sample_json() -> String {
        json!({
            "type": "excalidraw", "version": 2, "source": "test",
            "elements": [
                {"id":"r1","type":"rectangle","x":10,"y":20,"width":100,"height":50,
                 "strokeColor":"#e03131","backgroundColor":"#ffc9c9","strokeWidth":2,
                 "roundness":{"type":3},"angle":0,"opacity":100,"groupIds":["g1"],
                 "boundElements":[{"type":"text","id":"t1"}],"customField":"zůstane"},
                {"id":"t1","type":"text","x":30,"y":35,"width":60,"height":25,
                 "text":"Ahoj","fontSize":20,"textAlign":"center","containerId":"r1",
                 "strokeColor":"#1e1e1e","groupIds":["g1"]},
                {"id":"a1","type":"arrow","x":110,"y":45,"width":80,"height":0,
                 "points":[[0,0],[80,0]],"strokeColor":"#1e1e1e","endArrowhead":"arrow",
                 "startArrowhead":null,"startBinding":{"elementId":"r1","focus":0,"gap":1},
                 "groupIds":[]},
                {"id":"d1","type":"rectangle","x":0,"y":0,"width":5,"height":5,"isDeleted":true},
                {"id":"f1","type":"freedraw","x":0,"y":100,"points":[[0,0],[5,5],[10,0]],
                 "strokeColor":"#1971c2","groupIds":[]}
            ],
            "appState": {"viewBackgroundColor": "#f8f9fa"},
            "files": {}
        })
        .to_string()
    }

    fn markdown(block: &str, info: &str) -> String {
        format!(
            "---\n\nexcalidraw-plugin: parsed\ntags: [excalidraw]\n\n---\n==⚠  Switch ==\n\n\n\
             # Excalidraw Data\n\n## Text Elements\nAhoj ^t1\n\n## Embedded Files\nabc: [[obrazek.png]]\n\n\
             %%\n## Drawing\n```{info}\n{block}\n```\n%%\n"
        )
    }

    #[test]
    fn reads_plain_json_and_draws_the_scene() {
        let doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        assert_eq!(doc.len(), 4);
        let scene = doc.scene(&no_preview);
        assert_eq!(scene.background, Some([0xf8, 0xf9, 0xfa, 255]));
        let rect = scene.find("r1").expect("obdélník");
        assert_eq!(rect.stroke, Some([0xe0, 0x31, 0x31, 255]));
        assert_eq!(rect.fill, Some([0xff, 0xc9, 0xc9, 255]));
        assert!(matches!(rect.geometry, Geometry::Rect { radius, .. } if radius > 0.0));
        let arrow = scene.find("a1").expect("šipka");
        assert!(arrow.arrow_end && !arrow.arrow_start);
        assert!(
            matches!(&arrow.geometry, Geometry::Path { points, .. } if points[1] == [190.0, 45.0])
        );
        assert!(matches!(
            &scene.find("f1").expect("tah").geometry,
            Geometry::Path { smooth: true, .. }
        ));
        // Smazané prvky se nekreslí.
        assert!(scene.find("d1").is_none());
    }

    #[test]
    fn reads_the_plugin_markdown_with_a_plain_json_block() {
        let doc = ExcalidrawDoc::parse(&markdown(&sample_json(), "json"), true).expect("platné");
        assert_eq!(doc.len(), 4);
    }

    #[test]
    fn reads_compressed_json_blocks_split_into_lines() {
        let packed = lz_str::compress_to_base64(&sample_json());
        let wrapped: Vec<String> = packed
            .as_bytes()
            .chunks(64)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect();
        let doc = ExcalidrawDoc::parse(&markdown(&wrapped.join("\n"), "compressed-json"), true)
            .expect("platné");
        assert_eq!(doc.len(), 4);
        assert!(doc.scene(&no_preview).find("t1").is_some());
    }

    #[test]
    fn restores_texts_from_the_text_elements_section() {
        let mut value: Value = serde_json::from_str(&sample_json()).expect("json");
        value["elements"][1]["text"] = json!("");
        let doc =
            ExcalidrawDoc::parse(&markdown(&value.to_string(), "json"), true).expect("platné");
        assert_eq!(doc.text_of("t1").as_deref(), Some("Ahoj"));
    }

    #[test]
    fn markdown_round_trip_keeps_head_embedded_files_and_unknown_fields() {
        let text = markdown(&sample_json(), "json");
        let mut doc = ExcalidrawDoc::parse(&text, true).expect("platné");
        assert!(doc.move_by("r1", [5.0, 5.0]));
        let saved = doc.serialize();
        assert!(saved.starts_with("---\n\nexcalidraw-plugin: parsed"));
        assert!(saved.contains("## Text Elements\nAhoj ^t1"));
        assert!(saved.contains("## Embedded Files\nabc: [[obrazek.png]]"));
        assert!(saved.contains("%%\n## Drawing\n```json\n"));
        let again = ExcalidrawDoc::parse(&saved, true).expect("platné");
        assert_eq!(again.element("r1").expect("r1")["customField"], "zůstane");
        assert_eq!(number(again.element("r1").expect("r1"), "x", 0.0), 15.0);
        // Druhé uložení je beze změny.
        assert_eq!(again.serialize(), saved);
    }

    #[test]
    fn text_elements_section_keeps_the_unwrapped_text_of_a_shape() {
        let mut value: Value = serde_json::from_str(&sample_json()).expect("json");
        value["elements"][1]["rawText"] = json!("Ahoj");
        let mut doc =
            ExcalidrawDoc::parse(&markdown(&value.to_string(), "json"), true).expect("platné");
        // Úprava existujícího textu: v obdélníku širokém 100 se zalomí.
        assert!(doc.set_text("r1", "Žluťoučký kůň úpěl"));
        let t1 = doc.element("t1").expect("t1");
        assert!(string(t1, "text").expect("text").contains('\n'));
        assert_eq!(string(t1, "originalText"), Some("Žluťoučký kůň úpěl"));
        assert_eq!(string(t1, "rawText"), Some("Žluťoučký kůň úpěl"));
        // Nový text v tvaru bez textu.
        let rect = doc
            .add(Tool::Rect, &[[0.0, 200.0], [100.0, 250.0]], "")
            .expect("obdélník");
        assert!(doc.set_text(&rect, "Ďábelské ódy na kůň"));
        let saved = doc.serialize();
        assert!(saved.contains("## Text Elements\nŽluťoučký kůň úpěl ^t1\n"));
        assert!(saved.contains("\nĎábelské ódy na kůň ^"));
        // Po znovuotevření zůstane text svázaný s tvarem a zalomený.
        let again = ExcalidrawDoc::parse(&saved, true).expect("platné");
        let t1 = again.element("t1").expect("t1");
        assert_eq!(string(t1, "originalText"), Some("Žluťoučký kůň úpěl"));
        assert!(string(t1, "text").expect("text").contains('\n'));
        let bound = again
            .elements()
            .iter()
            .find(|e| string(e, "containerId") == Some(rect.as_str()))
            .expect("text v tvaru");
        assert_eq!(string(bound, "originalText"), Some("Ďábelské ódy na kůň"));
        let id = string(bound, "id").expect("id");
        assert_eq!(
            again.element(&rect).expect("tvar")["boundElements"],
            json!([{ "type": "text", "id": id }])
        );
    }

    #[test]
    fn moving_a_shape_moves_its_group_and_bound_text() {
        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        doc.move_by("r1", [10.0, 0.0]);
        assert_eq!(number(doc.element("r1").expect("r1"), "x", 0.0), 20.0);
        assert_eq!(number(doc.element("t1").expect("t1"), "x", 0.0), 40.0);
        assert!(!doc.move_by("neexistuje", [1.0, 1.0]));
    }

    #[test]
    fn moving_a_shape_drags_the_bound_end_of_arrows() {
        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        doc.move_by("r1", [10.0, 5.0]);
        let arrow = doc.element("a1").expect("a1");
        // Začátek se posunul s obdélníkem, konec zůstal na (190, 45).
        assert_eq!(number(arrow, "x", 0.0), 120.0);
        assert_eq!(number(arrow, "y", 0.0), 50.0);
        assert_eq!(arrow["points"], json!([[0, 0], [70.0, -5.0]]));
        assert_eq!(number(arrow, "width", 0.0), 70.0);
        assert_eq!(number(arrow, "height", 0.0), 5.0);

        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        doc.move_by("f1", [10.0, 0.0]);
        assert_eq!(number(doc.element("a1").expect("a1"), "x", 0.0), 110.0);
    }

    #[test]
    fn resizing_a_shape_keeps_bound_arrow_ends_on_it() {
        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        // r1: x 10, y 20, 100×50; šipka a1 začíná na pravém okraji (110, 45).
        assert!(doc.resize("r1", [200.0, 100.0]));
        let arrow = doc.element("a1").expect("a1");
        // Pravý okraj uprostřed výšky: (10 + 200, 20 + 50), konec zůstal na (190, 45).
        assert_eq!(number(arrow, "x", 0.0), 210.0);
        assert_eq!(number(arrow, "y", 0.0), 70.0);
        assert_eq!(arrow["points"][1], json!([-20.0, -25.0]));
        // Text „Ahoj“ (odhad 48×25) je uprostřed tvaru 10..210 × 20..120.
        let text = doc.element("t1").expect("t1");
        assert_eq!(number(text, "x", 0.0), 86.0);
        assert_eq!(number(text, "y", 0.0), 57.5);
    }

    #[test]
    fn wraps_text_by_words_and_splits_long_words() {
        // Písmo 10 → 6 px na znak, 60 px = 10 znaků na řádek.
        assert_eq!(
            wrap_text("jedna dva tři čtyři", 60.0, 10.0),
            "jedna dva\ntři čtyři"
        );
        assert_eq!(
            wrap_text("abcdefghijklmno", 60.0, 10.0),
            "abcdefghij\nklmno"
        );
        assert_eq!(wrap_text("a\nb", 60.0, 10.0), "a\nb");
    }

    #[test]
    fn long_text_in_a_shape_wraps_and_grows_the_shape() {
        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        // r1 je 100×50, vnitřní šířka 90 px = 7 znaků písma 20.
        assert!(doc.set_text("r1", "Soubory .md na disku"));
        let text = doc.element("t1").expect("t1");
        assert_eq!(string(text, "text"), Some("Soubory\n.md na\ndisku"));
        assert_eq!(string(text, "originalText"), Some("Soubory .md na disku"));
        assert!(number(text, "width", 0.0) <= 90.0);
        // Tři řádky (75 px) + odsazení se do výšky 50 nevejdou, tvar se zvýší na 85.
        let shape = doc.element("r1").expect("r1");
        assert_eq!(number(shape, "height", 0.0), 85.0);
        assert_eq!(number(text, "y", 0.0), 20.0 + 5.0);
        // Užší tvar text zalomí znovu, z původního textu.
        assert!(doc.resize("r1", [300.0, 85.0]));
        let text = doc.element("t1").expect("t1");
        assert_eq!(string(text, "text"), Some("Soubory .md na disku"));
    }

    #[test]
    fn clicking_bound_text_selects_its_container() {
        let doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        let scene = doc.scene(&|_| None);
        let text = scene.find("t1").expect("t1");
        let b = text.bounds();
        let middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        assert_eq!(scene.hit(middle, 2.0).map(|s| s.id.as_str()), Some("r1"));
        assert_eq!(doc.text_of("r1").as_deref(), Some("Ahoj"));
    }

    #[test]
    fn deleting_removes_bound_text_and_unlinks_arrows() {
        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        assert!(doc.delete("r1"));
        assert!(doc.element("t1").is_none());
        assert!(doc.element("a1").expect("šipka zůstává")["startBinding"].is_null());
        assert_eq!(doc.len(), 2);
    }

    #[test]
    fn draws_every_kind_of_element_and_the_result_reopens() {
        let mut doc = ExcalidrawDoc::empty(true);
        let rect = doc
            .add(Tool::Rect, &[[0.0, 0.0], [120.0, 60.0]], "")
            .expect("obdélník");
        doc.add(Tool::Ellipse, &[[200.0, 0.0], [260.0, 60.0]], "")
            .expect("elipsa");
        doc.add(Tool::Diamond, &[[300.0, 0.0], [360.0, 60.0]], "")
            .expect("kosočtverec");
        doc.add(Tool::Line, &[[0.0, 100.0], [100.0, 100.0]], "")
            .expect("čára");
        let arrow = doc
            .add(Tool::Arrow, &[[0.0, 120.0], [100.0, 160.0]], "")
            .expect("šipka");
        doc.add(
            Tool::Draw,
            &[[0.0, 200.0], [10.0, 210.0], [20.0, 200.0]],
            "",
        )
        .expect("tah");
        doc.add(Tool::Text, &[[0.0, 300.0]], "Popisek")
            .expect("text");
        assert!(doc.set_text(&rect, "Uvnitř"));
        assert_eq!(doc.text_of(&rect).as_deref(), Some("Uvnitř"));
        assert_eq!(doc.len(), 8);

        let reopened = ExcalidrawDoc::parse(&doc.serialize(), true).expect("platné");
        let scene = reopened.scene(&no_preview);
        assert_eq!(scene.shapes.len(), 8);
        assert!(scene.find(&arrow).expect("šipka").arrow_end);
        assert_eq!(reopened.text_of(&rect).as_deref(), Some("Uvnitř"));
        // Rozměry se vejdou do ohraničení.
        let bounds = scene.bounds().expect("neprázdná");
        assert!(bounds[2] >= 360.0 && bounds[3] >= 300.0);
    }

    #[test]
    fn rejects_empty_drags_and_empty_text() {
        let mut doc = ExcalidrawDoc::empty(false);
        assert!(doc.add(Tool::Rect, &[[5.0, 5.0], [5.5, 5.5]], "").is_none());
        assert!(doc.add(Tool::Text, &[[0.0, 0.0]], "").is_none());
        assert!(
            doc.add(Tool::Select, &[[0.0, 0.0], [9.0, 9.0]], "")
                .is_none()
        );
        assert!(doc.is_empty());
    }

    #[test]
    fn clearing_the_text_of_a_container_removes_the_bound_text() {
        let mut doc = ExcalidrawDoc::parse(&sample_json(), false).expect("platné");
        assert!(doc.set_text("r1", ""));
        assert!(doc.element("t1").is_none());
    }

    #[test]
    fn broken_input_is_reported() {
        assert!(ExcalidrawDoc::parse("{", false).is_err());
        assert!(ExcalidrawDoc::parse("## Drawing\nnic", true).is_err());
        assert!(ExcalidrawDoc::parse("## Drawing\n```compressed-json\n!!!\n```", true).is_err());
        assert!(
            ExcalidrawDoc::parse("   \n", true)
                .expect("prázdné")
                .is_empty()
        );
    }

    #[test]
    fn detects_paths() {
        assert!(is_excalidraw_path("Kresby/Mapa.excalidraw.md"));
        assert!(is_excalidraw_path("a.EXCALIDRAW"));
        assert!(!is_excalidraw_path("a.md"));
    }
}
