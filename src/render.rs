//! Draws a picture.

use std::collections::HashMap;
use std::sync::Mutex;

use rayon::prelude::*;
use tiny_skia::{FillRule, Mask, Path, Pixmap, Stroke as Line, StrokeDash, Transform};

use crate::color::Color;
use crate::effects;
use crate::error::Pos;
use crate::layer::{Area, How, Layer, over, premultiply};
use crate::model;
use crate::paint::{Bounds, Paint};
use crate::read::built_in;
use crate::scene::{Blend, Item, Mirror, Role, Scene, Shape, Side, Stroke};

/// What to draw, in the picture's own units.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// How many pixels one unit gets.
    pub scale: f32,
}

/// A named part of the picture, and where it ended up.
#[derive(Clone, Debug)]
pub struct Part {
    pub path: String,
    pub kind: String,
    pub pos: Pos,
    pub depth: usize,
    pub bounds: Option<Bounds>,
}

impl Scene {
    pub fn whole(&self, width: f32) -> View {
        let (x, y) = if self.centered {
            (-self.width / 2.0, -self.height / 2.0)
        } else {
            (0.0, 0.0)
        };
        View {
            x,
            y,
            w: self.width,
            h: self.height,
            scale: width / self.width,
        }
    }
}

/// Everything is drawn larger and then made smaller, for clean edges and effects.
const OVERSAMPLE: f32 = 2.0;
const MAX_PIXELS: f32 = 40e6;

pub fn render(scene: &Scene, view: View) -> Result<Pixmap, String> {
    let (w, h) = (size(view.w * view.scale), size(view.h * view.scale));
    let fits = (w * h) as f32 * OVERSAMPLE * OVERSAMPLE <= MAX_PIXELS;
    let times = if fits { OVERSAMPLE } else { 1.0 };
    let view = View {
        scale: view.scale * times,
        ..view
    };
    let times = times as usize;
    let layer = draw(scene, view, (w * times, h * times), None);
    let mut pixmap = Pixmap::new(w as u32, h as u32).ok_or("the picture is too large")?;
    let share = 1.0 / (times * times) as f32;
    let bytes = pixmap.data_mut().par_chunks_mut(w * 4).enumerate();
    bytes.for_each(|(y, row)| {
        for (x, out) in row.chunks_mut(4).enumerate() {
            let mut sum = [0.0; 4];
            for dy in 0..times {
                let from = (y * times + dy) * w * times + x * times;
                for p in &layer.pixels[from..from + times] {
                    sum = std::array::from_fn(|i| sum[i] + p[i] * share);
                }
            }
            let alpha = (sum[3] * 255.0).round().clamp(0.0, 255.0);
            for i in 0..3 {
                out[i] = (sum[i] * 255.0).round().clamp(0.0, alpha) as u8;
            }
            out[3] = alpha as u8;
        }
    });
    Ok(pixmap)
}

/// All named parts, in the order they're written.
pub fn parts(scene: &Scene) -> Vec<Part> {
    let view = scene.whole(scene.width.min(512.0));
    let found = Mutex::new(HashMap::new());
    let size = (size(view.w * view.scale), size(view.h * view.scale));
    draw(scene, view, size, Some(&found));
    let found = found.into_inner().unwrap_or_default();
    let mut parts = Vec::new();
    list(&scene.items, "", 0, &found, view, &mut parts);
    parts
}

type Found = Mutex<HashMap<*const Item, Area>>;

fn list(
    items: &[Item],
    before: &str,
    depth: usize,
    found: &HashMap<*const Item, Area>,
    view: View,
    parts: &mut Vec<Part>,
) {
    for item in items {
        let mut path = before.to_owned();
        let mut depth = depth;
        if let Some(name) = &item.name {
            path = join(before, name);
            depth += 1;
            let bounds = found.get(&std::ptr::from_ref(item)).map(|a| Bounds {
                x: a.x0 as f32 / view.scale + view.x,
                y: a.y0 as f32 / view.scale + view.y,
                w: a.w() as f32 / view.scale,
                h: a.h() as f32 / view.scale,
            });
            parts.push(Part {
                path: path.clone(),
                kind: item.kind.clone(),
                pos: item.pos,
                depth: depth - 1,
                bounds,
            });
        }
        // What's inside of `coin { }` can't be told apart from the next one's.
        if item.name.is_some() || built_in(&item.kind) {
            list(&item.items, &path, depth, found, view, parts);
        }
    }
}

fn join(before: &str, name: &str) -> String {
    if before.is_empty() {
        name.to_owned()
    } else {
        format!("{before}.{name}")
    }
}

/// Hides everything except one part.
pub fn only(items: &mut Vec<Item>, wanted: &str, before: &str) {
    items.retain_mut(|item| {
        let path = match &item.name {
            Some(name) => join(before, name),
            None => before.to_owned(),
        };
        if item.name.is_some() && path == wanted {
            return true;
        }
        if item.name.is_none() && !built_in(&item.kind) {
            return false;
        }
        only(&mut item.items, wanted, &path);
        let inside = !item.items.is_empty();
        if inside && item.shape.is_some() {
            // Its parts stay cut to its outline, but it isn't painted itself.
            item.stroke = None;
        }
        inside
    });
}

fn size(v: f32) -> usize {
    v.round().max(1.0) as usize
}

/// Draws items on their own, wherever they are.
pub fn flat(items: &[Item], scale: f32) -> Option<Layer> {
    const FAR: i32 = 8192;
    let all = Area {
        x0: -FAR,
        y0: -FAR,
        x1: FAR,
        y1: FAR,
    };
    let drawer = Drawer {
        canvas: all,
        clip: all,
        found: None,
    };
    let mut layer = None;
    drawer.items(
        &mut layer,
        items,
        Transform::from_scale(scale, scale),
        |_| true,
    );
    layer
}

/// A path filled with white.
pub fn outline_layer(path: &Path, scale: f32) -> Option<Layer> {
    let path = path
        .clone()
        .transform(Transform::from_scale(scale, scale))?;
    let area = around(&path, 2.0);
    let cover = cover(&path, FillRule::Winding, area)?;
    let mut layer = Layer::new(area);
    for (p, c) in layer.pixels.iter_mut().zip(cover) {
        *p = [c; 4];
    }
    Some(layer)
}

fn draw(scene: &Scene, view: View, (w, h): (usize, usize), found: Option<&Found>) -> Layer {
    let canvas = Area {
        x0: 0,
        y0: 0,
        x1: w as i32,
        y1: h as i32,
    };
    let drawer = Drawer {
        canvas: canvas.grow(16.0),
        // Effects can reach in from outside of the canvas.
        clip: canvas.grow(w.max(h) as f32 * 0.25),
        found,
    };
    let base = Transform::from_translate(-view.x, -view.y).post_scale(view.scale, view.scale);
    let mut layer = Layer::new(canvas);
    if let Some(paint) = &scene.background {
        let whole = scene.whole(scene.width);
        let bounds = Bounds {
            x: whole.x,
            y: whole.y,
            w: whole.w,
            h: whole.h,
        };
        fill(&mut layer, None, paint, base, bounds, Blend::Normal);
    }
    let mut all = Some(layer);
    drawer.items(&mut all, &scene.items, base, |_| true);
    all.unwrap_or_else(|| Layer::new(canvas)).moved_to(canvas)
}

struct Drawer<'a> {
    canvas: Area,
    clip: Area,
    found: Option<&'a Found>,
}

impl Drawer<'_> {
    fn items(
        &self,
        layer: &mut Option<Layer>,
        items: &[Item],
        base: Transform,
        wanted: impl Fn(&Item) -> bool,
    ) {
        for item in items.iter().filter(|i| !i.hidden && wanted(i)) {
            let Some(drawn) = self.item(item, base) else {
                // A mask with nothing in it hides everything.
                if item.role == Role::Mask {
                    *layer = None;
                }
                continue;
            };
            let how = match item.role {
                Role::Paint => How::Over(item.blend),
                Role::Inside => How::Inside(item.blend),
                Role::Cut => How::Cut,
                Role::Mask => How::Mask,
            };
            match layer {
                Some(layer) => layer.put(&drawn, &how),
                None if item.role == Role::Paint => *layer = Some(drawn),
                None => {}
            }
        }
    }

    fn item(&self, item: &Item, base: Transform) -> Option<Layer> {
        let own = Transform::from_translate(item.at.0, item.at.1)
            .pre_concat(Transform::from_rotate(item.rotate))
            .pre_concat(Transform::from_skew(
                item.skew.0.to_radians().tan(),
                item.skew.1.to_radians().tan(),
            ))
            .pre_scale(item.scale.0, item.scale.1);
        let mut layer: Option<Layer> = None;
        for copy in copies(item) {
            let ts = base.pre_concat(copy).pre_concat(own);
            if let Some(drawn) = self.content(item, ts) {
                match &mut layer {
                    Some(layer) => layer.put(&drawn, &How::Over(Blend::Normal)),
                    None => layer = Some(drawn),
                }
            }
        }
        let mut layer = layer?;
        if let (Some(found), true) = (self.found, item.name.is_some())
            && let (Some(bounds), Ok(mut found)) = (layer.bounds(), found.lock())
        {
            found
                .entry(std::ptr::from_ref(item))
                .and_modify(|area| *area = area.with(&bounds))
                .or_insert(bounds);
        }
        let scale = scale_of(base.pre_concat(own));
        for effect in &item.effects {
            layer = effects::apply(layer, effect, scale, self.clip);
        }
        if item.opacity < 1.0 {
            layer.each(|_, _, p| *p = p.map(|v| v * item.opacity));
        }
        Some(layer)
    }

    fn content(&self, item: &Item, ts: Transform) -> Option<Layer> {
        if let Some(model) = &item.model {
            let (layer, touched) = {
                // Off the canvas, only effects could still show it.
                let clip = if item.effects.is_empty() {
                    self.canvas.and(&self.clip)
                } else {
                    self.clip
                };
                model::draw(item, model, ts, clip, self.found.is_some())?
            };
            if let Some(mut found) = self.found.and_then(|f| f.lock().ok()) {
                for (item, area) in touched {
                    let known = found.entry(item).or_insert(area);
                    *known = known.with(&area);
                }
            }
            return Some(layer);
        }
        let mut layer = None;
        if let Some(shape) = &item.shape {
            let (cover, bounds) = self.shape(item, shape, ts)?;
            layer = Some(cover);
            // What's in a shape is painted onto it, and never past its edge.
            if !item.items.is_empty()
                && let Some(under) = &mut layer
            {
                self.onto(under, &item.items, ts);
            }
            if let (Some(stroke), Some(under)) = (&item.stroke, &mut layer) {
                self.stroke(under, stroke, shape, ts, bounds);
            }
            return layer;
        }
        if item.fill.is_empty() {
            self.items(&mut layer, &item.items, ts, |_| true);
            return layer;
        }
        // With a fill, the items only give the outline, and `inside` paints on it after.
        self.items(&mut layer, &item.items, ts, |i| i.role != Role::Inside);
        let layer = layer.as_mut()?;
        let area = layer.bounds()?;
        let back = ts.invert()?;
        let bounds = local(area, back);
        let cover = layer.alpha();
        layer.pixels.fill([0.0; 4]);
        for paint in &item.fill {
            fill(layer, Some(&cover), paint, ts, bounds, Blend::Normal);
        }
        let mut layer = Some(std::mem::replace(layer, Layer::new(area)));
        self.items(&mut layer, &item.items, ts, |i| i.role == Role::Inside);
        layer
    }

    fn onto(&self, under: &mut Layer, items: &[Item], ts: Transform) {
        for item in items.iter().filter(|i| !i.hidden) {
            if let Some(drawn) = self.item(item, ts) {
                let how = match item.role {
                    Role::Paint | Role::Inside => How::Inside(item.blend),
                    Role::Cut => How::Cut,
                    Role::Mask => How::Mask,
                };
                under.put(&drawn, &how);
            }
        }
    }

    fn shape(&self, item: &Item, shape: &Shape, ts: Transform) -> Option<(Layer, Bounds)> {
        let b = shape.path.compute_tight_bounds()?;
        let bounds = Bounds {
            x: b.x(),
            y: b.y(),
            w: b.width(),
            h: b.height(),
        };
        let path = shape.path.clone().transform(ts)?;
        let width = item.stroke.as_ref().map_or(0.0, |s| s.width) * scale_of(ts);
        let area = around(&path, width).and(&self.clip);
        if area.empty() {
            return None;
        }
        let mut layer = Layer::new(area);
        if !shape.open {
            let cover = cover(&path, rule(shape), area)?;
            for paint in &item.fill {
                fill(&mut layer, Some(&cover), paint, ts, bounds, Blend::Normal);
            }
        }
        Some((layer, bounds))
    }

    fn stroke(
        &self,
        layer: &mut Layer,
        stroke: &Stroke,
        shape: &Shape,
        ts: Transform,
        bounds: Bounds,
    ) -> Option<()> {
        let side = if shape.open {
            Side::Center
        } else {
            stroke.side
        };
        let double = if side == Side::Center { 1.0 } else { 2.0 };
        let line = Line {
            width: stroke.width * double,
            line_cap: stroke.cap,
            line_join: stroke.join,
            dash: stroke
                .dash
                .clone()
                .and_then(|dash| StrokeDash::new(dash, 0.0)),
            ..Line::default()
        };
        let scale = scale_of(ts);
        let dashed = line
            .dash
            .as_ref()
            .and_then(|dash| shape.path.dash(dash, scale));
        let path = dashed.as_ref().unwrap_or(&shape.path);
        let path = path.stroke(&line, scale)?.transform(ts)?;
        let mut mask = cover(&path, FillRule::Winding, layer.area)?;
        if side != Side::Center {
            let inside = shape.path.clone().transform(ts)?;
            let inside = cover(&inside, rule(shape), layer.area)?;
            for (m, i) in mask.iter_mut().zip(inside) {
                *m *= if side == Side::Inside { i } else { 1.0 - i };
            }
        }
        let half = match side {
            Side::Center => stroke.width / 2.0,
            Side::Inside => 0.0,
            Side::Outside => stroke.width,
        };
        let bounds = Bounds {
            x: bounds.x - half,
            y: bounds.y - half,
            w: bounds.w + half * 2.0,
            h: bounds.h + half * 2.0,
        };
        fill(layer, Some(&mask), &stroke.paint, ts, bounds, Blend::Normal);
        Some(())
    }
}

/// Where each copy goes, around the origin of what the item is in.
fn copies(item: &Item) -> Vec<Transform> {
    let mut all = vec![Transform::identity()];
    if let Some(r) = item.repeat {
        all = (0..r.count)
            .map(|i| {
                let i = i as f32;
                let scale = r.scale.powf(i);
                Transform::from_translate(r.x * i, r.y * i)
                    .pre_concat(Transform::from_rotate(r.rotate * i))
                    .pre_scale(scale, scale)
            })
            .collect();
    }
    let flips: &[(f32, f32)] = match item.mirror {
        Mirror::None => &[],
        Mirror::X => &[(-1.0, 1.0)],
        Mirror::Y => &[(1.0, -1.0)],
        Mirror::Both => &[(-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)],
    };
    let flipped: Vec<Transform> = flips
        .iter()
        .flat_map(|(x, y)| all.iter().map(|t| t.post_scale(*x, *y)))
        .collect();
    all.extend(flipped);
    all
}

fn rule(shape: &Shape) -> FillRule {
    if shape.even_odd {
        FillRule::EvenOdd
    } else {
        FillRule::Winding
    }
}

pub fn scale_of(ts: Transform) -> f32 {
    (ts.sx * ts.sy - ts.kx * ts.ky).abs().sqrt()
}

fn around(path: &Path, extra: f32) -> Area {
    let b = path.bounds();
    let whole = |v: f32| v.clamp(-1e6, 1e6) as i32;
    Area {
        x0: whole(b.left().floor()),
        y0: whole(b.top().floor()),
        x1: whole(b.right().ceil()),
        y1: whole(b.bottom().ceil()),
    }
    .grow(extra + 1.0)
}

/// The bounds of an area, before it was moved and turned.
fn local(area: Area, back: Transform) -> Bounds {
    let (x0, x1) = (area.x0 as f32, area.x1 as f32);
    let (y0, y1) = (area.y0 as f32, area.y1 as f32);
    let mut corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|c| c.into());
    back.map_points(&mut corners);
    let xs = corners.map(|p| p.x);
    let ys = corners.map(|p| p.y);
    let low = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
    let high = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
    Bounds {
        x: low(xs),
        y: low(ys),
        w: high(xs) - low(xs),
        h: high(ys) - low(ys),
    }
}

/// How much of each pixel the path covers.
fn cover(path: &Path, rule: FillRule, area: Area) -> Option<Vec<f32>> {
    let mut mask = Mask::new(area.w() as u32, area.h() as u32)?;
    let ts = Transform::from_translate(-area.x0 as f32, -area.y0 as f32);
    mask.fill_path(path, rule, true, ts);
    Some(mask.data().iter().map(|v| f32::from(*v) / 255.0).collect())
}

fn fill(
    layer: &mut Layer,
    cover: Option<&[f32]>,
    paint: &Paint,
    ts: Transform,
    bounds: Bounds,
    blend: Blend,
) {
    let Some(back) = ts.invert() else { return };
    let (area, w) = (layer.area, layer.area.w());
    let px = 1.0 / scale_of(ts).max(1e-6);
    let solid: Option<Color> = match paint {
        Paint::Solid(color) => Some(*color),
        _ => None,
    };
    layer.each(|x, y, p| {
        let i = (y - area.y0) as usize * w + (x - area.x0) as usize;
        let cover = cover.map_or(1.0, |c| c[i]);
        if cover <= 0.0 {
            return;
        }
        let color = solid.unwrap_or_else(|| {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let lx = back.sx * x + back.kx * y + back.tx;
            let ly = back.ky * x + back.sy * y + back.ty;
            paint.at(lx, ly, bounds, px)
        });
        *p = over(*p, premultiply(color).map(|v| v * cover), blend, false);
    });
}
