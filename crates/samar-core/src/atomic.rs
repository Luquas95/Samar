use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

/// Zapíše soubor atomicky: data jdou do dočasného souboru ve stejné složce, ten se uloží na disk
/// a přejmenuje přes cíl. Při pádu nebo vypnutí tak zůstane buď celý starý, nebo celý nový obsah.
///
/// Dočasný soubor začíná tečkou, takže ho watcher i seznam poznámek ignorují.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "cesta nemá název souboru"))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temp = dir.join(format!(
        ".{}.{}-{nanos}.samar-tmp",
        name.to_string_lossy(),
        process::id()
    ));

    let result = (|| {
        let existing = fs::metadata(path).ok();
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // Dočasný soubor vzniká rovnou s právy původního souboru (např. 0600), ať obsah
        // nikdy nebude chvíli čitelný pro ostatní.
        #[cfg(unix)]
        if let Some(meta) = &existing {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(meta.permissions().mode());
        }
        let mut file = options.open(&temp)?;
        // `mode` při vytvoření ořezává umask, takže práva se před zápisem ještě nastaví přesně.
        if let Some(meta) = &existing {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();

    match result {
        Ok(()) => {
            // Uložení záznamu o přejmenování; selhání nevadí, data už jsou na disku.
            if let Ok(dir) = File::open(dir) {
                let _ = dir.sync_all();
            }
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_replaces_file_without_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("poznámka.md");
        write_atomic(&path, "první".as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "první");
        write_atomic(&path, "druhá, delší".as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "druhá, delší");

        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["poznámka.md"]);
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions_of_existing_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tajné.md");
        fs::write(&path, "a").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&path, b"b").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn fails_cleanly_when_directory_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chybí").join("a.md");
        assert!(write_atomic(&path, b"x").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
