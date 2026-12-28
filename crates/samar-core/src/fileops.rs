use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::VaultError;
use crate::vault::Vault;

/// Kam Samar maže soubory a složky (`[files] delete-to`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeleteMode {
    /// Koš systému, při jeho selhání (a na Androidu vždy) `.samar/trash` ve vaultu.
    #[default]
    Trash,
    /// Vždy `.samar/trash` ve vaultu, koš systému se nezkouší.
    Vault,
    /// Přímé smazání bez koše: pro vault na připojené složce cloudu, kde smazaný soubor
    /// odkládá server.
    Direct,
}

impl Vault {
    /// Založí prázdnou poznámku (včetně chybějících složek v cestě). Existující soubor nepřepíše.
    pub fn create_note(&self, relative: &str) -> Result<(), VaultError> {
        let path = self.resolve_inside(relative)?;
        self.ensure_free(relative)?;
        create_parent(&path)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map(drop)
            .map_err(|e| already_exists_or_io(relative, &path, e))
    }

    /// Založí složku (včetně chybějících rodičů). Existující cesta je chyba.
    pub fn create_folder(&self, relative: &str) -> Result<(), VaultError> {
        let path = self.resolve_inside(relative)?;
        self.ensure_free(relative)?;
        create_parent(&path)?;
        fs::create_dir(&path).map_err(|e| already_exists_or_io(relative, &path, e))
    }

    /// Přejmenuje nebo přesune soubor či složku. Cíl nesmí existovat; složka nejde přesunout
    /// do sebe sama. Chybějící cílové složky se založí.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), VaultError> {
        let source = self.resolve_inside(from)?;
        let target = self.resolve_inside(to)?;
        if fs::symlink_metadata(&source).is_err() {
            return Err(VaultError::Missing(from.to_owned()));
        }
        if to
            .trim_end_matches('/')
            .starts_with(&format!("{}/", from.trim_end_matches('/')))
        {
            return Err(VaultError::MoveIntoItself(from.to_owned()));
        }
        // Při změně velikosti písmen na nerozlišujícím systému cíl "existuje" jako zdroj sám.
        if from != to {
            self.ensure_free(to)?;
        }
        create_parent(&target)?;
        fs::rename(&source, &target).map_err(|e| VaultError::io(&source, e))
    }

    /// Zkopíruje soubor (ne složku) na volnou cestu `to`. Chybějící cílové složky se založí.
    pub fn copy_file(&self, from: &str, to: &str) -> Result<(), VaultError> {
        let source = self.resolve_inside(from)?;
        let target = self.resolve_inside(to)?;
        if !fs::symlink_metadata(&source).is_ok_and(|meta| meta.is_file()) {
            return Err(VaultError::Missing(from.to_owned()));
        }
        self.ensure_free(to)?;
        create_parent(&target)?;
        // `create_new` chrání před souborem, který mezitím vznikl.
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| already_exists_or_io(to, &target, e))?;
        let mut input = fs::File::open(&source).map_err(|e| VaultError::io(&source, e))?;
        std::io::copy(&mut input, &mut output).map_err(|e| VaultError::io(&target, e))?;
        Ok(())
    }

    /// Smaže soubor nebo složku podle `mode`: do koše, nebo přímo.
    pub fn delete(&self, relative: &str, mode: DeleteMode) -> Result<(), VaultError> {
        let path = self.resolve_inside(relative)?;
        if fs::symlink_metadata(&path).is_err() {
            return Err(VaultError::Missing(relative.to_owned()));
        }
        match mode {
            DeleteMode::Trash => self.discard(&path, relative),
            DeleteMode::Vault => self.discard_local(&path, relative),
            DeleteMode::Direct => remove(&path),
        }
    }

    #[cfg(not(target_os = "android"))]
    fn discard(&self, path: &Path, relative: &str) -> Result<(), VaultError> {
        self.discard_with(path, relative, |path| {
            trash::delete(path).map_err(|e| e.to_string())
        })
    }

    /// Zkusí koš systému (`system`); když selže, přesune položku do koše ve vaultu. Koš systému
    /// nejde použít na připojené vzdálené složce (síťový disk, cloud ve správci souborů), kde
    /// ho není kam založit. Když selže i koš ve vaultu, chyba uvede obě příčiny.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    fn discard_with(
        &self,
        path: &Path,
        relative: &str,
        system: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), VaultError> {
        let Err(system_error) = system(path) else {
            return Ok(());
        };
        self.discard_local(path, relative)
            .map_err(|local_error| VaultError::Trash {
                path: path.to_owned(),
                message: format!("{system_error}; koš ve vaultu: {local_error}"),
            })
    }

    #[cfg(target_os = "android")]
    fn discard(&self, path: &Path, relative: &str) -> Result<(), VaultError> {
        self.discard_local(path, relative)
    }

    /// Přesune položku do skryté složky `.samar/trash` ve vaultu (stejná cesta; při kolizi se
    /// přidá číslo). Android koš systému nemá; na desktopu je to záloha, když koš systému selže.
    fn discard_local(&self, path: &Path, relative: &str) -> Result<(), VaultError> {
        // Koš ani žádná jeho existující složka nesmí být symbolický odkaz: položka by se
        // jinak přesunula mimo vault.
        let base = crate::history::inside_samar(
            self,
            &format!("{}/{relative}", crate::deleted::LOCAL_TRASH),
        )
        .map_err(|message| VaultError::Trash {
            path: path.to_owned(),
            message,
        })?;
        let mut target = base.clone();
        let mut n = 1;
        while fs::symlink_metadata(&target).is_ok() {
            let name = base
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            target = base.with_file_name(format!("{name}.{n}"));
            n += 1;
        }
        create_parent(&target)?;
        fs::rename(path, &target).map_err(|e| VaultError::io(path, e))?;
        mark_deleted_now(&target);
        Ok(())
    }

    /// Jako [`Vault::resolve`], ale navíc odmítne cestu, jejíž existující předek vede přes
    /// symbolický odkaz mimo vault. Samotný poslední článek se nesleduje (odkaz se přesune jako odkaz).
    fn resolve_inside(&self, relative: &str) -> Result<PathBuf, VaultError> {
        let path = self.resolve(relative)?;
        let outside = || VaultError::OutsideVault(relative.to_owned());
        let mut ancestor = path.parent();
        while let Some(dir) = ancestor {
            match fs::canonicalize(dir) {
                Ok(real) if real.starts_with(self.root()) => return Ok(path),
                Ok(_) => return Err(outside()),
                Err(e) if e.kind() == ErrorKind::NotFound => ancestor = dir.parent(),
                Err(e) => return Err(VaultError::io(dir, e)),
            }
        }
        Err(outside())
    }

    fn ensure_free(&self, relative: &str) -> Result<(), VaultError> {
        let path = self.resolve_inside(relative)?;
        match fs::symlink_metadata(&path) {
            Ok(_) => Err(VaultError::AlreadyExists(relative.to_owned())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(VaultError::io(path, e)),
        }
    }
}

/// Smaže soubor nebo celou složku natrvalo. Symbolický odkaz se smaže jako odkaz, jeho cíl zůstane.
fn remove(path: &Path) -> Result<(), VaultError> {
    let meta = fs::symlink_metadata(path).map_err(|e| VaultError::io(path, e))?;
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
    .map_err(|e| VaultError::io(path, e))
}

/// Nastaví čas změny souborů v `path` (soubor nebo celá složka) na teď. Přesun do
/// `.samar/trash` čas souboru nemění, a koš čte čas smazání právě z něj
/// ([`crate::deleted`]); bez toho by ukazoval čas poslední úpravy. Selhání nevadí: položka
/// zůstane v koši, jen se starším časem.
pub(crate) fn mark_deleted_now(path: &Path) {
    let now = std::time::SystemTime::now();
    let mut stack = vec![path.to_owned()];
    while let Some(current) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&current) else {
            continue;
        };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&current) {
                stack.extend(entries.flatten().map(|entry| entry.path()));
            }
        } else if meta.is_file()
            && let Ok(file) = fs::File::options().write(true).open(&current)
        {
            let _ = file.set_modified(now);
        }
    }
}

fn create_parent(path: &Path) -> Result<(), VaultError> {
    match path.parent() {
        Some(parent) => fs::create_dir_all(parent).map_err(|e| VaultError::io(parent, e)),
        None => Ok(()),
    }
}

fn already_exists_or_io(relative: &str, path: &Path, error: std::io::Error) -> VaultError {
    if error.kind() == ErrorKind::AlreadyExists {
        VaultError::AlreadyExists(relative.to_owned())
    } else {
        VaultError::io(path, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    #[test]
    fn a_failing_system_trash_falls_back_to_the_trash_in_the_vault() {
        let (dir, vault) = vault();
        fs::create_dir_all(dir.path().join("Složka")).unwrap();
        let path = dir.path().join("Složka/a.md");
        fs::write(&path, "text").unwrap();
        vault
            .discard_with(&path, "Složka/a.md", |_| Err("koš není".to_owned()))
            .unwrap();
        assert!(!path.exists());
        let kept = dir.path().join(".samar/trash/Složka/a.md");
        assert_eq!(fs::read_to_string(kept).unwrap(), "text");
        // Položku ukáže pohled smazaných a jde obnovit.
        let listed = crate::deleted::list_bounded(&vault, std::time::Duration::ZERO).0;
        assert!(listed.iter().any(|item| item.path == "Složka/a.md"));

        // Funkční koš systému se použije a do vaultu se nic nepřesouvá.
        let other = dir.path().join("b.md");
        fs::write(&other, "x").unwrap();
        vault.discard_with(&other, "b.md", |_| Ok(())).unwrap();
        assert!(other.exists());
        assert!(!dir.path().join(".samar/trash/b.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_trash_in_the_vault_never_leads_outside_through_a_symlink() {
        let outside = tempfile::tempdir().unwrap();
        for link in [".samar/trash", ".samar/trash/Složka"] {
            let (dir, vault) = vault();
            fs::create_dir_all(dir.path().join("Složka")).unwrap();
            let path = dir.path().join("Složka/a.md");
            fs::write(&path, "text").unwrap();
            let link = dir.path().join(link);
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(outside.path(), &link).unwrap();
            let result = vault.discard_with(&path, "Složka/a.md", |_| Err("koš není".to_owned()));
            assert!(
                matches!(result, Err(VaultError::Trash { .. })),
                "{result:?}"
            );
            assert!(path.exists());
            assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn the_vault_trash_mode_moves_files_and_folders_to_the_vault() {
        let (dir, vault) = vault();
        fs::create_dir_all(dir.path().join("Složka")).unwrap();
        fs::write(dir.path().join("a.md"), "A").unwrap();
        fs::write(dir.path().join("Složka/b.md"), "B").unwrap();
        vault.delete("a.md", DeleteMode::Vault).unwrap();
        vault.delete("Složka", DeleteMode::Vault).unwrap();
        assert!(!dir.path().join("a.md").exists());
        assert!(!dir.path().join("Složka").exists());
        let kept = |name: &str| fs::read_to_string(dir.path().join(".samar/trash").join(name));
        assert_eq!(kept("a.md").unwrap(), "A");
        assert_eq!(kept("Složka/b.md").unwrap(), "B");

        let item = crate::deleted::find(&vault, "a.md").unwrap();
        assert!(!item.in_system_trash());
        crate::deleted::restore(&vault, &item).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("a.md")).unwrap(), "A");
    }

    #[test]
    fn direct_deletion_removes_files_and_folders_without_any_trash() {
        let (dir, vault) = vault();
        fs::create_dir_all(dir.path().join("Složka/Vnořená")).unwrap();
        for name in ["a.md", "b.md", "Složka/c.md", "Složka/Vnořená/d.md"] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        vault.delete("a.md", DeleteMode::Direct).unwrap();
        vault.delete("Složka", DeleteMode::Direct).unwrap();
        assert!(!dir.path().join("a.md").exists());
        assert!(!dir.path().join("Složka").exists());
        assert!(dir.path().join("b.md").exists());
        assert!(!dir.path().join(".samar/trash").exists());
        // V koši systému ani ve vaultu nic z toho není.
        assert!(crate::deleted::find(&vault, "a.md").is_none());
        assert!(crate::deleted::find(&vault, "Složka").is_none());

        assert!(matches!(
            vault.delete("a.md", DeleteMode::Direct),
            Err(VaultError::Missing(_))
        ));
        assert!(vault.delete("", DeleteMode::Direct).is_err());
        assert_eq!(DeleteMode::default(), DeleteMode::Trash);
    }

    #[cfg(unix)]
    #[test]
    fn direct_deletion_of_a_symlink_keeps_its_target() {
        let (dir, vault) = vault();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("a.md"), "x").unwrap();
        let link = dir.path().join("odkaz");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        vault.delete("odkaz", DeleteMode::Direct).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(outside.path().join("a.md").exists());
    }

    #[test]
    fn deleted_files_get_the_time_of_deletion() {
        let (dir, _vault) = vault();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::create_dir_all(dir.path().join("Složka/Vnořená")).unwrap();
        for name in ["a.md", "Složka/b.md", "Složka/Vnořená/c.md"] {
            let path = dir.path().join(name);
            fs::write(&path, "x").unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        mark_deleted_now(&dir.path().join("a.md"));
        mark_deleted_now(&dir.path().join("Složka"));
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for name in ["a.md", "Složka/b.md", "Složka/Vnořená/c.md"] {
            let modified = fs::metadata(dir.path().join(name))
                .unwrap()
                .modified()
                .unwrap();
            assert!(modified > hour_ago, "{name}");
        }
    }

    #[test]
    fn copy_file_makes_a_new_file_and_refuses_existing_ones() {
        let (dir, vault) = vault();
        fs::write(dir.path().join("a.md"), "obsah").unwrap();
        vault.copy_file("a.md", "Kopie/a 1.md").unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("Kopie/a 1.md")).unwrap(),
            "obsah"
        );
        assert!(vault.copy_file("a.md", "Kopie/a 1.md").is_err());
        assert!(vault.copy_file("chybí.md", "b.md").is_err());
    }

    #[test]
    fn creates_notes_and_folders_with_missing_parents_but_never_overwrites() {
        let (_dir, vault) = vault();
        vault.create_note("Projekty/Nový/a.md").unwrap();
        vault.create_folder("Archiv/2026").unwrap();
        assert!(vault.root().join("Projekty/Nový/a.md").is_file());
        assert!(vault.root().join("Archiv/2026").is_dir());
        fs::write(vault.root().join("b.md"), "text").unwrap();
        assert!(matches!(
            vault.create_note("b.md"),
            Err(VaultError::AlreadyExists(_))
        ));
        assert!(matches!(
            vault.create_folder("Archiv"),
            Err(VaultError::AlreadyExists(_))
        ));
        assert_eq!(
            fs::read_to_string(vault.root().join("b.md")).unwrap(),
            "text"
        );
        assert!(matches!(
            vault.create_note("../venku.md"),
            Err(VaultError::OutsideVault(_))
        ));
    }

    #[test]
    fn rename_moves_files_and_folders_and_refuses_to_overwrite() {
        let (_dir, vault) = vault();
        vault.create_note("a.md").unwrap();
        vault.create_note("b.md").unwrap();
        vault.create_note("Složka/x.md").unwrap();
        vault.rename("a.md", "Jinde/c.md").unwrap();
        assert!(vault.root().join("Jinde/c.md").is_file());
        vault.rename("Složka", "Jinde/Složka").unwrap();
        assert!(vault.root().join("Jinde/Složka/x.md").is_file());
        assert!(matches!(
            vault.rename("b.md", "Jinde/c.md"),
            Err(VaultError::AlreadyExists(_))
        ));
        assert!(matches!(
            vault.rename("Jinde", "Jinde/Složka/Jinde"),
            Err(VaultError::MoveIntoItself(_))
        ));
        assert!(matches!(
            vault.rename("není.md", "d.md"),
            Err(VaultError::Missing(_))
        ));
    }

    #[test]
    fn rename_allows_changing_only_letter_case() {
        let (_dir, vault) = vault();
        vault.create_note("poznámka.md").unwrap();
        vault.rename("poznámka.md", "Poznámka.md").unwrap();
        assert!(vault.root().join("Poznámka.md").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_paths_through_symlinked_folders_leading_outside() {
        let (_dir, vault) = vault();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("tajné.md"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path(), vault.root().join("odkaz")).unwrap();
        vault.create_note("a.md").unwrap();
        for result in [
            vault.create_note("odkaz/nová.md"),
            vault.create_folder("odkaz/Nová/vnořená"),
            vault.rename("a.md", "odkaz/a.md"),
            vault.rename("odkaz/tajné.md", "tajné.md"),
            vault.delete("odkaz/tajné.md", DeleteMode::Trash),
            vault.delete("odkaz/tajné.md", DeleteMode::Vault),
            vault.delete("odkaz/tajné.md", DeleteMode::Direct),
        ] {
            assert!(matches!(result, Err(VaultError::OutsideVault(_))));
        }
        assert!(outside.path().join("tajné.md").is_file());
        assert!(!outside.path().join("nová.md").exists());
    }
}
