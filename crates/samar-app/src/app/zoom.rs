//! Zoom textu editoru (modul `zoom`, #218): Ctrl+kolečko, Ctrl+=, Ctrl+- a Ctrl+0 mění
//! velikost písma všech editorů jako násobek velikosti z tématu. Násobek se ukládá do stavu
//! okna (`samar_core::UiState`, `$XDG_STATE_HOME/samar/ui-state.toml`) a po startu se obnoví;
//! základní velikost se nastavuje v tématu.

use super::Samar;
use super::modules::ZOOM;

/// Krok zoomu z klávesnice.
const STEP: f32 = 0.1;
/// Nejmenší a největší násobek.
const MIN: f32 = 0.5;
const MAX: f32 = 3.0;

impl Samar {
    /// Velikost písma editoru po zoomu.
    pub(super) fn editor_size(&self) -> f32 {
        self.theme.font.size * self.zoom
    }

    /// Krok zoomu z klávesnice nebo palety: `1` zvětší, `-1` zmenší, `0` vrátí výchozí.
    pub(super) fn zoom_step(&mut self, step: i8) {
        if !self.module_on(ZOOM) {
            return;
        }
        let zoom = match step {
            0 => 1.0,
            step => self.zoom + f32::from(step) * STEP,
        };
        self.set_zoom(zoom);
    }

    /// Ctrl+kolečko: `delta` řádků kolečka (kladné nahoru = zvětšit).
    pub(super) fn zoom_by_wheel(&mut self, delta: f32) {
        if !self.module_on(ZOOM) || delta == 0.0 {
            return;
        }
        self.set_zoom(self.zoom + delta.clamp(-3.0, 3.0) * STEP);
    }

    /// Nastaví násobek (zaokrouhlený na desetiny, v mezích), přesází editory a uloží ho.
    pub(super) fn set_zoom(&mut self, zoom: f32) {
        let zoom = rounded(zoom);
        if (zoom - self.zoom).abs() < f32::EPSILON {
            return;
        }
        self.apply_zoom(zoom);
        if let Some(path) = &self.ui_state_path
            && let Err(error) = {
                let mut state = samar_core::UiState::load(path);
                state.zoom = zoom;
                state.save(path)
            }
        {
            self.notice = Some(format!("Zoom se neuložil: {error}"));
            return;
        }
        self.inform(format!("Zoom textu: {} %", (zoom * 100.0).round()));
    }

    /// Obnoví uložený zoom po startu (bez oznámení).
    pub(super) fn restore_ui_state(&mut self) {
        let Some(path) = &self.ui_state_path else {
            return;
        };
        let zoom = rounded(samar_core::UiState::load(path).zoom);
        if (zoom - self.zoom).abs() >= f32::EPSILON {
            self.apply_zoom(zoom);
        }
    }

    /// Nastaví násobek a přesází editory obou panelů.
    fn apply_zoom(&mut self, zoom: f32) {
        self.zoom = zoom;
        let size = self.editor_size();
        let font = self.editor_font.font;
        self.editor.set_font(font, size);
        if let Some(editor) = self
            .workspace
            .as_mut()
            .and_then(crate::workspace::Workspace::parked_editor_mut)
        {
            editor.set_font(font, size);
        }
    }
}

/// Násobek v mezích, zaokrouhlený na desetiny; neplatné číslo (NaN) je výchozí velikost.
fn rounded(zoom: f32) -> f32 {
    if zoom.is_nan() {
        return 1.0;
    }
    (zoom.clamp(MIN, MAX) * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use crate::app::Message;
    use crate::app::tests::app;
    use crate::editor_view::Action;

    #[test]
    fn keys_and_wheel_change_the_editor_size_within_limits() {
        let mut app = app();
        let base = app.editor.font_size();
        let _ = app.update(Message::Zoom(1));
        assert!((app.editor.font_size() - base * 1.1).abs() < 0.01);
        let _ = app.update(Message::Editor(Action::Zoom(-2.0)));
        assert!((app.editor.font_size() - base * 0.9).abs() < 0.01);
        for _ in 0..40 {
            let _ = app.update(Message::Zoom(-1));
        }
        assert!((app.editor.font_size() - base * 0.5).abs() < 0.01);
        let _ = app.update(Message::Zoom(0));
        assert!((app.editor.font_size() - base).abs() < 0.01);
    }

    #[test]
    fn zoom_is_saved_and_restored_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui-state.toml");
        let mut app = app();
        let base = app.editor.font_size();
        app.ui_state_path = Some(file.clone());
        let _ = app.update(Message::Zoom(1));
        let _ = app.update(Message::Zoom(1));
        assert!((samar_core::UiState::load(&file).zoom - 1.2).abs() < 0.001);

        let mut again = crate::app::tests::app();
        again.ui_state_path = Some(file);
        again.restore_ui_state();
        assert!((again.editor.font_size() - base * 1.2).abs() < 0.01);
        assert!(again.notice.is_none());
    }
}
