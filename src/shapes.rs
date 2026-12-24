//! Outlines of the shapes, around their own center unless they're made of points.

use crate::space::V3;
use tiny_skia::{Path, PathBuilder, Rect, Transform};

pub type Point = (f32, f32);

/// A point on a circle. 0 degrees is right and 90 is down.
pub fn polar(angle: f32, r: f32) -> Point {
    let (sin, cos) = angle.to_radians().sin_cos();
    (cos * r, sin * r)
}

pub fn ellipse(rx: f32, ry: f32) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_ltrb(-rx, -ry, rx, ry)?)
}

/// Has to be filled with the even-odd rule.
pub fn ring(outer: f32, inner: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.push_path(&ellipse(outer, outer)?);
    pb.push_path(&ellipse(inner, inner)?);
    pb.finish()
}

/// Corners go top left, top right, bottom right, bottom left.
pub fn rect(w: f32, h: f32, corners: [f32; 4]) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (x, y) = (w / 2.0, h / 2.0);
    let max = x.min(y);
    let [a, b, c, d] = corners.map(|r| r.clamp(0.0, max));
    // How far a curve's handles go to look like a circle.
    let k = 1.0 - 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(-x + a, -y);
    pb.line_to(x - b, -y);
    pb.cubic_to(x - b * k, -y, x, -y + b * k, x, -y + b);
    pb.line_to(x, y - c);
    pb.cubic_to(x, y - c * k, x - c * k, y, x - c, y);
    pb.line_to(-x + d, y);
    pb.cubic_to(-x + d * k, y, -x, y - d * k, -x, y - d);
    pb.line_to(-x, -y + a);
    pb.cubic_to(-x, -y + a * k, -x + a * k, -y, -x + a, -y);
    pb.close();
    pb.finish()
}

pub fn line(points: &[Point]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(points.first()?.0, points[0].1);
    for p in &points[1..] {
        pb.line_to(p.0, p.1);
    }
    pb.finish()
}

/// A closed shape with straight sides, and corners cut round.
pub fn polygon(points: &[Point], round: f32) -> Option<Path> {
    let n = points.len();
    if n < 3 {
        return None;
    }
    let mut pb = PathBuilder::new();
    for i in 0..n {
        let (before, corner, after) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        // Where the corner's curve starts or ends, at most halfway along the side.
        let toward = |p: Point| {
            let (dx, dy) = (p.0 - corner.0, p.1 - corner.1);
            let length = dx.hypot(dy).max(1e-6);
            let t = (round / length).min(0.5);
            (corner.0 + dx * t, corner.1 + dy * t)
        };
        let (start, end) = (toward(before), toward(after));
        if i == 0 {
            pb.move_to(start.0, start.1);
        } else {
            pb.line_to(start.0, start.1);
        }
        if round > 0.0 {
            pb.quad_to(corner.0, corner.1, end.0, end.1);
        }
    }
    pb.close();
    pb.finish()
}

pub fn ngon(sides: usize, r: f32) -> Vec<Point> {
    let step = 360.0 / sides as f32;
    (0..sides)
        .map(|i| polar(-90.0 + step * i as f32, r))
        .collect()
}

pub fn star(tips: usize, outer: f32, inner: f32) -> Vec<Point> {
    let step = 180.0 / tips as f32;
    (0..tips * 2)
        .map(|i| {
            polar(
                -90.0 + step * i as f32,
                if i % 2 == 0 { outer } else { inner },
            )
        })
        .collect()
}

/// Part of a circle's edge, or a slice of the circle when it's closed.
pub fn arc(r: f32, from: f32, to: f32, slice: bool) -> Option<Path> {
    let steps = ((to - from).abs() / 45.0).ceil().clamp(1.0, 64.0);
    let step = (to - from) / steps;
    let handle = 4.0 / 3.0 * (step.to_radians() / 4.0).tan() * r;
    let mut pb = PathBuilder::new();
    let start = polar(from, r);
    if slice {
        pb.move_to(0.0, 0.0);
        pb.line_to(start.0, start.1);
    } else {
        pb.move_to(start.0, start.1);
    }
    for i in 0..steps as usize {
        let (a, b) = (from + step * i as f32, from + step * (i + 1) as f32);
        let (p, q) = (polar(a, r), polar(b, r));
        let (pt, qt) = (polar(a + 90.0, handle), polar(b + 90.0, handle));
        pb.cubic_to(p.0 + pt.0, p.1 + pt.1, q.0 - qt.0, q.1 - qt.1, q.0, q.1);
    }
    if slice {
        pb.close();
    }
    pb.finish()
}

/// Dots along a smooth line in space, with how thick it is at each.
pub fn along3(points: &[V3], widths: &[f32]) -> Vec<(V3, f32)> {
    let n = points.len();
    let steps = if n <= 2 { 1 } else { 5 };
    let total = (n - 1) * steps;
    let get = |i: isize| points[i.clamp(0, n as isize - 1) as usize];
    (0..=total)
        .map(|i| {
            let k = (i / steps).min(n - 2) as isize;
            let t = i as f32 / steps as f32 - k as f32;
            let (a, b, c, d) = (get(k - 1), get(k), get(k + 1), get(k + 2));
            let p = b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * (t * t)
                + (b * 3.0 - a - c * 3.0 + d) * (t * t * t);
            (p * 0.5, width(widths, i as f32 / total as f32) / 2.0)
        })
        .collect()
}

/// The width at a part of the way, going smoothly from each to the next.
fn width(widths: &[f32], t: f32) -> f32 {
    let t = t * (widths.len() - 1) as f32;
    let k = (t as usize).min(widths.len() - 1);
    let next = widths[(k + 1).min(widths.len() - 1)];
    let f = t - k as f32;
    widths[k] + (next - widths[k]) * f * f * (3.0 - 2.0 * f)
}

/// The handles of the smooth curve from each point to the next.
fn spline(points: &[Point], closed: bool) -> Vec<[Point; 4]> {
    let n = points.len() as i32;
    let get = |i: i32| {
        points[if closed {
            i.rem_euclid(n)
        } else {
            i.clamp(0, n - 1)
        } as usize]
    };
    (0..if closed { n } else { n - 1 })
        .map(|i| {
            let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
            // Handles as long as a third of the way at most, so uneven points don't make loops.
            let reach = (c.0 - b.0).hypot(c.1 - b.1) / 3.0;
            let handle = |from: Point, to: Point| {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let length = dx.hypot(dy).max(1e-6);
                let k = (length / 6.0).min(reach) / length;
                (dx * k, dy * k)
            };
            let (h1, h2) = (handle(a, c), handle(b, d));
            [b, (b.0 + h1.0, b.1 + h1.1), (c.0 - h2.0, c.1 - h2.1), c]
        })
        .collect()
}

pub fn smooth(points: &[Point], closed: bool) -> Option<Path> {
    if points.len() < 2 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].0, points[0].1);
    for [_, a, b, c] in spline(points, closed) {
        pb.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
    }
    if closed {
        pb.close();
    }
    pb.finish()
}

/// A smooth stroke that gets thicker and thinner along the way.
pub fn brush(points: &[Point], widths: &[f32]) -> Option<Path> {
    if points.len() < 2 || widths.is_empty() {
        return None;
    }
    const STEPS: usize = 20;
    let curves = spline(points, false);
    let total = curves.len() * STEPS;
    let mut dots = Vec::with_capacity(total + 1);
    for i in 0..=total {
        let k = (i / STEPS).min(curves.len() - 1);
        let t = i as f32 / STEPS as f32 - k as f32;
        let u = 1.0 - t;
        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let x = (0..4).map(|j| curves[k][j].0 * w[j]).sum::<f32>();
        let y = (0..4).map(|j| curves[k][j].1 * w[j]).sum::<f32>();
        let r = width(widths, i as f32 / total as f32) / 2.0;
        dots.push((x, y, r.max(0.01)));
    }
    // Dots with bands between them, all turning the same way so that overlaps stay filled.
    let mut pb = PathBuilder::new();
    for &(x, y, r) in &dots {
        pb.push_path(&ellipse(r, r)?.transform(Transform::from_translate(x, y))?);
    }
    for pair in dots.windows(2) {
        let [(x0, y0, r0), (x1, y1, r1)] = [pair[0], pair[1]];
        let (dx, dy) = (x1 - x0, y1 - y0);
        let length = dx.hypot(dy);
        if length < 1e-6 {
            continue;
        }
        let (nx, ny) = (-dy / length, dx / length);
        pb.move_to(x0 - nx * r0, y0 - ny * r0);
        pb.line_to(x1 - nx * r1, y1 - ny * r1);
        pb.line_to(x1 + nx * r1, y1 + ny * r1);
        pb.line_to(x0 + nx * r0, y0 + ny * r0);
        pb.close();
    }
    pb.finish()
}

/// Path data as SVG writes it.
pub fn svg(data: &str) -> Result<Path, String> {
    use svgtypes::SimplePathSegment as S;
    let mut pb = PathBuilder::new();
    for segment in svgtypes::SimplifyingPathParser::from(data) {
        match segment.map_err(|e| format!("this path can't be read: {e}"))? {
            S::MoveTo { x, y } => pb.move_to(x as f32, y as f32),
            S::LineTo { x, y } => pb.line_to(x as f32, y as f32),
            S::Quadratic { x1, y1, x, y } => {
                pb.quad_to(x1 as f32, y1 as f32, x as f32, y as f32);
            }
            S::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => pb.cubic_to(
                x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
            ),
            S::ClosePath => pb.close(),
        }
    }
    pb.finish().ok_or_else(|| "this path is empty".into())
}
