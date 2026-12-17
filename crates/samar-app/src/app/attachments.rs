//! Přílohy v poznámce (#216): obrázek ze schránky, soubor přetažený do editoru nebo do stromu.
//!
//! Vložený obrázek a soubor puštěný do editoru se uloží do složky příloh (`[attachments] folder`,
//! jinak podle Obsidianu, jinak `Přílohy`) a na místo se vloží `![[…]]`. Soubor puštěný mimo
//! editor se zkopíruje do složky stromu pod ukazatelem (jinak do kořene vaultu). Soubor, který
//! už ve vaultu je, se nekopíruje: editor na něj jen odkáže.

use std::path::PathBuf;

use iced::{Point, Task};
use samar_core::attachments;

use super::{Message, Samar};
use crate::editor_view::Action;

impl Samar {
    /// Ctrl+V bez textu ve schránce: přečte obrázek (mimo hlavní vlákno).
    pub(super) fn paste_image(&mut self) -> Task<Message> {
        // Android obrázek ze schránky číst neumí; vložení textu tu nesmí hlásit chybu obrázku.
        if cfg!(target_os = "android") {
            return Task::none();
        }
        if !self.editor.is_editable() || self.workspace.as_ref().and_then(|ws| ws.note()).is_none()
        {
            return Task::none();
        }
        Task::perform(
            async { crate::system::clipboard_image() },
            Message::PastedImage,
        )
    }

    /// Obrázek ze schránky dorazil: uloží ho do složky příloh a vloží odkaz u kurzoru.
    pub(super) fn pasted_image(
        &mut self,
        image: Result<(String, Vec<u8>), String>,
    ) -> Task<Message> {
        let (mime, bytes) = match image {
            Ok(image) => image,
            Err(error) => {
                self.notice = Some(error);
                return Task::none();
            }
        };
        let Some(workspace) = &self.workspace else {
            return Task::none();
        };
        let Some(extension) = attachments::image_extension(&mime) else {
            return Task::none();
        };
        let folder = workspace.attachment_folder();
        let stem = attachments::pasted_stem(chrono::Local::now().naive_local());
        match attachments::store_bytes(workspace.vault(), &folder, &stem, extension, &bytes) {
            Ok(relative) => {
                let embed = workspace.embed(&relative);
                self.notice = Some(format!("Obrázek uložen: {relative}"));
                self.update(Message::Editor(Action::Insert(embed)))
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                Task::none()
            }
        }
    }

    /// Soubor puštěný do editoru v bodě `point`.
    pub(super) fn drop_into_note(&mut self, point: Point, path: PathBuf) -> Task<Message> {
        if !self.editor.is_editable() {
            self.notice = Some("Poznámka je jen pro čtení, příloha se nevložila.".into());
            return Task::none();
        }
        let Some(workspace) = &self.workspace else {
            return Task::none();
        };
        let vault = workspace.vault();
        let stored = match vault
            .relative(&path)
            .filter(|_| path.starts_with(vault.root()))
        {
            Some(inside) => Ok(inside),
            None => attachments::copy_into(vault, &workspace.attachment_folder(), &path),
        };
        match stored {
            Ok(relative) => {
                let text = workspace.embed(&relative);
                self.notice = Some(format!("Příloha vložena: {relative}"));
                self.update(Message::Editor(Action::PastePrimary { point, text }))
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                Task::none()
            }
        }
    }

    /// Soubor puštěný mimo editor: kopie do složky stromu pod ukazatelem, jinak do kořene.
    pub(super) fn drop_into_vault(&mut self, path: PathBuf) {
        let folder = self
            .hover
            .clone()
            .map(|hover| self.folder_of(&hover))
            .unwrap_or_default();
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        if path.starts_with(workspace.vault().root()) {
            self.notice = Some("Soubor už ve vaultu je.".into());
            return;
        }
        self.notice = Some(
            match attachments::copy_into(workspace.vault(), &folder, &path) {
                Ok(relative) => {
                    workspace.refresh_tree();
                    format!("Zkopírováno do vaultu: {relative}")
                }
                Err(error) => error.to_string(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::app::tests::{app, vault_dir};

    fn opened(files: &[(&str, &str)], note: &str) -> (tempfile::TempDir, Samar) {
        let dir = vault_dir(files);
        let mut app = app();
        let _ = app.update(Message::OpenVault(dir.path().to_owned()));
        let _ = app.update(Message::OpenNote(note.into()));
        (dir, app)
    }

    #[test]
    fn pasted_image_is_stored_in_the_attachment_folder_and_embedded() {
        let (dir, mut app) = opened(
            &[
                ("Projekty/A.md", ""),
                (".samar/config.toml", "[attachments]\nfolder = \"./obr\"\n"),
            ],
            "Projekty/A.md",
        );
        let _ = app.update(Message::PastedImage(Ok((
            "image/png".into(),
            b"png".to_vec(),
        ))));
        let text = app.editor.editor().text();
        assert!(text.starts_with("![[Obrázek "), "{text}");
        let stored: Vec<_> = fs::read_dir(dir.path().join("Projekty/obr"))
            .unwrap()
            .collect();
        assert_eq!(stored.len(), 1);
        let _ = app.update(Message::PastedImage(Err(
            "Ve schránce není text ani obrázek.".into(),
        )));
        assert_eq!(
            app.notice.as_deref(),
            Some("Ve schránce není text ani obrázek.")
        );
    }

    #[test]
    fn dropped_files_are_copied_once_and_linked() {
        let (dir, mut app) = opened(&[("A.md", ""), ("Přílohy/staré.png", "x")], "A.md");
        let outside = tempfile::tempdir().unwrap();
        let source = outside.path().join("plán.pdf");
        fs::write(&source, b"pdf").unwrap();
        let _ = app.update(Message::Editor(Action::DropFile {
            point: Point::ORIGIN,
            path: source.clone(),
        }));
        assert!(dir.path().join("Přílohy/plán.pdf").is_file());
        // Soubor, který už ve vaultu je, se nekopíruje.
        let _ = app.update(Message::Editor(Action::DropFile {
            point: Point::ORIGIN,
            path: dir.path().join("Přílohy/staré.png"),
        }));
        let text = app.editor.editor().text();
        assert!(text.contains("![[plán.pdf]]"), "{text}");
        assert!(text.contains("![[staré.png]]"), "{text}");
        assert_eq!(fs::read_dir(dir.path().join("Přílohy")).unwrap().count(), 2);

        // Mimo editor: kopie do kořene vaultu (nad stromem do složky pod ukazatelem).
        let _ = app.update(Message::FileDropped(source.clone()));
        assert!(dir.path().join("plán.pdf").is_file());
        app.hover = Some("Přílohy/staré.png".into());
        let _ = app.update(Message::FileDropped(source));
        assert!(dir.path().join("Přílohy/plán 1.pdf").is_file());
    }
}
