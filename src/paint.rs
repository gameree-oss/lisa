//! What shapes are filled with.

use std::sync::Arc;

use crate::color::Color;
use crate::shapes::polar;

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Color),
    /// Along an angle, across the whole shape.
    Linear {
        stops: Vec<(f32, Color)>,
        angle: f32,
    },
    /// Out from a point. -1 and 1 are the shape's edges.
    Radial {
        stops: Vec<(f32, Color)>,
        at: (f32, f32),
        r: f32,
    },
    /// Around a point, like a clock's hand.
    Conic {
        stops: Vec<(f32, Color)>,
        at: (f32, f32),
        angle: f32,
    },
    Noise {
        a: Color,
        b: Color,
        /// How big the blotches are, across and down.
        size: (f32, f32),
        detail: u32,
        contrast: f32,
        seed: u32,
    },
    Stripes {
        a: Color,
        b: Color,
        width: f32,
        angle: f32,
    },
    Dots {
        a: Color,
        b: Color,
        r: f32,
        gap: f32,
    },
    Checker {
        a: Color,
        b: Color,
        size: f32,
    },
    /// Stretched over the shape.
    Picture(Arc<Picture>),
}

/// Pixels to paint with, from a file or a sprite's rows.
#[derive(Debug)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color>,
    /// Keep hard edges between pixels.
    pub sharp: bool,
}

/// The shape's bounds, in its own coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Paint {
    /// The color at a point. `px` is how big a pixel is there, to keep edges smooth.
    pub fn at(&self, x: f32, y: f32, b: Bounds, px: f32) -> Color {
        // From -1 to 1 across the shape.
        let u = (x - b.x) / b.w.max(1e-6) * 2.0 - 1.0;
        let v = (y - b.y) / b.h.max(1e-6) * 2.0 - 1.0;
        match self {
            Paint::Solid(color) => *color,
            Paint::Linear { stops, angle } => {
                let (dx, dy) = polar(*angle, 1.0);
                // So that the first and last colors land exactly on the corners.
                let (w, h) = (b.w / 2.0, b.h / 2.0);
                let reach = (dx * w).abs() + (dy * h).abs();
                let t = (u * w * dx + v * h * dy) / reach.max(1e-6);
                along(stops, t / 2.0 + 0.5)
            }
            Paint::Radial { stops, at, r } => along(stops, (u - at.0).hypot(v - at.1) / r),
            Paint::Conic { stops, at, angle } => {
                let turn = (v - at.1).atan2(u - at.0).to_degrees() - angle;
                along(stops, (turn / 360.0).rem_euclid(1.0))
            }
            Paint::Noise {
                a,
                b,
                size,
                detail,
                contrast,
                seed,
            } => {
                let n = fractal(x / size.0, y / size.1, *detail, *seed);
                a.mix(*b, (n * contrast + 0.5).clamp(0.0, 1.0))
            }
            Paint::Stripes { a, b, width, angle } => {
                let (dx, dy) = polar(*angle, 1.0);
                let t = ((x * dx + y * dy) / (width * 2.0)).rem_euclid(1.0) * width * 2.0;
                // The distance to the nearest edge between two stripes.
                let d = if t < *width {
                    -t.min(width - t)
                } else {
                    (t - width).min(width * 2.0 - t)
                };
                a.mix(*b, (d / px + 0.5).clamp(0.0, 1.0))
            }
            Paint::Dots { a, b, r, gap } => {
                let cell = |v: f32| (v / gap).rem_euclid(1.0) * gap - gap / 2.0;
                let d = cell(x).hypot(cell(y)) - r;
                a.mix(*b, (d / px + 0.5).clamp(0.0, 1.0))
            }
            Paint::Checker { a, b, size } => {
                let odd = ((x / size).floor() + (y / size).floor()).rem_euclid(2.0) >= 1.0;
                if odd { *b } else { *a }
            }
            Paint::Picture(picture) => picture.at(u / 2.0 + 0.5, v / 2.0 + 0.5),
        }
    }
}

impl Picture {
    fn at(&self, u: f32, v: f32) -> Color {
        let (x, y) = (u * self.width as f32, v * self.height as f32);
        let get = |x: f32, y: f32| {
            let x = (x.max(0.0) as usize).min(self.width - 1);
            let y = (y.max(0.0) as usize).min(self.height - 1);
            self.pixels[y * self.width + x]
        };
        if self.sharp {
            return get(x, y);
        }
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let mut sum = [0.0; 4];
        for (dx, dy, w) in [
            (0.0, 0.0, (1.0 - fx) * (1.0 - fy)),
            (1.0, 0.0, fx * (1.0 - fy)),
            (0.0, 1.0, (1.0 - fx) * fy),
            (1.0, 1.0, fx * fy),
        ] {
            let c = get(x.floor() + dx, y.floor() + dy);
            for (s, v) in sum.iter_mut().zip([c.r * c.a, c.g * c.a, c.b * c.a, c.a]) {
                *s += v * w;
            }
        }
        let a = sum[3].max(1e-6);
        Color::new(sum[0] / a, sum[1] / a, sum[2] / a, sum[3])
    }
}

pub fn along(stops: &[(f32, Color)], t: f32) -> Color {
    let next = stops.partition_point(|(at, _)| *at <= t);
    match (next.checked_sub(1).map(|i| stops[i]), stops.get(next)) {
        (Some((from, a)), Some((to, b))) => a.mix(*b, (t - from) / (to - from).max(1e-6)),
        (Some((_, a)), None) => a,
        (None, Some((_, b))) => *b,
        (None, None) => Color::CLEAR,
    }
}

/// The same numbers always give the same result, from 0 to 1.
pub fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9e37_79b9) ^ (x as u32).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0xc2b2_ae35) ^ (y as u32).wrapping_mul(0x27d4_eb2f);
    h = (h ^ (h >> 13)).wrapping_mul(0x1656_67b1);
    h = (h ^ (h >> 16)).wrapping_mul(0x9e37_79b9);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Smooth noise, around -0.5 to 0.5.
pub fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let corner = |dx: i32, dy: i32| {
        let (gx, gy) = polar(hash(ix as i32 + dx, iy as i32 + dy, seed) * 360.0, 1.0);
        gx * (fx - dx as f32) + gy * (fy - dy as f32)
    };
    let ease = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (sx, sy) = (ease(fx), ease(fy));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    (top + (bottom - top) * sy) * 0.7
}

fn fractal(x: f32, y: f32, detail: u32, seed: u32) -> f32 {
    let (mut sum, mut size, mut strength) = (0.0, 1.0, 1.0);
    for i in 0..detail.clamp(1, 8) {
        sum += noise(x * size, y * size, seed.wrapping_add(i)) * strength;
        size *= 2.0;
        strength *= 0.5;
    }
    sum
}
