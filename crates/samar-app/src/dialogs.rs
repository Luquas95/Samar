//! Systémové dialogy pro výběr složky a souboru. Na Androidu zatím nejsou (nemá je `rfd`;
//! přístup k souborům přes SAF přijde později, ADR 0041), tam vrací `None`.

use std::path::PathBuf;

/// Jde na téhle platformě vybrat složku dialogem? Na Androidu `pick_folder` vrací vždy `None`,
/// proto se tam akce „Otevřít složku…“ nenabízejí.
pub(crate) const HAS_FOLDER_PICKER: bool = !cfg!(target_os = "android");

#[cfg(not(target_os = "android"))]
pub(crate) async fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .pick_folder()
        .await
        .map(|folder| folder.path().to_owned())
}

#[cfg(not(target_os = "android"))]
pub(crate) async fn pick_file(title: &str, filter: &str, extensions: &[&str]) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter(filter, extensions)
        .pick_file()
        .await
        .map(|file| file.path().to_owned())
}

/// Složka, kam se naposledy ukládalo (export), dokud aplikace běží.
#[cfg(not(target_os = "android"))]
static LAST_SAVE_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Dialog pro uložení začíná v naposledy použité složce, jinak v Dokumentech (XDG), jinak
/// v domovské složce; ne ve složce, ze které se aplikace spustila (UX-39).
#[cfg(not(target_os = "android"))]
pub(crate) async fn save_file(title: &str, name: &str, extension: &str) -> Option<PathBuf> {
    let last = LAST_SAVE_DIR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title(title)
        .set_file_name(name)
        .add_filter(extension.to_uppercase(), &[extension]);
    if let Some(dir) = last.filter(|dir| dir.is_dir()).or_else(documents_dir) {
        dialog = dialog.set_directory(dir);
    }
    let path = dialog
        .save_file()
        .await
        .map(|file| file.path().to_owned())?;
    if let Some(dir) = path.parent() {
        *LAST_SAVE_DIR
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dir.to_owned());
    }
    Some(path)
}

/// Složka dokumentů: `XDG_DOCUMENTS_DIR` z prostředí nebo z `user-dirs.dirs`, jinak `~`.
#[cfg(not(target_os = "android"))]
fn documents_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let from_env = std::env::var_os("XDG_DOCUMENTS_DIR").map(PathBuf::from);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    let from_file = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| user_dir(&text, "XDG_DOCUMENTS_DIR", &home));
    from_env
        .or(from_file)
        .filter(|dir| dir.is_dir() && dir != &home)
        .or(Some(home))
}

/// Hodnota `KLÍČ="$HOME/…"` ze souboru `user-dirs.dirs`.
#[cfg(not(target_os = "android"))]
fn user_dir(text: &str, key: &str, home: &std::path::Path) -> Option<PathBuf> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with(&format!("{key}=")))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    match value.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => Some(PathBuf::from(value)),
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn the_documents_folder_comes_from_user_dirs() {
        let home = std::path::Path::new("/home/user");
        let text =
            "# komentář\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumenty\"\nXDG_MUSIC_DIR=\"$HOME/Hudba\"\n";
        assert_eq!(
            user_dir(text, "XDG_DOCUMENTS_DIR", home),
            Some(PathBuf::from("/home/user/Dokumenty"))
        );
        assert_eq!(user_dir(text, "XDG_VIDEOS_DIR", home), None);
    }
}

#[cfg(target_os = "android")]
pub(crate) async fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "android")]
pub(crate) async fn pick_file(
    _title: &str,
    _filter: &str,
    _extensions: &[&str],
) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "android")]
pub(crate) async fn save_file(_title: &str, _name: &str, _extension: &str) -> Option<PathBuf> {
    None
}
