//! Systémové dialogy pro výběr složky a souboru přes `rfd`. Na Androidu nejsou: složka i soubor
//! se tam vybírají procházením úložiště přímo v aplikaci (kořen dává [`storage_root`]) a ukládá
//! se do sdílené složky bez dialogu.

use std::path::PathBuf;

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

/// Na Androidu se složka i soubor vybírají procházením přímo v aplikaci (viz [`storage_root`]):
/// systémový výběr vrací adresu dokumentu, ne cestu, a na některých zařízeních nenabídne nic.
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

/// Kořen sdíleného úložiště, když k němu aplikace má přístup; jinak o přístup požádá a vrátí
/// `None`. Mimo Android vždy `None` (vybírá systémový dialog).
#[cfg(target_os = "android")]
pub(crate) async fn storage_root() -> Option<PathBuf> {
    // Volání do aktivity jde přes JNI, proto mimo vlákno rozhraní.
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(crate::system::storage_root());
    });
    receiver.await.ok().flatten()
}

#[cfg(not(target_os = "android"))]
pub(crate) async fn storage_root() -> Option<PathBuf> {
    None
}

/// Na Androidu chybí dialog pro uložení: soubor se uloží do složky `Download/Samar` ve sdíleném
/// úložišti (od Androidu 11 bez oprávnění), jinak do vlastní složky aplikace ve sdíleném úložišti.
#[cfg(target_os = "android")]
pub(crate) async fn save_file(_title: &str, name: &str, extension: &str) -> Option<PathBuf> {
    let shared = std::env::var_os("EXTERNAL_STORAGE")
        .map(|root| PathBuf::from(root).join("Download").join("Samar"));
    let own = std::env::var_os("SAMAR_EXPORT_DIR").map(PathBuf::from);
    shared
        .into_iter()
        .chain(own)
        .find_map(|dir| new_file_in(&dir, name, extension))
}

/// Založí v `dir` nový prázdný soubor `name.extension`; obsazené jméno dostane pořadové číslo.
/// `None`, když do složky nejde zapisovat.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn new_file_in(dir: &std::path::Path, name: &str, extension: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let name: String = name
        .chars()
        .map(|c| if c == '/' || c == '\\' { '-' } else { c })
        .collect();
    // Jméno může příponu už mít.
    let suffix = format!(".{extension}");
    let name = match name.len().checked_sub(suffix.len()) {
        Some(at) if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(&suffix) => {
            &name[..at]
        }
        _ => name.as_str(),
    };
    (1..1000).find_map(|n| {
        let file = if n == 1 {
            format!("{name}.{extension}")
        } else {
            format!("{name} ({n}).{extension}")
        };
        let path = dir.join(file);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => Some(Some(path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
            Err(_) => Some(None),
        }
    })?
}

#[cfg(test)]
mod new_file_tests {
    use super::new_file_in;

    #[test]
    fn taken_name_gets_a_number_and_slashes_are_replaced() {
        let dir = tempfile::tempdir().expect("složka");
        let first = new_file_in(dir.path(), "a/b", "pdf").expect("první");
        assert_eq!(first.file_name().and_then(|n| n.to_str()), Some("a-b.pdf"));
        let named = new_file_in(dir.path(), "c.PDF", "pdf").expect("s příponou");
        assert_eq!(named.file_name().and_then(|n| n.to_str()), Some("c.pdf"));
        let second = new_file_in(dir.path(), "a/b", "pdf").expect("druhý");
        assert_eq!(
            second.file_name().and_then(|n| n.to_str()),
            Some("a-b (2).pdf")
        );
    }

    #[test]
    fn unwritable_folder_gives_none() {
        let dir = tempfile::tempdir().expect("složka");
        let file = dir.path().join("soubor");
        std::fs::write(&file, "x").expect("zápis");
        assert!(new_file_in(&file.join("pod"), "a", "pdf").is_none());
    }
}
