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

#[cfg(not(target_os = "android"))]
pub(crate) async fn save_file(title: &str, name: &str, extension: &str) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .set_file_name(name)
        .add_filter(extension.to_uppercase(), &[extension])
        .save_file()
        .await
        .map(|file| file.path().to_owned())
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
