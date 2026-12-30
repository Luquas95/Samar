//! Formátování výběru: barevné zvýraznění (Ctrl+Alt+1–4, Ctrl+Alt+-) a barevný text.
//! Úprava textu je čistá funkce v `samar_md::decorate`; tady se jen převádí mezi znaky
//! editoru a bajty textu a výsledek se použije jako jedna úprava (jedno undo).

use std::ops::Range;

use samar_md::{Decoration, Wrap, decorate, toggle_wrap};
use samar_theme::HIGHLIGHT_SLOTS;

use super::Samar;

/// Co se s výběrem udělá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatAction {
    /// Zvýraznění barvou na klávesách Ctrl+Alt+1–4 (číslo 1–4).
    Highlight(u8),
    RemoveHighlight,
    /// Barva textu podle pořadí v `Highlight::all` (0–8).
    TextColor(u8),
    RemoveTextColor,
    /// Přidá nebo odebere značku kolem výběru (tučné, kurzíva…).
    Wrap(Wrap),
}

/// České názvy barev v pořadí `samar_theme::Highlight::all`.
const COLOR_NAMES: [&str; 9] = [
    "růžová",
    "červená",
    "oranžová",
    "žlutá",
    "zelená",
    "azurová",
    "modrá",
    "fialová",
    "šedá",
];

/// Akce barev textu v `[keys]`, v pořadí [`COLOR_NAMES`].
pub(crate) const TEXT_COLOR_ACTIONS: [&str; 9] = [
    "text-color-1",
    "text-color-2",
    "text-color-3",
    "text-color-4",
    "text-color-5",
    "text-color-6",
    "text-color-7",
    "text-color-8",
    "text-color-9",
];

impl FormatAction {
    pub(crate) fn label(self) -> String {
        match self {
            Self::Highlight(slot) => {
                let name = HIGHLIGHT_SLOTS
                    .get(usize::from(slot).saturating_sub(1))
                    .and_then(|english| {
                        samar_theme::Theme::amoled()
                            .highlight
                            .all()
                            .iter()
                            .position(|(name, _)| name == english)
                    })
                    .map_or("", |index| COLOR_NAMES[index]);
                format!("Zvýraznit výběr: {name}")
            }
            Self::RemoveHighlight => "Odstranit zvýraznění".to_owned(),
            Self::TextColor(index) => format!(
                "Barva textu: {}",
                COLOR_NAMES.get(usize::from(index)).copied().unwrap_or("")
            ),
            Self::RemoveTextColor => "Odstranit barvu textu".to_owned(),
            Self::Wrap(wrap) => match wrap {
                Wrap::Bold => "Formát: tučně",
                Wrap::Italic => "Formát: kurzíva",
                Wrap::Strike => "Formát: přeškrtnutí",
                Wrap::Highlight => "Formát: zvýraznění ==",
                Wrap::Code => "Formát: kód",
                Wrap::Link => "Formát: odkaz [[ ]]",
            }
            .to_owned(),
        }
    }

    /// Akce v `[keys]`, jejíž zkratku paleta ukáže vedle příkazu.
    pub(crate) fn shortcut_action(self) -> Option<&'static str> {
        Some(match self {
            Self::TextColor(index) => TEXT_COLOR_ACTIONS.get(usize::from(index))?,
            Self::RemoveTextColor => "text-color-remove",
            Self::Highlight(1) => "highlight-1",
            Self::Highlight(2) => "highlight-2",
            Self::Highlight(3) => "highlight-3",
            Self::Highlight(4) => "highlight-4",
            Self::RemoveHighlight => "highlight-remove",
            Self::Wrap(Wrap::Bold) => "format-bold",
            Self::Wrap(Wrap::Italic) => "format-italic",
            Self::Wrap(Wrap::Strike) => "format-strike",
            Self::Wrap(Wrap::Highlight) => "format-highlight",
            Self::Wrap(Wrap::Code) => "format-code",
            Self::Wrap(Wrap::Link) => "format-link",
            _ => return None,
        })
    }
}

/// Index znaku odpovídající bajtové pozici.
fn char_index(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

/// Bajtová pozice odpovídající indexu znaku.
fn byte_index(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(index, _)| index)
}

impl Samar {
    /// Použije formátování na výběr aktivního editoru.
    pub(super) fn format_selection(&mut self, action: FormatAction) {
        if !self.editor.is_editable() {
            return;
        }
        let highlight = &self.theme.highlight;
        let rgba = |index: usize| {
            let color = highlight.all()[index].1;
            [color.r, color.g, color.b, color.a]
        };
        let text = self.editor.editor().text();
        let selection = self.editor.editor().selection();
        let range = byte_index(&text, selection.start())..byte_index(&text, selection.end());
        let (kind, color) = match action {
            FormatAction::Wrap(wrap) => {
                let edit = toggle_wrap(&text, range, wrap);
                self.apply_text_edit(&text, &edit);
                return;
            }
            FormatAction::Highlight(slot) => {
                let name = HIGHLIGHT_SLOTS.get(usize::from(slot).saturating_sub(1));
                let Some(color) = name.and_then(|name| highlight.by_name(name)) else {
                    return;
                };
                (
                    Decoration::Highlight,
                    Some([color.r, color.g, color.b, color.a]),
                )
            }
            FormatAction::RemoveHighlight => (Decoration::Highlight, None),
            FormatAction::TextColor(index) if usize::from(index) < 9 => {
                (Decoration::TextColor, Some(rgba(usize::from(index))))
            }
            FormatAction::TextColor(_) => return,
            FormatAction::RemoveTextColor => (Decoration::TextColor, None),
        };

        let Some(edit) = decorate(&text, range, kind, color) else {
            return;
        };
        self.apply_text_edit(&text, &edit);
    }

    /// Použije úpravu (bajty v `text`) jako jednu úpravu editoru a vybere její výběr.
    fn apply_text_edit(&mut self, text: &str, edit: &samar_md::TextEdit) {
        let chars: Range<usize> =
            char_index(text, edit.range.start)..char_index(text, edit.range.end);
        self.editor.replace_range(chars.clone(), &edit.text);
        let new_text = self.editor.editor().text();
        let selected =
            char_index(&new_text, edit.selection.start)..char_index(&new_text, edit.selection.end);
        self.editor.select_range(selected);
        self.touch_autosave();
    }

    /// Vloží text na místo kurzoru nebo výběru (emoji z výběru v paletě).
    pub(super) fn insert_text(&mut self, text: &str) {
        if !self.editor.is_editable() {
            return;
        }
        self.editor
            .apply(crate::editor_view::Action::Insert(text.into()));
        self.touch_autosave();
    }
}
