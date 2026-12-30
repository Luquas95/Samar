//! Spolupráce se systémem: otevření složky ve správci souborů a adresy v prohlížeči.

use std::path::Path;

/// Jde na téhle platformě otevřít správce souborů?
pub(crate) const HAS_FILE_MANAGER: bool = !cfg!(target_os = "android");

/// Otevře `dir` ve správci souborů systému (na Linuxu přes `xdg-open`).
pub(crate) fn open_in_file_manager(dir: &Path) -> Result<(), String> {
    open_with_system(dir.as_os_str())
}

/// Schémata, která Samar z odkazu otevře; ostatní (`file:`, `javascript:`, vlastní obslužné
/// programy jiných aplikací…) odmítne.
const ALLOWED_SCHEMES: [&str; 7] = ["http", "https", "mailto", "tel", "sms", "geo", "ftp"];

/// Pasivní druhy souborů, které z odkazu otevře výchozí aplikace; ostatní Samar odmítne.
/// Chybí formáty s makry (`doc`, `xls`, `ppt`, `*m`) a se skripty (`svg`, `xml`, `html`).
const ALLOWED_FILES: [&str; 27] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "tif", "tiff", "txt", "csv", "docx",
    "xlsx", "pptx", "odt", "ods", "odp", "rtf", "mp3", "ogg", "flac", "wav", "m4a", "mp4", "webm",
    "mkv", "zip",
];

/// Otevře adresu z odkazu (`https:`, `mailto:`, `tel:`…) ve výchozí aplikaci systému.
pub(crate) fn open_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once(':').unwrap_or_default();
    let scheme = scheme.to_ascii_lowercase();
    if !ALLOWED_SCHEMES.contains(&scheme.as_str()) {
        return Err(format!("Odkaz se schématem {scheme}: Samar neotevře."));
    }
    let web = matches!(scheme.as_str(), "http" | "https" | "ftp");
    let host = rest
        .strip_prefix("//")
        .map(|r| r.split(['/', '?', '#']).next().unwrap_or(""));
    if (web && host.is_none_or(str::is_empty)) || url.chars().any(char::is_control) {
        return Err("Adresa odkazu není platná.".into());
    }
    #[cfg(target_os = "android")]
    {
        android::view(url)
    }
    #[cfg(not(target_os = "android"))]
    {
        open_target(url)
    }
}

/// Je cíl odkazu soubor, který Samar sám nezobrazí (má příponu, není poznámka ani dokument)?
pub(crate) fn is_foreign_file(target: &str) -> bool {
    let Some(extension) = Path::new(target).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    !extension.eq_ignore_ascii_case("md") && samar_core::DocumentKind::of(target).is_none()
}

/// Otevřel by [`open_file`] soubor tohoto druhu?
pub(crate) fn opens(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|extension| ALLOWED_FILES.contains(&extension.to_ascii_lowercase().as_str()))
}

/// Otevře soubor ve výchozí aplikaci: jen pasivní druhy (obrázek, kancelář, zvuk…) a nikdy
/// soubor s právem spuštění.
pub(crate) fn open_file(path: &Path) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if is_executable(path) {
        return Err("Spustitelné soubory Samar z odkazu neotevře.".into());
    }
    if !ALLOWED_FILES.contains(&extension.as_str()) {
        return Err(format!("Soubory .{extension} Samar z odkazu neotevře."));
    }
    open_with_system(path.as_os_str())
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_: &Path) -> bool {
    false
}

/// Typy obrázků ze schránky v pořadí, ve kterém se berou.
const CLIPBOARD_IMAGES: [&str; 6] = [
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "image/avif",
    "image/bmp",
];

/// Největší obrázek, který se ze schránky vloží.
const CLIPBOARD_IMAGE_LIMIT: usize = 64 * 1024 * 1024;

/// Program na schránku: název, argumenty pro výpis typů a argumenty pro čtení typu.
type ClipboardTool = (
    &'static str,
    &'static [&'static str],
    fn(&str) -> Vec<String>,
);

/// Obrázek ze schránky (typ MIME a data). Schránka Iced umí jen text, proto se čte přes
/// `wl-paste` (Wayland) nebo `xclip` (X11); blokuje, volá se mimo hlavní vlákno.
pub(crate) fn clipboard_image() -> Result<(String, Vec<u8>), String> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let (program, list, read): ClipboardTool = if wayland {
        ("wl-paste", &["--list-types"], |mime| {
            vec!["--no-newline".into(), "--type".into(), mime.into()]
        })
    } else if cfg!(all(
        unix,
        not(target_os = "android"),
        not(target_os = "macos")
    )) {
        (
            "xclip",
            &["-selection", "clipboard", "-t", "TARGETS", "-o"],
            |mime| {
                ["-selection", "clipboard", "-t", mime, "-o"]
                    .map(String::from)
                    .to_vec()
            },
        )
    } else {
        return Err("Vložení obrázku ze schránky tu zatím není k dispozici.".into());
    };
    let run = |args: &[String]| {
        std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
    };
    let types =
        run(&list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>()).map_err(|_| {
            format!("Obrázek ze schránky potřebuje program {program} (wl-clipboard nebo xclip).")
        })?;
    let types = String::from_utf8_lossy(&types.stdout);
    let Some(mime) = CLIPBOARD_IMAGES
        .into_iter()
        .find(|mime| types.lines().any(|line| line.trim() == *mime))
    else {
        return Err("Ve schránce není text ani obrázek.".into());
    };
    let output = run(&read(mime))
        .map_err(|e| format!("Nejde spustit {program}: {}", samar_core::io_message(&e)))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err("Obrázek ze schránky se nepodařilo přečíst.".into());
    }
    if output.stdout.len() > CLIPBOARD_IMAGE_LIMIT {
        return Err("Obrázek ve schránce je příliš velký (nad 64 MiB).".into());
    }
    Ok((mime.to_owned(), output.stdout))
}

/// Vloží HTML do schránky jako `text/html` (e-mail, kancelářský dokument). Schránka Iced umí
/// jen text, proto přes `wl-copy` (Wayland) nebo `xclip` (X11); blokuje, volá se mimo hlavní vlákno.
pub(crate) fn copy_html(html: &str) -> Result<(), String> {
    use std::io::Write as _;
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let (program, args): (&str, &[&str]) = if wayland {
        ("wl-copy", &["--type", "text/html"])
    } else if cfg!(all(
        unix,
        not(target_os = "android"),
        not(target_os = "macos")
    )) {
        (
            "xclip",
            &["-selection", "clipboard", "-t", "text/html", "-i"],
        )
    } else {
        return Err("Kopírování jako HTML tu zatím není k dispozici.".into());
    };
    let mut child = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|_| {
            format!("Kopírování jako HTML potřebuje program {program} (wl-clipboard nebo xclip).")
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(html.as_bytes())
            .map_err(|e| format!("Nejde zapsat do {program}: {}", samar_core::io_message(&e)))?;
    }
    // `wl-copy` po přečtení vstupu přejde do pozadí a nadřazený proces skončí.
    let status = child
        .wait()
        .map_err(|e| format!("{program} neskončil: {}", samar_core::io_message(&e)))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} skončil chybou."))
    }
}

/// Otevře soubor, který Samar sám vytvořil (PDF k tisku), ve výchozí aplikaci. Blokuje až
/// [`OPEN_CHECK`]: když `xdg-open` mezitím skončí chybou (žádná aplikace pro PDF), vrátí chybu,
/// místo aby hláška tvrdila, že je PDF otevřené. Volá se mimo hlavní vlákno.
pub(crate) fn open_generated(path: &Path) -> Result<(), String> {
    let mut child = spawn_open(path.as_os_str())?;
    let start = std::time::Instant::now();
    while start.elapsed() < OPEN_CHECK {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                return Err(
                    "Soubor nejde otevřít: v systému není aplikace pro PDF (xdg-open).".into(),
                );
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    reap(child);
    Ok(())
}

/// Jak dlouho se čeká, zda otevření souboru hned neselže.
const OPEN_CHECK: std::time::Duration = std::time::Duration::from_secs(2);

/// Otevře adresu nebo soubor ve výchozí aplikaci systému (prohlížeč u `https://`).
pub(crate) fn open_target(target: &str) -> Result<(), String> {
    open_with_system(std::ffi::OsStr::new(target))
}

fn open_with_system(target: &std::ffi::OsStr) -> Result<(), String> {
    spawn_open(target).map(reap)
}

/// Počká na konec spuštěného programu ve vlastním vlákně, aby po něm nezůstal zombie proces.
fn reap(mut child: std::process::Child) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

fn spawn_open(target: &std::ffi::OsStr) -> Result<std::process::Child, String> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else if HAS_FILE_MANAGER {
        "xdg-open"
    } else {
        return Err("Otevření v jiné aplikaci tu není k dispozici.".into());
    };
    std::process::Command::new(program)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Nejde spustit {program}: {}", samar_core::io_message(&e)))
}

/// Android: kořen sdíleného úložiště; bez přístupu k němu aktivita o přístup požádá a vrátí se
/// `None`. Volat mimo hlavní vlákno.
#[cfg(target_os = "android")]
pub(crate) fn storage_root() -> Option<std::path::PathBuf> {
    android::storage_root()
        .ok()
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from)
}

/// Android: adresa se otevře přes `Intent.ACTION_VIEW` (prohlížeč, pošta, telefon…), bez `unsafe`.
#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JClassLoader, JString, JValue};
    use jni::refs::LoaderContext;
    use jni::{JavaVM, jni_sig, jni_str};

    /// Zavolá `SamarActivity.storageRoot()`. Třídu aplikace je nutné načíst přes její zavaděč,
    /// nativní vlákno ji jinak nenajde.
    pub(super) fn storage_root() -> Result<String, String> {
        let vm = JavaVM::singleton().map_err(|e| e.to_string())?;
        vm.attach_current_thread(|env| -> jni::errors::Result<String> {
            let result = (|| {
                let app = env
                    .call_static_method(
                        jni_str!("android/app/ActivityThread"),
                        jni_str!("currentApplication"),
                        jni_sig!("()Landroid/app/Application;"),
                        &[],
                    )?
                    .l()?;
                let loader = env
                    .call_method(
                        &app,
                        jni_str!("getClassLoader"),
                        jni_sig!("()Ljava/lang/ClassLoader;"),
                        &[],
                    )?
                    .l()?;
                let loader = env.cast_local::<JClassLoader>(loader)?;
                let class = LoaderContext::Loader(&loader).load_class(
                    env,
                    jni_str!("io.github.luquas95.samar.SamarActivity"),
                    true,
                )?;
                let path = env
                    .call_static_method(
                        &class,
                        jni_str!("storageRoot"),
                        jni_sig!("()Ljava/lang/String;"),
                        &[],
                    )?
                    .l()?;
                env.cast_local::<JString>(path)?.try_to_string(env)
            })();
            if env.exception_check() {
                env.exception_clear();
            }
            result
        })
        .map_err(|e| e.to_string())
    }

    /// `Intent.FLAG_ACTIVITY_NEW_TASK`: aktivitu spouští kontext aplikace, ne aktivita.
    const NEW_TASK: i32 = 0x1000_0000;

    pub(super) fn view(url: &str) -> Result<(), String> {
        let vm = JavaVM::singleton().map_err(|e| format!("Odkaz nejde otevřít: {e}"))?;
        vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let result = (|| {
                let app = env
                    .call_static_method(
                        jni_str!("android/app/ActivityThread"),
                        jni_str!("currentApplication"),
                        jni_sig!("()Landroid/app/Application;"),
                        &[],
                    )?
                    .l()?;
                let text = env.new_string(url)?;
                let uri = env
                    .call_static_method(
                        jni_str!("android/net/Uri"),
                        jni_str!("parse"),
                        jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                        &[JValue::from(&text)],
                    )?
                    .l()?;
                let action = env.new_string("android.intent.action.VIEW")?;
                let intent = env.new_object(
                    jni_str!("android/content/Intent"),
                    jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                    &[JValue::from(&action), JValue::from(&uri)],
                )?;
                env.call_method(
                    &intent,
                    jni_str!("addFlags"),
                    jni_sig!("(I)Landroid/content/Intent;"),
                    &[JValue::Int(NEW_TASK)],
                )?;
                env.call_method(
                    &app,
                    jni_str!("startActivity"),
                    jni_sig!("(Landroid/content/Intent;)V"),
                    &[JValue::from(&intent)],
                )?;
                Ok(())
            })();
            // Např. `ActivityNotFoundException`, když adresu nic neumí otevřít.
            if env.exception_check() {
                env.exception_clear();
            }
            result
        })
        .map_err(|e| format!("Odkaz nejde otevřít: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_files_and_refused_links() {
        assert!(is_foreign_file("Přílohy/tabulka.xlsx"));
        assert!(is_foreign_file("obr.png"));
        assert!(!is_foreign_file("Poznámka.md"));
        assert!(!is_foreign_file("Poznámka"));
        assert!(!is_foreign_file("Plátno.canvas"));
        assert!(!is_foreign_file("kniha.pdf"));
        assert!(open_url("file:///etc/passwd").is_err());
        assert!(open_url("JavaScript:alert(1)").is_err());
        assert!(open_url("steam://run/1").is_err());
        assert!(open_url("https:nic").is_err());
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("spust.desktop");
        std::fs::write(&script, "[Desktop Entry]").unwrap();
        assert!(open_file(&script).unwrap_err().contains(".desktop"));
        let macro_doc = dir.path().join("stary.doc");
        std::fs::write(&macro_doc, "").unwrap();
        assert!(open_file(&macro_doc).is_err());
    }
}
