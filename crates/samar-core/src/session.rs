use std::fs;
use std::path::PathBuf;

use crate::atomic::write_atomic;
use crate::error::VaultError;
use crate::text_format::TextFormat;
use crate::vault::Vault;

/// Otisk obsahu souboru (FNV-1a, 64 bitů). Slouží jen k porovnání v rámci jednoho běhu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentHash(u64);

impl ContentHash {
    pub fn of(bytes: &[u8]) -> Self {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        Self(bytes.iter().fold(OFFSET, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
        }))
    }
}

/// Co se stalo se souborem na disku, od té doby, co ho Samar načetl nebo uložil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum External {
    Unchanged,
    /// Obsah na disku je jiný (změna z jiného programu).
    Modified,
    Deleted,
}

/// Důvod, proč se uložení zastavilo, aby se nepřepsala cizí změna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// Soubor se na disku změnil.
    Modified,
    /// Soubor byl smazán.
    Deleted,
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("soubor se mezitím změnil na disku")]
    Conflict(Conflict),
    #[error(transparent)]
    Vault(#[from] VaultError),
}

/// Otevřená poznámka: pamatuje si, jaký obsah Samar naposledy viděl na disku, a podle toho pozná
/// změnu z jiného programu. Uložení nikdy nepřepíše cizí změnu, dokud to uživatel nepotvrdí.
///
/// Mezi kontrolou a přejmenováním dočasného souboru může soubor změnit jiný program;
/// takové okno je řádově milisekundy a týká se každého editoru, který ukládá bez zámků.
#[derive(Debug, Clone)]
pub struct NoteSession {
    relative: String,
    path: PathBuf,
    /// Otisk obsahu, který Samar naposledy přečetl nebo zapsal; `None` = soubor ještě nevznikl.
    known: Option<ContentHash>,
    /// BOM a konce řádků souboru; text v editoru je má vždy normalizované (#212).
    format: TextFormat,
}

impl NoteSession {
    /// Otevře poznámku a vrátí její text.
    pub fn open(vault: &Vault, relative: &str) -> Result<(Self, String), VaultError> {
        let path = vault.resolve_note(relative)?;
        let (raw, hash) = read_text(&path)?;
        let (text, format) = TextFormat::decode(&raw);
        let session = Self {
            relative: relative.to_owned(),
            path,
            known: Some(hash),
            format,
        };
        Ok((session, text))
    }

    /// Cesta poznámky relativní k vaultu.
    pub fn relative(&self) -> &str {
        &self.relative
    }

    /// Porovná disk s tím, co Samar naposledy viděl.
    pub fn check_external(&self) -> External {
        match (read_hash(&self.path), self.known) {
            (None, Some(_)) => External::Deleted,
            (None, None) => External::Unchanged,
            (Some(disk), known) if known == Some(disk) => External::Unchanged,
            (Some(_), _) => External::Modified,
        }
    }

    /// Uloží text atomicky, pokud se soubor na disku mezitím nezměnil.
    pub fn save(&mut self, text: &str) -> Result<(), SaveError> {
        match self.check_external() {
            External::Unchanged => self.write(text),
            External::Modified => Err(SaveError::Conflict(Conflict::Modified)),
            External::Deleted => Err(SaveError::Conflict(Conflict::Deleted)),
        }
    }

    /// Uloží text bez ohledu na změny na disku (volba „přepsat disk“, nebo znovu vytvořit smazaný soubor).
    pub fn save_overwriting(&mut self, text: &str) -> Result<(), SaveError> {
        self.write(text)
    }

    /// Načte text z disku a zahodí lokální změny (volba „načíst z disku“).
    pub fn reload(&mut self) -> Result<String, VaultError> {
        let (raw, hash) = read_text(&self.path)?;
        let (text, format) = TextFormat::decode(&raw);
        self.known = Some(hash);
        self.format = format;
        Ok(text)
    }

    /// Poznámka byla přejmenována nebo přesunuta; ukládat se bude na novou cestu.
    pub fn moved_to(&mut self, vault: &Vault, relative: &str) -> Result<(), VaultError> {
        self.path = vault.resolve(relative)?;
        relative.clone_into(&mut self.relative);
        Ok(())
    }

    /// BOM a konce řádků, které se zachovají při uložení.
    pub fn format(&self) -> TextFormat {
        self.format
    }

    fn write(&mut self, text: &str) -> Result<(), SaveError> {
        let raw = self.format.encode(text);
        write_atomic(&self.path, raw.as_bytes()).map_err(|e| VaultError::io(&self.path, e))?;
        self.known = Some(ContentHash::of(raw.as_bytes()));
        Ok(())
    }
}

fn read_text(path: &std::path::Path) -> Result<(String, ContentHash), VaultError> {
    let bytes = fs::read(path).map_err(|e| VaultError::io(path, e))?;
    let hash = ContentHash::of(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| VaultError::Invalid {
        path: path.to_owned(),
        message: "není v kódování UTF-8. Samar umí jen UTF-8, převeď soubor jiným editorem \
                  (např. `iconv -f cp1250 -t utf-8`)."
            .to_owned(),
    })?;
    Ok((text, hash))
}

fn read_hash(path: &std::path::Path) -> Option<ContentHash> {
    fs::read(path).ok().map(|bytes| ContentHash::of(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_with(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        for (name, text) in files {
            let path = vault.resolve(name).unwrap();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        (dir, vault)
    }

    #[test]
    fn opens_saves_and_reads_back() {
        let (_dir, vault) = vault_with(&[("a.md", "původní")]);
        let (mut note, text) = NoteSession::open(&vault, "a.md").unwrap();
        assert_eq!(text, "původní");
        assert_eq!(note.check_external(), External::Unchanged);

        note.save("nový obsah ěščř").unwrap();
        assert_eq!(
            fs::read_to_string(vault.resolve("a.md").unwrap()).unwrap(),
            "nový obsah ěščř"
        );
        // Vlastní zápis není externí změna a další uložení projde.
        assert_eq!(note.check_external(), External::Unchanged);
        note.save("znovu").unwrap();
    }

    #[test]
    fn own_write_does_not_look_like_external_change() {
        let (_dir, vault) = vault_with(&[("a.md", "x")]);
        let (mut note, _) = NoteSession::open(&vault, "a.md").unwrap();
        note.save("y").unwrap();
        assert_eq!(note.check_external(), External::Unchanged);
    }

    #[test]
    fn save_refuses_to_overwrite_external_change() {
        let (_dir, vault) = vault_with(&[("a.md", "původní")]);
        let (mut note, _) = NoteSession::open(&vault, "a.md").unwrap();
        fs::write(vault.resolve("a.md").unwrap(), "z jiného programu").unwrap();

        assert_eq!(note.check_external(), External::Modified);
        assert!(matches!(
            note.save("moje změna"),
            Err(SaveError::Conflict(Conflict::Modified))
        ));
        assert_eq!(
            fs::read_to_string(vault.resolve("a.md").unwrap()).unwrap(),
            "z jiného programu"
        );

        note.save_overwriting("moje změna").unwrap();
        assert_eq!(
            fs::read_to_string(vault.resolve("a.md").unwrap()).unwrap(),
            "moje změna"
        );
        assert_eq!(note.check_external(), External::Unchanged);
    }

    #[test]
    fn reload_takes_disk_version_and_clears_conflict() {
        let (_dir, vault) = vault_with(&[("a.md", "1")]);
        let (mut note, _) = NoteSession::open(&vault, "a.md").unwrap();
        fs::write(vault.resolve("a.md").unwrap(), "2").unwrap();
        assert_eq!(note.reload().unwrap(), "2");
        assert_eq!(note.check_external(), External::Unchanged);
    }

    #[test]
    fn same_content_written_by_another_program_is_not_a_conflict() {
        let (_dir, vault) = vault_with(&[("a.md", "1")]);
        let (mut note, _) = NoteSession::open(&vault, "a.md").unwrap();
        fs::write(vault.resolve("a.md").unwrap(), "1").unwrap();
        assert_eq!(note.check_external(), External::Unchanged);
        note.save("2").unwrap();
    }

    #[test]
    fn detects_deleted_file_and_can_recreate_it() {
        let (_dir, vault) = vault_with(&[("a.md", "1")]);
        let (mut note, _) = NoteSession::open(&vault, "a.md").unwrap();
        fs::remove_file(vault.resolve("a.md").unwrap()).unwrap();

        assert_eq!(note.check_external(), External::Deleted);
        assert!(matches!(
            note.save("2"),
            Err(SaveError::Conflict(Conflict::Deleted))
        ));
        note.save_overwriting("2").unwrap();
        assert_eq!(
            fs::read_to_string(vault.resolve("a.md").unwrap()).unwrap(),
            "2"
        );
    }

    #[test]
    fn follows_rename() {
        let (_dir, vault) = vault_with(&[("a.md", "1")]);
        let (mut note, _) = NoteSession::open(&vault, "a.md").unwrap();
        fs::rename(
            vault.resolve("a.md").unwrap(),
            vault.resolve("b.md").unwrap(),
        )
        .unwrap();
        note.moved_to(&vault, "b.md").unwrap();
        assert_eq!(note.relative(), "b.md");
        assert_eq!(note.check_external(), External::Unchanged);
        note.save("2").unwrap();
        assert_eq!(
            fs::read_to_string(vault.resolve("b.md").unwrap()).unwrap(),
            "2"
        );
    }

    #[test]
    fn rejects_paths_outside_the_vault_and_invalid_utf8() {
        let (_dir, vault) = vault_with(&[]);
        assert!(matches!(
            NoteSession::open(&vault, "../a.md"),
            Err(VaultError::OutsideVault(_))
        ));
        fs::write(vault.resolve("bin.md").unwrap(), [0xff, 0xfe, 0x00]).unwrap();
        let error = NoteSession::open(&vault, "bin.md").unwrap_err();
        assert!(matches!(error, VaultError::Invalid { .. }));
        assert!(error.to_string().contains("UTF-8"), "{error}");
    }

    #[test]
    fn crlf_and_bom_are_kept_on_save() {
        let raw = "\u{feff}# Nadpis\r\n- a\r\n";
        let (_dir, vault) = vault_with(&[("w.md", raw)]);
        let (mut session, text) = NoteSession::open(&vault, "w.md").unwrap();
        assert_eq!(text, "# Nadpis\n- a\n");
        session.save("# Nadpis\n- a\n- b\n").unwrap();
        let path = vault.resolve("w.md").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\u{feff}# Nadpis\r\n- a\r\n- b\r\n"
        );
        assert_eq!(session.check_external(), External::Unchanged);
    }
}
