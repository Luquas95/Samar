//! `gantt`: sekce a úlohy s daty (`YYYY-MM-DD`), délkami (`14d`, `2w`, `12h`), závislostmi
//! (`after id`), stavy `done`/`active`/`crit` a milníky. Osa času má rozumný krok popisků.

use std::collections::HashMap;

use super::source::Source;
use super::svg::{Anchor, Canvas, Pt, Style};
use super::text;
use super::{Diagram, MermaidError, Theme, finish};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Normal,
    Done,
    Active,
    Crit,
}

#[derive(Debug, Clone)]
struct Task {
    name: String,
    section: usize,
    status: Status,
    milestone: bool,
    /// Začátek a konec ve dnech od 1. 1. 1970 (zlomek = hodiny).
    start: f64,
    end: f64,
}

#[derive(Debug, Default)]
struct Model {
    title: Option<String>,
    sections: Vec<String>,
    tasks: Vec<Task>,
}

/// Nejdelší rozsah úlohy i celého diagramu (sto let); delší vstup je chyba.
const MAX_SPAN_DAYS: f64 = 36_500.0;
/// Nejvíc popisků na ose.
const MAX_TICKS: usize = 100;

/// Dny od 1. 1. 1970 pro občanské datum (proleptický gregoriánský kalendář).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn parse_date(token: &str) -> Option<f64> {
    let mut parts = token.split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || y.len() != 4 {
        return None;
    }
    let (y, m, d) = (
        y.parse().ok()?,
        m.parse::<i64>().ok()?,
        d.parse::<i64>().ok()?,
    );
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from_civil(y, m, d) as f64)
}

/// Délka (`14d`, `2w`, `12h`, `1M`) ve dnech.
fn parse_duration(token: &str) -> Option<f64> {
    let unit = token.chars().last()?;
    let value: f64 = token[..token.len() - unit.len_utf8()].parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let days = match unit {
        'd' => value,
        'w' => value * 7.0,
        'h' => value / 24.0,
        'M' => value * 30.0,
        'y' => value * 365.0,
        _ => return None,
    };
    (days <= MAX_SPAN_DAYS).then_some(days)
}

fn parse(source: &Source) -> Result<Model, MermaidError> {
    let mut m = Model {
        title: source.title.clone(),
        ..Model::default()
    };
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut previous_end: Option<f64> = None;
    for line in source.body() {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word {
            "title" => m.title = Some(rest.trim().to_owned()),
            "section" => m.sections.push(rest.trim().to_owned()),
            "dateFormat" | "axisFormat" | "tickInterval" | "excludes" | "includes"
            | "todayMarker" | "weekday" | "weekend" | "accTitle" | "accDescr" | "click" => {}
            _ => {
                let Some((name, spec)) = line.split_once(':') else {
                    continue;
                };
                let mut status = Status::Normal;
                let mut milestone = false;
                let mut rest: Vec<&str> = Vec::new();
                for token in spec.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                    match token {
                        "done" => status = Status::Done,
                        "active" => status = Status::Active,
                        "crit" => status = Status::Crit,
                        "milestone" => milestone = true,
                        other => rest.push(other),
                    }
                }
                // [id,] [začátek,] konec|délka
                let (id, start_token, end_token) = match rest.as_slice() {
                    [] => continue,
                    [end] => (None, None, *end),
                    [start, end] => {
                        if parse_date(start).is_some() || start.starts_with("after ") {
                            (None, Some(*start), *end)
                        } else {
                            (Some(*start), None, *end)
                        }
                    }
                    [.., id, start, end] => (Some(*id), Some(*start), *end),
                };
                let start = match start_token {
                    Some(t) if t.starts_with("after ") => t[6..]
                        .split_whitespace()
                        .filter_map(|id| ids.get(id).map(|&i| m.tasks[i].end))
                        .fold(None, |acc: Option<f64>, e| {
                            Some(acc.map_or(e, |a| a.max(e)))
                        }),
                    Some(t) => parse_date(t),
                    None => None,
                }
                .or(previous_end)
                .or_else(|| parse_date(end_token));
                let Some(start) = start else {
                    return Err(MermaidError::Syntax(format!(
                        "úloha „{}“ nemá začátek",
                        name.trim()
                    )));
                };
                let end = parse_date(end_token)
                    .or_else(|| parse_duration(end_token).map(|d| start + d))
                    .ok_or_else(|| {
                        MermaidError::Syntax(format!("neplatný konec úlohy: {end_token}"))
                    })?;
                let end = if milestone { start } else { end.max(start) };
                if m.sections.is_empty() {
                    m.sections.push(String::new());
                }
                m.tasks.push(Task {
                    name: name.trim().to_owned(),
                    section: m.sections.len() - 1,
                    status,
                    milestone,
                    start,
                    end,
                });
                if let Some(id) = id {
                    ids.insert(id.to_owned(), m.tasks.len() - 1);
                }
                previous_end = Some(end);
            }
        }
    }
    if m.tasks.is_empty() {
        return Err(MermaidError::Syntax("gantt nemá žádné úlohy".to_owned()));
    }
    let first = m.tasks.iter().map(|t| t.start).fold(f64::MAX, f64::min);
    let last = m.tasks.iter().map(|t| t.end).fold(f64::MIN, f64::max);
    if !(last - first).is_finite() || last - first > MAX_SPAN_DAYS {
        return Err(MermaidError::Syntax("gantt je příliš dlouhý".to_owned()));
    }
    Ok(m)
}

/// Krok popisků osy ve dnech tak, aby jich bylo nejvýš kolem dvanácti.
fn tick_step(span: f64) -> f64 {
    [1.0, 2.0, 7.0, 14.0, 30.0, 91.0, 182.0, 365.0, 730.0, 1825.0]
        .into_iter()
        .find(|s| span / s <= 12.0)
        .unwrap_or(3650.0)
}

fn tick_label(day: f64, step: f64) -> String {
    let (y, mo, d) = civil_from_days(day.floor() as i64);
    if step >= 365.0 {
        y.to_string()
    } else if step >= 30.0 {
        format!("{mo}/{y}")
    } else {
        format!("{d}. {mo}.")
    }
}

pub(super) fn render(source: &Source, theme: &Theme) -> Result<Diagram, MermaidError> {
    let m = parse(source)?;
    let fs = theme.font_size;
    let min_day = m.tasks.iter().map(|t| t.start).fold(f64::MAX, f64::min);
    let max_day = m.tasks.iter().map(|t| t.end).fold(f64::MIN, f64::max);
    let span = (max_day - min_day).max(1.0);
    let label_w = m
        .tasks
        .iter()
        .map(|t| text::width(&t.name, fs, false))
        .chain(m.sections.iter().map(|s| text::width(s, fs, true)))
        .fold(80.0f32, f32::max)
        + 24.0;
    let chart_w = 640.0f32;
    let x_of = |day: f64| label_w + ((day - min_day) / span) as f32 * chart_w;
    let title_h = m.title.as_ref().map_or(0.0, |_| fs * 1.8 + 12.0);
    let axis_h = fs * 1.6 + 8.0;
    let (row_h, section_h) = (30.0f32, 28.0f32);

    // Svislé rozložení řádků.
    let mut rows: Vec<(f32, Option<usize>, Option<usize>)> = Vec::new(); // (y, sekce, úloha)
    let mut y = title_h + axis_h;
    for (si, name) in m.sections.iter().enumerate() {
        let tasks: Vec<usize> = (0..m.tasks.len())
            .filter(|&t| m.tasks[t].section == si)
            .collect();
        if tasks.is_empty() {
            continue;
        }
        if !name.is_empty() {
            rows.push((y, Some(si), None));
            y += section_h;
        }
        for t in tasks {
            rows.push((y, None, Some(t)));
            y += row_h;
        }
    }
    let total_h = y + 4.0;
    let total_w = label_w + chart_w + 8.0;

    let mut canvas = Canvas::new();
    // Mřížka a popisky osy.
    let step = tick_step(span);
    let mut tick = (min_day / step).ceil() * step;
    let mut ticks = 0;
    while tick <= max_day + 1e-6 && ticks < MAX_TICKS {
        ticks += 1;
        let x = x_of(tick);
        canvas.line(
            Pt::new(x, title_h + axis_h - 4.0),
            Pt::new(x, total_h),
            &Style::line(theme.cluster_stroke, 0.8).dashed("2 5"),
        );
        canvas.label(
            x,
            title_h + axis_h / 2.0 - 2.0,
            &tick_label(tick, step),
            fs - 2.0,
            theme.muted,
            Anchor::Middle,
        );
        tick += step;
    }
    for (y, section, task) in &rows {
        if let Some(si) = section {
            canvas.line(
                Pt::new(0.0, *y),
                Pt::new(total_w, *y),
                &Style::line(theme.cluster_stroke, 1.0),
            );
            canvas.label(
                8.0,
                y + section_h / 2.0,
                &m.sections[*si],
                fs,
                theme.accent,
                Anchor::Start,
            );
        }
        let Some(ti) = task else { continue };
        let t = &m.tasks[*ti];
        canvas.label(
            label_w - 12.0 - text::width(&t.name, fs, false),
            y + row_h / 2.0,
            &t.name,
            fs,
            theme.text,
            Anchor::Start,
        );
        let (fill, stroke, dash) = match t.status {
            Status::Normal => (theme.muted, theme.line, None),
            Status::Active => (theme.line, theme.accent, None),
            Status::Done => (theme.background, theme.muted, Some("4 3")),
            Status::Crit => (theme.series(3), theme.series(3), None),
        };
        let mut style = Style::shape(Some(fill), stroke, 1.4);
        if let Some(d) = dash {
            style = style.dashed(d);
        }
        let cy = y + row_h / 2.0;
        if t.milestone {
            let x = x_of(t.start);
            canvas.polygon(
                &[
                    Pt::new(x, cy - 9.0),
                    Pt::new(x + 9.0, cy),
                    Pt::new(x, cy + 9.0),
                    Pt::new(x - 9.0, cy),
                ],
                &style,
            );
        } else {
            let (x0, x1) = (x_of(t.start), x_of(t.end));
            canvas.rect(x0, cy - 9.0, (x1 - x0).max(4.0), 18.0, 3.0, &style);
        }
    }
    if let Some(title) = &m.title {
        canvas.text(
            total_w / 2.0,
            title_h / 2.0,
            &text::lines(title),
            fs * 1.2,
            theme.accent,
            Anchor::Middle,
            true,
        );
    }
    Ok(finish(canvas, Pt::new(0.0, 0.0), Pt::new(total_w, total_h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Model {
        parse(&Source::parse(text)).expect("gantt")
    }

    #[test]
    fn civil_date_conversion_round_trips() {
        for (y, m, d) in [
            (1970, 1, 1),
            (2026, 11, 23),
            (2000, 2, 29),
            (1999, 12, 31),
            (2100, 3, 1),
        ] {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d));
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            days_from_civil(2026, 11, 23) - days_from_civil(2026, 11, 20),
            3
        );
    }

    #[test]
    fn parses_dates_durations_dependencies_and_flags() {
        let m = model(
            "gantt\ntitle Plán\nsection Fáze 6\nMermaid :a1, 2026-11-23, 14d\nTesty :after a1, 5d\nHotovo :done, crit, 2026-11-20, 2026-11-25\nMilník :milestone, m1, 2026-12-01, 0d\nDalší : 2d",
        );
        assert_eq!(m.title.as_deref(), Some("Plán"));
        let t = &m.tasks;
        assert_eq!(t[0].end - t[0].start, 14.0);
        assert_eq!(t[1].start, t[0].end);
        assert_eq!(t[1].end - t[1].start, 5.0);
        assert!(t[2].status == Status::Done || t[2].status == Status::Crit);
        assert_eq!(t[2].end - t[2].start, 5.0);
        assert!(t[3].milestone && t[3].start == t[3].end);
        assert_eq!(t[4].start, t[3].end, "bez začátku navazuje na předchozí");
    }

    #[test]
    fn invalid_input_is_an_error() {
        assert!(parse(&Source::parse("gantt")).is_err());
        assert!(parse(&Source::parse("gantt\nA : 2026-01-01, blbost")).is_err());
        assert!(parse(&Source::parse("gantt\nA : 5d")).is_err());
    }

    #[test]
    fn absurd_durations_and_spans_are_rejected() {
        for spec in [
            "1e300d",
            "infd",
            "NaNd",
            "-5d",
            "99999999d",
            "2026-01-01, 9999-12-31",
        ] {
            let text = format!("gantt\nA : 2026-01-01, {spec}");
            assert!(parse(&Source::parse(&text)).is_err(), "{spec}");
        }
        assert!(parse_duration("36500d").is_some());
        assert!(parse_duration("36501d").is_none());
    }

    #[test]
    fn renders_title_sections_tasks_and_axis() {
        let d = render(
            &Source::parse("gantt\ntitle Plán\ndateFormat YYYY-MM-DD\nsection Fáze 6\nMermaid :a1, 2026-11-23, 14d\nTesty :after a1, 5d\nsection Fáze 7\nGraf :2026-12-20, 10d"),
            &Theme::amoled(),
        )
        .expect("diagram");
        for word in ["Plán", "Fáze 6", "Fáze 7", "Mermaid", "Testy", "Graf"] {
            assert!(d.svg.contains(word), "{word}");
        }
        assert!(d.width > 600.0 && d.height > 150.0);
    }

    #[test]
    fn tick_step_keeps_the_axis_readable() {
        assert_eq!(tick_step(10.0), 1.0);
        assert!(tick_step(400.0) >= 30.0);
        assert!(tick_label(days_from_civil(2026, 11, 23) as f64, 1.0).contains("23."));
    }
}
