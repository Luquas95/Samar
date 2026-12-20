//! Export diagramu mermaid pod kurzorem do SVG nebo PNG (příkazy modulu `mermaid`).

use std::path::PathBuf;

use iced::Task;
use samar_render::mermaid::{self, Theme};

use super::{Message, Samar};

/// Formát exportu diagramu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiagramFormat {
    Svg,
    Png,
}

impl DiagramFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
        }
    }
}

/// Zdroj diagramu z ohrady ` ```mermaid ` kolem řádku `line` (číslováno od nuly).
pub(crate) fn mermaid_block_at(text: &str, line: usize) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut open: Option<usize> = None;
    for (i, l) in lines.iter().enumerate() {
        let trimmed = l.trim_start();
        match open {
            None if trimmed.starts_with("```mermaid") => open = Some(i),
            Some(start) if trimmed.starts_with("```") => {
                if (start..=i).contains(&line) {
                    return Some(lines[start + 1..i].join("\n"));
                }
                open = None;
            }
            _ => {}
        }
    }
    // Nezavřená ohrada sahá do konce poznámky.
    open.filter(|start| *start <= line)
        .map(|start| lines[start + 1..].join("\n"))
}

/// Výchozí název exportu podle poznámky (`Projekty/Plán.md` → `Plán.svg`).
pub(super) fn default_name(note: Option<&str>, extension: &str) -> String {
    let stem = note
        .and_then(|n| std::path::Path::new(n).file_stem())
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("diagram");
    format!("{stem}.{extension}")
}

/// Cesta z dialogu s jednou příponou: některé dialogy (portál) přidají příponu filtru i ke
/// jménu, které ji už má (`mindmap.svg.svg`, #132), jiné ji nepřidají vůbec.
pub(super) fn with_single_extension(path: PathBuf, extension: &str) -> PathBuf {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return path;
    };
    let suffix = format!(".{extension}");
    let lower = name.to_lowercase();
    if lower.ends_with(&format!("{suffix}{suffix}")) {
        let trimmed = &name[..name.len() - suffix.len()];
        return path.with_file_name(trimmed);
    }
    if lower.ends_with(&suffix) {
        return path;
    }
    path.with_file_name(format!("{name}{suffix}"))
}

async fn save(
    bytes: Vec<u8>,
    name: String,
    extension: &'static str,
) -> Result<Option<PathBuf>, String> {
    let Some(path) = crate::dialogs::save_file("Exportovat diagram", &name, extension).await else {
        return Ok(None);
    };
    let path = with_single_extension(path, extension);
    std::fs::write(&path, bytes).map_err(|e| {
        format!(
            "Diagram se nepodařilo uložit: {}",
            samar_core::io_message(&e)
        )
    })?;
    Ok(Some(path))
}

impl Samar {
    /// Téma diagramů z barev aktuálního tématu aplikace.
    pub(super) fn diagram_theme(&self) -> Theme {
        let colors = &self.theme.colors;
        let rgb = |c: samar_theme::Rgba| [c.r, c.g, c.b];
        Theme {
            text: rgb(colors.fg),
            muted: rgb(colors.muted),
            line: rgb(colors.fg),
            node_fill: rgb(colors.bg),
            node_stroke: rgb(colors.fg),
            accent: rgb(colors.accent),
            cluster_stroke: rgb(colors.muted),
            background: rgb(colors.bg),
            ..Theme::amoled()
        }
    }

    /// Exportuje diagram, v jehož ohradě je kurzor: vykreslí ho a nabídne uložení do souboru.
    pub(super) fn export_diagram(&mut self, format: DiagramFormat) -> Task<Message> {
        let text = self.editor.editor().text();
        let Some(source) = mermaid_block_at(&text, self.editor.cursor_line()) else {
            self.notice = Some("Kurzor není v bloku mermaid.".into());
            return Task::none();
        };
        let theme = self.diagram_theme();
        let rendered = match format {
            DiagramFormat::Svg => mermaid::render_svg(&source, &theme).map(|d| d.svg.into_bytes()),
            DiagramFormat::Png => mermaid::render_png(&source, &theme, 2.0),
        };
        match rendered {
            Ok(bytes) => {
                let note = self
                    .workspace
                    .as_ref()
                    .and_then(|ws| ws.note())
                    .map(|n| n.relative().to_owned());
                let name = default_name(note.as_deref(), format.extension());
                Task::perform(
                    save(bytes, name, format.extension()),
                    Message::DiagramExported,
                )
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                Task::none()
            }
        }
    }

    /// Výsledek uložení exportu: oznámení o cestě nebo o chybě.
    pub(super) fn diagram_exported(&mut self, result: Result<Option<PathBuf>, String>) {
        match result {
            Ok(Some(path)) => self.inform(format!("Diagram uložen: {}", path.display())),
            Ok(None) => {}
            Err(error) => self.notice = Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_files_get_exactly_one_extension() {
        let one = |p: &str| with_single_extension(PathBuf::from(p), "svg");
        assert_eq!(one("/x/mindmap.svg.svg"), PathBuf::from("/x/mindmap.svg"));
        assert_eq!(one("/x/mindmap.SVG.svg"), PathBuf::from("/x/mindmap.SVG"));
        assert_eq!(one("/x/mindmap.svg"), PathBuf::from("/x/mindmap.svg"));
        assert_eq!(one("/x/mindmap"), PathBuf::from("/x/mindmap.svg"));
        assert_eq!(one("/x/a.png"), PathBuf::from("/x/a.png.svg"));
    }

    #[test]
    fn the_default_name_comes_from_the_note() {
        assert_eq!(default_name(Some("Projekty/Plán.md"), "png"), "Plán.png");
        assert_eq!(default_name(None, "svg"), "diagram.svg");
    }

    const NOTE: &str =
        "úvod\n```mermaid\nflowchart TD\nA --> B\n```\nkonec\n```rust\nfn x() {}\n```\n";

    #[test]
    fn finds_the_block_around_the_cursor_line() {
        for line in 1..=4 {
            assert_eq!(
                mermaid_block_at(NOTE, line).as_deref(),
                Some("flowchart TD\nA --> B"),
                "řádek {line}"
            );
        }
    }

    #[test]
    fn lines_outside_or_in_other_fences_have_no_diagram() {
        assert_eq!(mermaid_block_at(NOTE, 0), None);
        assert_eq!(mermaid_block_at(NOTE, 5), None);
        assert_eq!(mermaid_block_at(NOTE, 7), None);
    }

    #[test]
    fn unclosed_fence_reaches_the_end_of_the_note() {
        assert_eq!(
            mermaid_block_at("```mermaid\npie\n\"A\" : 1", 2).as_deref(),
            Some("pie\n\"A\" : 1")
        );
    }

    #[test]
    fn second_block_is_found_independently() {
        let text = "```mermaid\nA\n```\n```mermaid\nB\n```";
        assert_eq!(mermaid_block_at(text, 1).as_deref(), Some("A"));
        assert_eq!(mermaid_block_at(text, 4).as_deref(), Some("B"));
    }
}
