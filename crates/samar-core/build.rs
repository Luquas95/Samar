//! Vloží ukázkový vault (`fixtures/vault/`) do knihovny, aby ho šlo z uvítací obrazovky
//! rozbalit i z nainstalované binárky (issue #105). Vygeneruje `sample_vault.rs` se seznamem
//! `(relativní cesta, include_bytes!)`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let root = manifest.join("../../fixtures/vault");
    println!("cargo:rerun-if-changed={}", root.display());

    let mut files = Vec::new();
    collect(&root, &root, &mut files);
    files.sort();

    let mut out = String::from("pub(crate) static SAMPLE_VAULT: &[(&str, &[u8])] = &[\n");
    for (relative, absolute) in &files {
        println!("cargo:rerun-if-changed={}", absolute.display());
        let _ = writeln!(
            out,
            "    ({relative:?}, include_bytes!({:?})),",
            absolute.display().to_string()
        );
    }
    out.push_str("];\n");

    let target = PathBuf::from(env::var_os("OUT_DIR").unwrap_or_default()).join("sample_vault.rs");
    if let Err(error) = fs::write(&target, out) {
        panic!("nejde zapsat {}: {error}", target.display());
    }
}

/// Projde složku rekurzivně; skryté soubory a složky (`.samar/` apod.) vynechá.
fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect(root, &path, files);
        } else if let Ok(relative) = path.strip_prefix(root) {
            let relative = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let absolute = fs::canonicalize(&path).unwrap_or(path);
            files.push((relative, absolute));
        }
    }
}
