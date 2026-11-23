//! `timeline`: období (`2004 : Facebook : Google`), jejich události, sekce a titulek. Období leží
//! na vodorovné ose, události pod ní; sekce mají vlastní barvu.

use super::source::Source;
use super::svg::{Anchor, Canvas, Head, Pt, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone)]
struct Period {
    label: String,
    events: Vec<String>,
    section: usize,
}

#[derive(Debug, Default)]
struct Model {
    title: Option<String>,
    sections: Vec<String>,
    periods: Vec<Period>,
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model {
        title: source.title.clone(),
        ..Model::default()
    };
    for line in source.body() {
        if let Some(rest) = line.strip_prefix("title ") {
            m.title = Some(rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix("section ") {
            m.sections.push(rest.trim().to_owned());
        } else if let Some(rest) = line.strip_prefix(':') {
            // pokračování: další události posledního období
            if let Some(last) = m.periods.last_mut() {
                last.events.extend(
                    rest.split(':')
                        .map(|e| e.trim().to_owned())
                        .filter(|e| !e.is_empty()),
                );
            }
        } else if !line.starts_with("accTitle") && !line.starts_with("accDescr") {
            let mut parts = line.split(':').map(str::trim);
            let Some(label) = parts.next().filter(|l| !l.is_empty()) else {
                continue;
            };
            if m.sections.is_empty() {
                m.sections.push(String::new());
            }
            m.periods.push(Period {
                label: label.to_owned(),
                events: parts.filter(|e| !e.is_empty()).map(str::to_owned).collect(),
                section: m.sections.len() - 1,
            });
        }
    }
    if m.periods.is_empty() {
        return Err(MermaidError::Syntax(
            "timeline nemá žádná období".to_owned(),
        ));
    }
    Ok(m)
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let wrap_w = 150.0;
    let wrapped: Vec<Vec<Vec<String>>> = m
        .periods
        .iter()
        .map(|p| {
            p.events
                .iter()
                .map(|e| text::wrap(&text::lines(e), fs - 1.0, false, wrap_w))
                .collect()
        })
        .collect();
    let widths: Vec<f32> = m
        .periods
        .iter()
        .zip(&wrapped)
        .map(|(p, events)| {
            let ev = events
                .iter()
                .map(|l| text::block(l, fs - 1.0, false).0)
                .fold(0.0, f32::max);
            (text::width(&p.label, fs, true).max(ev) + 36.0).max(120.0)
        })
        .collect();
    let gap = 14.0;
    let mut xs = Vec::with_capacity(widths.len());
    let mut x = 0.0f32;
    for w in &widths {
        xs.push(x);
        x += w + gap;
    }
    let total_w = x - gap + 30.0;

    let title_h = m.title.as_ref().map_or(0.0, |_| fs * 1.8 + 14.0);
    let section_h = if m.sections.iter().any(|s| !s.is_empty()) {
        34.0
    } else {
        0.0
    };
    let label_h = fs * 1.25 + 18.0;
    let axis_y = title_h + section_h + 10.0 + label_h + 14.0;

    let mut canvas = Canvas::new();
    let mut bottom = axis_y + 20.0;
    // Sekce: pás nad obdobími.
    for (si, name) in m.sections.iter().enumerate() {
        let members: Vec<usize> = (0..m.periods.len())
            .filter(|&p| m.periods[p].section == si)
            .collect();
        let (Some(&first), Some(&last)) = (members.first(), members.last()) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let (x0, x1) = (xs[first], xs[last] + widths[last]);
        let color = theme.series(si);
        canvas.rect(
            x0,
            title_h,
            x1 - x0,
            section_h - 6.0,
            4.0,
            &Style::shape(Some(theme.background), color, 1.6),
        );
        canvas.text(
            (x0 + x1) / 2.0,
            title_h + (section_h - 6.0) / 2.0,
            &text::lines(name),
            fs,
            color,
            Anchor::Middle,
            true,
        );
    }
    for (pi, p) in m.periods.iter().enumerate() {
        let color = theme.series(p.section);
        let cx = xs[pi] + widths[pi] / 2.0;
        let top = title_h + section_h + 10.0;
        canvas.rect(
            xs[pi],
            top,
            widths[pi],
            label_h,
            4.0,
            &Style::shape(Some(color), color, 1.4),
        );
        let ink = if (u16::from(color[0]) + u16::from(color[1]) + u16::from(color[2])) / 3 > 110 {
            [0, 0, 0]
        } else {
            [255, 255, 255]
        };
        canvas.text(
            cx,
            top + label_h / 2.0,
            &text::lines(&p.label),
            fs,
            ink,
            Anchor::Middle,
            true,
        );
        canvas.line(
            Pt::new(cx, top + label_h),
            Pt::new(cx, axis_y),
            &Style::line(color, 1.4),
        );
        let mut y = axis_y + 14.0;
        for lines in &wrapped[pi] {
            let h = text::block(lines, fs - 1.0, false).1 + 14.0;
            canvas.line(
                Pt::new(cx, y - 14.0),
                Pt::new(cx, y),
                &Style::line(color, 1.2).dashed("3 3"),
            );
            canvas.rect(
                xs[pi],
                y,
                widths[pi],
                h,
                4.0,
                &Style::shape(Some(theme.node_fill), color, 1.4),
            );
            canvas.text(
                cx,
                y + h / 2.0,
                lines,
                fs - 1.0,
                theme.text,
                Anchor::Middle,
                false,
            );
            y += h + 14.0;
        }
        bottom = bottom.max(y - 14.0);
    }
    // Osa s šipkou.
    canvas.line(
        Pt::new(-6.0, axis_y),
        Pt::new(total_w - 14.0, axis_y),
        &Style::line(theme.line, 2.0),
    );
    canvas.head(
        Head::Arrow,
        Pt::new(total_w, axis_y),
        Pt::new(total_w - 20.0, axis_y),
        theme.line,
        theme.background,
    );
    if let Some(title) = &m.title {
        canvas.text(
            total_w / 2.0,
            title_h / 2.0 - 2.0,
            &text::lines(title),
            fs * 1.2,
            theme.accent,
            Anchor::Middle,
            true,
        );
    }
    Ok(finish(
        canvas,
        Pt::new(-6.0, 0.0),
        Pt::new(total_w, bottom + 4.0),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        parse(&Source::parse(text)).expect("timeline")
    }

    #[test]
    fn parses_periods_events_continuations_and_sections() {
        let m = model(
            "timeline\ntitle Historie\nsection Raná doba\n2002 : LinkedIn\n2004 : Facebook : Google\n     : Gmail\nsection Později\n2005 : YouTube",
        );
        assert_eq!(m.title.as_deref(), Some("Historie"));
        assert_eq!(m.sections, ["Raná doba", "Později"]);
        assert_eq!(m.periods.len(), 3);
        assert_eq!(m.periods[1].events, ["Facebook", "Google", "Gmail"]);
        assert_eq!(m.periods[2].section, 1);
    }

    #[test]
    fn periods_without_sections_still_work() {
        let m = model("timeline\n2020 : A\n2021");
        assert_eq!(m.periods.len(), 2);
        assert!(m.periods[1].events.is_empty());
    }

    #[test]
    fn renders_periods_events_and_title() {
        let d = render(
            &Source::parse("timeline\ntitle Historie\nsection Raná doba\n2002 : LinkedIn\n2004 : Facebook : Google\nsection Později\n2005 : YouTube"),
            &Theme::amoled(),
        )
        .expect("diagram");
        for word in ["Historie", "Raná doba", "2004", "Google", "YouTube"] {
            assert!(d.svg.contains(word), "{word}");
        }
        assert!(d.width > 300.0 && d.height > 150.0);
    }

    #[test]
    fn empty_timeline_is_an_error() {
        assert!(parse(&Source::parse("timeline\ntitle X")).is_err());
    }
}
