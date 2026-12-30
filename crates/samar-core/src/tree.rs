use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use crate::error::VaultError;
use crate::vault::Vault;

/// Řazení položek ve stromu souborů.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortMode {
    /// Podle názvu A–Z bez ohledu na velikost písmen.
    #[default]
    NameAsc,
    /// Podle názvu Z–A.
    NameDesc,
    /// Naposledy změněné nahoře.
    ModifiedNewest,
    /// Nejdéle nezměněné nahoře.
    ModifiedOldest,
    /// Naposledy vytvořené nahoře.
    CreatedNewest,
    /// Nejdřív vytvořené nahoře.
    CreatedOldest,
}

impl SortMode {
    /// Režim podle nastavení: `by` je `name`, `modified` nebo `created`.
    pub fn from_setting(by: &str, descending: bool) -> Self {
        match (by, descending) {
            ("modified", true) => Self::ModifiedNewest,
            ("modified", false) => Self::ModifiedOldest,
            ("created", true) => Self::CreatedNewest,
            ("created", false) => Self::CreatedOldest,
            (_, true) => Self::NameDesc,
            (_, false) => Self::NameAsc,
        }
    }

    /// Další režim v pořadí, pro tlačítko přepínající řazení. Prochází jen nejběžnější.
    pub fn next(self) -> Self {
        match self {
            Self::NameAsc => Self::NameDesc,
            Self::NameDesc => Self::ModifiedNewest,
            Self::ModifiedNewest
            | Self::ModifiedOldest
            | Self::CreatedNewest
            | Self::CreatedOldest => Self::NameAsc,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "A–Z",
            Self::NameDesc => "Z–A",
            Self::ModifiedNewest => "nové",
            Self::ModifiedOldest => "staré",
            Self::CreatedNewest => "nově založené",
            Self::CreatedOldest => "dřív založené",
        }
    }
}

/// Jeden řádek stromu: složka, nebo poznámka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// Cesta relativní k vaultu (oddělovač `/`).
    pub path: String,
    /// Název k zobrazení; u poznámek bez `.md`.
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
}

impl Vault {
    /// Plochý seznam řádků stromu v pořadí zobrazení. Obsah složky je v něm jen tehdy, je-li
    /// její cesta v `expanded`. Skryté položky (`.samar`, `.git`…), symlinky a soubory, které
    /// nejsou poznámky, dokumenty (plátno, kresby, PDF, EPUB) ani přílohy (obrázky, zvuk, video),
    /// se vynechají; prázdné složky zůstanou, aby šlo do nich přesouvat.
    pub fn tree(
        &self,
        expanded: &HashSet<String>,
        sort: SortMode,
    ) -> Result<Vec<TreeEntry>, VaultError> {
        self.tree_with(expanded, sort, true)
    }

    /// [`Vault::tree`], kde složky nemusí být před soubory (`folders_first`).
    pub fn tree_with(
        &self,
        expanded: &HashSet<String>,
        sort: SortMode,
        folders_first: bool,
    ) -> Result<Vec<TreeEntry>, VaultError> {
        let mut rows = Vec::new();
        let order = (sort, folders_first);
        collect(self.root(), "", 0, expanded, order, &mut rows)?;
        Ok(rows)
    }
}

struct Item {
    name: String,
    is_dir: bool,
    modified: SystemTime,
    created: SystemTime,
}

fn collect(
    dir: &Path,
    prefix: &str,
    depth: usize,
    expanded: &HashSet<String>,
    (sort, folders_first): (SortMode, bool),
    rows: &mut Vec<TreeEntry>,
) -> Result<(), VaultError> {
    let mut items = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| VaultError::io(dir, e))? {
        let entry = entry.map_err(|e| VaultError::io(dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let is_dir = kind.is_dir();
        let is_note = kind.is_file() && name.len() > 3 && name.to_lowercase().ends_with(".md");
        let is_document = kind.is_file()
            && (crate::DocumentKind::of(&name).is_some()
                || crate::attachments::is_attachment(&name));
        if name.starts_with('.') || !(is_dir || is_note || is_document) {
            continue;
        }
        let metadata = entry.metadata().ok();
        let modified = metadata
            .as_ref()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        // Některé souborové systémy datum vytvoření neznají.
        let created = metadata.and_then(|m| m.created().ok()).unwrap_or(modified);
        items.push(Item {
            name,
            is_dir,
            modified,
            created,
        });
    }
    items.sort_by(|a, b| {
        let by_kind = if folders_first {
            b.is_dir.cmp(&a.is_dir)
        } else {
            std::cmp::Ordering::Equal
        };
        by_kind.then_with(|| {
            // Česká abeceda bez ohledu na velikost písmen, stejně na desktopu i na Androidu.
            let by_name = crate::collate::compare_names(&a.name, &b.name);
            match sort {
                SortMode::NameAsc => by_name,
                SortMode::NameDesc => by_name.reverse(),
                SortMode::ModifiedNewest => b.modified.cmp(&a.modified).then(by_name),
                SortMode::ModifiedOldest => a.modified.cmp(&b.modified).then(by_name),
                SortMode::CreatedNewest => b.created.cmp(&a.created).then(by_name),
                SortMode::CreatedOldest => a.created.cmp(&b.created).then(by_name),
            }
        })
    });
    for item in items {
        let path = format!("{prefix}{}", item.name);
        // Poznámky se ukazují bez `.md`, ostatní dokumenty s příponou (`Plán.canvas`).
        let name = if item.is_dir || !item.name.to_lowercase().ends_with(".md") {
            item.name.clone()
        } else {
            item.name[..item.name.len() - 3].to_owned()
        };
        rows.push(TreeEntry {
            path: path.clone(),
            name,
            is_dir: item.is_dir,
            depth,
        });
        if item.is_dir && expanded.contains(&path) {
            collect(
                &dir.join(&item.name),
                &format!("{path}/"),
                depth + 1,
                expanded,
                (sort, folders_first),
                rows,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn folders_can_be_sorted_among_notes_and_the_oldest_first() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["B", "D"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let now = SystemTime::now();
        for (note, age) in [("A.md", 10), ("C.md", 30), ("E.md", 20)] {
            let file = fs::File::create(dir.path().join(note)).unwrap();
            file.set_modified(now - Duration::from_secs(age)).unwrap();
        }
        let vault = Vault::open(dir.path()).unwrap();
        let names = |sort, folders_first| -> Vec<String> {
            let rows = vault
                .tree_with(&HashSet::new(), sort, folders_first)
                .unwrap();
            rows.into_iter().map(|row| row.name).collect()
        };
        assert_eq!(names(SortMode::NameAsc, false), ["A", "B", "C", "D", "E"]);
        assert_eq!(names(SortMode::NameAsc, true), ["B", "D", "A", "C", "E"]);
        let oldest = SortMode::from_setting("modified", false);
        assert_eq!(names(oldest, true)[2..], ["C", "E", "A"]);
    }

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        for note in [
            "b.md",
            "A.md",
            "Projekty/Samar.md",
            "Projekty/Hlubší/x.md",
            "Archiv/z.md",
        ] {
            vault.create_note(note).unwrap();
        }
        vault.create_folder("Prázdná").unwrap();
        fs::write(vault.root().join("text.txt"), "x").unwrap();
        fs::write(vault.root().join("Projekty/foto.png"), "x").unwrap();
        fs::create_dir(vault.root().join(".git")).unwrap();
        (dir, vault)
    }

    fn paths(rows: &[TreeEntry]) -> Vec<&str> {
        rows.iter().map(|r| r.path.as_str()).collect()
    }

    #[test]
    fn collapsed_tree_lists_folders_first_without_hidden_and_foreign_files() {
        let (_d, v) = vault();
        let rows = v.tree(&HashSet::new(), SortMode::NameAsc).unwrap();
        assert_eq!(
            paths(&rows),
            ["Archiv", "Prázdná", "Projekty", "A.md", "b.md"]
        );
        assert_eq!(rows[3].name, "A");
        assert!(rows[0].is_dir && !rows[3].is_dir);
    }

    #[test]
    fn documents_are_listed_with_their_extension() {
        let (_d, v) = vault();
        for name in [
            "Plán.canvas",
            "Kniha.pdf",
            "K.epub",
            "Kresba.excalidraw.md",
            "D.drawio.svg",
            "obrázek.svg",
        ] {
            fs::write(v.root().join(name), "x").unwrap();
        }
        let rows = v.tree(&HashSet::new(), SortMode::NameAsc).unwrap();
        assert_eq!(
            paths(&rows)[3..],
            [
                "A.md",
                "b.md",
                "D.drawio.svg",
                "K.epub",
                "Kniha.pdf",
                "Kresba.excalidraw.md",
                "obrázek.svg",
                "Plán.canvas"
            ]
        );
        let name = |path: &str| rows.iter().find(|r| r.path == path).unwrap().name.clone();
        assert_eq!(name("Plán.canvas"), "Plán.canvas");
        assert_eq!(name("Kresba.excalidraw.md"), "Kresba.excalidraw");
        // Poznámky se seznamem nemíchají: kresba Excalidraw není poznámka.
        let notes = v.list_notes().unwrap();
        assert!(notes.iter().all(|n| !n.contains("excalidraw")), "{notes:?}");
    }

    #[test]
    fn expanded_folders_show_children_with_depth() {
        let (_d, v) = vault();
        let expanded: HashSet<String> = ["Projekty", "Projekty/Hlubší"].map(String::from).into();
        let rows = v.tree(&expanded, SortMode::NameDesc).unwrap();
        assert_eq!(
            paths(&rows),
            [
                "Projekty",
                "Projekty/Hlubší",
                "Projekty/Hlubší/x.md",
                "Projekty/Samar.md",
                "Projekty/foto.png",
                "Prázdná",
                "Archiv",
                "b.md",
                "A.md"
            ]
        );
        assert_eq!(rows[2].depth, 2);
    }

    #[test]
    fn names_sort_by_the_czech_alphabet() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        for folder in ["Základy", "Údržba", "Velke", "Šablony", "Sešit"] {
            v.create_folder(folder).unwrap();
        }
        for note in ["Poznámka 10.md", "Poznámka 2.md", "chata.md", "hrad.md"] {
            v.create_note(note).unwrap();
        }
        let rows = v.tree(&HashSet::new(), SortMode::NameAsc).unwrap();
        assert_eq!(
            paths(&rows),
            [
                "Sešit",
                "Šablony",
                "Údržba",
                "Velke",
                "Základy",
                "hrad.md",
                "chata.md",
                "Poznámka 2.md",
                "Poznámka 10.md"
            ]
        );
    }

    #[test]
    fn modified_sort_puts_newest_notes_first() {
        let (_d, v) = vault();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(v.root().join("b.md"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let rows = v.tree(&HashSet::new(), SortMode::ModifiedNewest).unwrap();
        assert_eq!(paths(&rows)[3..], ["A.md", "b.md"]);
        assert_eq!(SortMode::NameAsc.next().next().next(), SortMode::NameAsc);
    }
}
