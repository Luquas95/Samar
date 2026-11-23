//! `pie`: výsečový graf s legendou, volitelně s hodnotami (`showData`) a titulkem.

use super::source::Source;
use super::svg::{Anchor, Canvas, Pt, Style, num};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Default)]
struct Model {
    title: Option<String>,
    show_data: bool,
    slices: Vec<(String, f64)>,
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model {
        title: source.title.clone(),
        ..Model::default()
    };
    let header = source.lines.first().map_or("", String::as_str);
    m.show_data = header.contains("showData");
    if let Some((_, rest)) = header.split_once("title ") {
        m.title = Some(rest.trim().to_owned());
    }
    for line in source.body() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("title ") {
            m.title = Some(rest.trim().to_owned());
        } else if line == "showData" {
            m.show_data = true;
        } else if let Some((label, value)) = line.rsplit_once(':') {
            let value = value.trim().parse::<f64>().map_err(|_| {
                MermaidError::Syntax(format!("neplatná hodnota výseče: {}", value.trim()))
            })?;
            if value < 0.0 {
                return Err(MermaidError::Syntax("záporná hodnota výseče".to_owned()));
            }
            m.slices.push((text::unquote(label), value));
        }
    }
    if m.slices.iter().all(|(_, v)| *v <= 0.0) {
        return Err(MermaidError::Syntax("koláč nemá žádná data".to_owned()));
    }
    Ok(m)
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let total: f64 = m.slices.iter().map(|(_, v)| v).sum();
    let radius = 130.0f32;
    let title_h = m.title.as_ref().map_or(0.0, |_| fs * 1.8 + 14.0);
    let center = Pt::new(radius + 10.0, title_h + radius + 10.0);
    let mut canvas = Canvas::new();

    let mut angle = -std::f64::consts::FRAC_PI_2;
    for (i, (_, value)) in m.slices.iter().enumerate() {
        if *value <= 0.0 {
            continue;
        }
        let sweep = value / total * std::f64::consts::TAU;
        let color = theme.series(i);
        let style = Style::shape(Some(color), theme.background, 2.0);
        if sweep >= std::f64::consts::TAU - 1e-6 {
            canvas.ellipse(center.x, center.y, radius, radius, &style);
        } else {
            let (a0, a1) = (angle, angle + sweep);
            let p = |a: f64| {
                Pt::new(
                    center.x + radius * a.cos() as f32,
                    center.y + radius * a.sin() as f32,
                )
            };
            let (s, e) = (p(a0), p(a1));
            let large = i32::from(sweep > std::f64::consts::PI);
            let d = format!(
                "M{},{} L{},{} A{r},{r} 0 {large} 1 {},{} Z",
                num(center.x),
                num(center.y),
                num(s.x),
                num(s.y),
                num(e.x),
                num(e.y),
                r = num(radius),
            );
            canvas.path(&d, &style);
        }
        let share = value / total * 100.0;
        if share >= 4.0 {
            let mid = angle + sweep / 2.0;
            let at = Pt::new(
                center.x + radius * 0.65 * mid.cos() as f32,
                center.y + radius * 0.65 * mid.sin() as f32,
            );
            let ink = if luminance(color) > 0.45 {
                [0, 0, 0]
            } else {
                [255, 255, 255]
            };
            canvas.text(
                at.x,
                at.y,
                &[format!("{}%", share.round() as i64)],
                fs - 1.0,
                ink,
                Anchor::Middle,
                true,
            );
        }
        angle += sweep;
    }

    // Legenda vpravo.
    let legend_x = center.x + radius + 36.0;
    let mut legend_w = 0.0f32;
    for (i, (label, value)) in m.slices.iter().enumerate() {
        let y = center.y - radius + 14.0 + i as f32 * (fs * 1.7);
        canvas.rect(
            legend_x,
            y - 7.0,
            14.0,
            14.0,
            2.0,
            &Style::filled(theme.series(i)),
        );
        let shown = if m.show_data {
            format!("{label} [{}]", fmt_value(*value))
        } else {
            label.clone()
        };
        legend_w = legend_w.max(text::width(&shown, fs, false));
        canvas.label(legend_x + 22.0, y, &shown, fs, theme.text, Anchor::Start);
    }
    let width = legend_x + 22.0 + legend_w;
    if let Some(title) = &m.title {
        canvas.text(
            center.x,
            title_h / 2.0 + 4.0,
            &text::lines(title),
            fs * 1.3,
            theme.accent,
            Anchor::Middle,
            true,
        );
    }
    let height = center.y + radius + 10.0;
    Ok(finish(canvas, Pt::new(0.0, 0.0), Pt::new(width, height)))
}

fn fmt_value(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v}")
    }
}

fn luminance(c: [u8; 3]) -> f32 {
    (0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2])) / 255.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_title_values_and_show_data() {
        let m = parse(&Source::parse(
            "pie showData\n title Psi a kočky\n \"Psi\" : 386\n \"Kočky\" : 85.5",
        ))
        .expect("pie");
        assert!(m.show_data);
        assert_eq!(m.title.as_deref(), Some("Psi a kočky"));
        assert_eq!(
            m.slices,
            [("Psi".to_owned(), 386.0), ("Kočky".to_owned(), 85.5)]
        );
    }

    #[test]
    fn renders_slices_legend_and_percentages() {
        let d = render(
            &Source::parse("pie title Test\n\"A\" : 75\n\"B\" : 25"),
            &Theme::amoled(),
        )
        .expect("pie");
        assert!(d.svg.contains("75%") && d.svg.contains("25%") && d.svg.contains(">Test<"));
        assert_eq!(d.svg.matches("<path").count(), 2);
    }

    #[test]
    fn single_slice_is_a_full_circle() {
        let d = render(&Source::parse("pie\n\"A\" : 1"), &Theme::amoled()).expect("pie");
        assert!(d.svg.contains("<ellipse"));
    }

    #[test]
    fn invalid_data_is_an_error() {
        assert!(parse(&Source::parse("pie\n\"A\" : x")).is_err());
        assert!(parse(&Source::parse("pie\n\"A\" : 0")).is_err());
        assert!(parse(&Source::parse("pie")).is_err());
    }
}
