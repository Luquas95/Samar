//! Spolupráce se systémem: otevření složky ve správci souborů.

use std::path::Path;

/// Jde na téhle platformě otevřít správce souborů?
pub(crate) const HAS_FILE_MANAGER: bool = !cfg!(target_os = "android");

/// Otevře `dir` ve správci souborů systému (na Linuxu přes `xdg-open`).
pub(crate) fn open_in_file_manager(dir: &Path) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else if HAS_FILE_MANAGER {
        "xdg-open"
    } else {
        return Err("Správce souborů tu není k dispozici.".into());
    };
    std::process::Command::new(program)
        .arg(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("Správce souborů nejde otevřít ({program}): {e}"))
}
