//! Pixels to paint with, from a file or a sprite's rows.

use std::path::Path;

use crate::color::Color;

#[derive(Debug)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// The picture, and then half its size again and again, for when it's drawn small.
    levels: Vec<Level>,
    /// Keep hard edges between pixels.
    sharp: bool,
}

#[derive(Debug)]
struct Level {
    width: usize,
    height: usize,
    pixels: Vec<Color>,
}

/// Larger ones are made smaller, since a canvas can't show more anyway.
const MAX_SIDE: u32 = 4096;

impl Picture {
    pub fn new(width: usize, height: usize, pixels: Vec<Color>, sharp: bool) -> Picture {
        let mut levels = vec![Level {
            width,
            height,
            pixels,
        }];
        while !sharp && levels.last().is_some_and(|l| l.width.min(l.height) > 1) {
            let next = levels[levels.len() - 1].half();
            levels.push(next);
        }
        Picture {
            width,
            height,
            levels,
            sharp,
        }
    }

    /// `cutout` clears a plain background, and says how different its colors can be.
    pub fn load(path: &Path, cutout: Option<f32>) -> Result<Picture, String> {
        let mut image = image::open(path).map_err(|e| e.to_string())?;
        if image.width().max(image.height()) > MAX_SIDE {
            image = image.thumbnail(MAX_SIDE, MAX_SIDE);
        }
        let image = image.to_rgba8();
        let (w, h) = (image.width() as usize, image.height() as usize);
        let mut pixels: Vec<Color> = image
            .pixels()
            .map(|p| {
                let [r, g, b, a] = p.0.map(|v| f32::from(v) / 255.0);
                Color::new(r, g, b, a)
            })
            .collect();
        if let Some(room) = cutout {
            cut_out(&mut pixels, w, h, room);
        }
        Ok(Picture::new(w, h, pixels, false))
    }

    /// The color at a place from 0 to 1. `step` is how far it is to the next pixel drawn.
    pub fn at(&self, u: f32, v: f32, step: f32) -> Color {
        let skipped = (step * self.width as f32).max(1.0).log2().round() as usize;
        let level = &self.levels[skipped.min(self.levels.len() - 1)];
        let (x, y) = (u * level.width as f32, v * level.height as f32);
        if self.sharp {
            level.get(x, y)
        } else {
            level.between(x - 0.5, y - 0.5)
        }
    }
}

impl Level {
    fn get(&self, x: f32, y: f32) -> Color {
        let x = (x.max(0.0) as usize).min(self.width - 1);
        let y = (y.max(0.0) as usize).min(self.height - 1);
        self.pixels[y * self.width + x]
    }

    fn between(&self, x: f32, y: f32) -> Color {
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let at = |dx: f32, dy: f32| self.get(x.floor() + dx, y.floor() + dy);
        average([
            (at(0.0, 0.0), (1.0 - fx) * (1.0 - fy)),
            (at(1.0, 0.0), fx * (1.0 - fy)),
            (at(0.0, 1.0), (1.0 - fx) * fy),
            (at(1.0, 1.0), fx * fy),
        ])
    }

    fn half(&self) -> Level {
        let (width, height) = (self.width.div_ceil(2), self.height.div_ceil(2));
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let at = |dx: usize, dy: usize| {
                    (self.get((x * 2 + dx) as f32, (y * 2 + dy) as f32), 0.25)
                };
                pixels.push(average([at(0, 0), at(1, 0), at(0, 1), at(1, 1)]));
            }
        }
        Level {
            width,
            height,
            pixels,
        }
    }
}

/// Clear pixels don't count, or their hidden color would show at edges.
fn average(all: [(Color, f32); 4]) -> Color {
    let mut sum = [0.0; 4];
    for (c, w) in all {
        for (s, v) in sum.iter_mut().zip([c.r * c.a, c.g * c.a, c.b * c.a, c.a]) {
            *s += v * w;
        }
    }
    let a = sum[3].max(1e-6);
    Color::new(sum[0] / a, sum[1] / a, sum[2] / a, sum[3])
}

/// Goes in from the edges, as long as the color stays close to the background's.
fn cut_out(pixels: &mut [Color], w: usize, h: usize, room: f32) {
    let corners = [0, w - 1, (h - 1) * w, h * w - 1].map(|i| pixels[i]);
    let far = |a: Color, b: Color| {
        let (a, b) = (a.lab(), b.lab());
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    };
    // The corner that's most like the others.
    let odd = |c: &Color| corners.iter().map(|o| far(*c, *o)).sum::<f32>();
    let Some(back) = corners.into_iter().min_by(|a, b| odd(a).total_cmp(&odd(b))) else {
        return;
    };
    let top = (0..w).chain((h - 1) * w..h * w);
    let sides = (0..h).flat_map(|y| [y * w, y * w + w - 1]);
    let mut todo: Vec<usize> = top.chain(sides).collect();
    let mut seen = vec![false; pixels.len()];
    while let Some(i) = todo.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let off = far(pixels[i], back) / room.max(1e-3);
        if off > 2.0 {
            continue;
        }
        // Pixels at the edge are a mix of both, so they only get partly clear.
        let keep = (off - 1.0).clamp(0.0, 1.0);
        let p = pixels[i];
        let clean = |v: f32, b: f32| ((v - b * (1.0 - keep)) / keep.max(0.05)).clamp(0.0, 1.0);
        pixels[i] = Color::new(
            clean(p.r, back.r),
            clean(p.g, back.g),
            clean(p.b, back.b),
            p.a * keep,
        );
        if off > 1.0 {
            continue;
        }
        let (x, y) = (i % w, i / w);
        todo.extend((x > 0).then(|| i - 1));
        todo.extend((x + 1 < w).then_some(i + 1));
        todo.extend((y > 0).then(|| i - w));
        todo.extend((y + 1 < h).then_some(i + w));
    }
}

/// Saves the picture on the clipboard as a PNG.
pub fn paste(to: &Path) -> Result<(u32, u32), String> {
    if to.exists() {
        return Err(format!(
            "{} is already there. Pick another name",
            to.display()
        ));
    }
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("no clipboard: {e}"))?;
    let data = clipboard.get_image().map_err(|e| match e {
        arboard::Error::ContentNotAvailable => "there's no picture on the clipboard".into(),
        e => format!("can't read the clipboard: {e}"),
    })?;
    let (w, h) = (data.width as u32, data.height as u32);
    let image = image::RgbaImage::from_raw(w, h, data.bytes.into_owned())
        .ok_or("the picture on the clipboard is broken")?;
    image
        .save_with_format(to, image::ImageFormat::Png)
        .map_err(|e| format!("can't write {}: {e}", to.display()))?;
    Ok((w, h))
}

/// Reads a picture to put it next to another.
pub fn pixmap(path: &Path) -> Result<tiny_skia::Pixmap, String> {
    let fail = |e: String| format!("can't read {}: {e}", path.display());
    let image = image::open(path)
        .map_err(|e| fail(e.to_string()))?
        .to_rgba8();
    let mut out = tiny_skia::Pixmap::new(image.width(), image.height())
        .ok_or_else(|| fail("it's empty".into()))?;
    for (to, from) in out.pixels_mut().iter_mut().zip(image.pixels()) {
        let [r, g, b, a] = from.0;
        *to = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Ok(out)
}
