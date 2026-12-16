//! Kompatibilita s vaultem z Obsidianu: čtení `.obsidian/app.json` a tvar vkládaných odkazů.
//! Samar do `.obsidian/` nikdy nezapisuje; vlastní volby v `config.toml` mají přednost.

use std::fs;

use crate::Vault;

/// Volby z `.obsidian/app.json`, které Samar přebírá, když nemá vlastní.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObsidianSettings {
    /// `attachmentFolderPath`: složka příloh (`/`, `./`, `./sub`, cesta od kořene).
    pub attachment_folder: Option<String>,
    /// `newFileLocation`: `root`, `current` nebo `folder`.
    pub new_file_location: Option<String>,
    /// `newFileFolderPath`: složka pro `newFileLocation = folder`.
    pub new_file_folder: Option<String>,
    /// `useMarkdownLinks`: vkládat Markdown `[a](a.md)` místo `[[a]]`.
    pub markdown_links: Option<bool>,
    /// `newLinkFormat`: `shortest`, `relative` nebo `absolute`.
    pub link_path: Option<LinkPath>,
}

/// Přečte `.obsidian/app.json`. Chybějící, nečitelný nebo symbolický odkaz dá prázdné volby.
pub fn read(vault: &Vault) -> ObsidianSettings {
    let file = vault.root().join(".obsidian/app.json");
    let symlink = |path: &std::path::Path| {
        fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
    };
    if symlink(&file) || symlink(&vault.root().join(".obsidian")) {
        return ObsidianSettings::default();
    }
    let Ok(text) = fs::read_to_string(&file) else {
        return ObsidianSettings::default();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return ObsidianSettings::default();
    };
    let text = |key: &str| {
        json.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
    };
    ObsidianSettings {
        attachment_folder: text("attachmentFolderPath"),
        new_file_location: text("newFileLocation"),
        new_file_folder: text("newFileFolderPath"),
        markdown_links: json
            .get("useMarkdownLinks")
            .and_then(serde_json::Value::as_bool),
        link_path: text("newLinkFormat").as_deref().and_then(LinkPath::parse),
    }
}

/// Jak se zapisuje cesta v nově vkládaném odkazu (`newLinkFormat` v Obsidianu).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinkPath {
    /// Jen název, je-li jednoznačný, jinak celá cesta od kořene.
    #[default]
    Shortest,
    /// Cesta relativní ke složce poznámky (`../Archiv/x.md`).
    Relative,
    /// Celá cesta od kořene vaultu.
    Absolute,
}

impl LinkPath {
    /// `shortest`, `relative`, `absolute`; jiná hodnota dá `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "shortest" => Some(Self::Shortest),
            "relative" => Some(Self::Relative),
            "absolute" => Some(Self::Absolute),
            _ => None,
        }
    }
}

/// Tvar vkládaných odkazů: wikilink nebo Markdown a podoba cesty.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkStyle {
    pub markdown: bool,
    pub path: LinkPath,
}

/// Cíl odkazu na soubor `path` (od kořene vaultu, s příponou) z poznámky `from` podle `mode`.
/// Přípona zůstává, wikilink na poznámku ji pak odstraní sám.
pub fn link_target(vault: &Vault, from: Option<&str>, path: &str, mode: LinkPath) -> String {
    match (mode, from) {
        (LinkPath::Absolute, _) | (LinkPath::Relative, None) => path.to_owned(),
        (LinkPath::Relative, Some(from)) => relative_path(from, path),
        (LinkPath::Shortest, _) => {
            let name = path.rsplit('/').next().unwrap_or(path);
            // Název stačí, když podle pravidel hledání (nejkratší cesta) vede právě sem.
            let unique = vault
                .find_file(name)
                .and_then(|found| vault.relative(&found))
                .is_some_and(|found| found == path);
            if unique {
                name.to_owned()
            } else {
                path.to_owned()
            }
        }
    }
}

/// Cesta k `to` relativně ke složce poznámky `from` (obě od kořene vaultu): `../Archiv/x.md`.
pub fn relative_path(from: &str, to: &str) -> String {
    let mut from_dir: Vec<&str> = from.split('/').collect();
    from_dir.pop();
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from_dir
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count()
        .min(to_parts.len().saturating_sub(1));
    let mut out: Vec<&str> = vec![".."; from_dir.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let file = dir.path().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    #[test]
    fn reads_the_obsidian_app_settings() {
        let (_d, v) = vault(&[(
            ".obsidian/app.json",
            r#"{"attachmentFolderPath":"./přílohy","newFileLocation":"folder",
                "newFileFolderPath":"Inbox","useMarkdownLinks":true,"newLinkFormat":"relative"}"#,
        )]);
        assert_eq!(
            read(&v),
            ObsidianSettings {
                attachment_folder: Some("./přílohy".into()),
                new_file_location: Some("folder".into()),
                new_file_folder: Some("Inbox".into()),
                markdown_links: Some(true),
                link_path: Some(LinkPath::Relative),
            }
        );
        let (_d, empty) = vault(&[(".obsidian/app.json", "{rozbité")]);
        assert_eq!(read(&empty), ObsidianSettings::default());
    }

    #[test]
    fn link_targets_follow_the_path_mode() {
        let (_d, v) = vault(&[
            ("Projekty/Samar.md", ""),
            ("Samar.md", ""),
            ("P/Jediná.md", ""),
        ]);
        let from = Some("Deník/den.md");
        assert_eq!(
            link_target(&v, from, "P/Jediná.md", LinkPath::Shortest),
            "Jediná.md"
        );
        assert_eq!(
            link_target(&v, from, "Projekty/Samar.md", LinkPath::Shortest),
            "Projekty/Samar.md"
        );
        assert_eq!(
            link_target(&v, from, "P/Jediná.md", LinkPath::Absolute),
            "P/Jediná.md"
        );
        assert_eq!(
            link_target(&v, from, "P/Jediná.md", LinkPath::Relative),
            "../P/Jediná.md"
        );
        assert_eq!(relative_path("P/Q/a.md", "P/b.md"), "../b.md");
        assert_eq!(relative_path("a.md", "b.md"), "b.md");
    }
}
