//! What can be done to a layer after it's painted.

use rayon::prelude::*;

use crate::color::Color;
use crate::layer::{Area, How, Layer, Pixel, blur, distances, over, premultiply};
use crate::paint::{Bounds, hash, noise};
use crate::scene::{Blend, Effect};
use crate::shapes::polar;

/// `scale` is how many pixels one unit is, and `clip` the area that matters.
pub fn apply(layer: Layer, effect: &Effect, scale: f32, clip: Area) -> Layer {
    let room = |by: f32| layer.area.grow(by * scale + 2.0).and(&clip);
    match effect {
        Effect::Shadow { x, y, blur, color } => {
            let reach = x.abs().max(y.abs()) + blur * 1.5;
            let mut under = silhouette(&layer, room(reach), (x * scale, y * scale), blur * scale);
            under.paint(*color, 1.0);
            under.layer.put(&layer, &How::Over(Blend::Normal));
            under.layer
        }
        Effect::Glow {
            size,
            color,
            strength,
        } => {
            let mut under = silhouette(&layer, room(size * 1.5), (0.0, 0.0), size * scale);
            // Doubled, because a blur is only half as strong at the edge.
            under.paint(*color, 2.0 * strength);
            under.layer.put(&layer, &How::Over(Blend::Normal));
            under.layer
        }
        Effect::InnerShadow { x, y, blur, color } => {
            inner(layer, (x * scale, y * scale), blur * scale, *color, 1.0)
        }
        Effect::InnerGlow {
            size,
            color,
            strength,
        } => inner(layer, (0.0, 0.0), size * scale, *color, 2.0 * strength),
        Effect::Outline { width, paint } => {
            let area = room(*width);
            let mut out = layer.moved_to(area);
            let far = distances(&solid(&out), area.w(), area.h());
            let bounds = Bounds {
                x: area.x0 as f32 + 2.0,
                y: area.y0 as f32 + 2.0,
                w: area.w() as f32 - 4.0,
                h: area.h() as f32 - 4.0,
            };
            let w = area.w();
            out.each(|x, y, p| {
                let i = (y - area.y0) as usize * w + (x - area.x0) as usize;
                // Only around the shape, so that it doesn't show through glass.
                let around = (far[i] + 1.5).clamp(0.0, 1.0);
                let cover = (width * scale - far[i] + 0.5).clamp(0.0, 1.0) * around;
                if cover > 0.0 && p[3] < 1.0 {
                    let color = paint.at(x as f32 + 0.5, y as f32 + 0.5, bounds, 1.0);
                    let under = premultiply(color).map(|v| v * cover);
                    *p = over(under, *p, Blend::Normal, false);
                }
            });
            out
        }
        Effect::Bevel {
            size,
            angle,
            strength,
            light,
            shade,
            soften,
        } => bevel(
            layer,
            size * scale,
            *angle,
            *strength,
            [*light, *shade],
            *soften,
        ),
        Effect::Extrude { x, y, color, to } => extrude(
            &layer,
            room(x.abs().max(y.abs())),
            (x * scale, y * scale),
            [*color, *to],
        ),
        Effect::Blur { size } => {
            let mut out = layer.moved_to(room(size * 1.5));
            let (w, h) = (out.area.w(), out.area.h());
            let planes: Vec<Vec<f32>> = (0..4)
                .into_par_iter()
                .map(|c| {
                    let mut plane: Vec<f32> = out.pixels.iter().map(|p| p[c]).collect();
                    blur(&mut plane, w, h, size * scale / 2.0);
                    plane
                })
                .collect();
            for (i, p) in out.pixels.iter_mut().enumerate() {
                *p = std::array::from_fn(|c| planes[c][i]);
            }
            out
        }
        Effect::Grain { amount, size, seed } => {
            let mut out = layer;
            let size = size * scale;
            out.each(|x, y, p| {
                let cell = |v: i32| (v as f32 / size).floor() as i32;
                let by = (hash(cell(x), cell(y), *seed) - 0.5) * amount;
                for i in 0..3 {
                    p[i] = (p[i] + by * p[3]).clamp(0.0, p[3]);
                }
            });
            out
        }
        Effect::Roughen { amount, size, seed } => {
            let mut out = Layer::new(room(*amount));
            let (size, amount) = (size * scale, amount * scale * 2.0);
            out.each(|x, y, p| {
                let (fx, fy) = (x as f32, y as f32);
                let by = |seed| {
                    let n = noise(fx / size, fy / size, seed);
                    (n + noise(fx / size * 2.0, fy / size * 2.0, seed) * 0.5) * amount
                };
                *p = between(&layer, fx + by(*seed), fy + by(seed.wrapping_add(7)));
            });
            out
        }
        Effect::Pixelate { size } => {
            let size = (size * scale).round().max(1.0) as i32;
            let mut out = Layer::new(room(size as f32 / scale));
            out.each(|x, y, p| {
                let (x, y) = (x.div_euclid(size) * size, y.div_euclid(size) * size);
                let mut sum = [0.0; 4];
                for dy in 0..size {
                    for dx in 0..size {
                        let q = layer.get(x + dx, y + dy);
                        sum = std::array::from_fn(|i| sum[i] + q[i]);
                    }
                }
                *p = sum.map(|v| v / (size * size) as f32);
            });
            out
        }
        Effect::Tint { color, amount } => {
            let mut out = layer;
            let tint = premultiply(color.alpha(color.a * amount));
            out.each(|_, _, p| *p = over(*p, tint, Blend::Normal, true));
            out
        }
        Effect::Adjust {
            brightness,
            contrast,
            saturation,
            hue,
        } => {
            let mut out = layer;
            out.each(|_, _, p| {
                if p[3] <= 0.0 {
                    return;
                }
                let a = p[3];
                let level =
                    |v: f32| ((v / a - 0.5) * (1.0 + contrast) + 0.5 + brightness).clamp(0.0, 1.0);
                let color = Color::new(level(p[0]), level(p[1]), level(p[2]), a);
                *p = premultiply(color.saturate(*saturation).turn_hue(*hue));
            });
            out
        }
    }
}

struct Silhouette {
    layer: Layer,
    alpha: Vec<f32>,
}

impl Silhouette {
    fn paint(&mut self, color: Color, strength: f32) {
        let pixels = self.layer.pixels.par_iter_mut().zip(&self.alpha);
        pixels.for_each(|(p, a)| {
            *p = premultiply(color.alpha(color.a * (a * strength).clamp(0.0, 1.0)));
        });
    }
}

fn silhouette(layer: &Layer, area: Area, by: (f32, f32), size: f32) -> Silhouette {
    let mut moved = Layer::new(area);
    moved.each(|x, y, p| p[3] = between(layer, x as f32 - by.0, y as f32 - by.1)[3]);
    let mut alpha = moved.alpha();
    blur(&mut alpha, area.w(), area.h(), size / 2.0);
    Silhouette {
        layer: moved,
        alpha,
    }
}

/// Paints the blurred outside onto the inside.
fn inner(mut layer: Layer, by: (f32, f32), size: f32, color: Color, strength: f32) -> Layer {
    let area = layer
        .area
        .grow(size * 1.5 + by.0.abs().max(by.1.abs()) + 2.0);
    let mut shape = silhouette(&layer, area, by, size);
    for a in &mut shape.alpha {
        *a = 1.0 - *a;
    }
    shape.paint(color, strength);
    layer.put(&shape.layer, &How::Inside(Blend::Normal));
    layer
}

/// The alpha as if nothing was see-through, so that only real edges count as edges.
fn solid(layer: &Layer) -> Vec<f32> {
    let mut out = layer.clone();
    out.each(|x, y, p| {
        if p[3] <= 0.0 || p[3] >= 1.0 {
            return;
        }
        let near = (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (dx, dy)));
        let most = near
            .map(|(dx, dy)| layer.get(x + dx, y + dy)[3])
            .fold(0.0, f32::max);
        if most > 0.15 {
            p[3] /= most;
        }
    });
    out.alpha()
}

/// A pixel that doesn't have to sit on the grid.
fn between(layer: &Layer, x: f32, y: f32) -> Pixel {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ix, iy) = (ix as i32, iy as i32);
    if fx == 0.0 && fy == 0.0 {
        return layer.get(ix, iy);
    }
    let [a, b] = [layer.get(ix, iy), layer.get(ix + 1, iy)];
    let [c, d] = [layer.get(ix, iy + 1), layer.get(ix + 1, iy + 1)];
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fy
    })
}

/// Rounds the edges as if the shape had a thickness, and lights them.
fn bevel(
    layer: Layer,
    size: f32,
    angle: f32,
    strength: f32,
    [light, shade]: [Color; 2],
    soften: f32,
) -> Layer {
    let area = layer.area.grow(2.0);
    let (w, h) = (area.w(), area.h());
    let mut out = layer.moved_to(area);
    let mut height: Vec<f32> = distances(&solid(&out), w, h)
        .into_par_iter()
        .map(|d| {
            let t = (-d / size).clamp(0.0, 1.0);
            size * (1.0 - (1.0 - t).powi(2)).sqrt()
        })
        .collect();
    blur(&mut height, w, h, (size * soften * 0.5).max(0.7));

    let up = 40f32.to_radians();
    let (lx, ly) = polar(angle, up.cos());
    let flat = up.sin();
    let at = |x: i32, y: i32| {
        let x = (x - area.x0).clamp(0, w as i32 - 1) as usize;
        let y = (y - area.y0).clamp(0, h as i32 - 1) as usize;
        height[y * w + x]
    };
    out.each(|x, y, p| {
        if p[3] <= 0.0 {
            return;
        }
        let dx = (at(x - 1, y) - at(x + 1, y)) / 2.0;
        let dy = (at(x, y - 1) - at(x, y + 1)) / 2.0;
        let facing = (dx * lx + dy * ly + flat) / (dx * dx + dy * dy + 1.0).sqrt() - flat;
        let (color, amount, blend) = if facing > 0.0 {
            (light, facing / (1.0 - flat), Blend::Screen)
        } else {
            (shade, -facing / (1.0 + flat), Blend::Multiply)
        };
        let alpha = (color.a * amount * strength).clamp(0.0, 1.0);
        *p = over(*p, premultiply(color.alpha(alpha)), blend, true);
    });
    out
}

/// Drags the shape along a line, to give it a side.
fn extrude(layer: &Layer, area: Area, by: (f32, f32), [near, far]: [Color; 2]) -> Layer {
    let steps = by.0.hypot(by.1).ceil().clamp(1.0, 4096.0);
    let mut out = Layer::new(area);
    out.each(|x, y, p| {
        let (mut cover, mut depth) = (0.0f32, 0.0);
        for i in 0..=steps as usize {
            let t = i as f32 / steps;
            let a = between(layer, x as f32 - by.0 * t, y as f32 - by.1 * t)[3];
            if a > cover {
                (cover, depth) = (a, t);
            }
            if cover > 0.996 {
                break;
            }
        }
        if cover > 0.0 {
            let color = near.mix(far, depth);
            *p = premultiply(color.alpha(color.a * cover));
        }
    });
    out.put(layer, &How::Over(Blend::Normal));
    out
}
