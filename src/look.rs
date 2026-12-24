//! Ways of looking at a picture that make mistakes easy to see.

use tiny_skia::{
    FillRule, Paint, Pixmap, PixmapPaint, PremultipliedColorU8, Rect, Stroke, Transform,
};

use crate::render::View;
use crate::shapes;
use crate::text::{Text, outline};

/// Behind clear pixels, so that both light and dark edges show.
pub fn checkered(picture: &Pixmap) -> Pixmap {
    let mut out = picture.clone();
    let w = picture.width();
    for (i, p) in out.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i as u32 % w / 16, i as u32 / w / 16);
        *p = under(*p, if (x + y) % 2 == 0 { 118 } else { 138 });
    }
    out
}

fn on(picture: &Pixmap, gray: u8) -> Pixmap {
    let mut out = picture.clone();
    for p in out.pixels_mut() {
        *p = under(*p, gray);
    }
    out
}

fn under(p: PremultipliedColorU8, gray: u8) -> PremultipliedColorU8 {
    let rest = (u16::from(gray) * u16::from(255 - p.alpha()) / 255) as u8;
    let c = |v: u8| v.saturating_add(rest);
    PremultipliedColorU8::from_rgba(c(p.red()), c(p.green()), c(p.blue()), 255).unwrap_or(p)
}

/// Without color, light and dark have to carry the picture alone.
pub fn gray(picture: &mut Pixmap) {
    for p in picture.pixels_mut() {
        let y = 0.2126 * f32::from(p.red())
            + 0.7152 * f32::from(p.green())
            + 0.0722 * f32::from(p.blue());
        let y = (y.round() as u8).min(p.alpha());
        *p = PremultipliedColorU8::from_rgba(y, y, y, p.alpha()).unwrap_or(*p);
    }
}

/// Lines with their numbers, to read places from.
pub fn grid(picture: &mut Pixmap, view: View) {
    // About ten lines, on round numbers.
    let rough = view.w.max(view.h) / 10.0;
    let power = 10f32.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .map(|k| k * power)
        .into_iter()
        .find(|s| *s >= rough)
        .unwrap_or(rough);
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let mut n = (view.x / step).ceil();
    while n * step <= view.x + view.w {
        let x = (n * step - view.x) * view.scale;
        rule(picture, &[(x, 0.0), (x, h)], n == 0.0);
        label(picture, n * step, x + 4.0, 12.0);
        n += 1.0;
    }
    let mut n = (view.y / step).ceil();
    while n * step <= view.y + view.h {
        let y = (n * step - view.y) * view.scale;
        rule(picture, &[(0.0, y), (w, y)], n == 0.0);
        label(picture, n * step, 4.0, y + 12.0);
        n += 1.0;
    }
}

fn rule(picture: &mut Pixmap, points: &[(f32, f32)], main: bool) {
    let Some(path) = shapes::line(points) else {
        return;
    };
    let mut paint = Paint::default();
    // Dark and light next to each other show on everything.
    for (color, by) in [([0, 0, 0], 0.0), ([255, 255, 255], 1.0)] {
        paint.set_color_rgba8(color[0], color[1], color[2], if main { 230 } else { 90 });
        let stroke = Stroke {
            width: if main { 2.0 } else { 1.0 },
            ..Stroke::default()
        };
        let ts = Transform::from_translate(by, by);
        picture.stroke_path(&path, &paint, &stroke, ts, None);
    }
}

fn label(picture: &mut Pixmap, value: f32, x: f32, y: f32) {
    let text = format!("{}", (value * 100.0).round() / 100.0);
    write(picture, &text, x, y);
}

fn write(picture: &mut Pixmap, text: &str, x: f32, y: f32) {
    let path = outline(&Text {
        text,
        font: None,
        size: 13.0,
        weight: 600,
        italic: false,
        spacing: 0.0,
        line_height: 1.2,
        align: -1.0,
    });
    let Ok(Some(path)) = path else { return };
    let b = path.bounds();
    let mut paint = Paint::default();
    paint.set_color_rgba8(0, 0, 0, 190);
    if let Some(back) = Rect::from_ltrb(x - 3.0, y - 8.0, x + b.right() + 4.0, y + 8.0) {
        picture.fill_rect(back, &paint, Transform::identity(), None);
    }
    paint.set_color_rgba8(255, 255, 255, 255);
    let ts = Transform::from_translate(x, y);
    picture.fill_path(&path, &paint, FillRule::Winding, ts, None);
}

/// Pictures next to each other, each with a title.
pub fn row(pictures: &[(String, Pixmap)]) -> Option<Pixmap> {
    const GAP: u32 = 16;
    const TITLE: u32 = 24;
    let w = pictures.iter().map(|(_, p)| p.width() + GAP).sum::<u32>() + GAP;
    let h = pictures.iter().map(|(_, p)| p.height()).max()? + GAP * 2 + TITLE;
    let mut out = Pixmap::new(w, h)?;
    out.fill(tiny_skia::Color::from_rgba8(60, 60, 60, 255));
    let mut x = GAP;
    for (title, picture) in pictures {
        write(&mut out, title, x as f32 + 3.0, (GAP + 6) as f32);
        paste(&mut out, picture, x, GAP + TITLE);
        x += picture.width() + GAP;
    }
    Some(out)
}

fn paste(out: &mut Pixmap, picture: &Pixmap, x: u32, y: u32) {
    let paint = PixmapPaint::default();
    let ts = Transform::identity();
    out.draw_pixmap(x as i32, y as i32, picture.as_ref(), &paint, ts, None);
}

/// The sizes an icon is really seen at, on dark and on light.
pub fn sizes(pictures: &[Pixmap]) -> Option<Pixmap> {
    let mut columns = Vec::new();
    for picture in pictures {
        let (w, h) = (picture.width(), picture.height());
        let mut both = Pixmap::new(w, h * 2)?;
        paste(&mut both, &on(picture, 24), 0, 0);
        paste(&mut both, &on(picture, 240), 0, h);
        columns.push((format!("{w}"), both));
    }
    row(&columns)
}
