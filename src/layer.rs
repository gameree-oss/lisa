//! Pixels, and what can be done to them.

use rayon::prelude::*;

use crate::color::Color;
use crate::scene::Blend;

/// A part of the canvas, in pixels. The end isn't included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Area {
    pub fn w(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    pub fn h(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    pub fn empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn and(&self, o: &Area) -> Area {
        Area {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    pub fn with(&self, o: &Area) -> Area {
        Area {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn grow(&self, by: f32) -> Area {
        let by = by.ceil().clamp(0.0, 1e6) as i32;
        Area {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
        }
    }
}

/// Red, green, blue and alpha. The colors are already multiplied by alpha.
pub type Pixel = [f32; 4];

#[derive(Clone, Debug)]
pub struct Layer {
    pub area: Area,
    pub pixels: Vec<Pixel>,
}

pub enum How {
    Over(Blend),
    /// Only where there's something already.
    Inside(Blend),
    Cut,
    Mask,
}

impl Layer {
    pub fn new(area: Area) -> Layer {
        Layer {
            area,
            pixels: vec![[0.0; 4]; area.w() * area.h()],
        }
    }

    /// The same picture in another area. What's outside of it is lost.
    pub fn moved_to(&self, area: Area) -> Layer {
        let mut layer = Layer::new(area);
        let both = area.and(&self.area);
        if both.empty() {
            return layer;
        }
        for y in both.y0..both.y1 {
            let from = self.index(both.x0, y);
            let to = layer.index(both.x0, y);
            layer.pixels[to..to + both.w()].copy_from_slice(&self.pixels[from..from + both.w()]);
        }
        layer
    }

    pub fn index(&self, x: i32, y: i32) -> usize {
        (y - self.area.y0) as usize * self.area.w() + (x - self.area.x0) as usize
    }

    pub fn get(&self, x: i32, y: i32) -> Pixel {
        let a = &self.area;
        if x < a.x0 || y < a.y0 || x >= a.x1 || y >= a.y1 {
            return [0.0; 4];
        }
        self.pixels[self.index(x, y)]
    }

    /// Changes every pixel, knowing where it is.
    pub fn each(&mut self, f: impl Fn(i32, i32, &mut Pixel) + Sync) {
        let (area, w) = (self.area, self.area.w().max(1));
        self.pixels
            .par_chunks_mut(w)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, pixel) in row.iter_mut().enumerate() {
                    f(area.x0 + x as i32, area.y0 + y as i32, pixel);
                }
            });
    }

    pub fn alpha(&self) -> Vec<f32> {
        self.pixels.par_iter().map(|p| p[3]).collect()
    }

    /// The part that isn't empty.
    pub fn bounds(&self) -> Option<Area> {
        let mut found: Option<Area> = None;
        let w = self.area.w().max(1);
        for (y, row) in self.pixels.chunks(w).enumerate() {
            let seen = |p: &Pixel| p[3] > 0.02;
            let (Some(a), Some(b)) = (row.iter().position(seen), row.iter().rposition(seen)) else {
                continue;
            };
            let (x, y) = (self.area.x0, self.area.y0 + y as i32);
            let line = Area {
                x0: x + a as i32,
                y0: y,
                x1: x + b as i32 + 1,
                y1: y + 1,
            };
            found = Some(found.map_or(line, |f| f.with(&line)));
        }
        found
    }

    pub fn put(&mut self, top: &Layer, how: &How) {
        if let How::Over(_) = how
            && self.area.with(&top.area) != self.area
        {
            *self = self.moved_to(self.area.with(&top.area));
        }
        if let How::Mask = how {
            self.each(|x, y, p| *p = p.map(|v| v * top.get(x, y)[3]));
            return;
        }
        let both = self.area.and(&top.area);
        if both.empty() {
            return;
        }
        let (area, w) = (self.area, self.area.w());
        let rows = self.pixels.par_chunks_mut(w).enumerate();
        rows.for_each(|(row, pixels)| {
            let y = area.y0 + row as i32;
            if y < both.y0 || y >= both.y1 {
                return;
            }
            let from = top.index(both.x0, y);
            let to = (both.x0 - area.x0) as usize;
            let above = &top.pixels[from..from + both.w()];
            for (under, above) in pixels[to..to + both.w()].iter_mut().zip(above) {
                match how {
                    How::Over(blend) => *under = over(*under, *above, *blend, false),
                    How::Inside(blend) => *under = over(*under, *above, *blend, true),
                    How::Cut => *under = under.map(|v| v * (1.0 - above[3])),
                    How::Mask => unreachable!("handled above"),
                }
            }
        });
    }
}

pub fn premultiply(c: Color) -> Pixel {
    [c.r * c.a, c.g * c.a, c.b * c.a, c.a]
}

pub fn over(under: Pixel, above: Pixel, blend: Blend, inside: bool) -> Pixel {
    let (ua, aa) = (under[3], above[3]);
    if aa <= 0.0 || (inside && ua <= 0.0) {
        return under;
    }
    if blend == Blend::Normal && !inside {
        return std::array::from_fn(|i| above[i] + under[i] * (1.0 - aa));
    }
    let mut out = [0.0; 4];
    for i in 0..3 {
        let (u, a) = (under[i] / ua.max(1e-6), above[i] / aa);
        let mixed = if ua > 0.0 { mix(blend, u, a) } else { a };
        let alone = if inside { 0.0 } else { (1.0 - ua) * above[i] };
        out[i] = alone + ua * aa * mixed + (1.0 - aa) * under[i];
    }
    out[3] = if inside { ua } else { aa + ua * (1.0 - aa) };
    out
}

fn mix(blend: Blend, u: f32, a: f32) -> f32 {
    let hard = |u: f32, a: f32| {
        if a <= 0.5 {
            2.0 * u * a
        } else {
            1.0 - 2.0 * (1.0 - u) * (1.0 - a)
        }
    };
    match blend {
        Blend::Normal => a,
        Blend::Multiply => u * a,
        Blend::Screen => u + a - u * a,
        Blend::Overlay => hard(a, u),
        Blend::HardLight => hard(u, a),
        Blend::SoftLight => {
            if a <= 0.5 {
                u - (1.0 - 2.0 * a) * u * (1.0 - u)
            } else {
                let d = if u <= 0.25 {
                    ((16.0 * u - 12.0) * u + 4.0) * u
                } else {
                    u.sqrt()
                };
                u + (2.0 * a - 1.0) * (d - u)
            }
        }
        Blend::Add => (u + a).min(1.0),
        Blend::Darken => u.min(a),
        Blend::Lighten => u.max(a),
        Blend::Dodge if u <= 0.0 => 0.0,
        Blend::Dodge if a >= 1.0 => 1.0,
        Blend::Dodge => (u / (1.0 - a)).min(1.0),
        Blend::Burn if u >= 1.0 => 1.0,
        Blend::Burn if a <= 0.0 => 0.0,
        Blend::Burn => 1.0 - ((1.0 - u) / a).min(1.0),
        Blend::Difference => (u - a).abs(),
    }
}

/// Blurs one channel. Three box blurs in a row look the same as a real Gaussian.
pub fn blur(plane: &mut Vec<f32>, w: usize, h: usize, sigma: f32) {
    if sigma < 0.2 || w == 0 || h == 0 {
        return;
    }
    // Rows, then the picture turned on its side, because memory is quicker in rows.
    plane.par_chunks_mut(w).for_each(|row| blur_row(row, sigma));
    let mut side = turned(plane, w, h);
    side.par_chunks_mut(h).for_each(|row| blur_row(row, sigma));
    *plane = turned(&side, h, w);
}

fn blur_row(row: &mut [f32], sigma: f32) {
    let mut out = vec![0.0; row.len()];
    // The width three boxes need to spread as far, which needn't be whole.
    let radius = ((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0;
    let whole = radius.floor() as usize;
    let part = radius - radius.floor();
    let size = 2.0 * radius + 1.0;
    let n = row.len();
    for _ in 0..3 {
        let get = |i: isize| {
            if i >= 0 && (i as usize) < n {
                row[i as usize]
            } else {
                0.0
            }
        };
        let r = whole as isize;
        let mut sum: f64 = (-r..=r).map(|i| f64::from(get(i))).sum();
        for (i, out) in out.iter_mut().enumerate() {
            let i = i as isize;
            let edges = part * (get(i - r - 1) + get(i + r + 1));
            *out = ((sum as f32 + edges) / size).max(0.0);
            sum += f64::from(get(i + r + 1)) - f64::from(get(i - r));
        }
        row.copy_from_slice(&out);
    }
}

fn turned(plane: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0; plane.len()];
    out.par_chunks_mut(h).enumerate().for_each(|(x, column)| {
        for (y, v) in column.iter_mut().enumerate() {
            *v = plane[y * w + x];
        }
    });
    out
}

/// How far every pixel is from the edge. Below zero is inside.
pub fn distances(alpha: &[f32], w: usize, h: usize) -> Vec<f32> {
    const FAR: f32 = 1e12;
    // Half covered pixels sit on the edge, so they give the distances their smoothness.
    let squared = |inside: bool| {
        let start = alpha.par_iter().map(|&a| {
            let a = if inside { 1.0 - a } else { a };
            if a >= 0.999 {
                0.0
            } else if a <= 0.001 {
                FAR
            } else {
                (0.5 - a).max(0.0).powi(2)
            }
        });
        let mut grid: Vec<f32> = start.collect();
        grid.par_chunks_mut(w).for_each(nearest);
        let mut grid = turned(&grid, w, h);
        grid.par_chunks_mut(h).for_each(nearest);
        turned(&grid, h, w)
    };
    let (outside, inside) = (squared(false), squared(true));
    outside
        .par_iter()
        .zip(&inside)
        .map(|(o, i)| o.sqrt() - i.sqrt())
        .collect()
}

/// Squared distances along one row (Felzenszwalb and Huttenlocher).
fn nearest(row: &mut [f32]) {
    let f: Vec<f64> = row.iter().map(|v| f64::from(*v)).collect();
    let n = f.len();
    let mut v = vec![0usize; n];
    let mut z = vec![0f64; n + 1];
    let mut k = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    let sq = |i: usize| (i * i) as f64;
    for q in 1..n {
        loop {
            let r = v[k];
            let s = ((f[q] + sq(q)) - (f[r] + sq(r))) / (2.0 * (q - r) as f64);
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f64::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, out) in row.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let r = v[k];
        *out = ((q as f64 - r as f64).powi(2) + f[r]) as f32;
    }
}
