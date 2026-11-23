//! Kreslení hran mezi uzly rozloženého grafu: oříznutí na obrys uzlu, zkrácení před hrotem,
//! hladká křivka a hroty. Sdílí ho třídní, ER a stavový diagram.

use super::layout::Route;
use super::svg::{Canvas, Head, Outline, Pt, Rgb, Style, exit_point};

/// Uzel, ke kterému hrana přiléhá.
#[derive(Debug, Clone, Copy)]
pub(super) struct End {
    pub center: Pt,
    pub w: f32,
    pub h: f32,
    pub outline: Outline,
}

/// Nakreslená hrana: body výsledné křivky a konce čáry (špičky hrotů).
#[derive(Debug, Clone)]
pub(super) struct Drawn {
    pub points: Vec<Pt>,
    pub start: Pt,
    pub end: Pt,
}

/// Oříznuté body trasy: první a poslední leží na obrysu uzlů.
pub(super) fn clip(route: &Route, a: &End, b: &End) -> Option<Vec<Pt>> {
    let mut pts = route.points.clone();
    if pts.len() < 2 {
        return None;
    }
    let last = pts.len() - 1;
    pts[0] = exit_point(a.outline, a.center, a.w, a.h, pts[1]);
    pts[last] = exit_point(b.outline, b.center, b.w, b.h, pts[last - 1]);
    Some(pts)
}

/// Nakreslí hranu od `a` k `b`; `tail` je hrot u `a`, `head` u `b`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    canvas: &mut Canvas,
    route: &Route,
    a: &End,
    b: &End,
    style: &Style,
    tail: Head,
    head: Head,
    color: Rgb,
    background: Rgb,
) -> Option<Drawn> {
    let mut pts = clip(route, a, b)?;
    let last = pts.len() - 1;
    let (start, end) = (pts[0], pts[last]);
    let (after_start, before_end) = (pts[1], pts[last - 1]);
    pts[last] = end.toward(before_end, head.len());
    pts[0] = start.toward(after_start, tail.len());
    canvas.curve(&pts, style);
    canvas.head(head, end, before_end, color, background);
    canvas.head(tail, start, after_start, color, background);
    Some(Drawn {
        points: pts,
        start,
        end,
    })
}

/// Bod ve vzdálenosti `by` od `from` směrem k `to`, posunutý kolmo o `side` (popisky u konců).
pub(super) fn beside(from: Pt, to: Pt, by: f32, side: f32) -> Pt {
    let p = from.toward(to, by);
    let d = from.dist(to).max(1e-3);
    let (ux, uy) = ((to.x - from.x) / d, (to.y - from.y) / d);
    Pt::new(p.x - uy * side, p.y + ux * side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_is_clipped_to_both_boxes() {
        let a = End {
            center: Pt::new(0.0, 0.0),
            w: 40.0,
            h: 20.0,
            outline: Outline::Box,
        };
        let b = End {
            center: Pt::new(0.0, 100.0),
            ..a
        };
        let route = Route {
            points: vec![a.center, b.center],
            label: None,
        };
        let pts = clip(&route, &a, &b).expect("trasa");
        assert!((pts[0].y - 10.0).abs() < 1e-3);
        assert!((pts[1].y - 90.0).abs() < 1e-3);
    }

    #[test]
    fn beside_offsets_perpendicular() {
        let p = beside(Pt::new(0.0, 0.0), Pt::new(10.0, 0.0), 4.0, 5.0);
        assert!((p.x - 4.0).abs() < 1e-3 && (p.y - 5.0).abs() < 1e-3);
    }
}
