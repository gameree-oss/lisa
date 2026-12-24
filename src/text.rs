//! Turns text into outlines, with the fonts on this computer.

use std::sync::OnceLock;

use fontdb::{Database, Family, Query, Stretch, Style, Weight};
use rustybuzz::ttf_parser::{OutlineBuilder, Tag};
use rustybuzz::{Face, UnicodeBuffer, Variation};
use tiny_skia::{Path, PathBuilder};

pub struct Text<'a> {
    pub text: &'a str,
    pub font: Option<&'a str>,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub spacing: f32,
    pub line_height: f32,
    /// -1 is left, 0 is center and 1 is right.
    pub align: f32,
}

pub fn fonts() -> &'static Database {
    static FONTS: OnceLock<Database> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        db
    })
}

pub fn families() -> Vec<String> {
    let mut names: Vec<String> = fonts()
        .faces()
        .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The outline, with the capitals centered around the origin.
pub fn outline(text: &Text) -> Result<Option<Path>, String> {
    let db = fonts();
    let mut families: Vec<Family> = Vec::new();
    match text.font {
        Some(name) => families.push(Family::Name(name)),
        None => families.extend(
            [
                "Inter",
                "Noto Sans",
                "DejaVu Sans",
                "Segoe UI",
                "Helvetica Neue",
                "Arial",
            ]
            .map(Family::Name),
        ),
    }
    let query = Query {
        families: &families,
        weight: Weight(text.weight),
        stretch: Stretch::Normal,
        style: if text.italic {
            Style::Italic
        } else {
            Style::Normal
        },
    };
    let id = match db.query(&query) {
        Some(id) => id,
        None => match (text.font, db.faces().next()) {
            // Another computer has other fonts, and the picture is still worth drawing.
            (Some(name), _) => {
                let known = families_like(name);
                eprintln!(
                    "note: this computer has no font called \"{name}\"{known}. Using another one, `lisa fonts` lists them"
                );
                return outline(&Text {
                    font: None,
                    ..*text
                });
            }
            (None, Some(face)) => face.id,
            (None, None) => return Err("there are no fonts on this computer".into()),
        },
    };
    db.with_face_data(id, |data, index| {
        let mut face = Face::from_slice(data, index).ok_or("this font can't be read")?;
        face.set_variations(&[Variation {
            tag: Tag::from_bytes(b"wght"),
            value: f32::from(text.weight),
        }]);
        Ok(shape(&face, text))
    })
    .unwrap_or_else(|| Err("this font can't be read".into()))
}

fn families_like(name: &str) -> String {
    let known = families();
    crate::error::suggest(name, known.iter().map(String::as_str))
}

fn shape(face: &Face, text: &Text) -> Option<Path> {
    let scale = text.size / face.units_per_em() as f32;
    let cap = face
        .capital_height()
        .filter(|h| *h > 0)
        .map_or(text.size * 0.7, |h| f32::from(h) * scale);
    let lines: Vec<&str> = text.text.split('\n').collect();
    let step = text.size * text.line_height;
    let mut pen = Pen {
        pb: PathBuilder::new(),
        x: 0.0,
        y: cap / 2.0 - step * (lines.len() - 1) as f32 / 2.0,
        scale,
    };
    for line in lines {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(line);
        let glyphs = rustybuzz::shape(face, &[], buffer);
        let count = glyphs.len() as f32;
        let advances: i32 = glyphs.glyph_positions().iter().map(|p| p.x_advance).sum();
        let width = advances as f32 * scale + text.spacing * (count - 1.0).max(0.0);
        let mut x = -width / 2.0 * (text.align + 1.0);
        for (info, at) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
            let baseline = pen.y;
            pen.x = x + at.x_offset as f32 * scale;
            pen.y -= at.y_offset as f32 * scale;
            let id = rustybuzz::ttf_parser::GlyphId(info.glyph_id as u16);
            face.outline_glyph(id, &mut pen);
            pen.y = baseline;
            x += at.x_advance as f32 * scale + text.spacing;
        }
        pen.y += step;
    }
    pen.pb.finish()
}

struct Pen {
    pb: PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}

impl Pen {
    /// Fonts have y going up.
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.pb.move_to(p.0, p.1);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.pb.line_to(p.0, p.1);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, p) = (self.at(x1, y1), self.at(x, y));
        self.pb.quad_to(a.0, a.1, p.0, p.1);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.pb.cubic_to(a.0, a.1, b.0, b.1, p.0, p.1);
    }

    fn close(&mut self) {
        self.pb.close();
    }
}
