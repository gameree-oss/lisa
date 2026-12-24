//! Draws solids with light and shadows, by walking along rays until they touch something.

use std::sync::Arc;

use rayon::prelude::*;
use tiny_skia::Transform;

use crate::color::Color;
use crate::layer::{Area, How, Layer, Pixel, blur, distances};
use crate::paint::{Bounds, hash};
use crate::render::{flat, scale_of};
use crate::scene::{Blend, Item, Look, Material, Model, Role, Solid};
use crate::shapes;
use crate::space::{Place, V3, v3};

/// A flat drawing, with how far every point is from its edge.
#[derive(Debug)]
struct Sheet {
    layer: Layer,
    far: Vec<f32>,
    /// Pixels in one unit.
    scale: f32,
}

impl Sheet {
    fn new(layer: &Layer, scale: f32) -> Option<Sheet> {
        let layer = layer.moved_to(layer.bounds()?.grow(3.0));
        let (w, h) = (layer.area.w(), layer.area.h());
        let mut far = distances(&layer.alpha(), w, h);
        // Pixels would show as steps along the edge.
        soften(&mut far, w, h);
        Some(Sheet { layer, far, scale })
    }

    /// The middle and half the size.
    fn extent(&self) -> [f32; 4] {
        let a = self.layer.area;
        let half = |a: i32, b: i32| (b - a) as f32 / 2.0 / self.scale;
        let mid = |a: i32, b: i32| (a + b) as f32 / 2.0 / self.scale;
        [
            mid(a.x0, a.x1),
            mid(a.y0, a.y1),
            half(a.x0, a.x1),
            half(a.y0, a.y1),
        ]
    }

    fn distance(&self, x: f32, y: f32) -> f32 {
        let area = self.layer.area;
        let (w, h) = (area.w(), area.h());
        let px = x * self.scale - area.x0 as f32 - 0.5;
        let py = y * self.scale - area.y0 as f32 - 0.5;
        let cx = px.clamp(0.0, w as f32 - 1.001);
        let cy = py.clamp(0.0, h as f32 - 1.001);
        let (ix, iy) = (cx as usize, cy as usize);
        let (fx, fy) = (cx - ix as f32, cy - iy as f32);
        let at = |x: usize, y: usize| self.far[y * w + x];
        let top = at(ix, iy) * (1.0 - fx) + at(ix + 1, iy) * fx;
        let bottom = at(ix, iy + 1) * (1.0 - fx) + at(ix + 1, iy + 1) * fx;
        let inside = top * (1.0 - fy) + bottom * fy;
        (inside + (px - cx).hypot(py - cy)) / self.scale
    }

    /// The color, taken from a little further in when it's at the edge.
    fn color(&self, x: f32, y: f32) -> Option<Color> {
        let step = 1.0 / self.scale;
        let far = self.distance(x, y);
        let dx = self.distance(x + step, y) - self.distance(x - step, y);
        let dy = self.distance(x, y + step) - self.distance(x, y - step);
        let long = dx.hypot(dy).max(1e-6);
        let by = (far + 2.0 * step).max(0.0) / long;
        let get = |v: f32| (v * self.scale).floor() as i32;
        let [r, g, b, a] = self.layer.get(get(x - dx * by), get(y - dy * by));
        (a > 0.05).then(|| Color::new(r / a, g / a, b / a, 1.0))
    }
}

/// Averages each point with those around it, a few times.
fn soften(far: &mut [f32], w: usize, h: usize) {
    for _ in 0..6 {
        let old = far.to_vec();
        far.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            for (x, v) in row.iter_mut().enumerate() {
                let (left, right) = (x.saturating_sub(1), (x + 1).min(w - 1));
                let (up, down) = (y.saturating_sub(1), (y + 1).min(h - 1));
                let line = |y: usize| old[y * w + left] + old[y * w + x] * 2.0 + old[y * w + right];
                *v = (line(up) + line(y) * 2.0 + line(down)) / 16.0;
            }
        });
    }
}

#[derive(Debug)]
struct Cone {
    ends: [(V3, f32); 2],
    /// A ball around it.
    center: V3,
    reach: f32,
}

#[derive(Debug)]
enum Form {
    Ball(V3),
    Box(V3, f32),
    /// Bottom radius, top radius, half the height, rounding.
    Cylinder(f32, f32, f32, f32),
    Donut(f32, f32),
    /// Dots with their radius, and rounded cones between them.
    Limb(Arc<Vec<Cone>>),
    /// A drawing with a thickness.
    Slab(Arc<Sheet>, f32, f32),
    /// A drawing spun around the y axis.
    Lathe(Arc<Sheet>),
}

impl Form {
    fn distance(&self, p: V3) -> f32 {
        match self {
            Form::Ball(r) => {
                if r.x == r.y && r.y == r.z {
                    return p.len() - r.x;
                }
                let k0 = v3(p.x / r.x, p.y / r.y, p.z / r.z).len();
                let k1 = v3(p.x / (r.x * r.x), p.y / (r.y * r.y), p.z / (r.z * r.z)).len();
                if k1 < 1e-9 {
                    return -r.x.min(r.y).min(r.z);
                }
                k0 * (k0 - 1.0) / k1
            }
            Form::Box(half, round) => {
                let q = p.map(f32::abs) - half.map(|h| h - round);
                q.map(|v| v.max(0.0)).len() + q.most().min(0.0) - round
            }
            Form::Cylinder(bottom, top, half, round) => {
                let (r1, r2) = ((bottom - round).max(0.0), (top - round).max(0.0));
                let h = half - round;
                let q = (p.x.hypot(p.z), p.y);
                let k = (r2 - r1, 2.0 * h);
                let r = if q.1 < 0.0 { r1 } else { r2 };
                let a = (q.0 - q.0.min(r), q.1.abs() - h);
                let t = ((r2 - q.0) * k.0 + (h - q.1) * k.1) / (k.0 * k.0 + k.1 * k.1);
                let t = t.clamp(0.0, 1.0);
                let b = (q.0 - r2 + k.0 * t, q.1 - h + k.1 * t);
                let inside = if b.0 < 0.0 && a.1 < 0.0 { -1.0 } else { 1.0 };
                let near = (a.0 * a.0 + a.1 * a.1).min(b.0 * b.0 + b.1 * b.1);
                inside * near.sqrt() - round
            }
            Form::Donut(r, thick) => (p.x.hypot(p.y) - r).hypot(p.z) - thick,
            Form::Limb(cones) => {
                let mut near = f32::MAX;
                for cone in cones.iter() {
                    let off = p - cone.center;
                    let reach = near + cone.reach;
                    if near == f32::MAX || (reach > 0.0 && off.dot(off) < reach * reach) {
                        near = near.min(rounded_cone(p, cone.ends[0], cone.ends[1]));
                    }
                }
                near
            }
            Form::Slab(sheet, half, round) => {
                let x = sheet.distance(p.x, -p.y) + round;
                let y = p.z.abs() - half + round;
                x.max(y).min(0.0) + x.max(0.0).hypot(y.max(0.0)) - round
            }
            Form::Lathe(sheet) => sheet.distance(p.x.hypot(p.z), -p.y),
        }
    }

    /// The middle and half the size.
    fn extent(&self) -> (V3, V3) {
        match self {
            Form::Ball(r) => (V3::default(), *r),
            Form::Box(half, _) => (V3::default(), *half),
            Form::Cylinder(a, b, h, _) => (V3::default(), v3(a.max(*b), *h, a.max(*b))),
            Form::Donut(r, t) => (V3::default(), v3(r + t, r + t, *t)),
            Form::Limb(cones) => {
                let dots = || cones.iter().flat_map(|c| c.ends);
                let low =
                    |f: fn(&V3) -> f32| dots().map(|(p, r)| f(&p) - r).fold(f32::MAX, f32::min);
                let high =
                    |f: fn(&V3) -> f32| dots().map(|(p, r)| f(&p) + r).fold(f32::MIN, f32::max);
                let a = v3(low(|p| p.x), low(|p| p.y), low(|p| p.z));
                let b = v3(high(|p| p.x), high(|p| p.y), high(|p| p.z));
                ((a + b) * 0.5, (b - a) * 0.5)
            }
            Form::Slab(sheet, half, _) => {
                let [x, y, w, h] = sheet.extent();
                (v3(x, -y, 0.0), v3(w, h, *half))
            }
            Form::Lathe(sheet) => {
                let [_, y, w, h] = sheet.extent();
                (v3(0.0, -y, 0.0), v3(w, h, w))
            }
        }
    }
}

fn rounded_cone(p: V3, (a, r1): (V3, f32), (b, r2): (V3, f32)) -> f32 {
    let ba = b - a;
    let l2 = ba.dot(ba);
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    // One end swallows the other.
    if a2 <= 1e-6 {
        return ((p - a).len() - r1).min((p - b).len() - r2);
    }
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = pa.dot(ba);
    let z = y - l2;
    let d = pa * l2 - ba * y;
    let x2 = d.dot(d);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        (x2 + z2).sqrt() * il2 - r2
    } else if y.signum() * a2 * y2 < k {
        (x2 + y2).sqrt() * il2 - r1
    } else {
        ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
    }
}

#[derive(Debug)]
struct Body {
    form: Form,
    place: Place,
    look: Look,
    /// The form's middle and half its size.
    extent: (V3, V3),
    /// A ball around it.
    center: V3,
    reach: f32,
    /// Which of the named items it belongs to.
    items: Vec<*const Item>,
}

/// Bodies that melt together or are cut. Most have only one.
#[derive(Debug)]
struct Unit {
    bodies: Vec<Body>,
    cuts: Vec<Body>,
    smooth: f32,
    center: V3,
    reach: f32,
    /// How fine its surface is, to look at it from no closer.
    grain: f32,
    glass: bool,
}

// The pointers only tell items apart, and are never followed.
unsafe impl Sync for Body {}
unsafe impl Send for Body {}

/// What a surface is like at one point.
#[derive(Clone, Copy)]
struct Surface {
    color: V3,
    metal: f32,
    rough: f32,
    soft: f32,
    emit: f32,
    fuzz: f32,
}

impl Surface {
    fn mix(self, o: Surface, t: f32) -> Surface {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Surface {
            color: self.color.mix(o.color, t),
            metal: m(self.metal, o.metal),
            rough: m(self.rough, o.rough),
            soft: m(self.soft, o.soft),
            emit: m(self.emit, o.emit),
            fuzz: m(self.fuzz, o.fuzz),
        }
    }
}

impl Body {
    fn new(form: Form, place: Place, look: Look, items: Vec<*const Item>) -> Body {
        let extent = form.extent();
        let reach = match form {
            Form::Ball(r) => r.most(),
            _ => extent.1.len(),
        };
        Body {
            center: place.out(extent.0),
            reach: reach * place.scale,
            extent,
            form,
            place,
            look,
            items,
        }
    }

    fn distance(&self, p: V3) -> f32 {
        self.form.distance(self.place.back(p)) * self.place.scale
    }

    fn surface(&self, p: V3) -> Surface {
        let p = self.place.back(p);
        let (middle, half) = self.extent;
        let color = match (&self.look.color, &self.form) {
            (Some(paint), _) => {
                let bounds = Bounds {
                    x: middle.x - half.x,
                    y: -middle.y - half.y,
                    w: half.x * 2.0,
                    h: half.y * 2.0,
                };
                paint.at(p.x, -p.y, bounds, half.most() / 200.0)
            }
            (None, Form::Slab(sheet, ..)) => sheet.color(p.x, -p.y).unwrap_or(GRAY),
            _ => GRAY,
        };
        let mut color = linear(color);
        let material = self.look.material.unwrap_or(Material::Plastic);
        let (metal, rough, soft, fuzz) = match material {
            Material::Plastic => (0.0, 0.35, 0.1, 0.0),
            Material::Matte => (0.0, 0.9, 0.1, 0.0),
            Material::Skin => (0.0, 0.5, 0.35, 0.15),
            Material::Metal => (1.0, 0.28, 0.0, 0.0),
            Material::Stone => (0.0, 0.95, 0.0, 0.0),
            Material::Wood => (0.0, 0.65, 0.0, 0.0),
            Material::Cloth => (0.0, 1.0, 0.25, 0.5),
            Material::Glass => (0.0, 0.05, 0.0, 0.0),
            Material::Light => (0.0, 1.0, 0.0, 0.0),
        };
        // Patterns stay the same size on large and small things.
        let size = half.most().max(1e-3);
        match material {
            Material::Stone => {
                let n = clouds(p * (5.0 / size)) + clouds(p * (14.0 / size)) * 0.6;
                color = color * (1.0 + n * 0.7);
            }
            Material::Wood => {
                let stretch = if half.x > half.y {
                    v3(1.5, 16.0, 16.0)
                } else {
                    v3(16.0, 1.5, 16.0)
                };
                let n = clouds(p * stretch * (1.0 / size));
                color = color * (1.0 + n * 0.9);
            }
            _ => {}
        }
        Surface {
            color,
            metal,
            rough: self
                .look
                .shine
                .map_or(rough, |s| (1.0 - s).clamp(0.05, 1.0)),
            soft,
            emit: if material == Material::Light {
                1.0
            } else {
                0.0
            },
            fuzz,
        }
    }

    /// How thick it is where it's thin, so that small things get thin lines.
    fn thick(&self) -> f32 {
        let half = self.extent.1;
        let own = match &self.form {
            Form::Limb(cones) => {
                let all = cones.iter().flat_map(|c| c.ends);
                all.map(|(_, r)| r).fold(0.0, f32::max)
            }
            Form::Donut(_, thick) => *thick,
            // The middle one, because a wide plate isn't small.
            _ => half.x.min(half.y).max(half.x.max(half.y).min(half.z)),
        };
        own * self.place.scale
    }

    fn lowest(&self) -> f32 {
        let (middle, half) = self.extent;
        let center = self.center;
        if let Form::Ball(_) = self.form {
            return center.y - half.y * self.place.scale;
        }
        let corner = |i: u32| {
            let sign = |bit: u32| if i & bit == 0 { -1.0 } else { 1.0 };
            self.place
                .out(middle + half * v3(sign(1), sign(2), sign(4)))
                .y
        };
        (0..8).map(corner).fold(f32::MAX, f32::min)
    }
}

const GRAY: Color = Color::new(0.62, 0.62, 0.64, 1.0);

impl Unit {
    fn new(bodies: Vec<Body>, cuts: Vec<Body>, smooth: f32) -> Option<Unit> {
        let spheres: Vec<(V3, f32)> = bodies.iter().map(|b| (b.center, b.reach)).collect();
        let (mut center, mut reach) = *spheres.first()?;
        for &(c, r) in &spheres[1..] {
            let d = (c - center).len();
            if d + r > reach {
                if d + reach <= r {
                    (center, reach) = (c, r);
                } else {
                    let whole = (d + r + reach) / 2.0;
                    center = center + (c - center) * ((whole - reach) / d);
                    reach = whole;
                }
            }
        }
        let mut bodies = bodies;
        // Large ones are most likely to be near, and then the others can be skipped.
        bodies.sort_by(|a: &Body, b| b.reach.total_cmp(&a.reach));
        let grain = bodies.iter().map(|b| match &b.form {
            Form::Slab(sheet, ..) | Form::Lathe(sheet) => 3.0 / sheet.scale * b.place.scale,
            _ => 0.0,
        });
        let grain = grain.fold(0.0, f32::max);
        let mut looks = bodies.iter().map(|b| b.look.material);
        Some(Unit {
            grain,
            glass: looks.all(|m| m == Some(Material::Glass)),
            bodies,
            cuts,
            smooth,
            center,
            reach: reach + smooth * 0.5,
        })
    }

    /// Only exact when it's nearer than `best`.
    fn distance(&self, p: V3, best: f32) -> f32 {
        let far = (p - self.center).len() - self.reach;
        // Far away, the ball around it is close enough.
        if far > self.reach * 0.3 || far >= best {
            return far;
        }
        let mut d = f32::MAX;
        for body in &self.bodies {
            // Too far away to change anything.
            if self.bodies.len() > 1 {
                let off = p - body.center;
                let reach = body.reach + d + self.smooth;
                if reach < 0.0 || (d < f32::MAX && off.dot(off) > reach * reach) {
                    continue;
                }
            }
            d = melt(d, body.distance(p), self.smooth).0;
        }
        for cut in &self.cuts {
            // Outside of it, there's nothing it could take away.
            let off = p - cut.center;
            let reach = cut.reach + (-d).max(0.0);
            if off.dot(off) < reach * reach {
                d = d.max(-cut.distance(p));
            }
        }
        d
    }

    fn surface(&self, p: V3) -> Surface {
        let mut d = f32::MAX;
        let mut found: Option<Surface> = None;
        for body in &self.bodies {
            let (next, share) = melt(d, body.distance(p), self.smooth);
            if share > 0.001 {
                let own = body.surface(p);
                found = Some(found.map_or(own, |f| f.mix(own, share)));
            }
            d = next;
        }
        for cut in &self.cuts {
            let c = -cut.distance(p);
            if c > d {
                d = c;
                // Cuts show the inside in their own color, when they have one.
                if cut.look.color.is_some() {
                    found = Some(cut.surface(p));
                }
            }
        }
        found.unwrap_or_else(|| self.bodies[0].surface(p))
    }

    fn nearest(&self, p: V3) -> &Body {
        let far = |b: &&Body| b.distance(p);
        let all = self.bodies.iter();
        all.min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(&self.bodies[0])
    }
}

/// The nearer of two distances, melted together over `k`, and how much the second counts.
fn melt(a: f32, b: f32, k: f32) -> (f32, f32) {
    if k <= 0.0 || (a - b).abs() >= k || a == f32::MAX {
        return if b < a { (b, 1.0) } else { (a, 0.0) };
    }
    let h = 0.5 + 0.5 * (a - b) / k;
    (a + (b - a) * h - k * h * (1.0 - h), h)
}

/// Collects the solids. What isn't set is taken from around them.
fn gather(
    items: &[Item],
    place: &Place,
    look: &Look,
    names: &[*const Item],
    units: &mut Vec<Unit>,
) {
    for item in items.iter().filter(|i| !i.hidden && i.role == Role::Paint) {
        for body in bodies(item, place, look, names) {
            match body {
                Piece::Body(body) => units.extend(Unit::new(vec![body], Vec::new(), 0.0)),
                Piece::Unit(unit) => units.push(unit),
            }
        }
    }
}

enum Piece {
    Body(Body),
    Unit(Unit),
}

fn bodies(item: &Item, place: &Place, look: &Look, names: &[*const Item]) -> Vec<Piece> {
    let look = Look {
        color: item.look.color.clone().or_else(|| look.color.clone()),
        material: item.look.material.or(look.material),
        shine: item.look.shine.or(look.shine),
    };
    let mut names = names.to_vec();
    if item.name.is_some() {
        names.push(std::ptr::from_ref(item));
    }
    let own = Place::new(item.at3, item.rotate3, item.scale.0);
    let form = item.solid.as_ref().and_then(|solid| form(solid, item));
    let form = form.map(Arc::new);
    let mut all = Vec::new();
    for copy in copies(item) {
        let place = place.then(&copy).then(&own);
        if let Some(form) = &form {
            let body = Body::new(share(form), place, look.clone(), names.clone());
            all.push(Piece::Body(body));
            continue;
        }
        let cuts: Vec<&Item> = item
            .items
            .iter()
            .filter(|i| i.role == Role::Cut && !i.hidden)
            .collect();
        if item.smooth <= 0.0 && cuts.is_empty() {
            let inner = item.items.iter().filter(|i| !i.hidden);
            all.extend(inner.flat_map(|i| bodies(i, &place, &look, &names)));
            continue;
        }
        let loose = |items: Vec<&Item>, look: &Look| {
            let pieces = items.into_iter().filter(|i| !i.hidden);
            let pieces = pieces.flat_map(|i| bodies(i, &place, look, &names));
            let bodies = pieces.flat_map(|p| match p {
                Piece::Body(b) => vec![b],
                Piece::Unit(u) => u.bodies,
            });
            bodies.collect::<Vec<Body>>()
        };
        let solid = loose(
            item.items
                .iter()
                .filter(|i| i.role == Role::Paint)
                .collect(),
            &look,
        );
        let plain = Look::default();
        let cut = cuts.iter().flat_map(|c| {
            let inner: Vec<&Item> = c.items.iter().collect();
            loose(
                inner,
                &Look {
                    color: c.look.color.clone(),
                    ..plain.clone()
                },
            )
        });
        let unit = Unit::new(solid, cut.collect(), item.smooth * place.scale);
        all.extend(unit.map(Piece::Unit));
    }
    all
}

/// Sheets are large, so copies of a form point at the same one.
fn share(form: &Form) -> Form {
    match form {
        Form::Ball(r) => Form::Ball(*r),
        Form::Box(h, r) => Form::Box(*h, *r),
        Form::Cylinder(a, b, h, r) => Form::Cylinder(*a, *b, *h, *r),
        Form::Donut(r, t) => Form::Donut(*r, *t),
        Form::Limb(cones) => Form::Limb(cones.clone()),
        Form::Slab(sheet, h, r) => Form::Slab(sheet.clone(), *h, *r),
        Form::Lathe(sheet) => Form::Lathe(sheet.clone()),
    }
}

fn copies(item: &Item) -> Vec<Place> {
    let mut all = vec![Place::START];
    if let Some(r) = item.repeat {
        all = (0..r.count)
            .map(|i| {
                let i = i as f32;
                let turn = v3(0.0, r.rotate * i, 0.0);
                Place::new(v3(r.x, r.y, r.z) * i, turn, r.scale.powf(i))
            })
            .collect();
    }
    if let Some((x, y, z)) = item.mirror3 {
        let flip = Place::flipped(x, y, z);
        let flipped: Vec<Place> = all.iter().map(|p| flip.then(p)).collect();
        all.extend(flipped);
    }
    all
}

fn form(solid: &Solid, item: &Item) -> Option<Form> {
    /// How many pixels a drawing gets on its longer side.
    const DETAIL: f32 = 640.0;
    Some(match solid {
        Solid::Ball(r) => Form::Ball(*r),
        Solid::Box(size, round) => {
            let half = *size * 0.5;
            Form::Box(half, round.min(half.x).min(half.y).min(half.z))
        }
        Solid::Cylinder { r, height, round } => {
            let half = height / 2.0;
            Form::Cylinder(r.0, r.1, half, round.min(half * 0.98).min(r.0.max(r.1)))
        }
        Solid::Donut(r, thick) => Form::Donut(*r, *thick),
        Solid::Limb(points, widths) => {
            let dots = shapes::along3(points, widths);
            let cones = dots.windows(2).map(|d| Cone {
                ends: [d[0], d[1]],
                center: (d[0].0 + d[1].0) * 0.5,
                reach: (d[1].0 - d[0].0).len() * 0.5 + d[0].1.max(d[1].1),
            });
            Form::Limb(Arc::new(cones.collect()))
        }
        Solid::Slab { depth, round } => {
            let small = flat(&item.items, 1.0)?;
            let area = small.bounds()?;
            let scale = (DETAIL / area.w().max(area.h()) as f32).clamp(0.05, 64.0);
            let sheet = Sheet::new(&flat(&item.items, scale)?, scale)?;
            let half = depth / 2.0;
            Form::Slab(Arc::new(sheet), half, round.min(half))
        }
        Solid::Lathe(path) => {
            let b = path.bounds();
            let scale = DETAIL * 1.5 / b.width().max(b.height());
            let layer = crate::render::outline_layer(path, scale)?;
            Form::Lathe(Arc::new(Sheet::new(&layer, scale)?))
        }
    })
}

struct Stage<'a> {
    units: Vec<Unit>,
    model: &'a Model,
    /// The middle of everything, and how far it reaches.
    center: V3,
    reach: f32,
    right: V3,
    up: V3,
    ahead: V3,
    light: V3,
    floor: Option<f32>,
}

#[derive(Clone, Copy)]
struct Ray {
    from: V3,
    to: V3,
}

struct Hit {
    p: V3,
    unit: usize,
    normal: V3,
    far: f32,
}

/// What a ray found.
#[derive(Clone, Copy, Default)]
struct Seen {
    color: Pixel,
    glow: f32,
    unit: Option<usize>,
    normal: V3,
    far: f32,
    /// How much light arrives, and how open the place is.
    light: Option<(f32, f32)>,
}

/// What rays next to each other share.
struct Tile {
    near: Vec<usize>,
    glass: Vec<usize>,
    /// Nothing is nearer than this.
    start: f32,
}

/// The part of the picture that rays go through, in the model's own units.
#[derive(Clone, Copy)]
struct Window {
    x: f32,
    y: f32,
    size: f32,
}

impl Stage<'_> {
    fn new<'a>(item: &'a Item, model: &'a Model) -> Option<Stage<'a>> {
        let mut units = Vec::new();
        gather(
            &item.items,
            &Place::START,
            &Look::default(),
            &[],
            &mut units,
        );
        let first = units.first()?;
        let (mut low, mut high) = (first.center, first.center);
        for u in &units {
            let r = V3::all(u.reach);
            let (a, b) = (u.center - r, u.center + r);
            low = v3(low.x.min(a.x), low.y.min(a.y), low.z.min(a.z));
            high = v3(high.x.max(b.x), high.y.max(b.y), high.z.max(b.z));
        }
        let center = (low + high) * 0.5;
        let reach = units.iter().map(|u| (u.center - center).len() + u.reach);
        let reach = reach.fold(0.0, f32::max).max(1e-3);
        let (turn, tilt) = (model.turn, model.tilt.clamp(-89.0, 89.0));
        let light = v3(0.0, 0.0, 1.0)
            .turned(v3(-model.light.1, 0.0, 0.0))
            .turned(v3(0.0, model.light.0 + turn, 0.0));
        let floor = model.floor.map(|at| {
            at.unwrap_or_else(|| {
                let bodies = units.iter().flat_map(|u| &u.bodies);
                bodies.map(Body::lowest).fold(f32::MAX, f32::min)
            })
        });
        // Looking down means that the camera goes up.
        let turned = |v: V3| v.turned(v3(-tilt, 0.0, 0.0)).turned(v3(0.0, turn, 0.0));
        Some(Stage {
            units,
            model,
            center,
            reach,
            right: turned(v3(1.0, 0.0, 0.0)),
            up: turned(v3(0.0, 1.0, 0.0)),
            ahead: turned(v3(0.0, 0.0, -1.0)),
            light,
            floor,
        })
    }

    /// The ray through a point of the picture plane, which goes through the center.
    fn ray(&self, x: f32, y: f32) -> Ray {
        let on = self.center + self.right * x + self.up * y;
        let lens = self.model.lens.clamp(0.0, 120.0);
        if lens < 1.0 {
            return Ray {
                from: on - self.ahead * (self.reach * 2.0),
                to: self.ahead,
            };
        }
        let back = self.reach / (lens / 2.0).to_radians().sin();
        let eye = self.center - self.ahead * back;
        let to = (on - eye).unit();
        // Start where things can be, not at the eye.
        let skip = (back - self.reach * 1.1).max(0.0);
        Ray {
            from: eye + to * skip,
            to,
        }
    }

    /// The units a ray comes near to.
    fn near(&self, ray: Ray, room: f32, glass: bool, near: &mut Vec<usize>) {
        near.clear();
        for (i, u) in self.units.iter().enumerate() {
            let to = u.center - ray.from;
            let along = to.dot(ray.to);
            let off = to.dot(to) - along * along;
            let reach = u.reach + room;
            if off < reach * reach && along > -reach && u.glass == glass {
                near.push(i);
            }
        }
    }

    fn march(&self, ray: Ray, near: &[usize], start: f32) -> Option<Hit> {
        if near.is_empty() {
            return None;
        }
        let tiny = self.reach * 4e-4;
        let mut t = start;
        let end = self.reach * 4.5;
        for _ in 0..160 {
            let p = ray.from + ray.to * t;
            let (mut d, mut unit) = (f32::MAX, 0);
            for &i in near {
                let own = self.units[i].distance(p, d);
                if own < d {
                    (d, unit) = (own, i);
                }
            }
            if d < tiny {
                let normal = self.normal(p, unit);
                return Some(Hit {
                    p,
                    unit,
                    normal,
                    far: t,
                });
            }
            t += d * 0.9;
            if t > end {
                break;
            }
        }
        None
    }

    /// Gets a group of rays ready that are at most `wide` away from this one.
    fn tile(&self, ray: Ray, wide: f32) -> Tile {
        let (mut near, mut glass) = (Vec::new(), Vec::new());
        self.near(ray, wide, false, &mut near);
        self.near(ray, wide, true, &mut glass);
        let mut start = 0.0;
        for _ in 0..40 {
            let p = ray.from + ray.to * start;
            let step = self.nearest(&near, p, f32::MAX) - wide;
            if step < wide * 0.2 || start > self.reach * 4.5 {
                break;
            }
            start += step * 0.9;
        }
        Tile { near, glass, start }
    }

    fn nearest(&self, near: &[usize], p: V3, most: f32) -> f32 {
        let units = near.iter().map(|&i| &self.units[i]);
        units.fold(most, |best, unit| best.min(unit.distance(p, best)))
    }

    fn normal(&self, p: V3, unit: usize) -> V3 {
        let u = &self.units[unit];
        // One hard shade shows every step of a drawing's pixels, so look from further away.
        let grain = u.grain * if self.model.toon { 4.0 } else { 1.0 };
        let e = (u.reach.min(self.reach * 0.3) * 4e-3).max(grain);
        let k = [
            v3(1.0, -1.0, -1.0),
            v3(-1.0, -1.0, 1.0),
            v3(-1.0, 1.0, -1.0),
            v3(1.0, 1.0, 1.0),
        ];
        let sum = k.map(|k| k * u.distance(p + k * e, f32::MAX));
        (sum[0] + sum[1] + sum[2] + sum[3]).unit()
    }

    /// How much of the light arrives, with soft edges.
    fn lit(&self, p: V3, near: &mut Vec<usize>) -> f32 {
        let ray = Ray {
            from: p,
            to: self.light,
        };
        self.near(ray, self.reach * 0.05, false, near);
        let (mut t, mut lit) = (self.reach * 0.01, 1.0f32);
        for _ in 0..28 {
            let q = p + self.light * t;
            let d = self.nearest(near, q, f32::MAX);
            lit = lit.min(0.5 + 0.5 * d * 9.0 / t);
            if lit <= 0.0 || t > self.reach * 2.5 {
                break;
            }
            t += d.max(self.reach * 0.006 + t * 0.06);
        }
        let lit = lit.clamp(0.0, 1.0);
        lit * lit * (3.0 - 2.0 * lit)
    }

    /// How open the place is. Corners and gaps get less light from around them.
    fn open(&self, p: V3, normal: V3, near: &mut Vec<usize>) -> f32 {
        let (mut shut, mut weight) = (0.0, 1.0);
        let most = self.reach * 0.032 * 4.0;
        near.clear();
        near.extend(self.units.iter().enumerate().filter_map(|(i, u)| {
            let reach = u.reach + most * 2.0;
            let off = p - u.center;
            (!u.glass && off.dot(off) < reach * reach).then_some(i)
        }));
        for i in 1..=4 {
            let step = self.reach * 0.032 * i as f32;
            let q = p + normal * step;
            let d = self.nearest(near, q, step);
            shut += (step - d) / step * weight;
            weight *= 0.8;
        }
        (1.0 - shut * 0.4).clamp(0.0, 1.0)
    }

    /// A made up studio, for things to reflect.
    fn around(&self, to: V3, rough: f32) -> V3 {
        let wide = 0.12 + rough;
        let step = |from: f32, v: f32| {
            let t = ((v - from) / wide + 0.5).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let base = v3(0.16, 0.15, 0.17).mix(v3(0.62, 0.68, 0.8), step(0.05, to.y));
        let lamp = step(0.72, to.dot(self.light)) * 1.7;
        let side = step(
            0.8,
            to.dot(self.right * -0.8 + self.up * 0.2 + self.ahead * 0.5),
        );
        base + self.lamp() * lamp + linear(self.model.rim) * side
    }

    fn lamp(&self) -> V3 {
        linear(self.model.light_color)
    }

    fn shade(&self, hit: &Hit, ray: Ray, light: (f32, f32)) -> (V3, f32) {
        let s = self.units[hit.unit].surface(hit.p);
        if self.model.toon {
            return (self.cartoon(&s, hit, ray, light.0), s.emit);
        }
        if s.emit > 0.99 {
            // Hot in the middle, and its own color at the edge.
            let facing = -hit.normal.dot(ray.to);
            let hot = facing.clamp(0.0, 1.0).powi(2);
            // Orange gets yellow before it gets white, like fire. Others only get lighter.
            let c = s.color;
            let warm = (c.x - c.y).max(0.0) * 0.6 * (c.y * 6.0).min(1.0);
            let core = v3(c.x, c.y + warm, c.z).mix(V3::all(1.0), 0.2);
            return (c.mix(core, hot * 0.5), 1.0);
        }
        let n = hit.normal;
        let v = -ray.to;
        let facing = n.dot(self.light);
        let (lit, open) = light;
        let key = ((facing + s.soft) / (1.0 + s.soft)).max(0.0) * lit;
        let sky = v3(0.3, 0.31, 0.36).mix(v3(0.62, 0.66, 0.76), n.y * 0.5 + 0.5);
        // Shade keeps its color stronger, which looks alive instead of gray.
        let deep = s.color.map(|c| c.powf(1.22));
        let body = deep * sky * (open * 0.72) + s.color * self.lamp() * (key * 1.05);

        let mirror = ray.to - n * (2.0 * ray.to.dot(n));
        let edge = (1.0 - n.dot(v).clamp(0.0, 1.0)).powi(5);
        let base = V3::all(0.04).mix(s.color, s.metal);
        let shine = base + (V3::all(1.0) - base) * (edge * (1.0 - s.rough * 0.8));
        let hidden = 0.35 + 0.65 * open;
        let sheen =
            shine * self.around(mirror, s.rough) * hidden * (1.0 - s.rough * 0.6 * (1.0 - s.metal));

        let half = (self.light + v).unit();
        let sharp = 2.0 / (s.rough * s.rough).powi(2).max(1e-4) - 2.0;
        let spot = n.dot(half).max(0.0).powf(sharp.max(1.0));
        let spot = spot * lit * facing.max(0.0).sqrt() * (1.0 - s.rough).powi(2) * 1.6;
        let glint = self.lamp().mix(self.lamp() * s.color * 2.0, s.metal) * spot;

        // Light from behind lifts it off the background.
        let behind = (-self.ahead * -0.7 + self.right * 0.7 + self.up * 0.25).unit();
        let rim = (1.0 - n.dot(v).max(0.0)).powi(3) * (n.dot(behind) + 0.3).max(0.0);
        let rim = linear(self.model.rim) * (rim * (0.55 + s.fuzz) * open);
        let rim = rim * (s.color * 0.7 + V3::all(0.3));

        (body * (1.0 - s.metal * 0.45) + sheen + glint + rim, 0.0)
    }

    /// One color, one shade of it, and a spot on what's polished.
    fn cartoon(&self, s: &Surface, hit: &Hit, ray: Ray, lit: f32) -> V3 {
        if s.emit > 0.99 {
            return s.color;
        }
        let step = |v: f32, at: f32, wide: f32| ((v - at) / wide + 0.5).clamp(0.0, 1.0);
        let facing = hit.normal.dot(self.light);
        let light = step(facing, 0.1, 0.03) * step(lit, 0.45, 0.2);
        let shade = s.color.map(|c| c.powf(1.12) * 0.56);
        let color = shade.mix(s.color, light);
        let half = (self.light - ray.to).unit();
        let spot = step(hit.normal.dot(half), 0.985 - s.rough * 0.05, 0.006);
        let bright = if s.rough < 0.45 { 0.4 } else { 0.0 };
        color.mix(V3::all(1.0), spot * light * bright)
    }

    /// Follows one ray. `known` finds light that was worked out for a place next to it.
    fn see(
        &self,
        ray: Ray,
        tile: &Tile,
        start: f32,
        known: impl Fn(usize, V3) -> Option<(f32, f32)>,
        near: &mut Vec<usize>,
    ) -> Seen {
        let hit = self.march(ray, &tile.near, start);
        let mut seen = Seen {
            far: f32::MAX,
            ..Seen::default()
        };
        if let Some(hit) = &hit {
            let n = hit.normal;
            // Shades have hard edges in a cartoon, so what's next to it isn't close enough.
            let known = known(hit.unit, n).filter(|_| !self.model.toon);
            let light = known.unwrap_or_else(|| {
                // Surfaces must not shade themselves in steps, which hard edges would show.
                let off = if self.model.toon { 0.02 } else { 0.004 };
                let start = hit.p + n * (self.reach * off);
                let lit = if n.dot(self.light) > -0.4 {
                    self.lit(start, near)
                } else {
                    0.0
                };
                // Cartoons have no use for how open it is.
                let open = if self.model.toon {
                    1.0
                } else {
                    self.open(hit.p, n, near)
                };
                (lit, open)
            });
            let (color, glow) = self.shade(hit, ray, light);
            seen = Seen {
                color: if self.model.toon {
                    exact(color, 1.0)
                } else {
                    finish(color, 1.0)
                },
                glow,
                unit: Some(hit.unit),
                normal: n,
                far: hit.far,
                light: Some(light),
            };
        } else if let Some(floor) = self.floor
            && ray.to.y < -1e-4
        {
            let t = (floor - ray.from.y) / ray.to.y;
            let p = ray.from + ray.to * t;
            let up = v3(0.0, 1.0, 0.0);
            let off = (v3(p.x, floor, p.z) - v3(self.center.x, floor, self.center.z)).len();
            let fade = (1.0 - (off / self.reach - 0.8) / 1.2).clamp(0.0, 1.0);
            if t > -self.reach && fade > 0.0 {
                let shade = (1.0 - self.lit(p + up * (self.reach * 0.004), near)) * 0.42;
                let close = (1.0 - self.open(p, up, near)) * 0.75;
                seen.color[3] = (shade + close - shade * close) * fade * fade;
            }
        }
        // Glass goes over whatever is behind it.
        if let Some(glass) = self.march(ray, &tile.glass, 0.0)
            && glass.far < seen.far
        {
            let n = glass.normal;
            let s = self.units[glass.unit].surface(glass.p);
            let mirror = ray.to - n * (2.0 * ray.to.dot(n));
            let edge = (1.0 - (-n.dot(ray.to)).clamp(0.0, 1.0)).powi(3);
            let lamp = mirror.dot(self.light).max(0.0).powi(60) * 1.6;
            let light = self.around(mirror, 0.05) * (0.06 + edge * 0.7) + self.lamp() * lamp;
            let alpha = (0.16 + edge * 0.6 + lamp).min(1.0);
            let over = finish(s.color * 0.75 + light, alpha);
            seen.color = std::array::from_fn(|i| over[i] + seen.color[i] * (1.0 - alpha));
            seen.glow *= 1.0 - alpha;
            // Its edges have to be clean too, but light behind it isn't its own.
            seen.unit = Some(glass.unit);
            seen.normal = n;
            seen.light = None;
        }
        seen
    }
}

/// Bright colors bend towards white instead of being cut off.
fn finish(color: V3, alpha: f32) -> Pixel {
    let top = color.most();
    let mut c = color;
    if top > 0.8 {
        let to = 0.8 + 0.2 * (1.0 - (-(top - 0.8) / 0.45).exp());
        let white = ((top - 1.0) * 0.35).clamp(0.0, 0.8);
        c = (color * (to / top)).mix(V3::all(to), white);
    }
    exact(c, alpha)
}

fn exact(c: V3, alpha: f32) -> Pixel {
    let gamma = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    [
        gamma(c.x) * alpha,
        gamma(c.y) * alpha,
        gamma(c.z) * alpha,
        alpha,
    ]
}

fn linear(c: Color) -> V3 {
    v3(c.r, c.g, c.b).map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Smooth noise through space, around -0.5 to 0.5.
fn clouds(p: V3) -> f32 {
    let cell = p.map(f32::floor);
    let f = p - cell;
    let ease = f.map(|t| t * t * (3.0 - 2.0 * t));
    let (x, y, z) = (cell.x as i32, cell.y as i32, cell.z as i32);
    let at = |dx: i32, dy: i32, dz: i32| hash(x + dx, y + dy, (z + dz) as u32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let layer = |dz: i32| {
        let top = mix(at(0, 0, dz), at(1, 0, dz), ease.x);
        let bottom = mix(at(0, 1, dz), at(1, 1, dz), ease.x);
        mix(top, bottom, ease.y)
    };
    mix(layer(0), layer(1), ease.z) - 0.5
}

pub type Touched = Vec<(*const Item, Area)>;

/// Draws a model, sized to fit. Also tells where each named part is.
pub fn draw(
    item: &Item,
    model: &Model,
    ts: Transform,
    clip: Area,
    want_touched: bool,
) -> Option<(Layer, Touched)> {
    let stage = Stage::new(item, model)?;
    let window = match model.unit {
        Some(unit) => Window {
            x: -stage.center.dot(stage.right),
            y: -stage.center.dot(stage.up),
            size: 1.0 / unit,
        },
        None => stage.fit()?,
    };
    let back = ts.invert()?;
    let (w, h) = match model.unit {
        // Everything around where 0, 0, 0 is.
        Some(unit) => {
            let side = (stage.center.len() + stage.reach) * 2.4 * unit;
            (side, side)
        }
        None => model.size,
    };

    // Shadows on the floor go further than the model.
    // With a fixed unit there's room for it already.
    let line = match (model.ink, model.unit) {
        (Some((wide, _)), None) => wide / w.min(h),
        _ => 0.0,
    };
    let room = if stage.floor.is_some() { 0.6 } else { 0.02 } + line;
    let mut corners = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .map(|(x, y): (f32, f32)| (x * w * (0.5 + room), y * h * (0.5 + room)).into());
    ts.map_points(&mut corners);
    let edge = |f: fn(f32, f32) -> f32, v: [f32; 4]| v.into_iter().reduce(f).unwrap_or(0.0);
    let (xs, ys) = (corners.map(|p| p.x), corners.map(|p| p.y));
    let area = Area {
        x0: edge(f32::min, xs).floor() as i32 & !1,
        y0: edge(f32::min, ys).floor() as i32 & !1,
        x1: edge(f32::max, xs).ceil() as i32,
        y1: edge(f32::max, ys).ceil() as i32,
    }
    .and(&clip);
    if area.empty() {
        return None;
    }

    let ray = |x: f32, y: f32| {
        let lx = back.sx * x + back.kx * y + back.tx;
        let ly = back.ky * x + back.sy * y + back.ty;
        stage.ray(window.x + lx * window.size, window.y - ly * window.size)
    };

    // One look for every four pixels, then a closer one where something changes.
    const TILE: usize = 8;
    let (cols, rows) = (area.w().div_ceil(2), area.h().div_ceil(2));
    let (across, down) = (cols.div_ceil(TILE), rows.div_ceil(TILE));
    let pixel = window.size / scale_of(ts);
    let tiles: Vec<Tile> = (0..across * down)
        .into_par_iter()
        .map(|i| {
            let middle = |i: usize| ((i * TILE) as f32 + TILE as f32 / 2.0) * 2.0;
            let x = area.x0 as f32 + middle(i % across);
            let y = area.y0 as f32 + middle(i / across);
            // To the corner, and a bit more for what the lens spreads.
            stage.tile(ray(x, y), pixel * TILE as f32 * 1.42 * 1.8)
        })
        .collect();
    let tile = |col: usize, row: usize| &tiles[row / TILE * across + col / TILE];
    let coarse: Vec<Seen> = (0..cols * rows)
        .into_par_iter()
        .map_init(Vec::new, |near, i| {
            let (col, row) = (i % cols, i / cols);
            let x = area.x0 as f32 + col as f32 * 2.0 + 1.0;
            let y = area.y0 as f32 + row as f32 * 2.0 + 1.0;
            let tile = tile(col, row);
            stage.see(ray(x, y), tile, tile.start, |_, _| None, near)
        })
        .collect();
    let around = |i: usize| {
        let (x, y) = (i % cols, i / cols);
        let xs = x.saturating_sub(1)..(x + 2).min(cols);
        let ys = y.saturating_sub(1)..(y + 2).min(rows);
        let all = ys.flat_map(move |y| xs.clone().map(move |x| y * cols + x));
        all.map(|i| &coarse[i])
    };
    let differs = |i: usize| {
        let own = &coarse[i];
        around(i).any(|other| {
            let step = (0..4).map(|c| (own.color[c] - other.color[c]).abs());
            own.unit != other.unit
                || (own.unit.is_some() && own.normal.dot(other.normal) < 0.9)
                || step.fold(0.0, f32::max) > if model.toon { 0.02 } else { 0.15 }
        })
    };
    let edges: Vec<bool> = (0..cols * rows).into_par_iter().map(differs).collect();

    let mut layer = Layer::new(area);
    let mut glow = vec![0.0f32; layer.pixels.len()];
    let mut spots = vec![Spot::default(); layer.pixels.len()];
    let aw = area.w();
    let lines = layer.pixels.par_chunks_mut(aw).zip(glow.par_chunks_mut(aw));
    let lines = lines.zip(spots.par_chunks_mut(aw));
    lines
        .enumerate()
        .for_each_init(Vec::new, |near, (y, ((line, glow), spots))| {
            for x in 0..aw {
                let i = y / 2 * cols + x / 2;
                if !edges[i] {
                    (line[x], glow[x]) = (coarse[i].color, coarse[i].glow);
                    spots[x] = Spot::new(&coarse[i]);
                    continue;
                }
                let (px, py) = ((area.x0 + x as i32) as f32, (area.y0 + y as i32) as f32);
                // Off the grid, so that all four pixels that are merged later see another part.
                let (dx, dy) = match (x % 2, y % 2) {
                    (0, 0) => (0.75, 0.25),
                    (1, 0) => (0.75, 0.75),
                    (0, _) => (0.25, 0.25),
                    _ => (0.25, 0.75),
                };
                let known = |unit: usize, normal: V3| {
                    let same = around(i).filter(|s| s.unit == Some(unit) && s.light.is_some());
                    let nearest = same.map(|s| (s.normal.dot(normal), s.light));
                    let nearest = nearest.max_by(|a, b| a.0.total_cmp(&b.0))?;
                    (nearest.0 > 0.8).then_some(nearest.1).flatten()
                };
                let first = around(i).map(|s| s.far).fold(f32::MAX, f32::min);
                let tile = tile(x / 2, y / 2);
                let start = tile
                    .start
                    .max(first.min(stage.reach * 4.0) - stage.reach * 0.08);
                let seen = stage.see(ray(px + dx, py + dy), tile, start, known, near);
                (line[x], glow[x]) = (seen.color, seen.glow);
                spots[x] = Spot::new(&seen);
            }
        });
    if !model.toon && glow.iter().any(|g| *g > 0.0) {
        shine(&mut layer, &glow);
    }
    if let Some((wide, color)) = model.ink {
        let wide = wide * model.unit.unwrap_or(1.0) * scale_of(ts);
        stage.ink(&mut layer, &spots, wide, color, pixel);
    }

    let mut touched: Touched = Vec::new();
    if !want_touched {
        return Some((layer, touched));
    }
    for (i, seen) in coarse.iter().enumerate() {
        let Some(unit) = seen.unit else { continue };
        let (x, y) = (
            (i % cols) as i32 * 2 + area.x0,
            (i / cols) as i32 * 2 + area.y0,
        );
        let spot = Area {
            x0: x,
            y0: y,
            x1: x + 2,
            y1: y + 2,
        };
        let unit = &stage.units[unit];
        let body = if unit.bodies.len() == 1 {
            &unit.bodies[0]
        } else {
            let mut near = Vec::new();
            let ray = ray(x as f32 + 1.0, y as f32 + 1.0);
            stage.near(ray, 0.0, unit.glass, &mut near);
            match stage.march(ray, &near, 0.0) {
                Some(hit) => stage.units[hit.unit].nearest(hit.p),
                None => continue,
            }
        };
        for item in &body.items {
            match touched.iter_mut().find(|(i, _)| i == item) {
                Some((_, area)) => *area = area.with(&spot),
                None => touched.push((*item, spot)),
            }
        }
    }
    Some((layer, touched))
}

/// What a line needs to know about a pixel.
#[derive(Clone, Copy, Default)]
struct Spot {
    unit: Option<usize>,
    far: f32,
    normal: V3,
}

impl Spot {
    fn new(seen: &Seen) -> Spot {
        Spot {
            unit: seen.unit,
            far: seen.far,
            normal: seen.normal,
        }
    }
}

impl Stage<'_> {
    /// Draws lines around every part, and where one goes in front of itself.
    fn ink(&self, layer: &mut Layer, spots: &[Spot], wide: f32, color: Color, pixel: f32) {
        let (w, h) = (layer.area.w(), layer.area.h());
        let thick = |unit: usize| {
            let bodies = self.units[unit].bodies.iter();
            bodies.map(Body::thick).fold(0.0, f32::max) / pixel
        };
        let own: Vec<f32> = (0..self.units.len())
            .map(|u| wide * (thick(u) / (wide * 3.0)).clamp(0.35, 1.0))
            .collect();
        let line = |a: &Spot, b: &Spot| -> f32 {
            match (a.unit, b.unit) {
                (None, None) => 0.0,
                (Some(u), None) | (None, Some(u)) => own[u] * 1.2,
                (Some(x), Some(y)) if x != y => own[if a.far < b.far { x } else { y }] * 0.85,
                (Some(x), Some(_)) => {
                    if (a.far - b.far).abs() > self.reach * 0.05 {
                        own[x] * 0.85
                    } else if a.normal.dot(b.normal) < 0.6 {
                        own[x] * 0.5
                    } else {
                        0.0
                    }
                }
            }
        };
        let mut cover = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let here = &spots[y * w + x];
                let mut most = 0.0f32;
                if x + 1 < w {
                    most = most.max(line(here, &spots[y * w + x + 1]));
                }
                if y + 1 < h {
                    most = most.max(line(here, &spots[(y + 1) * w + x]));
                }
                if most <= 0.0 {
                    continue;
                }
                let r = most / 2.0;
                let side = (r + 1.0).ceil() as usize;
                for v in y.saturating_sub(side)..(y + side + 1).min(h) {
                    for u in x.saturating_sub(side)..(x + side + 1).min(w) {
                        let off = (u as f32 - x as f32).hypot(v as f32 - y as f32);
                        let spot = &mut cover[v * w + u];
                        *spot = spot.max((r + 0.5 - off).clamp(0.0, 1.0));
                    }
                }
            }
        }
        for (p, cover) in layer.pixels.iter_mut().zip(cover) {
            let a = cover * color.a;
            let ink = [color.r * a, color.g * a, color.b * a, a];
            *p = std::array::from_fn(|c| ink[c] + p[c] * (1.0 - a));
        }
    }
}

/// Light spreads from what glows onto everything around it.
fn shine(layer: &mut Layer, glow: &[f32]) {
    let (w, h) = (layer.area.w(), layer.area.h());
    let size = w.max(h) as f32 * 0.022;
    let planes: Vec<Vec<f32>> = (0..4)
        .into_par_iter()
        .map(|c| {
            let pixels = layer.pixels.iter().zip(glow);
            let mut plane: Vec<f32> = pixels.map(|(p, g)| p[c] * g).collect();
            blur(&mut plane, w, h, size);
            plane
        })
        .collect();
    let mut light = Layer::new(layer.area);
    for (i, p) in light.pixels.iter_mut().enumerate() {
        let a = planes[3][i];
        let k = (a * 1.7).min(0.9) / a.max(1e-6);
        *p = std::array::from_fn(|c| planes[c][i] * k);
    }
    layer.put(&light, &How::Over(Blend::Screen));
}

impl Stage<'_> {
    /// Finds where the model is with a small picture, so that it can fill its size.
    fn fit(&self) -> Option<Window> {
        const N: i32 = 160;
        let touches = |x: f32, y: f32, near: &mut Vec<usize>| {
            let ray = self.ray(x, y);
            for glass in [false, true] {
                self.near(ray, 0.0, glass, near);
                if self.march(ray, near, 0.0).is_some() {
                    return true;
                }
            }
            false
        };
        let mut found: Option<Area> = None;
        let step = self.reach * 2.4 / N as f32;
        let at = |i: i32| (i as f32 + 0.5) * step - self.reach * 1.2;
        let lines: Vec<Area> = (0..N)
            .into_par_iter()
            .filter_map(|y| {
                let mut near = Vec::new();
                let hits: Vec<i32> = (0..N)
                    .filter(|x| touches(at(*x), at(y), &mut near))
                    .collect();
                Some(Area {
                    x0: *hits.first()?,
                    y0: y,
                    x1: hits.last()? + 1,
                    y1: y + 1,
                })
            })
            .collect();
        for line in lines {
            found = Some(found.map_or(line, |f| f.with(&line)));
        }
        let a = found?;
        let (w, h) = (a.w() as f32 * step, a.h() as f32 * step);
        let middle = |a: i32, b: i32| (a + b) as f32 / 2.0 * step - self.reach * 1.2;
        Some(Window {
            x: middle(a.x0, a.x1),
            y: middle(a.y0, a.y1),
            size: (w / self.model.size.0).max(h / self.model.size.1),
        })
    }
}
