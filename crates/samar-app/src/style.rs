//! Převod `samar-theme` na styly Icedu. Žádné šedé plochy: panely odděluje čára, ne barva.

use iced::widget::{button, container, pane_grid, scrollable};
use iced::{Border, Color, Theme, theme};
use samar_theme::Rgba;

pub fn color(rgba: Rgba) -> Color {
    Color::from_rgba8(rgba.r, rgba.g, rgba.b, f32::from(rgba.a) / 255.0)
}

/// Iced téma s paletou odvozenou z `[colors]`.
pub fn iced_theme(theme: &samar_theme::Theme) -> Theme {
    let c = &theme.colors;
    Theme::custom(
        "Samar",
        theme::Palette {
            background: color(c.bg),
            text: color(c.fg),
            primary: color(c.accent),
            success: color(c.accent),
            warning: color(c.warning),
            danger: color(c.error),
        },
    )
}

/// Barvy zvýraznění Markdownu odvozené z barev motivu: značky tlumeně, nadpisy barvou nadpisů
/// (`heading`), odkazy barvou zvýraznění, kód a zvýraznění varovnou barvou. Každá má proti
/// pozadí editoru kontrast aspoň 4,5 : 1 (WCAG AA): značky na řádku s kurzorem jsou vidět
/// a tlumená barva rozhraní, dělaná pro popisky, se pro text případně ztmaví či zesvětlí.
pub fn syntax_colors(
    theme: &samar_theme::Theme,
    formatting: &crate::app::Formatting,
) -> crate::editor_view::SyntaxColors {
    let c = &theme.colors;
    let readable = |rgba: Rgba| {
        color(samar_theme::ensure_contrast(
            rgba,
            c.bg,
            samar_theme::MIN_CONTRAST,
        ))
    };
    crate::editor_view::SyntaxColors {
        marker: readable(c.muted),
        heading: readable(c.heading),
        quote: readable(c.muted),
        code: readable(c.warning),
        link: readable(c.accent),
        tag: readable(c.accent),
        highlight: readable(c.warning),
        comment: readable(c.muted),
        strike: readable(c.muted),
        frontmatter: readable(c.muted),
        footnote: readable(c.accent),
        task_meta: readable(c.muted),
        tokens: token_colors(theme),
        background: color(c.bg),
        default_fill: color(
            theme
                .highlight
                .by_name(&formatting.highlight)
                .unwrap_or(theme.highlight.yellow),
        ),
        colored_tags: formatting.colored_tags,
    }
}

/// Barvy zvýrazněného kódu z palety `[highlight]` motivu; komentáře a operátory tlumeně.
fn token_colors(theme: &samar_theme::Theme) -> crate::editor_view::TokenColors {
    let h = &theme.highlight;
    let bg = theme.colors.bg;
    crate::editor_view::TokenColors {
        keyword: token_color(h.purple, bg),
        function: token_color(h.blue, bg),
        type_: token_color(h.cyan, bg),
        constant: token_color(h.orange, bg),
        number: token_color(h.orange, bg),
        string: token_color(h.green, bg),
        comment: token_color(theme.colors.muted, bg),
        operator: token_color(theme.colors.muted, bg),
        property: token_color(h.yellow, bg),
        variable: token_color(h.pink, bg),
    }
}

/// Barva kódu z palety `[highlight]` čitelná proti pozadí. Pastelové barvy palety jsou dělané
/// pro černé pozadí; na světlém by text skoro zmizel, proto se jako barvy tagů ztmaví na
/// kontrast WCAG AA (a bez průhlednosti). Barva s dost kontrastem zůstane, jak je.
fn token_color(highlight: Rgba, bg: Rgba) -> Color {
    let readable = samar_theme::ensure_contrast(highlight, bg, samar_theme::MIN_CONTRAST);
    if readable == highlight {
        color(highlight)
    } else {
        color(Rgba::new(readable.r, readable.g, readable.b, 255))
    }
}

/// Panel: průhledné pozadí a tenký rámeček barvy `border`.
pub fn panel(theme: &samar_theme::Theme) -> container::Style {
    container::Style {
        border: Border {
            color: color(theme.colors.border),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// Boční panel: plocha barvy `surface` a tenký rámeček (AMOLED má `surface` černou, takže
/// vypadá jako dřív).
pub fn side_panel(theme: &samar_theme::Theme) -> container::Style {
    container::Style {
        background: Some(color(theme.colors.surface).into()),
        ..panel(theme)
    }
}

/// Ztmavení aplikace pod dialogem.
pub fn scrim() -> container::Style {
    container::Style {
        background: Some(
            Color {
                a: 0.45,
                ..Color::BLACK
            }
            .into(),
        ),
        ..container::Style::default()
    }
}

/// Dialog nad ztmavenou aplikací: pozadí tématu, rámeček, zaoblení a stín.
pub fn dialog(theme: &samar_theme::Theme) -> container::Style {
    container::Style {
        background: Some(color(theme.colors.bg).into()),
        border: Border {
            color: color(theme.colors.border),
            width: 1.0,
            radius: RADIUS_TILE.into(),
        },
        shadow: iced::Shadow {
            color: Color {
                a: 0.4,
                ..Color::BLACK
            },
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 32.0,
        },
        ..container::Style::default()
    }
}

/// Karta: plocha `surface` (`muted` = jen pozadí), rámeček a zaoblení.
pub fn card(theme: &samar_theme::Theme, muted: bool) -> container::Style {
    let c = &theme.colors;
    container::Style {
        background: Some(color(if muted { c.bg } else { c.surface }).into()),
        border: Border {
            color: color(c.border),
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..container::Style::default()
    }
}

/// Obrys vzorku barvy na kartě Nastavení: bez něj by vzorek podobný kartě nebyl vidět. Proti ní
/// má kontrast aspoň 3 : 1 (WCAG 1.4.11).
pub fn swatch_outline(colors: &samar_theme::Colors) -> Rgba {
    samar_theme::ensure_contrast(colors.border, colors.surface, 3.0)
}

/// Lišta (taby, stavový řádek, lišta úprav): plocha barvy `bars`, čára dole.
pub fn bar(theme: &samar_theme::Theme) -> container::Style {
    container::Style {
        background: Some(color(theme.colors.bars).into()),
        ..container::Style::default()
    }
}

/// Zaoblení podle zadání vzhledu (issue #300): dlaždice, tlačítka a pole, řádky.
pub const RADIUS_TILE: f32 = 14.0;
pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_ROW: f32 = 6.0;

/// Záře barvy `accent` u hlavních prvků tématu s efektem `glow` (UFO), jinak žádný stín.
pub fn glow(theme: &samar_theme::Theme, strength: f32) -> iced::Shadow {
    if !theme.effects.glow {
        return iced::Shadow::default();
    }
    iced::Shadow {
        color: Color {
            a: 0.55 * strength,
            ..color(theme.colors.accent)
        },
        offset: iced::Vector::ZERO,
        blur_radius: 10.0,
    }
}

/// Vstupní pole se zaoblením a rámečkem barvy `border`, při fokusu `accent`.
pub fn field(
    theme: &samar_theme::Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    use iced::widget::text_input::Status;
    let c = &theme.colors;
    let border = match status {
        Status::Focused { .. } => color(c.accent),
        Status::Hovered => color(c.muted),
        _ => color(c.border),
    };
    iced::widget::text_input::Style {
        background: color(c.bg).into(),
        border: Border {
            color: border,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        icon: color(c.muted),
        placeholder: color(c.muted),
        value: color(c.fg),
        selection: color(c.field_selection()),
    }
}

/// Styl [`field`] pro `text_input(…).style(…)`. Každé textové pole aplikace má tento styl, nebo
/// vlastní nad [`field`] či [`invalid_field`]; hlídá to `field_audit`.
pub fn input(
    theme: &samar_theme::Theme,
) -> impl Fn(&Theme, iced::widget::text_input::Status) -> iced::widget::text_input::Style + use<> {
    let theme = theme.clone();
    move |_, status| field(&theme, status)
}

/// Víceřádkové pole se stejným vzhledem jako [`field`].
pub fn text_area(
    theme: &samar_theme::Theme,
) -> impl Fn(&Theme, iced::widget::text_editor::Status) -> iced::widget::text_editor::Style + use<>
{
    use iced::widget::{text_editor, text_input};
    let theme = theme.clone();
    move |_, status| {
        let status = match status {
            text_editor::Status::Focused { is_hovered } => {
                text_input::Status::Focused { is_hovered }
            }
            text_editor::Status::Hovered => text_input::Status::Hovered,
            _ => text_input::Status::Active,
        };
        let look = field(&theme, status);
        text_editor::Style {
            background: look.background,
            border: look.border,
            placeholder: look.placeholder,
            value: look.value,
            selection: look.selection,
        }
    }
}

/// Vstupní pole s chybnou hodnotou: rámeček barvy `error`.
pub fn invalid_field(
    theme: &samar_theme::Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    let mut style = field(theme, status);
    style.border.color = color(theme.colors.error);
    style
}

/// Rozbalovací nabídka: stejné pozadí, rámeček a zaoblení jako [`field`].
pub fn select(
    theme: &samar_theme::Theme,
    status: iced::widget::pick_list::Status,
) -> iced::widget::pick_list::Style {
    use iced::widget::pick_list::Status;
    let c = &theme.colors;
    let border = match status {
        Status::Opened { .. } => color(c.accent),
        Status::Hovered => color(c.muted),
        Status::Active => color(c.border),
    };
    iced::widget::pick_list::Style {
        text_color: color(c.fg),
        placeholder_color: color(c.muted),
        handle_color: color(c.muted),
        background: color(c.bg).into(),
        border: Border {
            color: border,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
    }
}

/// Seznam rozbalovací nabídky; vybraná položka má plochu výběru jako v navigaci.
pub fn select_menu(theme: &samar_theme::Theme) -> iced::widget::overlay::menu::Style {
    let c = &theme.colors;
    iced::widget::overlay::menu::Style {
        background: color(c.surface).into(),
        border: Border {
            color: color(c.border),
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        text_color: color(c.fg),
        selected_text_color: color(c.heading),
        selected_background: color(c.selection).into(),
        shadow: iced::Shadow {
            color: Color {
                a: 0.3,
                ..Color::BLACK
            },
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
    }
}

/// Dělicí lišty mezi panely: při najetí a tažení svítí `accent`.
pub fn splits(theme: &samar_theme::Theme) -> pane_grid::Style {
    let accent = color(theme.colors.accent);
    pane_grid::Style {
        hovered_region: pane_grid::Highlight {
            background: iced::Background::Color(Color { a: 0.2, ..accent }),
            border: Border::default(),
        },
        hovered_split: pane_grid::Line {
            color: color(theme.colors.muted),
            width: 2.0,
        },
        picked_split: pane_grid::Line {
            color: accent,
            width: 2.0,
        },
    }
}

/// Tlačítko bez plochy: text barvy `fg`, při najetí nebo je-li aktivní `accent`.
pub fn flat_button(
    theme: &samar_theme::Theme,
    active: bool,
    status: button::Status,
) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let text_color = if status == button::Status::Disabled {
        color(theme.colors.muted)
    } else if active || hovered {
        color(theme.colors.accent)
    } else {
        color(theme.colors.fg)
    };
    button::Style {
        background: None,
        text_color,
        border: Border::default(),
        shadow: iced::Shadow::default(),
        snap: true,
    }
}

/// Velikost drobného textu (vysvětlivky, metadata): o 2 body menší než písmo tématu, ale
/// nejméně 11 bodů, aby zůstal čitelný (UX-27). Větší než písmo tématu nikdy.
pub fn small_size(size: f32) -> f32 {
    (size - 2.0).max(11.0).min(size)
}

/// Hlavní tlačítko dialogu (potvrzuje ho i Enter): jako [`flat_button`], ale orámované
/// barvou `accent`, aby bylo jasné, co Enter udělá (UX-04, UX-17).
pub fn primary_button(theme: &samar_theme::Theme, status: button::Status) -> button::Style {
    let mut style = flat_button(theme, true, status);
    let disabled = status == button::Status::Disabled;
    style.border = Border {
        color: color(if disabled {
            theme.colors.border
        } else {
            theme.colors.accent
        }),
        width: 1.0,
        radius: RADIUS_CONTROL.into(),
    };
    if !disabled {
        style.shadow = glow(theme, 1.0);
    }
    style
}

/// Tlačítko, které něco nevratně smaže: písmo i okraj barvou chyby.
pub fn danger_button(theme: &samar_theme::Theme, status: button::Status) -> button::Style {
    let mut style = flat_button(theme, false, status);
    let disabled = status == button::Status::Disabled;
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    if !disabled {
        style.text_color = color(theme.colors.error);
    }
    style.border = Border {
        color: color(if disabled {
            theme.colors.border
        } else {
            theme.colors.error
        }),
        width: if hovered { 2.0 } else { 1.0 },
        radius: RADIUS_CONTROL.into(),
    };
    style
}

/// Posuvník bez šedých ploch: kolejnice průhledná, jezdec ve tmavě zelené.
pub fn scroll(
    theme: &samar_theme::Theme,
    base: &Theme,
    status: scrollable::Status,
) -> scrollable::Style {
    let mut style = scrollable::default(base, status);
    let scroller = iced::Background::Color(match status {
        scrollable::Status::Active { .. } => color(theme.colors.border),
        _ => color(theme.colors.muted),
    });
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.scroller.background = scroller;
    }
    style.container = container::Style::default();
    style.gap = None;
    style
}

/// Zaškrtávátko v barvách tématu: rámeček zvýrazňující barvou, zaškrtnuté vyplněné.
pub fn checkbox(
    theme: &samar_theme::Theme,
    status: iced::widget::checkbox::Status,
) -> iced::widget::checkbox::Style {
    use iced::widget::checkbox::Status;
    let (checked, hovered) = match status {
        Status::Active { is_checked } | Status::Disabled { is_checked } => (is_checked, false),
        Status::Hovered { is_checked } => (is_checked, true),
    };
    let accent = color(theme.colors.accent);
    iced::widget::checkbox::Style {
        background: iced::Background::Color(if checked {
            accent
        } else if hovered {
            color(theme.colors.selection)
        } else {
            Color::TRANSPARENT
        }),
        icon_color: color(theme.colors.bg),
        border: Border {
            color: accent,
            width: 1.5,
            radius: 3.0.into(),
        },
        text_color: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_colors_stay_on_amoled_and_darken_on_the_light_preset() {
        let amoled = samar_theme::Theme::amoled();
        assert_eq!(
            token_colors(&amoled).keyword,
            color(amoled.highlight.purple)
        );
        let light = samar_theme::Theme::from_toml("preset = \"light\"\n").unwrap();
        let keyword = token_colors(&light).keyword;
        let rgba = Rgba::new(
            (keyword.r * 255.0).round() as u8,
            (keyword.g * 255.0).round() as u8,
            (keyword.b * 255.0).round() as u8,
            255,
        );
        assert!(samar_theme::contrast_ratio(rgba, light.colors.bg) >= samar_theme::MIN_CONTRAST);
        assert!((keyword.a - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn color_swatches_have_a_visible_outline_in_every_preset() {
        for (name, _) in samar_theme::PRESETS {
            let c = samar_theme::preset_colors(name).unwrap();
            // Vybraný vzorek má obrys barvy nadpisů.
            for outline in [swatch_outline(&c), c.heading] {
                let ratio = samar_theme::contrast_ratio(outline, c.surface);
                assert!(ratio >= 3.0, "{name}: {outline} má jen {ratio:.2} : 1");
                assert_eq!(outline.a, 255, "{name}");
            }
        }
    }

    /// Text na řádku s kurzorem (Live Preview ukazuje zdroj) má v každé předvolbě proti pozadí
    /// editoru kontrast aspoň 4,5 : 1: nadpisy všech úrovní, běžný text i značky syntaxe.
    #[test]
    fn text_on_the_cursor_line_is_readable_in_every_preset() {
        use crate::editor_view::{Action, EditorState};
        let lines = [
            "# Nadpis 1",
            "## Nadpis 2",
            "### Nadpis 3",
            "#### Nadpis 4",
            "##### Nadpis 5",
            "###### Nadpis 6",
            "Text **tučně** *kurzíva* ~~škrt~~ ==zvýraznění== `kód` [[Odkaz]] #tag [^1]",
            "> citát s [odkazem](https://example.com)",
            "- [ ] úkol 📅 2026-11-01",
            "%%komentář%%",
        ];
        let text = lines.join("\n");
        for (name, _) in samar_theme::PRESETS {
            let theme = samar_theme::Theme::preset(name).unwrap();
            let c = &theme.colors;
            let mut state = EditorState::new(&text, iced::Font::DEFAULT, 14.0);
            state.apply(Action::Resize(iced::Size::new(900.0, 600.0)));
            state.set_syntax(Some(syntax_colors(
                &theme,
                &crate::app::Formatting::default(),
            )));
            assert_eq!(state.mode(), samar_core::EditorMode::LivePreview);
            let mut start = 0;
            for (line, content) in lines.iter().enumerate() {
                state.select_range(start..start);
                assert_eq!(state.cursor_line(), line);
                for (byte, _) in content.char_indices() {
                    // Bez vlastní barvy má písmo barvu textu widgetu (`fg`, `view.rs`).
                    let rgb = state
                        .style_at(line, byte)
                        .0
                        .map_or(c.fg, |(r, g, b)| Rgba::rgb(r, g, b));
                    // Podkladem je pozadí editoru, u `==zvýraznění==` podbarvení smíchané s ním.
                    let under = state.fill_at(line, byte).map_or(c.bg, |fill| {
                        let mix = |top: f32, bottom: u8| {
                            let bottom = f32::from(bottom) / 255.0;
                            ((top * fill.a + bottom * (1.0 - fill.a)) * 255.0).round() as u8
                        };
                        Rgba::rgb(
                            mix(fill.r, c.bg.r),
                            mix(fill.g, c.bg.g),
                            mix(fill.b, c.bg.b),
                        )
                    });
                    let ratio = samar_theme::contrast_ratio(rgb, under);
                    assert!(
                        ratio >= samar_theme::MIN_CONTRAST,
                        "{name}: řádek {line} ({content:?}), bajt {byte}: {rgb} na {under} má jen {ratio:.2} : 1"
                    );
                }
                start += content.len() + 1;
            }
        }
    }
}
