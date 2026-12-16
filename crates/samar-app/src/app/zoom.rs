//! Zoom textu editoru (modul `zoom`, #218): Ctrl+kolečko, Ctrl+=, Ctrl+- a Ctrl+0 mění
//! velikost písma všech editorů jako násobek velikosti z tématu. Zoom platí do konce běhu
//! aplikace; velikost natrvalo se nastavuje v tématu.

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

    /// Nastaví násobek (zaokrouhlený na desetiny, v mezích) a přesází editory.
    pub(super) fn set_zoom(&mut self, zoom: f32) {
        let zoom = ((zoom.clamp(MIN, MAX)) * 10.0).round() / 10.0;
        if (zoom - self.zoom).abs() < f32::EPSILON {
            return;
        }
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
        self.notice = Some(format!("Zoom textu: {} %", (zoom * 100.0).round()));
    }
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
}
