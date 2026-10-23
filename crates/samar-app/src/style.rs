//! Převod `samar-theme` na styly Icedu. Žádné šedé plochy: panely odděluje čára, ne barva.

use iced::widget::{container, pane_grid};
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
