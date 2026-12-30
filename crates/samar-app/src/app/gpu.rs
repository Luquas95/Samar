//! Výběr vyhlazování hran (MSAA) podle grafiky (#154).
//!
//! Ovladač Mesa „hasvk“ (Intel Gen7–8: Ivy Bridge, Bay Trail, Haswell, Broadwell, Cherry View)
//! podporuje Vulkan jen částečně. S MSAA v iced_wgpu na něm zůstávala po zmenšení okna stará
//! geometrie a ve vrstvě s víc sítěmi se první ztrácela. Bez MSAA se kreslí správně, jen hrany
//! tvarů nejsou vyhlazené. Volba `appearance.antialiasing` to přebije a proměnná
//! `SAMAR_MSAA=0|1` přebije i ji.

/// Má se zapnout MSAA? `choice` je hodnota volby `appearance.antialiasing`; s „auto“ se vypne
/// jen tehdy, když jsou všechny grafiky v systému na hasvk.
pub(crate) fn msaa(choice: &str) -> bool {
    match std::env::var("SAMAR_MSAA").as_deref() {
        Ok("0") => return false,
        Ok("1") => return true,
        _ => {}
    }
    match choice {
        "on" => return true,
        "off" => return false,
        _ => {}
    }
    // Grafiky se za běhu nemění a Nastavení se ptá při každém vykreslení.
    static GPUS: std::sync::OnceLock<Vec<(u16, u16)>> = std::sync::OnceLock::new();
    let gpus = GPUS.get_or_init(pci_gpus);
    gpus.is_empty() || !gpus.iter().all(|&(vendor, device)| hasvk(vendor, device))
}

/// PCI (vendor, device) grafik z `/sys/class/drm/card*/device` (mimo Linux prázdné).
fn pci_gpus() -> Vec<(u16, u16)> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let read = |path: std::path::PathBuf| -> Option<u16> {
        let text = std::fs::read_to_string(path).ok()?;
        u16::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
    };
    let mut gpus: Vec<(u16, u16)> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("card") && !name.contains('-')
        })
        .filter_map(|e| {
            let dev = e.path().join("device");
            Some((read(dev.join("vendor"))?, read(dev.join("device"))?))
        })
        .collect();
    gpus.sort_unstable();
    gpus.dedup();
    gpus
}

/// Grafika Intel, kterou obsluhuje ovladač hasvk (Gen7, Gen7.5, Gen8).
fn hasvk(vendor: u16, device: u16) -> bool {
    const INTEL: u16 = 0x8086;
    if vendor != INTEL {
        return false;
    }
    matches!(
        device,
        // Ivy Bridge
        0x0152 | 0x0156 | 0x015a | 0x0162 | 0x0166 | 0x016a
        // Bay Trail
        | 0x0155 | 0x0157 | 0x0f31..=0x0f33
        // Cherry View
        | 0x22b0..=0x22b3
    ) || matches!(device >> 8, 0x04 | 0x0a | 0x0c | 0x0d | 0x16) // Haswell, Broadwell
}

#[cfg(test)]
mod tests {
    use super::hasvk;

    #[test]
    fn haswell_and_broadwell_use_hasvk_but_newer_intel_and_others_do_not() {
        assert!(hasvk(0x8086, 0x0a2e)); // Haswell ULT
        assert!(hasvk(0x8086, 0x0416)); // Haswell GT2
        assert!(hasvk(0x8086, 0x1616)); // Broadwell
        assert!(hasvk(0x8086, 0x0166)); // Ivy Bridge
        assert!(!hasvk(0x8086, 0x5916)); // Kaby Lake (anv)
        assert!(!hasvk(0x8086, 0x9a49)); // Tiger Lake
        assert!(!hasvk(0x1002, 0x0a2e)); // AMD se stejným číslem zařízení
    }
}
