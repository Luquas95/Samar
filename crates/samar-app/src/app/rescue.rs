//! Ochrana neuloženého textu mimo běžné ukládání (#222): záchranné kopie v `.samar/rescue/`
//! při konfliktu, při zavření okna bez uložení, při ukončení signálem a při pádu, a jejich
//! nabídka k obnově po otevření vaultu.

use std::path::PathBuf;
use std::sync::Mutex;

use iced::Task;
use iced::futures::{SinkExt, Stream, StreamExt, channel::mpsc};
use iced::stream;

use super::keyring::EXIT_WAITS;
use super::settings::After;
use super::{Message, Prompt, Samar};
use crate::workspace::Saved;

/// Poslední neuložený text otevřené poznámky. Drží ho obsluha pádu a signálů, které ke stavu
/// aplikace nemají přístup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    pub file: PathBuf,
    pub text: String,
    pub revision: u64,
}

static SLOT: Mutex<Option<Slot>> = Mutex::new(None);

/// Zapíše obsah slotu do jeho záchranného souboru. Volá ho obsluha pádu i signálu.
pub(crate) fn flush_slot() {
    flush(&SLOT);
}

fn flush(slot: &Mutex<Option<Slot>>) {
    // Při pádu uprostřed zápisu slotu je zámek otrávený; data v něm jsou pořád celá.
    let slot = match slot.lock() {
        Ok(slot) => slot.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    if let Some(slot) = slot {
        let _ = samar_core::rescue::write_file(&slot.file, &slot.text);
    }
}

fn set_slot(slot: Option<Slot>) {
    let mut guard = match SLOT.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = slot;
}

/// Zapomene slot (po uložení poznámky).
pub(crate) fn forget_slot() {
    set_slot(None);
}

fn slot_revision() -> Option<u64> {
    match SLOT.lock() {
        Ok(slot) => slot.as_ref().map(|s| s.revision),
        Err(poisoned) => poisoned.into_inner().as_ref().map(|s| s.revision),
    }
}

/// Při pádu nejdřív zapíše neuložený text, pak nechá proběhnout výchozí výpis chyby.
pub(crate) fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        flush_slot();
        previous(info);
    }));
}

/// SIGTERM, SIGINT a SIGHUP: vlákno nejdřív zapíše slot (kdyby smyčka událostí neodpověděla),
/// pak pošle [`Message::Terminate`], aby aplikace poznámku uložila a skončila.
#[cfg(unix)]
pub(crate) fn signals(_: &()) -> impl Stream<Item = Message> + use<> {
    stream::channel(1, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded();
        std::thread::spawn(move || {
            use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
            let Ok(mut signals) = signal_hook::iterator::Signals::new([SIGTERM, SIGINT, SIGHUP])
            else {
                return;
            };
            for _ in signals.forever() {
                flush_slot();
                if tx.unbounded_send(()).is_err() {
                    break;
                }
            }
        });
        while rx.next().await.is_some() {
            if output.send(Message::Terminate).await.is_err() {
                break;
            }
        }
    })
}

impl Samar {
    /// Volá se s každým tiknutím: drží slot s neuloženým textem otevřené poznámky a při
    /// konfliktu (automatické ukládání stojí) průběžně zapisuje záchrannou kopii na disk.
    pub(super) fn rescue_tick(&mut self) {
        let Some(workspace) = &self.workspace else {
            set_slot(None);
            return;
        };
        if !workspace.is_dirty(&self.editor) {
            if slot_revision().is_some() {
                set_slot(None);
            }
            return;
        }
        let revision = self.editor.editor().revision();
        if slot_revision() == Some(revision) {
            return;
        }
        let Some(file) = workspace.rescue_file() else {
            return;
        };
        let text = self.editor.editor().text();
        if !workspace.can_autosave() {
            let _ = samar_core::rescue::write_file(&file, &text);
        }
        set_slot(Some(Slot {
            file,
            text,
            revision,
        }));
    }

    /// Ukončení signálem: uložit, a nejde-li to, nechat záchrannou kopii.
    pub(super) fn terminate(&mut self) -> Task<Message> {
        let saved = self.save();
        if let Some(workspace) = &self.workspace {
            if saved == Saved::No {
                // Kopie s aktuálním textem (vlákno signálu mohlo zapsat starší verzi ze slotu).
                let _ = workspace.write_rescue(&self.editor);
            } else if let Some(file) = workspace.rescue_file() {
                // Poznámka je uložená; kopie, kterou mezitím zapsalo vlákno signálu, je zbytečná.
                let _ = std::fs::remove_file(file);
            }
        }
        set_slot(None);
        iced::exit()
    }

    /// Zavření okna: na neuložené připojení a seznamy v Nastavení se zeptá, počká na rozdělaný
    /// zápis do klíčenky a uloží poznámku; když ta uložit nejde (konflikt), zapíše záchrannou
    /// kopii a zeptá se.
    pub(super) fn close_requested(&mut self) -> Task<Message> {
        if self.keyring.exiting {
            return iced::exit();
        }
        // Na odpověď se už čeká.
        if matches!(
            self.prompt,
            Some(
                Prompt::ConfirmClose
                    | Prompt::PlainOption { .. }
                    | Prompt::UnsavedSettings {
                        next: After::Exit,
                        ..
                    }
            )
        ) {
            return Task::none();
        }
        // Tajná volba, kterou klíčenka nepřevzala, čeká na rozhodnutí pod jiným dialogem.
        if self.secret_option_waits() {
            self.overlay = None;
            self.menu = None;
            self.editor_menu = None;
            self.show_secret_option();
            return self.settings_effects();
        }
        // Rozepsaná pole otevřeného Nastavení; neplatná hodnota konec aplikace nezdrží.
        self.flush_drafts(None);
        if self.ask_unsaved(After::Exit) {
            // Dotaz nahradil jiný dialog a nesmí zůstat pod nabídkou nebo paletou.
            self.overlay = None;
            self.menu = None;
            self.editor_menu = None;
            self.sync.consent = None;
            self.cancel_exit();
            return self.settings_effects();
        }
        // Nedokončený zápis by mohl připravit o heslo; podruhé už se nečeká (zamčená klíčenka).
        let waiting = self.exit_pending();
        self.keyring.exit_waits = self.keyring_writing() && !waiting;
        if self.keyring.exit_waits {
            if self.settings.is_none() {
                self.notice = Some(EXIT_WAITS.to_owned());
            }
            return Task::none();
        }
        if self.save() != Saved::No {
            set_slot(None);
            self.keyring.exiting = true;
            return iced::exit();
        }
        if let Some(workspace) = &self.workspace
            && let Err(error) = workspace.write_rescue(&self.editor)
        {
            self.notice = Some(format!("Záchrannou kopii nejde zapsat: {error}"));
        }
        self.prompt = Some(Prompt::ConfirmClose);
        self.editor.set_suspended(true);
        Task::none()
    }

    /// Po otevření vaultu nabídne obnovu první poznámky se záchrannou kopií.
    pub(super) fn offer_rescue(&mut self) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        let vault = workspace.vault();
        let offered = &self.rescue_offered;
        // Kopie se stejným textem, jaký je na disku, nic nezachraňuje.
        let rescued: Vec<String> = samar_core::rescue::list(vault)
            .into_iter()
            .filter(|path| !offered.contains(path))
            // Jen kopie poznámek, které jdou bezpečně otevřít (ne symlink, ne skrytá, ne mimo vault).
            .filter(|path| {
                let valid = vault.resolve_note(path).is_ok();
                if !valid {
                    samar_core::rescue::clear(vault, path);
                }
                valid
            })
            .filter(|path| {
                let disk = vault
                    .resolve_note(path)
                    .ok()
                    .and_then(|p| std::fs::read_to_string(p).ok());
                let same = disk.is_some() && disk == samar_core::rescue::read(vault, path);
                if same {
                    samar_core::rescue::clear(vault, path);
                }
                !same
            })
            .collect();
        if let Some(path) = rescued.first() {
            self.rescue_offered.insert(path.clone());
            self.prompt = Some(Prompt::Rescue {
                path: path.clone(),
                more: rescued.len() - 1,
            });
            self.editor.set_suspended(true);
        }
    }

    /// Otevře poznámku a vloží do ní text ze záchranné kopie (uloží ho autosave).
    pub(super) fn restore_rescue(&mut self, path: &str) {
        let Some(text) = self
            .workspace
            .as_ref()
            .and_then(|ws| samar_core::rescue::read(ws.vault(), path))
        else {
            return;
        };
        let exists = self
            .workspace
            .as_ref()
            .and_then(|ws| ws.vault().resolve_note(path).ok())
            .is_some_and(|p| p.is_file());
        if !exists
            && let Some(workspace) = &self.workspace
            && let Err(error) = workspace.vault().create_note(path)
        {
            self.notice = Some(error.to_string());
            return;
        }
        // Verze na disku jde po obnově vrátit z historie.
        if exists
            && let Some(workspace) = &self.workspace
            && let Some(disk) = workspace
                .vault()
                .resolve_note(path)
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
        {
            let settings = samar_core::history::HistorySettings {
                interval: std::time::Duration::ZERO,
                ..workspace.history_settings()
            };
            let now = crate::clock::now();
            let _ =
                samar_core::history::record(workspace.vault(), path, None, &disk, now, settings);
        }
        self.open_note(path);
        if self.editor.is_editable() {
            let total = self.editor.editor().text().chars().count();
            self.editor.replace_keeping_selection(0..total, &text);
            self.touch_autosave();
            self.inform(format!("Obnoven neuložený text „{path}“."));
        }
        self.editor.request_focus();
        self.offer_rescue();
    }

    /// Zahodí záchrannou kopii; její text zůstane v historii verzí poznámky.
    pub(super) fn discard_rescue(&mut self, path: &str) {
        if let Some(workspace) = &self.workspace {
            let vault = workspace.vault();
            if let Some(text) = samar_core::rescue::read(vault, path) {
                let settings = samar_core::history::HistorySettings {
                    interval: std::time::Duration::ZERO,
                    ..workspace.history_settings()
                };
                let now = crate::clock::now();
                let _ = samar_core::history::record(vault, path, None, &text, now, settings);
            }
            samar_core::rescue::clear(vault, path);
        }
        self.prompt = None;
        self.editor.request_focus();
        self.offer_rescue();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_writes_the_slot_even_with_a_poisoned_lock() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".samar/rescue/P/a.md");
        let slot = std::sync::Arc::new(Mutex::new(Some(Slot {
            file: file.clone(),
            text: "rozepsáno".into(),
            revision: 3,
        })));
        // Vlákno spadne s drženým zámkem, jako při pádu uprostřed práce se slotem.
        let held = slot.clone();
        let _ = std::thread::spawn(move || {
            let _guard = held.lock().unwrap();
            panic!("pád");
        })
        .join();
        assert!(slot.is_poisoned());
        flush(&slot);
        assert_eq!(std::fs::read_to_string(file).unwrap(), "rozepsáno");
    }
}
