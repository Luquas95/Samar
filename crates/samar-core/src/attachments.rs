//! Přílohy: kam se ukládají vložené a přetažené soubory a jak se na ně odkazuje.
//!
//! Složku určuje volba `[attachments] folder`; když chybí, převezme se `attachmentFolderPath`
//! z `.obsidian/app.json` (vault otevřený z Obsidianu ukládá tam, kam byl zvyklý). Hodnota má
//! tvar Obsidianu: `/` = kořen vaultu, `./` = složka poznámky, `./Podsložka` = podsložka
//! u poznámky, jiný text = cesta od kořene vaultu.

use std::fs;
use std::path::Path;

use crate::error::VaultError;
use crate::vault::Vault;

/// Výchozí složka příloh, když ji nenastavuje ani Samar, ani Obsidian.
pub const DEFAULT_FOLDER: &str = "Přílohy";

/// Přípony příloh, které strom ukazuje (obrázky, zvuk, video jako v Obsidianu); PDF a kresby
/// jsou dokumenty (`DocumentKind`) a ukazují se samy.
const SHOWN: [&str; 22] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "svg", "tif", "tiff", "mp3", "ogg", "flac",
    "wav", "m4a", "opus", "mp4", "webm", "mkv", "mov", "ogv", "3gp",
];

/// Je soubor příloha, kterou strom ukazuje?
pub fn is_attachment(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SHOWN.iter().any(|shown| ext.eq_ignore_ascii_case(shown)))
}

/// Počet souborů ve složce `dir` (i v podsložkách), které strom neukazuje (skryté, jiné typy);
/// smazání složky by je vzalo s sebou.
pub fn unlisted_files(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let note = name.to_lowercase().ends_with(".md");
        let document = crate::DocumentKind::of(&name).is_some();
        if kind.is_dir() && !name.starts_with('.') {
            count += unlisted_files(&entry.path());
        } else if kind.is_dir()
            || name.starts_with('.')
            || !(note || document || is_attachment(&name))
        {
            count += 1;
        }
    }
    count
}

/// Složka příloh z `.obsidian/app.json` (`attachmentFolderPath`), je-li.
pub fn obsidian_folder(vault: &Vault) -> Option<String> {
    crate::obsidian::read(vault).attachment_folder
}

/// Nastavení složky: volba Samaru, jinak Obsidian, jinak [`DEFAULT_FOLDER`].
pub fn folder_setting(configured: Option<&str>, vault: &Vault) -> String {
    configured
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| obsidian_folder(vault))
        .unwrap_or_else(|| DEFAULT_FOLDER.to_owned())
}

/// Složka příloh pro poznámku `note` (relativní cesta) jako cesta od kořene vaultu (`""` = kořen).
/// Cesta s `..` se odmítne a dá kořen.
pub fn resolve_folder(setting: &str, note: Option<&str>) -> String {
    let setting = setting.trim().replace('\\', "/");
    let note_dir = note
        .and_then(|note| note.rsplit_once('/'))
        .map_or("", |(dir, _)| dir);
    let joined = if setting == "." || setting == "./" {
        note_dir.to_owned()
    } else if let Some(sub) = setting.strip_prefix("./") {
        if note_dir.is_empty() {
            sub.to_owned()
        } else {
            format!("{note_dir}/{sub}")
        }
    } else {
        setting
    };
    let parts: Vec<&str> = joined
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.contains(&"..") {
        return String::new();
    }
    parts.join("/")
}

/// Jméno souboru, které ve složce `dir` ještě není: `název.přípona`, jinak `název 1.přípona`…
pub fn unique_name(dir: &Path, stem: &str, extension: &str) -> String {
    let name = |suffix: Option<usize>| {
        let stem = match suffix {
            Some(number) => format!("{stem} {number}"),
            None => stem.to_owned(),
        };
        if extension.is_empty() {
            stem
        } else {
            format!("{stem}.{extension}")
        }
    };
    let mut candidate = name(None);
    let mut number = 1;
    while fs::symlink_metadata(dir.join(&candidate)).is_ok() {
        candidate = name(Some(number));
        number += 1;
    }
    candidate
}

/// Název vloženého obrázku podle času (`Obrázek 20261216101530`), jako „Pasted image“ v Obsidianu.
pub fn pasted_stem(now: chrono::NaiveDateTime) -> String {
    format!("Obrázek {}", now.format("%Y%m%d%H%M%S"))
}

/// Přípona obrázku podle typu MIME ze schránky.
pub fn image_extension(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/bmp" => Some("bmp"),
        "image/avif" => Some("avif"),
        _ => None,
    }
}

/// Složka `folder` (cesta od kořene vaultu) připravená k zápisu. Hodnota může pocházet z cizího
/// vaultu (`config.toml`, `.obsidian/app.json`), proto se odmítne absolutní cesta, `..`, skrytá
/// složka a složka, která po založení leží mimo vault (symbolický odkaz).
fn target_dir(vault: &Vault, folder: &str) -> Result<std::path::PathBuf, VaultError> {
    let outside = || VaultError::OutsideVault(folder.to_owned());
    let dir = if folder.is_empty() {
        vault.root().to_path_buf()
    } else {
        if folder.split('/').any(|part| part.starts_with('.')) {
            return Err(outside());
        }
        vault.resolve(folder)?
    };
    let root =
        fs::canonicalize(vault.root()).map_err(|error| VaultError::io(vault.root(), error))?;
    let inside = |path: &Path| fs::canonicalize(path).is_ok_and(|real| real.starts_with(&root));
    // Nejdřív nejbližší existující předek: založení složky nesmí nic vytvořit mimo vault.
    let existing = dir
        .ancestors()
        .find(|path| path.exists())
        .unwrap_or(vault.root());
    if !inside(existing) {
        return Err(outside());
    }
    fs::create_dir_all(&dir).map_err(|error| VaultError::io(&dir, error))?;
    if !inside(&dir) {
        return Err(outside());
    }
    Ok(dir)
}

/// Uloží data do složky příloh poznámky a vrátí relativní cestu nového souboru.
pub fn store_bytes(
    vault: &Vault,
    folder: &str,
    stem: &str,
    extension: &str,
    bytes: &[u8],
) -> Result<String, VaultError> {
    let dir = target_dir(vault, folder)?;
    let name = unique_name(&dir, stem, extension);
    let target = dir.join(&name);
    crate::write_atomic(&target, bytes).map_err(|error| VaultError::io(&target, error))?;
    Ok(join(folder, &name))
}

/// Zkopíruje soubor zvenku do složky `folder` vaultu (bez přepsání existujícího) a vrátí
/// relativní cestu kopie. Složky se nekopírují.
pub fn copy_into(vault: &Vault, folder: &str, source: &Path) -> Result<String, VaultError> {
    if !source.is_file() {
        return Err(VaultError::io(
            source,
            std::io::Error::other("lze vložit jen soubor, ne složku"),
        ));
    }
    let dir = target_dir(vault, folder)?;
    let file = Path::new(source.file_name().unwrap_or_default());
    let stem = file
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("příloha");
    let extension = file.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    let name = unique_name(&dir, stem, extension);
    let target = dir.join(&name);
    fs::copy(source, &target).map_err(|error| VaultError::io(&target, error))?;
    Ok(join(folder, &name))
}

/// Vložení přílohy `relative` do poznámky `from`: `![[cíl]]`, nebo Markdown `![](cíl)`
/// s mezerami jako `%20`. Cíl má tvar podle `style.path` (výchozí: název, je-li ve vaultu
/// jediný, jinak celá cesta). Obrázky a ostatní soubory se vkládají stejně (`![[plán.pdf]]`
/// Samar i Obsidian zobrazí jako přílohu).
pub fn embed(
    vault: &Vault,
    relative: &str,
    from: Option<&str>,
    style: crate::obsidian::LinkStyle,
) -> String {
    if style.markdown {
        // Markdown odkaz nese cestu, aby fungoval i v jiných editorech: „nejkratší“ = od kořene.
        let mode = match style.path {
            crate::obsidian::LinkPath::Shortest => crate::obsidian::LinkPath::Absolute,
            mode => mode,
        };
        let target = crate::obsidian::link_target(vault, from, relative, mode);
        return format!("![]({})", target.replace(' ', "%20"));
    }
    let target = crate::obsidian::link_target(vault, from, relative, style.path);
    format!("![[{target}]]")
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wiki() -> crate::obsidian::LinkStyle {
        crate::obsidian::LinkStyle::default()
    }

    fn md() -> crate::obsidian::LinkStyle {
        crate::obsidian::LinkStyle {
            markdown: true,
            ..Default::default()
        }
    }

    #[test]
    fn folder_follows_obsidian_conventions() {
        assert_eq!(resolve_folder("Přílohy", Some("Projekty/A.md")), "Přílohy");
        assert_eq!(resolve_folder("/", Some("Projekty/A.md")), "");
        assert_eq!(resolve_folder("./", Some("Projekty/A.md")), "Projekty");
        assert_eq!(resolve_folder("./", Some("A.md")), "");
        assert_eq!(
            resolve_folder("./obr", Some("Projekty/A.md")),
            "Projekty/obr"
        );
        assert_eq!(resolve_folder("./obr", None), "obr");
        assert_eq!(resolve_folder("/Média/", None), "Média");
        assert_eq!(resolve_folder("../ven", Some("A.md")), "");
    }

    #[test]
    fn setting_falls_back_to_obsidian_then_default() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        assert_eq!(folder_setting(None, &vault), DEFAULT_FOLDER);
        fs::create_dir(dir.path().join(".obsidian")).unwrap();
        fs::write(
            dir.path().join(".obsidian/app.json"),
            r#"{"attachmentFolderPath": "./přílohy"}"#,
        )
        .unwrap();
        assert_eq!(folder_setting(None, &vault), "./přílohy");
        assert_eq!(folder_setting(Some(" "), &vault), "./přílohy");
        assert_eq!(folder_setting(Some("Média"), &vault), "Média");
    }

    #[test]
    fn stored_files_never_overwrite_and_embed_uses_short_name() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let first = store_bytes(&vault, "Přílohy", "Obrázek", "png", b"a").unwrap();
        let second = store_bytes(&vault, "Přílohy", "Obrázek", "png", b"b").unwrap();
        assert_eq!(first, "Přílohy/Obrázek.png");
        assert_eq!(second, "Přílohy/Obrázek 1.png");
        assert_eq!(fs::read(dir.path().join(&first)).unwrap(), b"a");
        assert_eq!(embed(&vault, &first, None, wiki()), "![[Obrázek.png]]");
        assert_eq!(
            embed(&vault, &second, None, md()),
            "![](Přílohy/Obrázek%201.png)"
        );

        let outside = tempfile::tempdir().unwrap();
        let source = outside.path().join("Obrázek.png");
        fs::write(&source, b"c").unwrap();
        let copied = copy_into(&vault, "", &source).unwrap();
        assert_eq!(copied, "Obrázek.png");
        // Stejný název je teď ve vaultu dvakrát: odkaz potřebuje celou cestu.
        assert_eq!(
            embed(&vault, &first, None, wiki()),
            "![[Přílohy/Obrázek.png]]"
        );
        assert!(copy_into(&vault, "", outside.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn attachment_folder_never_leads_outside_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("ven")).unwrap();
        assert!(store_bytes(&vault, "ven", "a", "png", b"x").is_err());
        assert!(store_bytes(&vault, "ven/hloub", "a", "png", b"x").is_err());
        assert!(store_bytes(&vault, ".samar", "a", "png", b"x").is_err());
        assert!(store_bytes(&vault, "/tmp", "a", "png", b"x").is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        // Visící symbolický odkaz se nepřepíše: dostane další volný název.
        fs::create_dir(dir.path().join("Přílohy")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("cíl.png"),
            dir.path().join("Přílohy/a.png"),
        )
        .unwrap();
        assert_eq!(
            store_bytes(&vault, "Přílohy", "a", "png", b"x").unwrap(),
            "Přílohy/a 1.png"
        );
        assert!(!outside.path().join("cíl.png").exists());
    }

    #[test]
    fn attachments_and_unlisted_files() {
        assert!(is_attachment("Přílohy/foto.JPG"));
        assert!(is_attachment("zvuk.opus"));
        assert!(!is_attachment("text.txt"));
        assert!(!is_attachment("Poznámka.md"));
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/.skryté")).unwrap();
        for name in ["a/x.md", "a/y.png", "a/z.txt", "a/.skryté/q.md", "a/p.pdf"] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        assert_eq!(unlisted_files(&dir.path().join("a")), 2);
    }

    #[test]
    fn pasted_names_and_extensions() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 16)
            .unwrap()
            .and_hms_opt(10, 15, 30)
            .unwrap();
        assert_eq!(pasted_stem(at), "Obrázek 20261216101530");
        assert_eq!(image_extension("image/jpeg"), Some("jpg"));
        assert_eq!(image_extension("text/plain"), None);
    }
}
