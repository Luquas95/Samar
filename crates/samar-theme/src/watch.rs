use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::{Theme, ThemeError};

/// Prodleva, po kterou se slučují série událostí z jednoho uložení souboru.
const DEBOUNCE: Duration = Duration::from_millis(100);

/// Drží sledování souboru tématu naživu; po zahození sledování skončí.
#[must_use = "po zahození handlu se sledování souboru zastaví"]
pub struct ThemeWatcher {
    _watcher: RecommendedWatcher,
}

impl std::fmt::Debug for ThemeWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThemeWatcher").finish_non_exhaustive()
    }
}

/// Sleduje soubor tématu a při každé změně zavolá `on_change` s nově načteným tématem
/// (nebo s chybou, je-li soubor rozbitý). Smazaný soubor vrátí výchozí téma.
///
/// Sleduje se nadřazená složka, protože editory ukládají přes dočasný soubor a přejmenování,
/// takže by sledování samotného souboru po prvním uložení přestalo fungovat.
/// Složka musí existovat.
pub fn watch(
    path: &Path,
    on_change: impl Fn(Result<Theme, ThemeError>) + Send + 'static,
) -> Result<ThemeWatcher, ThemeError> {
    let path = path.to_owned();
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_owned();
    let file_name = path.file_name().map(ToOwned::to_owned);

    let (tx, rx) = mpsc::channel::<()>();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let relevant = event.kind.is_create() || event.kind.is_modify() || event.kind.is_remove();
        let ours = event
            .paths
            .iter()
            .any(|p| p.file_name().is_some() && p.file_name() == file_name.as_deref());
        if relevant && ours {
            // Příjemce může být pryč, pak už na události nikdo nečeká.
            let _ = tx.send(());
        }
    })?;
    watcher.watch(&dir, RecursiveMode::NonRecursive)?;

    thread::Builder::new()
        .name("samar-theme-watch".into())
        .spawn(move || {
            // Vlákno skončí, jakmile se zahodí watcher (a s ním odesílatel `tx`).
            while rx.recv().is_ok() {
                thread::sleep(DEBOUNCE);
                while rx.try_recv().is_ok() {}
                on_change(Theme::load_or_default(&path));
            }
        })
        .map_err(|source| ThemeError::Read { path: dir, source })?;

    Ok(ThemeWatcher { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use super::*;
    use crate::Rgba;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("samar-theme-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reloads_theme_after_file_is_saved() {
        let dir = temp_dir("watch");
        let path = dir.join("theme.toml");
        let (tx, rx) = mpsc::channel();
        let _watcher = watch(&path, move |theme| {
            let _ = tx.send(theme);
        })
        .unwrap();

        // Uložení stejně jako v editoru: dočasný soubor a přejmenování.
        let tmp = dir.join("theme.toml.tmp");
        fs::write(&tmp, "[colors]\nfg = \"#112233\"\n").unwrap();
        fs::rename(&tmp, &path).unwrap();

        let theme = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("změna se nenačetla")
            .unwrap();
        assert_eq!(theme.colors.fg, Rgba::rgb(0x11, 0x22, 0x33));

        fs::write(&path, "[colors]\nfg = \"nesmysl\"\n").unwrap();
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("změna se nenačetla");
        assert!(result.is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
