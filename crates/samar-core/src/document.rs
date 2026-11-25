//! Dokumenty ve vaultu, které nejsou poznámky: plátno, kresby, diagramy, PDF a EPUB (fáze 8).
//! Samar je otevírá vlastním zobrazením; zdrojem pravdy zůstává soubor.

use std::fs;
use std::path::{Component, PathBuf};

use crate::atomic::write_atomic;
use crate::error::VaultError;
use crate::vault::Vault;

/// Největší soubor, který se načte do paměti.
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Druh dokumentu podle přípony.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    /// `.canvas`: JSON Canvas (Obsidian).
    Canvas,
    /// `.excalidraw`, `.excalidraw.md`.
    Excalidraw,
    /// `.drawio`, `.drawio.svg`.
    DrawIo,
    Pdf,
    Epub,
}

impl DocumentKind {
    /// Druh podle názvu souboru; poznámky a ostatní soubory nejsou dokument.
    pub fn of(path: &str) -> Option<Self> {
        let lower = path.to_lowercase();
        let ends = |suffix: &str| lower.ends_with(suffix) && lower.len() > suffix.len();
        if ends(".canvas") {
            Some(Self::Canvas)
        } else if ends(".excalidraw") || ends(".excalidraw.md") {
            Some(Self::Excalidraw)
        } else if ends(".drawio") || ends(".drawio.svg") {
            Some(Self::DrawIo)
        } else if ends(".pdf") {
            Some(Self::Pdf)
        } else if ends(".epub") {
            Some(Self::Epub)
        } else {
            None
        }
    }

    /// Je to kresba, kterou jde upravovat (ne čtečka)?
    pub fn is_drawing(self) -> bool {
        matches!(self, Self::Canvas | Self::Excalidraw | Self::DrawIo)
    }
}

impl Vault {
    /// Cesta dokumentu: jako [`Vault::resolve_note`], ale pro soubory s příponou dokumentu.
    /// Skryté složky, symbolický odkaz na soubor a cesta přes symlinkovanou složku mimo vault
    /// se odmítnou.
    pub fn resolve_document(&self, relative: &str) -> Result<PathBuf, VaultError> {
        let outside = || VaultError::OutsideVault(relative.to_owned());
        let path = self.resolve(relative)?;
        let hidden = std::path::Path::new(relative)
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.') && c != Component::CurDir);
        if hidden || DocumentKind::of(relative).is_none() {
            return Err(outside());
        }
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(outside()),
            Ok(_) | Err(_) => {}
        }
        let parent = path.parent().ok_or_else(outside)?;
        match fs::canonicalize(parent) {
            Ok(real) if real.starts_with(self.root()) => Ok(path),
            Ok(_) => Err(outside()),
            Err(_) => Ok(path),
        }
    }

    /// Přečte dokument (do 256 MB).
    pub fn read_document(&self, relative: &str) -> Result<Vec<u8>, VaultError> {
        let path = self.resolve_document(relative)?;
        let size = fs::metadata(&path)
            .map_err(|e| VaultError::io(&path, e))?
            .len();
        if size > MAX_BYTES {
            return Err(VaultError::Invalid {
                path,
                message: "soubor je větší než 256 MB".to_owned(),
            });
        }
        fs::read(&path).map_err(|e| VaultError::io(&path, e))
    }

    /// Zapíše dokument atomicky. Soubor nemusí existovat, jeho složka ano.
    pub fn write_document(&self, relative: &str, bytes: &[u8]) -> Result<(), VaultError> {
        let path = self.resolve_document(relative)?;
        write_atomic(&path, bytes).map_err(|e| VaultError::io(&path, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_document_kinds() {
        assert_eq!(
            DocumentKind::of("a/Plán.canvas"),
            Some(DocumentKind::Canvas)
        );
        assert_eq!(
            DocumentKind::of("K.excalidraw.md"),
            Some(DocumentKind::Excalidraw)
        );
        assert_eq!(
            DocumentKind::of("K.EXCALIDRAW"),
            Some(DocumentKind::Excalidraw)
        );
        assert_eq!(DocumentKind::of("d.drawio.svg"), Some(DocumentKind::DrawIo));
        assert_eq!(DocumentKind::of("d.drawio"), Some(DocumentKind::DrawIo));
        assert_eq!(DocumentKind::of("Kniha.PDF"), Some(DocumentKind::Pdf));
        assert_eq!(DocumentKind::of("k.epub"), Some(DocumentKind::Epub));
        assert_eq!(DocumentKind::of("poznámka.md"), None);
        assert_eq!(DocumentKind::of("obrázek.svg"), None);
        assert_eq!(DocumentKind::of(".canvas"), None);
        assert!(DocumentKind::Canvas.is_drawing() && !DocumentKind::Pdf.is_drawing());
    }

    #[test]
    fn documents_are_read_and_written_inside_the_vault_only() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        vault.write_document("Plán.canvas", b"{}").unwrap();
        assert_eq!(vault.read_document("Plán.canvas").unwrap(), b"{}");
        vault
            .write_document("Plán.canvas", b"{\"nodes\":[]}")
            .unwrap();
        assert_eq!(
            vault.read_document("Plán.canvas").unwrap(),
            b"{\"nodes\":[]}"
        );
        for refused in [
            "../ven.canvas",
            ".samar/x.canvas",
            "a.md",
            "x.txt",
            "/etc/a.pdf",
        ] {
            assert!(vault.resolve_document(refused).is_err(), "{refused}");
        }
        assert!(vault.read_document("chybí.canvas").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_documents_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("tajne.pdf"), "x").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("tajne.pdf"),
            dir.path().join("odkaz.pdf"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("ven")).unwrap();
        assert!(vault.resolve_document("odkaz.pdf").is_err());
        assert!(vault.resolve_document("ven/tajne.pdf").is_err());
    }
}
