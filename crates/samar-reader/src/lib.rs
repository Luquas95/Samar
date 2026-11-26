//! Čtečka dokumentů (fáze 8): PDF se vykresluje po stránkách, EPUB se čte jako text po
//! kapitolách a poznámky k nim se ukládají do Markdownu (ADR 0037). Nic tu nekreslí ani nečte
//! z disku; soubory dodává `samar-app`.

mod annotations;
mod epub;
mod pdf;
mod zip;

pub use annotations::{Annotation, Annotations, Location, annotations_path};
pub use epub::{Block, BlockKind, Chapter, Epub};
pub use pdf::{Pdf, RenderedPage};

/// Je soubor PDF (podle názvu)?
pub fn is_pdf_path(path: &str) -> bool {
    path.to_lowercase().ends_with(".pdf")
}

/// Je soubor EPUB (podle názvu)?
pub fn is_epub_path(path: &str) -> bool {
    path.to_lowercase().ends_with(".epub")
}

/// Chyba čtení dokumentu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaderError(pub String);

impl std::fmt::Display for ReaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReaderError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_paths() {
        assert!(is_pdf_path("Knihy/Rust.PDF"));
        assert!(is_epub_path("a.epub"));
        assert!(!is_pdf_path("a.epub"));
    }
}
