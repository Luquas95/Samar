//! Export aktivní poznámky do PDF a HTML, kopírování jako HTML a tisk (modul `export`, ADR 0046).

use std::path::PathBuf;

use iced::Task;
use samar_core::Vault;
use samar_render::export::{self, Image};

use super::diagram::{default_name, with_single_extension};
use super::{Message, Samar};

/// Co s poznámkou udělat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoteExport {
    Pdf,
    Html,
    /// HTML do schránky (vložení do e-mailu nebo dokumentu).
    CopyHtml,
    /// PDF do dočasné složky a otevření v prohlížeči PDF, odkud jde vytisknout.
    Print,
}

/// Titulek dokumentu: první nadpis první úrovně, jinak název souboru.
pub(crate) fn note_title(text: &str, stem: &str) -> String {
    let mut in_frontmatter = text.starts_with("---");
    for (index, line) in text.lines().enumerate() {
        if in_frontmatter {
            if index > 0 && line.trim_end() == "---" {
                in_frontmatter = false;
            }
            continue;
        }
        if let Some(title) = line.strip_prefix("# ") {
            let title = title.trim().trim_end_matches('#').trim();
            if !title.is_empty() {
                return title.to_owned();
            }
        }
    }
    stem.to_owned()
}

/// Obrázek z vaultu podle cíle odkazu (stejné hledání jako v editoru, `Vault::find_file`).
fn vault_image(vault: &Vault, target: &str) -> Option<Image> {
    if target.contains("://") {
        return None;
    }
    let path = vault.find_file(target)?;
    let extension = export::image_extension(path.to_str()?)?;
    let bytes = std::fs::read(path).ok()?;
    Some(Image { bytes, extension })
}

/// Vysází poznámku podle druhu exportu (blokuje, volá se mimo hlavní vlákno).
fn render(kind: NoteExport, text: &str, title: &str, vault: &Vault) -> Result<Vec<u8>, String> {
    let images = |target: &str| vault_image(vault, target);
    match kind {
        NoteExport::Pdf | NoteExport::Print => export::to_pdf(text, title, &images)
            .map_err(|e| format!("PDF se nepodařilo vysázet: {e}")),
        NoteExport::Html => Ok(export::to_html_document(text, title, &images).into_bytes()),
        NoteExport::CopyHtml => Ok(export::to_html_fragment(text, &images).into_bytes()),
    }
}

/// Výsledek exportu pro oznámení.
#[derive(Debug, Clone)]
pub(crate) enum Exported {
    Saved(PathBuf),
    Copied,
    Printing(PathBuf),
    Cancelled,
}

/// Uloží PDF k tisku do nového souboru jen pro uživatele: ve složce běhu (`XDG_RUNTIME_DIR`,
/// práva 0700), jinak v dočasné složce. Soubor vzniká výhradně (`O_EXCL`, práva 0600), takže
/// cizí soubor ani symbolický odkaz se stejným názvem nic nepřepíše.
fn print_file(name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let stem = std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("poznamka");
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{stem}-tisk-"))
        .suffix(".pdf")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    let (_, path) = file.keep().map_err(|e| e.error)?;
    Ok(path)
}

async fn run(
    kind: NoteExport,
    text: String,
    title: String,
    vault: Vault,
    name: String,
) -> Result<Exported, String> {
    let bytes = render(kind, &text, &title, &vault)?;
    match kind {
        NoteExport::Pdf | NoteExport::Html => {
            let extension = if kind == NoteExport::Pdf {
                "pdf"
            } else {
                "html"
            };
            let Some(path) =
                crate::dialogs::save_file("Exportovat poznámku", &name, extension).await
            else {
                return Ok(Exported::Cancelled);
            };
            let path = with_single_extension(path, extension);
            std::fs::write(&path, bytes)
                .map_err(|e| format!("Export se nepodařilo uložit: {e}"))?;
            Ok(Exported::Saved(path))
        }
        NoteExport::CopyHtml => {
            let html = String::from_utf8_lossy(&bytes);
            crate::system::copy_html(&html)?;
            Ok(Exported::Copied)
        }
        NoteExport::Print => {
            let path = print_file(&name, &bytes).map_err(|e| format!("Tisk: {e}"))?;
            crate::system::open_generated(&path)?;
            Ok(Exported::Printing(path))
        }
    }
}

impl Samar {
    /// Spustí export aktivní poznámky na pozadí.
    pub(super) fn export_note(&mut self, kind: NoteExport) -> Task<Message> {
        let Some(workspace) = self.workspace.as_ref() else {
            return Task::none();
        };
        let Some(note) = workspace.note().map(|n| n.relative().to_owned()) else {
            self.notice = Some("Export: není otevřená žádná poznámka.".into());
            return Task::none();
        };
        let vault = workspace.vault().clone();
        let text = self.editor.editor().text();
        let stem = std::path::Path::new(&note)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("poznamka")
            .to_owned();
        let title = note_title(&text, &stem);
        let extension = if kind == NoteExport::Html {
            "html"
        } else {
            "pdf"
        };
        let name = default_name(Some(&note), extension);
        self.notice = Some(match kind {
            NoteExport::Print => "Připravuji tisk…".into(),
            NoteExport::CopyHtml => "Kopíruji jako HTML…".into(),
            _ => "Exportuji poznámku…".into(),
        });
        Task::perform(run(kind, text, title, vault, name), Message::NoteExported)
    }

    /// Oznámení o výsledku exportu.
    pub(super) fn note_exported(&mut self, result: Result<Exported, String>) {
        self.notice = match result {
            Ok(Exported::Saved(path)) => Some(format!("Exportováno do {}", path.display())),
            Ok(Exported::Copied) => Some("Poznámka je ve schránce jako HTML.".into()),
            Ok(Exported::Printing(path)) => Some(format!(
                "PDF k tisku je otevřené v prohlížeči PDF ({}).",
                path.display()
            )),
            Ok(Exported::Cancelled) => None,
            Err(error) => Some(error),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_the_first_top_level_heading_outside_frontmatter() {
        assert_eq!(note_title("---\n# ne\n---\n## B\n# Plán #\n", "x"), "Plán");
        assert_eq!(note_title("text bez nadpisu", "Poznámka"), "Poznámka");
    }

    #[test]
    fn images_come_from_the_vault_and_never_from_outside() {
        let outer = tempfile::tempdir().unwrap();
        let dir = outer.path().join("vault");
        std::fs::create_dir_all(dir.join("Přílohy")).unwrap();
        std::fs::write(dir.join("Přílohy/obr.png"), b"png").unwrap();
        std::fs::write(outer.path().join("venku.png"), b"tajne").unwrap();
        let vault = Vault::open(&dir).unwrap();
        let found = vault_image(&vault, "obr.png").expect("podle jména");
        assert_eq!(found.extension, "png");
        assert_eq!(found.bytes, b"png");
        assert!(vault_image(&vault, "../venku.png").is_none());
        assert!(vault_image(&vault, "/etc/hostname").is_none());
        assert!(vault_image(&vault, "https://example.com/a.png").is_none());
        assert!(vault_image(&vault, "Přílohy/chybi.png").is_none());
    }

    #[test]
    fn print_files_are_new_private_files() {
        let first = print_file("Plán.pdf", b"%PDF-1").unwrap();
        let second = print_file("Plán.pdf", b"%PDF-2").unwrap();
        assert_ne!(first, second, "každý tisk má vlastní soubor");
        assert_eq!(std::fs::read(&first).unwrap(), b"%PDF-1");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "jen pro vlastníka");
        }
        assert!(
            first
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("Plán-tisk-")
        );
        let _ = std::fs::remove_file(first);
        let _ = std::fs::remove_file(second);
    }

    #[test]
    fn exports_render_html_and_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let html = render(NoteExport::Html, "# A\n\ntext", "A", &vault).unwrap();
        assert!(
            String::from_utf8(html)
                .unwrap()
                .contains("<title>A</title>")
        );
        let pdf = render(NoteExport::Pdf, "# A\n\ntext", "A", &vault).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
