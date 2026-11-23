//! Společná část všech diagramů: front matter, direktiva `%%{init: …}%%`, komentáře `%%` a
//! rozdělení na řádky. Pro konfiguraci se bere jen to, co renderer umí použít (`themeVariables`).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::Theme;
use super::svg::Rgb;

/// Předzpracovaný zdroj diagramu.
#[derive(Debug, Clone)]
pub(crate) struct Source {
    /// Neprázdné řádky bez komentářů, ořezané.
    pub lines: Vec<String>,
    /// Odsazení každého řádku v `lines` (tabulátor = 4); potřebuje ho `mindmap`.
    pub indents: Vec<usize>,
    /// Konfigurace z `%%{init: …}%%` nebo front matteru (`config:`).
    pub config: Value,
    /// Název z front matteru (`title:`).
    pub title: Option<String>,
}

static INIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)%%\{\s*(?:init|initialize)\s*:\s*(\{.*?\})\s*\}%%")
        .expect("platný regulární výraz")
});

fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text)
        .ok()
        .or_else(|| serde_json::from_str(&text.replace('\'', "\"")).ok())
}

impl Source {
    pub fn parse(source: &str) -> Self {
        let mut text = source.replace("\r\n", "\n");
        let mut config = Value::Null;
        let mut title = None;

        // Front matter `---` … `---`.
        if let Some(rest) = text.trim_start().strip_prefix("---\n")
            && let Some(end) = rest.find("\n---")
        {
            let front = rest[..end].to_owned();
            let after = rest[end + 4..].to_owned();
            for line in front.lines() {
                if let Some(value) = line.trim().strip_prefix("title:") {
                    title = Some(value.trim().trim_matches(['"', '\'']).to_owned());
                }
            }
            text = after;
        }

        // `%%{init: {...}}%%` může být i víceřádková.
        if let Some(found) = INIT.captures(&text).and_then(|c| c.get(1)) {
            config = parse_json(found.as_str()).unwrap_or(Value::Null);
        }
        let text = INIT.replace_all(&text, "").into_owned();

        let kept: Vec<(usize, String)> = text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("%%"))
            .map(|l| {
                let indent = l
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .map(|c| if c == '\t' { 4 } else { 1 })
                    .sum();
                (indent, l.trim().to_owned())
            })
            .collect();
        let (indents, lines) = kept.into_iter().unzip();
        Self {
            lines,
            indents,
            config,
            title,
        }
    }

    /// Téma upravené podle `themeVariables` z konfigurace diagramu.
    pub fn themed(&self, base: &Theme) -> Theme {
        let mut theme = base.clone();
        let vars = &self.config["themeVariables"];
        let color = |key: &str| vars[key].as_str().and_then(parse_color);
        if let Some(c) = color("primaryColor") {
            theme.node_fill = c;
        }
        if let Some(c) = color("primaryTextColor").or_else(|| color("textColor")) {
            theme.text = c;
        }
        if let Some(c) = color("primaryBorderColor") {
            theme.node_stroke = c;
        }
        if let Some(c) = color("lineColor") {
            theme.line = c;
        }
        if let Some(size) = vars["fontSize"]
            .as_str()
            .and_then(|s| s.trim_end_matches("px").trim().parse::<f32>().ok())
            .or_else(|| vars["fontSize"].as_f64().map(|v| v as f32))
        {
            theme.font_size = size.clamp(8.0, 40.0);
        }
        theme
    }

    /// Řádky po první (typ diagramu).
    pub fn body(&self) -> &[String] {
        self.lines.get(1..).unwrap_or(&[])
    }
}

/// Barva z `#rgb`, `#rrggbb` nebo základního jména.
pub(crate) fn parse_color(value: &str) -> Option<Rgb> {
    let v = value.trim().trim_end_matches(';').to_ascii_lowercase();
    if let Some(h) = v.strip_prefix('#') {
        return match h.len() {
            3 => {
                let d = |i: usize| u8::from_str_radix(&h[i..=i], 16).ok().map(|x| x * 17);
                Some([d(0)?, d(1)?, d(2)?])
            }
            6 | 8 => {
                let d = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
                Some([d(0)?, d(2)?, d(4)?])
            }
            _ => None,
        };
    }
    Some(match v.as_str() {
        "white" => [255, 255, 255],
        "black" => [0, 0, 0],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "lime" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "orange" => [255, 165, 0],
        "purple" => [128, 0, 128],
        "pink" => [255, 192, 203],
        "gray" | "grey" => [128, 128, 128],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_init_comments_and_blank_lines() {
        let s = Source::parse(
            "%%{init: {\"theme\": \"dark\"}}%%\n%% komentář\nflowchart LR\n\n  A --> B\n",
        );
        assert_eq!(s.lines, ["flowchart LR", "A --> B"]);
        assert_eq!(s.config["theme"], "dark");
    }

    #[test]
    fn init_accepts_single_quotes_and_multiple_lines() {
        let s = Source::parse(
            "%%{\n init: { 'themeVariables': { 'primaryColor': '#ff0000' } }\n}%%\npie\n",
        );
        assert_eq!(s.lines, ["pie"]);
        let theme = s.themed(&Theme::amoled());
        assert_eq!(theme.node_fill, [255, 0, 0]);
    }

    #[test]
    fn front_matter_gives_a_title() {
        let s = Source::parse("---\ntitle: Můj diagram\n---\nflowchart TD\nA-->B");
        assert_eq!(s.title.as_deref(), Some("Můj diagram"));
        assert_eq!(s.lines, ["flowchart TD", "A-->B"]);
    }

    #[test]
    fn colors_parse() {
        assert_eq!(parse_color("#f0a"), Some([255, 0, 170]));
        assert_eq!(parse_color("#00aa00"), Some([0, 170, 0]));
        assert_eq!(parse_color("Red"), Some([255, 0, 0]));
        assert_eq!(parse_color("nonsense"), None);
    }
}

/// Styl zadaný uživatelem (`fill:#f9f,stroke:#333,stroke-width:4px,color:#fff`).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct UserStyle {
    pub fill: Option<Rgb>,
    pub stroke: Option<Rgb>,
    pub width: Option<f32>,
    pub color: Option<Rgb>,
    pub dash: Option<String>,
}

impl UserStyle {
    /// Z dvojic `klíč:hodnota` oddělených čárkou (nebo středníkem).
    pub fn parse(text: &str) -> Self {
        let mut style = Self::default();
        for pair in text.split([',', ';']) {
            let Some((key, value)) = pair.split_once(':') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "fill" => style.fill = parse_color(value),
                "stroke" => style.stroke = parse_color(value),
                "color" => style.color = parse_color(value),
                "stroke-width" => {
                    style.width = value.trim_end_matches("px").trim().parse::<f32>().ok();
                }
                "stroke-dasharray" => {
                    // Jen čísla a mezery: hodnota jde do atributu SVG.
                    let dash = value.replace(',', " ");
                    if dash
                        .split_whitespace()
                        .all(|t| t.trim_end_matches("px").parse::<f32>().is_ok())
                    {
                        style.dash = Some(dash.split_whitespace().collect::<Vec<_>>().join(" "));
                    }
                }
                _ => {}
            }
        }
        style
    }

    /// Přepíše hodnoty tím, co je nastavené v `other`.
    pub fn merge(&mut self, other: &Self) {
        if other.fill.is_some() {
            self.fill = other.fill;
        }
        if other.stroke.is_some() {
            self.stroke = other.stroke;
        }
        if other.width.is_some() {
            self.width = other.width;
        }
        if other.color.is_some() {
            self.color = other.color;
        }
        if other.dash.is_some() {
            self.dash.clone_from(&other.dash);
        }
    }
}

/// Rozdělí text na slova oddělená čárkami (`A,B , C`).
pub(crate) fn comma_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}
