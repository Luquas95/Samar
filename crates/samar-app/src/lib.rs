//! Aplikace Samar (Iced UI): knihovna s vlastní aplikací, kterou spouští binárka `samar`
//! na desktopu a `android_main` na Androidu (ADR 0041).
//!
//! Jediný crate závislý na UI frameworku; veškerá logika žije v ostatních `samar-*` crates.

mod app;
mod art;
mod bubble;
mod clock;
mod dialogs;
mod editor_view;
mod fonts;
mod icon;
mod icons;
mod logo;
mod motion;
mod pointer;
mod scenery;
mod secrets;
mod style;
mod system;
mod tabs;
mod view;
mod workspace;

/// Spustí aplikaci (okno na desktopu, aktivita na Androidu).
pub fn run() -> iced::Result {
    app::run()
}

/// Vstupní bod Androidu: aktivita předá `AndroidApp`, který winit potřebuje k vytvoření
/// smyčky událostí. Konfigurace, stav a výchozí vault leží v úložišti aplikace.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Some(data) = app.internal_data_path() {
        let vault = data.join("vault");
        let _ = std::fs::create_dir_all(&vault);
        let welcome = vault.join("Vítej.md");
        if !welcome.exists() {
            let _ = std::fs::write(
                &welcome,
                "# Vítej v Samaru\n\nTohle je tvůj vault v úložišti aplikace. \
                 Poznámky jsou obyčejné soubory Markdown.\n\n- [ ] Napiš první poznámku\n",
            );
        }
        // SAFETY: běží na vlákně aktivity, než se spustí smyčka událostí a další vlákna.
        unsafe {
            std::env::set_var("HOME", &data);
            std::env::set_var("XDG_CONFIG_HOME", data.join("config"));
            std::env::set_var("XDG_STATE_HOME", data.join("state"));
            std::env::set_var("XDG_DATA_HOME", data.join("data"));
            std::env::set_var("SAMAR_VAULT", &vault);
            // Slovníky pravopisu sem z APK kopíruje SamarActivity.
            std::env::set_var("SAMAR_DICTIONARIES", data.join("dictionaries"));
            if let Some(shared) = app.external_data_path() {
                std::env::set_var("SAMAR_EXPORT_DIR", shared.join("Export"));
            }
        }
    }
    iced_winit::set_android_app(app);
    if let Err(error) = run() {
        eprintln!("Samar skončil chybou: {error}");
    }
}
