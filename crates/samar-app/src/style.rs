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
/// (`heading`), odkazy barvou zvýraznění, kód a zvýraznění varovnou barvou.
pub fn syntax_colors(
    theme: &samar_theme::Theme,
    formatting: &crate::app::Formatting,
) -> crate::editor_view::SyntaxColors {
    let c = &theme.colors;
    crate::editor_view::SyntaxColors {
        marker: color(c.muted),
        heading: color(c.heading),
        quote: color(c.muted),
        code: color(c.warning),
        link: color(c.accent),
        tag: color(c.accent),
        highlight: color(c.warning),
        comment: color(c.muted),
        strike: color(c.muted),
        frontmatter: color(c.muted),
        footnote: color(c.accent),
        task_meta: color(c.muted),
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
        comment: color(theme.colors.muted),
        operator: color(theme.colors.muted),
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
        selection: color(c.selection),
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
    style.border = Border {
        color: color(theme.colors.accent),
        width: 1.0,
        radius: RADIUS_CONTROL.into(),
    };
    style.shadow = glow(theme, 1.0);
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
}
