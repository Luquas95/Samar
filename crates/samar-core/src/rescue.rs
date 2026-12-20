//! Záchranné kopie neuloženého textu: `.samar/rescue/<cesta poznámky>`. Vznikají, když poznámku
//! nejde uložit (konflikt s diskem, zavření okna), při ukončení procesu signálem a při pádu.
//! Po úspěšném uložení poznámky se kopie smaže, po startu aplikace ji nabídne k obnově.

use std::fs;
use std::path::{Path, PathBuf};

use crate::atomic::write_atomic;
use crate::history::inside_samar;
use crate::vault::Vault;

const DIR: &str = ".samar/rescue";

/// Soubor se záchrannou kopií poznámky `relative`.
pub fn file_of(vault: &Vault, relative: &str) -> Result<PathBuf, String> {
    inside_samar(vault, &format!("{DIR}/{relative}"))
}

/// Zapíše záchrannou kopii textu `text` poznámky `relative`.
pub fn write(vault: &Vault, relative: &str, text: &str) -> Result<(), String> {
    let file = file_of(vault, relative)?;
    write_file(&file, text)
}

/// Zapíše záchrannou kopii do už spočítaného souboru (pro obsluhu pádu a signálů, kde vault
/// není po ruce).
pub fn write_file(file: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("{}: {}", parent.display(), crate::io_message(&e)))?;
    }
    write_atomic(file, text.as_bytes())
        .map_err(|e| format!("{}: {}", file.display(), crate::io_message(&e)))
}

/// Text záchranné kopie poznámky `relative`.
pub fn read(vault: &Vault, relative: &str) -> Option<String> {
    fs::read_to_string(file_of(vault, relative).ok()?).ok()
}

/// Smaže záchrannou kopii poznámky `relative` (chybějící nevadí).
pub fn clear(vault: &Vault, relative: &str) {
    if let Ok(file) = file_of(vault, relative) {
        let _ = fs::remove_file(file);
    }
}

/// Poznámky se záchrannou kopií, seřazené podle cesty.
pub fn list(vault: &Vault) -> Vec<String> {
    let Ok(root) = inside_samar(vault, DIR) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file()
                && let Ok(relative) = path.strip_prefix(&root)
                && let Some(relative) = relative.to_str()
                && !relative.ends_with(".samar-tmp")
            {
                found.push(relative.replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rescue_copies_are_written_listed_read_and_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert!(list(&vault).is_empty());
        write(&vault, "P/a.md", "neuloženo").unwrap();
        write(&vault, "b.md", "jiné").unwrap();
        assert_eq!(list(&vault), ["P/a.md", "b.md"]);
        assert_eq!(read(&vault, "P/a.md").as_deref(), Some("neuloženo"));
        clear(&vault, "P/a.md");
        assert_eq!(list(&vault), ["b.md"]);
        assert!(write(&vault, "../ven.md", "x").is_err());
    }
}
