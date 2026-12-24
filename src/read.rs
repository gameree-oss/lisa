//! Turns the entries of a config into a picture, and explains what's wrong with them.

use std::collections::HashMap;
use std::path::{Component, Path as FilePath, PathBuf};
use std::sync::Arc;

use tiny_skia::{LineCap, LineJoin};

use crate::color::Color;
use crate::error::{Error, Pos, Result, Source, err, suggest};
use crate::lexer::lex;
use crate::paint::Paint;
use crate::parser::{Arg, Block, Entry, EntryKind, Expr, ExprKind, parse};
use crate::picture::Picture;
use crate::scene::{
    Blend, Effect, Item, Look, Material, Mirror, Model, Repeat, Role, Scene, Shape, Side, Solid,
    Stroke,
};
use crate::shapes::{self, Point};
use crate::space::{V3, v3};
use crate::text;

#[derive(Clone, Debug)]
enum Value {
    Num(f32),
    Str(String),
    Color(Color),
    Paint(Paint),
    List(Vec<Value>),
    /// A word that isn't a named value, like `center`.
    Word(String),
}

impl Value {
    fn what(&self) -> String {
        match self {
            Value::Num(n) => format!("the number {n}"),
            Value::Str(s) => format!("the text \"{s}\""),
            Value::Color(_) => "a color".into(),
            Value::Paint(_) => "a paint".into(),
            Value::List(_) => "a list".into(),
            Value::Word(w) => format!("`{w}`"),
        }
    }
}

struct Val {
    name: Option<String>,
    value: Value,
    /// The word it was written as, in case that means something to the setting.
    word: Option<String>,
    pos: Pos,
}

const SHAPES: &[(&str, &[&str])] = &[
    ("circle", &["r"]),
    ("rect", &["size", "radius"]),
    ("ngon", &["sides", "r", "round"]),
    ("star", &["tips", "r", "round"]),
    ("ring", &["r"]),
    ("arc", &["r", "angles"]),
    ("pie", &["r", "angles"]),
    ("line", &["points"]),
    ("curve", &["points"]),
    ("brush", &["points", "width"]),
    ("poly", &["points", "round"]),
    ("blob", &["points"]),
    ("path", &["d"]),
    (
        "text",
        &[
            "text",
            "font",
            "size",
            "weight",
            "italic",
            "spacing",
            "line_height",
            "align",
        ],
    ),
    ("image", &["file", "size", "cutout"]),
    ("sprite", &["rows", "colors", "pixel"]),
    (
        "model",
        &[
            "size", "view", "lens", "light", "rim", "floor", "style", "ink", "unit",
        ],
    ),
];
/// What a model is made of.
const SOLIDS: &[(&str, &[&str])] = &[
    ("ball", &["r"]),
    ("box", &["size", "round"]),
    ("cylinder", &["r", "height", "round"]),
    ("limb", &["points", "width"]),
    ("donut", &["r"]),
    ("slab", &["depth", "round"]),
    ("lathe", &["points", "round"]),
];
const SOLID_GROUPS: &[&str] = &["group", "cut"];
const SOLID_COMMON: &[&str] = &[
    "at", "rotate", "scale", "mirror", "repeat", "color", "material", "shine", "smooth", "hidden",
];
const GROUPS: &[&str] = &["group", "layer", "inside", "cut", "mask"];
const COMMON: &[&str] = &[
    "at",
    "rotate",
    "scale",
    "skew",
    "mirror",
    "repeat",
    "fill",
    "stroke",
    "opacity",
    "blend",
    "hidden",
    "shadow",
    "inner_shadow",
    "glow",
    "inner_glow",
    "outline",
    "bevel",
    "extrude",
    "blur",
    "grain",
    "roughen",
    "pixelate",
    "tint",
    "adjust",
];
const TOP: &[&str] = &["canvas", "origin", "background", "export"];
const FUNCTIONS: &[&str] = &[
    "linear", "radial", "conic", "noise", "stripes", "dots", "checker", "image", "rgb", "hsl",
    "alpha", "mix", "lighten", "darken", "saturate", "hue",
];

/// Guards against files that define things inside themselves without end.
const MAX_ITEMS: usize = 50_000;
const MAX_DEPTH: usize = 64;
pub const MAX_SIZE: f32 = 8192.0;

type Own = HashMap<String, (Vec<Val>, Pos)>;
type Names = HashMap<String, Value>;

pub struct Reader {
    pub sources: Vec<Source>,
    /// The folder of the file that's drawn. Pictures and other files are found from there.
    folder: PathBuf,
    used: Vec<PathBuf>,
    globals: Names,
    /// Values from the command line, which win over the file's own.
    sets: Vec<(String, Expr)>,
    objects: HashMap<String, Block>,
    frames: Vec<Names>,
    count: usize,
    depth: usize,
    /// Whether what's read now is in a model.
    solid: bool,
}

impl Reader {
    pub fn new(folder: &FilePath) -> Self {
        Reader {
            sources: Vec::new(),
            folder: folder.to_owned(),
            used: Vec::new(),
            globals: Names::new(),
            sets: Vec::new(),
            objects: HashMap::new(),
            frames: Vec::new(),
            count: 0,
            depth: 0,
            solid: false,
        }
    }

    fn parse(&mut self, name: &str, text: String) -> Result<Vec<Entry>> {
        let file = self.sources.len();
        self.sources.push(Source {
            name: name.into(),
            text: text.clone(),
        });
        parse(lex(&text, file)?)
    }

    /// Replaces one of the named values, like `gold=#f00`.
    pub fn set(&mut self, text: &str) -> Result<()> {
        let entries = self.parse("--set", text.into())?;
        for entry in entries {
            match entry.kind {
                EntryKind::Name(name, value) => self.sets.push((name, value)),
                _ => return err(entry.pos, "write it like `gold=#ffc531`"),
            }
        }
        Ok(())
    }

    pub fn read(&mut self, name: &str, text: String) -> Result<Scene> {
        let entries = self.parse(name, text)?;
        let entries = self.collect(entries)?;
        for (name, value) in self.sets.clone() {
            let known = entries
                .iter()
                .any(|e| matches!(&e.kind, EntryKind::Name(n, _) if *n == name));
            if !known {
                let names = entries.iter().filter_map(|e| match &e.kind {
                    EntryKind::Name(n, _) => Some(n.as_str()),
                    _ => None,
                });
                let hint = suggest(&name, names);
                return err(value.pos, format!("the file has no value `{name}`{hint}"));
            }
            let value = self.value(&value)?;
            self.globals.insert(name, value);
        }

        let mut scene = Scene {
            width: 1024.0,
            height: 1024.0,
            centered: false,
            background: None,
            exports: Vec::new(),
            items: Vec::new(),
        };
        for entry in &entries {
            match &entry.kind {
                EntryKind::Name(name, value) => {
                    if !self.sets.iter().any(|(set, _)| set == name) {
                        let value = self.value(value)?;
                        self.globals.insert(name.clone(), value);
                    }
                }
                EntryKind::Setting(key, args) => self.top(&mut scene, key, args, entry.pos)?,
                EntryKind::Object { kind, name, body } => {
                    let item = self.item(kind, name.clone(), body, entry.pos)?;
                    scene.items.push(item);
                }
                EntryKind::Define(..) | EntryKind::Use(_) => {}
            }
        }
        Ok(scene)
    }

    /// Takes out the objects, and brings in what other files have.
    fn collect(&mut self, entries: Vec<Entry>) -> Result<Vec<Entry>> {
        let mut all = Vec::new();
        for entry in entries {
            match &entry.kind {
                EntryKind::Define(name, body) => {
                    if built_in(name) {
                        return err(entry.pos, format!("`{name}` is already built in"));
                    }
                    if self.objects.insert(name.clone(), body.clone()).is_some() {
                        return err(entry.pos, format!("there are two objects called `{name}`"));
                    }
                }
                EntryKind::Use(file) => {
                    let path = self.file(file, entry.pos)?;
                    if self.used.contains(&path) {
                        continue;
                    }
                    self.used.push(path.clone());
                    let text = std::fs::read_to_string(&path).map_err(|e| Error {
                        pos: Some(entry.pos),
                        message: format!("can't read {}: {e}", path.display()),
                    })?;
                    let inner = self.parse(file, text)?;
                    // Only objects and names, so that a file can also be a picture of its own.
                    let inner = self.collect(inner)?;
                    all.extend(
                        inner
                            .into_iter()
                            .filter(|e| matches!(e.kind, EntryKind::Name(..))),
                    );
                }
                _ => all.push(entry),
            }
        }
        Ok(all)
    }

    /// Files are only read from the picture's own folder.
    fn file(&self, name: &str, pos: Pos) -> Result<PathBuf> {
        if !stays_inside(name) {
            return err(
                pos,
                "files have to be in the same folder as this one, or below it. Copy it there first",
            );
        }
        Ok(self.folder.join(name))
    }

    fn top(&mut self, scene: &mut Scene, key: &str, args: &[Arg], pos: Pos) -> Result<()> {
        let vals = self.vals(args)?;
        match key {
            "canvas" => {
                let n = numbers(&vals, pos)?;
                let (w, h) = pair(&n, pos, "canvas: 1024, 1024")?;
                if !(1.0..=MAX_SIZE).contains(&w) || !(1.0..=MAX_SIZE).contains(&h) {
                    return err(pos, format!("a canvas goes from 1 to {MAX_SIZE} pixels"));
                }
                (scene.width, scene.height) = (w.round(), h.round());
            }
            "origin" => {
                scene.centered = word(&vals, pos, &[("center", true), ("top_left", false)])?;
            }
            "background" => scene.background = paints(&vals)?.pop(),
            "export" => {
                let name = string(&vals, pos)?;
                if !stays_inside(&name) || !name.ends_with(".png") {
                    return err(pos, "exports are .png files in this folder, or below it");
                }
                let width = match vals.get(1) {
                    Some(val) => {
                        let n = number(val)?;
                        if !(1.0..=MAX_SIZE).contains(&n) {
                            return err(val.pos, format!("the width goes from 1 to {MAX_SIZE}"));
                        }
                        Some(n as u32)
                    }
                    None => None,
                };
                scene.exports.push((name, width));
            }
            _ => {
                let hint = suggest(key, TOP.iter().copied());
                let list = words(TOP);
                return err(
                    pos,
                    format!("the picture has no setting `{key}`{hint}. It has {list}"),
                );
            }
        }
        Ok(())
    }

    fn item(&mut self, kind: &str, name: Option<String>, body: &Block, pos: Pos) -> Result<Item> {
        self.count += 1;
        if self.count > MAX_ITEMS || self.depth > MAX_DEPTH {
            return err(
                pos,
                "this is too much to draw. Does an object contain itself?",
            );
        }
        let mut item = Item {
            kind: kind.into(),
            name,
            pos,
            at: (0.0, 0.0),
            rotate: 0.0,
            scale: (1.0, 1.0),
            skew: (0.0, 0.0),
            mirror: Mirror::None,
            repeat: None,
            shape: None,
            fill: Vec::new(),
            stroke: None,
            effects: Vec::new(),
            opacity: 1.0,
            blend: Blend::Normal,
            role: match kind {
                "inside" => Role::Inside,
                "cut" => Role::Cut,
                "mask" => Role::Mask,
                _ => Role::Paint,
            },
            hidden: false,
            at3: V3::default(),
            rotate3: V3::default(),
            mirror3: None,
            solid: None,
            look: Look::default(),
            smooth: 0.0,
            model: None,
            items: Vec::new(),
        };
        self.depth += 1;
        let result = self.fill_item(&mut item, kind, body);
        self.depth -= 1;
        result.map(|()| item)
    }

    fn fill_item(&mut self, item: &mut Item, kind: &str, body: &Block) -> Result<()> {
        let mut own = HashMap::new();
        if let Some(object) = self.objects.get(kind).cloned() {
            let given = self.given(kind, &object, body)?;
            // An object sees its own names and the file's, but not those around where it's used.
            let around = std::mem::replace(&mut self.frames, vec![given]);
            let result = self.entries(item, &object, &mut own, Names::contains_key);
            self.frames = around;
            result?;
            self.frames.push(Names::new());
            let result = self.entries(item, body, &mut own, |_, _| true);
            self.frames.pop();
            return result;
        }

        let (shapes, groups) = kinds(self.solid);
        let params = shapes.iter().find(|(k, _)| *k == kind).map(|(_, p)| *p);
        if params.is_none() && !groups.contains(&kind) {
            if built_in(kind) {
                return err(
                    item.pos,
                    if self.solid {
                        format!("`{kind}` is flat. In a `model`, put it in a `slab`")
                    } else {
                        format!("`{kind}` is solid, so it has to be in a `model`")
                    },
                );
            }
            let known = shapes.iter().map(|(k, _)| *k);
            let known = known.chain(groups.iter().copied());
            let hint = suggest(kind, known.chain(self.objects.keys().map(String::as_str)));
            return err(item.pos, format!("there's no object `{kind}`{hint}"));
        }
        self.frames.push(Names::new());
        let result = self.entries(item, body, &mut own, |_, _| false);
        self.frames.pop();
        result?;
        if kind == "model" {
            item.model = Some(model(&own)?);
        } else if params.is_some() && self.solid {
            item.solid = Some(solid(kind, &own, item.pos)?);
        } else if params.is_some() {
            self.shape(item, kind, own)?;
        }
        Ok(())
    }

    /// The values an object is used with, in place of its own.
    fn given(&mut self, kind: &str, object: &Block, body: &Block) -> Result<Names> {
        let known: Vec<&str> = object
            .iter()
            .filter_map(|e| match &e.kind {
                EntryKind::Name(name, _) => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let mut given = Names::new();
        for entry in body.iter() {
            if let EntryKind::Name(name, value) = &entry.kind {
                if !known.contains(&name.as_str()) {
                    let hint = suggest(name, known.iter().copied());
                    return err(entry.pos, format!("`{kind}` has no value `{name}`{hint}"));
                }
                given.insert(name.clone(), self.value(value)?);
            }
        }
        Ok(given)
    }

    /// Goes through a block. Settings only some shapes have end up in `own`.
    fn entries(
        &mut self,
        item: &mut Item,
        block: &Block,
        own: &mut Own,
        skip: fn(&Names, &String) -> bool,
    ) -> Result<()> {
        for entry in block.iter() {
            match &entry.kind {
                EntryKind::Name(name, value) => {
                    if self.frames.last().is_some_and(|f| skip(f, name)) {
                        continue;
                    }
                    let value = self.value(value)?;
                    if let Some(frame) = self.frames.last_mut() {
                        frame.insert(name.clone(), value);
                    }
                }
                EntryKind::Setting(key, args) => {
                    let vals = self.vals(args)?;
                    self.setting(item, key, vals, entry.pos, own)?;
                }
                EntryKind::Object { kind, name, body } => {
                    let around = self.solid;
                    self.solid = match item.kind.as_str() {
                        "model" => true,
                        "slab" => false,
                        _ => around,
                    };
                    let child = self.item(kind, name.clone(), body, entry.pos);
                    self.solid = around;
                    item.items.push(child?);
                }
                EntryKind::Define(..) | EntryKind::Use(_) => {
                    return err(entry.pos, "this has to be outside of everything else");
                }
            }
        }
        Ok(())
    }

    fn setting(
        &mut self,
        item: &mut Item,
        key: &str,
        vals: Vec<Val>,
        pos: Pos,
        own: &mut Own,
    ) -> Result<()> {
        let shapes = kinds(self.solid).0;
        let params = shapes
            .iter()
            .find(|(k, _)| *k == item.kind)
            .map_or(&[][..], |(_, p)| *p);
        if params.contains(&key) {
            own.insert(key.into(), (vals, pos));
            return Ok(());
        }
        if self.solid {
            return solid_setting(item, key, vals, pos, params);
        }
        match key {
            "at" => item.at = pair(&numbers(&vals, pos)?, pos, "at: 100, 200")?,
            "rotate" => item.rotate = one(&vals, pos)?,
            "scale" => {
                let n = numbers(&vals, pos)?;
                item.scale = (n[0], *n.get(1).unwrap_or(&n[0]));
            }
            "skew" => {
                let n = numbers(&vals, pos)?;
                item.skew = (n[0], *n.get(1).unwrap_or(&0.0));
            }
            "mirror" => {
                item.mirror = word(
                    &vals,
                    pos,
                    &[
                        ("x", Mirror::X),
                        ("y", Mirror::Y),
                        ("both", Mirror::Both),
                        ("none", Mirror::None),
                    ],
                )?;
            }
            "repeat" => {
                let p = Params::new(
                    vals,
                    pos,
                    &[
                        ("count", N(1.0)),
                        ("rotate", N(0.0)),
                        ("x", N(0.0)),
                        ("y", N(0.0)),
                        ("scale", N(1.0)),
                    ],
                )?;
                let count = p.n("count");
                if !(1.0..=1000.0).contains(&count) {
                    return err(pos, "`repeat` goes from 1 to 1000");
                }
                item.repeat = Some(Repeat {
                    count: count as u32,
                    rotate: p.n("rotate"),
                    x: p.n("x"),
                    y: p.n("y"),
                    z: 0.0,
                    scale: p.n("scale"),
                });
            }
            "fill" => item.fill = paints(&vals)?,
            "stroke" => item.stroke = stroke(vals, pos)?,
            "opacity" => item.opacity = one(&vals, pos)?.clamp(0.0, 1.0),
            "blend" => item.blend = word(&vals, pos, Blend::ALL)?,
            "hidden" => item.hidden = truth(&vals, pos)?,
            _ => match effect(key, vals, pos)? {
                Some(effect) => item.effects.push(effect),
                None => {
                    let kind = &item.kind;
                    let known = COMMON.iter().chain(params).copied();
                    let hint = suggest(key, known);
                    let own = if params.is_empty() {
                        String::new()
                    } else {
                        format!(". Its own settings are {}", words(params))
                    };
                    return err(pos, format!("`{kind}` has no setting `{key}`{hint}{own}"));
                }
            },
        }
        Ok(())
    }

    /// Works out the outline, now that all settings are known.
    fn shape(&mut self, item: &mut Item, kind: &str, mut own: Own) -> Result<()> {
        let at = item.pos;
        let need = |key: &str, own: &Own| -> Result<Vec<f32>> {
            match own.get(key) {
                Some((vals, pos)) => numbers(vals, *pos),
                None => err(at, format!("this `{kind}` needs `{key}`")),
            }
        };
        let opt = |key: &str, or: f32| match own.get(key) {
            Some((vals, pos)) => one(vals, *pos),
            None => Ok(or),
        };
        let points = |own: &Own| match own.get("points") {
            Some((vals, pos)) => points(vals, *pos),
            None => err(at, format!("this `{kind}` needs `points`")),
        };
        let string_of = |key: &str| match own.get(key) {
            Some((vals, pos)) => string(vals, *pos).map(Some),
            None => Ok(None),
        };
        let fail = |message: String| Error {
            pos: Some(at),
            message,
        };

        let mut open = false;
        let path = match kind {
            "circle" => {
                let r = need("r", &own)?;
                shapes::ellipse(r[0], *r.get(1).unwrap_or(&r[0]))
            }
            "rect" => {
                let size = need("size", &own)?;
                let r = match own.contains_key("radius") {
                    true => need("radius", &own)?,
                    false => vec![0.0],
                };
                let corners = match r[..] {
                    [a, b, c, d] => [a, b, c, d],
                    _ => [r[0]; 4],
                };
                shapes::rect(size[0], *size.get(1).unwrap_or(&size[0]), corners)
            }
            "ngon" => {
                let sides = opt("sides", 6.0)?.clamp(3.0, 360.0);
                let points = shapes::ngon(sides as usize, need("r", &own)?[0]);
                shapes::polygon(&points, opt("round", 0.0)?)
            }
            "star" => {
                let tips = opt("tips", 5.0)?.clamp(2.0, 360.0);
                let r = need("r", &own)?;
                let inner = *r.get(1).unwrap_or(&(r[0] * 0.5));
                let points = shapes::star(tips as usize, r[0], inner);
                shapes::polygon(&points, opt("round", 0.0)?)
            }
            "ring" => {
                let r = need("r", &own)?;
                shapes::ring(r[0], *r.get(1).unwrap_or(&(r[0] * 0.7)))
            }
            "arc" | "pie" => {
                open = kind == "arc";
                let angles = need("angles", &own)?;
                let (from, to) = pair(&angles, at, "angles: 0, 90")?;
                shapes::arc(need("r", &own)?[0], from, to, !open)
            }
            "line" => {
                open = true;
                shapes::line(&points(&own)?)
            }
            "curve" => {
                open = true;
                shapes::smooth(&points(&own)?, false)
            }
            "brush" => shapes::brush(&points(&own)?, &need("width", &own)?),
            "poly" => shapes::polygon(&points(&own)?, opt("round", 0.0)?),
            "blob" => shapes::smooth(&points(&own)?, true),
            "path" => {
                let d = string_of("d")?.ok_or_else(|| fail("this `path` needs `d`".into()))?;
                Some(shapes::svg(&d).map_err(fail)?)
            }
            "text" => {
                let text = string_of("text")?
                    .ok_or_else(|| fail("this `text` needs `text: \"...\"`".into()))?;
                let font = string_of("font")?;
                let align = match own.get("align") {
                    Some((vals, pos)) => word(
                        vals,
                        *pos,
                        &[("left", -1.0), ("center", 0.0), ("right", 1.0)],
                    )?,
                    None => 0.0,
                };
                let italic = match own.get("italic") {
                    Some((vals, pos)) => truth(vals, *pos)?,
                    None => false,
                };
                text::outline(&text::Text {
                    text: &text,
                    font: font.as_deref(),
                    size: opt("size", 48.0)?,
                    weight: opt("weight", 400.0)?.clamp(1.0, 1000.0) as u16,
                    italic,
                    spacing: opt("spacing", 0.0)?,
                    line_height: opt("line_height", 1.2)?,
                    align,
                })
                .map_err(fail)?
            }
            "image" => {
                let name = string_of("file")?
                    .ok_or_else(|| fail("this `image` needs `file: \"...\"`".into()))?;
                let cutout = match own.get("cutout") {
                    Some((vals, pos)) => Some(one(vals, *pos)?),
                    None => None,
                };
                let picture = self.picture(&name, cutout, at)?;
                let (w, h) = (picture.width as f32, picture.height as f32);
                let (w, h) = match own.contains_key("size") {
                    true => {
                        let size = need("size", &own)?;
                        (size[0], *size.get(1).unwrap_or(&(size[0] * h / w)))
                    }
                    false => (w, h),
                };
                item.fill.insert(0, Paint::Picture(picture));
                shapes::rect(w, h, [0.0; 4])
            }
            "sprite" => {
                let pixel = opt("pixel", 1.0)?;
                let picture = sprite(own.remove("rows"), own.remove("colors"), at)?;
                let (w, h) = (picture.width as f32 * pixel, picture.height as f32 * pixel);
                item.fill.insert(0, Paint::Picture(Arc::new(picture)));
                shapes::rect(w, h, [0.0; 4])
            }
            _ => unreachable!("every shape in SHAPES is handled"),
        };
        match path {
            Some(path) => {
                item.shape = Some(Shape {
                    path,
                    open,
                    even_odd: kind == "ring",
                });
            }
            // Text can be empty, and shapes can be flat.
            None if kind == "text" => item.hidden = true,
            None => return err(at, format!("this `{kind}` has no area. Check its numbers")),
        }
        // Gray clay, so that a shape without colors can still be seen.
        if item.fill.is_empty() && item.stroke.is_none() {
            let gray = Paint::Solid(Color::new(0.5, 0.5, 0.5, 1.0));
            if open {
                item.stroke = Some(new_stroke(gray));
            } else {
                item.fill.push(gray);
            }
        }
        Ok(())
    }

    fn picture(&self, name: &str, cutout: Option<f32>, pos: Pos) -> Result<Arc<Picture>> {
        let path = self.file(name, pos)?;
        let picture = Picture::load(&path, cutout).map_err(|e| Error {
            pos: Some(pos),
            message: format!("can't read {}: {e}", path.display()),
        })?;
        Ok(Arc::new(picture))
    }

    fn vals(&mut self, args: &[Arg]) -> Result<Vec<Val>> {
        args.iter()
            .map(|arg| {
                Ok(Val {
                    name: arg.name.clone(),
                    value: self.value(&arg.value)?,
                    word: match &arg.value.kind {
                        ExprKind::Name(word) => Some(word.clone()),
                        _ => None,
                    },
                    pos: arg.value.pos,
                })
            })
            .collect()
    }

    fn value(&mut self, expr: &Expr) -> Result<Value> {
        Ok(match &expr.kind {
            ExprKind::Num(n) => Value::Num(*n as f32),
            ExprKind::Str(s) => Value::Str(s.clone()),
            ExprKind::Color(c) => Value::Color(*c),
            ExprKind::Name(name) => {
                let mut scopes = self.frames.iter().rev().chain([&self.globals]);
                match scopes.find_map(|names| names.get(name)) {
                    Some(value) => value.clone(),
                    None => Value::Word(name.clone()),
                }
            }
            ExprKind::List(items) => Value::List(
                items
                    .iter()
                    .map(|item| self.value(item))
                    .collect::<Result<_>>()?,
            ),
            ExprKind::Call(name, args) => {
                let vals = self.vals(args)?;
                self.call(name, vals, expr.pos)?
            }
        })
    }

    fn call(&mut self, name: &str, vals: Vec<Val>, pos: Pos) -> Result<Value> {
        const A: (&str, Kind) = ("a", C(Color::BLACK));
        const B: (&str, Kind) = ("b", C(Color::CLEAR));
        let color_and = |vals, other: &'static str, or: f32| -> Result<(Color, f32)> {
            let p = Params::new(vals, pos, &[("color", Needed), (other, N(or))])?;
            Ok((p.c("color"), p.n(other)))
        };
        Ok(match name {
            "linear" | "radial" | "conic" => {
                let (stops, rest): (Vec<Val>, Vec<Val>) = vals
                    .into_iter()
                    .partition(|v| v.name.is_none() && !matches!(v.value, Value::Num(_)));
                let stops = color_stops(&stops, pos)?;
                let spec: &[(&'static str, Kind)] = match name {
                    "linear" => &[("angle", N(90.0))],
                    "radial" => &[("r", N(1.0)), ("at", P(0.0, 0.0))],
                    _ => &[("angle", N(0.0)), ("at", P(0.0, 0.0))],
                };
                let p = Params::new(rest, pos, spec)?;
                Value::Paint(match name {
                    "linear" => Paint::Linear {
                        stops,
                        angle: p.n("angle"),
                    },
                    "radial" => Paint::Radial {
                        stops,
                        at: p.p("at"),
                        r: p.n("r").max(1e-3),
                    },
                    _ => Paint::Conic {
                        stops,
                        at: p.p("at"),
                        angle: p.n("angle"),
                    },
                })
            }
            "noise" => {
                let spec = [
                    A,
                    B,
                    ("size", P(40.0, 0.0)),
                    ("detail", N(3.0)),
                    ("contrast", N(1.5)),
                    ("seed", N(1.0)),
                ];
                let p = Params::new(vals, pos, &spec)?;
                let (x, y) = p.p("size");
                let y = if y == 0.0 { x } else { y };
                Value::Paint(Paint::Noise {
                    a: p.c("a"),
                    b: p.c("b"),
                    size: (x.max(0.1), y.max(0.1)),
                    detail: p.n("detail") as u32,
                    contrast: p.n("contrast"),
                    seed: p.n("seed") as u32,
                })
            }
            "stripes" => {
                let p = Params::new(vals, pos, &[A, B, ("width", N(20.0)), ("angle", N(45.0))])?;
                Value::Paint(Paint::Stripes {
                    a: p.c("a"),
                    b: p.c("b"),
                    width: p.n("width").max(0.1),
                    angle: p.n("angle"),
                })
            }
            "dots" => {
                let p = Params::new(vals, pos, &[A, B, ("r", N(6.0)), ("gap", N(24.0))])?;
                Value::Paint(Paint::Dots {
                    a: p.c("a"),
                    b: p.c("b"),
                    r: p.n("r"),
                    gap: p.n("gap").max(0.1),
                })
            }
            "checker" => {
                let p = Params::new(vals, pos, &[A, B, ("size", N(20.0))])?;
                Value::Paint(Paint::Checker {
                    a: p.c("a"),
                    b: p.c("b"),
                    size: p.n("size").max(0.1),
                })
            }
            "image" => {
                let cutout = match vals.get(1) {
                    Some(val) => Some(number(val)?),
                    None => None,
                };
                let picture = self.picture(&string(&vals, pos)?, cutout, pos)?;
                Value::Paint(Paint::Picture(picture))
            }
            "rgb" | "hsl" => {
                let n = numbers(&vals, pos)?;
                let ([a, b, c] | [a, b, c, _]) = n[..] else {
                    return err(pos, format!("write it like `{name}(200, 80%, 50%)`"));
                };
                let alpha = n.get(3).copied().unwrap_or(1.0);
                Value::Color(if name == "hsl" {
                    Color::from_hsl(a, b, c, alpha)
                } else {
                    Color::new(a / 255.0, b / 255.0, c / 255.0, alpha).clamped()
                })
            }
            "alpha" => {
                let (color, a) = color_and(vals, "alpha", 0.5)?;
                Value::Color(color.alpha(a).clamped())
            }
            "lighten" => {
                let (color, by) = color_and(vals, "by", 0.2)?;
                Value::Color(color.lighten(by))
            }
            "darken" => {
                let (color, by) = color_and(vals, "by", 0.2)?;
                Value::Color(color.lighten(-by))
            }
            "saturate" => {
                let (color, by) = color_and(vals, "by", 0.2)?;
                Value::Color(color.saturate(by))
            }
            "hue" => {
                let (color, by) = color_and(vals, "by", 30.0)?;
                Value::Color(color.turn_hue(by))
            }
            "mix" => {
                let spec = [("a", Needed), ("b", Needed), ("by", N(0.5))];
                let p = Params::new(vals, pos, &spec)?;
                Value::Color(p.c("a").mix(p.c("b"), p.n("by")))
            }
            _ => {
                let hint = suggest(name, FUNCTIONS.iter().copied());
                return err(pos, format!("there's no `{name}(...)`{hint}"));
            }
        })
    }
}

/// Whether a kind comes with Lisa, instead of being defined in a file.
pub fn built_in(kind: &str) -> bool {
    [false, true].iter().any(|solid| {
        let (shapes, groups) = kinds(*solid);
        groups.contains(&kind) || shapes.iter().any(|(k, _)| *k == kind)
    })
}

type Kinds = &'static [(&'static str, &'static [&'static str])];

fn kinds(solid: bool) -> (Kinds, &'static [&'static str]) {
    if solid {
        (SOLIDS, SOLID_GROUPS)
    } else {
        (SHAPES, GROUPS)
    }
}

/// Settings of everything in a model.
fn solid_setting(
    item: &mut Item,
    key: &str,
    vals: Vec<Val>,
    pos: Pos,
    params: &[&str],
) -> Result<()> {
    let three = |vals| -> Result<V3> {
        let p = Params::new(vals, pos, &[("x", N(0.0)), ("y", N(0.0)), ("z", N(0.0))])?;
        Ok(v3(p.n("x"), p.n("y"), p.n("z")))
    };
    match key {
        "at" => item.at3 = three(vals)?,
        "rotate" => item.rotate3 = three(vals)?,
        "scale" => {
            let scale = one(&vals, pos)?;
            if scale <= 0.0 {
                return err(pos, "in a model, `scale` is one number above 0");
            }
            item.scale = (scale, scale);
        }
        "mirror" => {
            let flips = [
                ("x", Some((-1.0, 1.0, 1.0))),
                ("y", Some((1.0, -1.0, 1.0))),
                ("z", Some((1.0, 1.0, -1.0))),
                ("none", None),
            ];
            item.mirror3 = word(&vals, pos, &flips)?;
        }
        "repeat" => {
            let spec = [
                ("count", N(1.0)),
                ("rotate", N(0.0)),
                ("x", N(0.0)),
                ("y", N(0.0)),
                ("z", N(0.0)),
                ("scale", N(1.0)),
            ];
            let p = Params::new(vals, pos, &spec)?;
            let count = p.n("count");
            if !(1.0..=200.0).contains(&count) || p.n("scale") <= 0.0 {
                return err(pos, "in a model, `repeat` goes from 1 to 200");
            }
            item.repeat = Some(Repeat {
                count: count as u32,
                rotate: p.n("rotate"),
                x: p.n("x"),
                y: p.n("y"),
                z: p.n("z"),
                scale: p.n("scale"),
            });
        }
        "color" | "fill" => item.look.color = paints(&vals)?.pop(),
        "material" => item.look.material = Some(word(&vals, pos, MATERIALS)?),
        "shine" => item.look.shine = Some(one(&vals, pos)?.clamp(0.0, 1.0)),
        "smooth" => item.smooth = one(&vals, pos)?.max(0.0),
        "hidden" => item.hidden = truth(&vals, pos)?,
        _ => {
            let kind = &item.kind;
            let hint = suggest(key, SOLID_COMMON.iter().chain(params).copied());
            let all: Vec<&str> = params.iter().chain(SOLID_COMMON).copied().collect();
            let list = words(&all);
            return err(
                pos,
                format!("in a model, `{kind}` has no setting `{key}`{hint}. It has {list}"),
            );
        }
    }
    Ok(())
}

const MATERIALS: &[(&str, Material)] = &[
    ("plastic", Material::Plastic),
    ("matte", Material::Matte),
    ("skin", Material::Skin),
    ("metal", Material::Metal),
    ("stone", Material::Stone),
    ("wood", Material::Wood),
    ("cloth", Material::Cloth),
    ("glass", Material::Glass),
    ("light", Material::Light),
];

fn model(own: &Own) -> Result<Model> {
    let mut model = Model {
        size: (900.0, 900.0),
        turn: 30.0,
        tilt: 18.0,
        lens: 25.0,
        light: (-40.0, 50.0),
        light_color: Color::new(1.0, 0.97, 0.92, 1.0),
        rim: Color::new(0.75, 0.85, 1.0, 1.0),
        floor: None,
        toon: false,
        ink: None,
        unit: None,
    };
    if let Some((vals, pos)) = own.get("size") {
        let n = numbers(vals, *pos)?;
        model.size = (n[0], *n.get(1).unwrap_or(&n[0]));
        if model.size.0 <= 0.0 || model.size.1 <= 0.0 {
            return err(*pos, "the size has to be above 0");
        }
    }
    if let Some((vals, pos)) = own.get("view") {
        (model.turn, model.tilt) = match &vals[0].value {
            Value::Word(_) => word(
                vals,
                *pos,
                &[
                    ("front", (0.0, 5.0)),
                    ("side", (90.0, 5.0)),
                    ("left", (90.0, 5.0)),
                    ("right", (-90.0, 5.0)),
                    ("back", (180.0, 5.0)),
                    ("top", (0.0, 80.0)),
                    ("iso", (45.0, 35.0)),
                    ("hero", (25.0, -8.0)),
                ],
            )?,
            _ => pair(&numbers(vals, *pos)?, *pos, "view: 30, 18")?,
        };
    }
    if let Some((vals, pos)) = own.get("lens") {
        model.lens = one(vals, *pos)?.clamp(0.0, 100.0);
    }
    if let Some((vals, pos)) = own.get("light") {
        let mut n = Vec::new();
        for val in vals {
            match &val.value {
                Value::Color(c) => model.light_color = *c,
                _ => n.push(number(val)?),
            }
        }
        if !n.is_empty() {
            model.light = pair(&n, *pos, "light: -40, 50, #fff")?;
        }
    }
    if let Some((vals, pos)) = own.get("rim") {
        model.rim = match &vals[0].value {
            Value::Color(c) => *c,
            Value::Word(w) if w == "none" => Color::BLACK,
            _ => return err(*pos, "expected a color, or `none`"),
        };
    }
    if let Some((vals, pos)) = own.get("floor") {
        model.floor = match &vals[0].value {
            Value::Num(n) => Some(Some(*n)),
            _ => word(vals, *pos, &[("shadow", Some(None)), ("none", None)])?,
        };
    }
    if let Some((vals, pos)) = own.get("style") {
        model.toon = word(vals, *pos, &[("toon", true), ("render", false)])?;
        if model.toon {
            model.ink = Some((model.size.0.min(model.size.1) * 0.009, INK));
        }
    }
    if let Some((vals, pos)) = own.get("ink") {
        let (mut wide, mut color) = model.ink.unwrap_or((model.size.0 * 0.009, INK));
        for val in vals {
            match &val.value {
                Value::Color(c) => color = *c,
                Value::Word(w) if w == "none" => wide = 0.0,
                _ => wide = number(val)?,
            }
        }
        if !(0.0..=200.0).contains(&wide) {
            return err(*pos, "lines go from 0 to 200 wide");
        }
        model.ink = (wide > 0.0).then_some((wide, color));
    }
    if let Some((vals, pos)) = own.get("unit") {
        let unit = one(vals, *pos)?;
        if unit <= 0.0 {
            return err(*pos, "a unit has to be larger than 0 pixels");
        }
        model.unit = Some(unit);
    }
    Ok(model)
}

const INK: Color = Color::new(0.13, 0.06, 0.07, 1.0);

fn solid(kind: &str, own: &Own, at: Pos) -> Result<Solid> {
    let need = |key: &str| match own.get(key) {
        Some((vals, pos)) => numbers(vals, *pos),
        None => err(at, format!("this `{kind}` needs `{key}`")),
    };
    let opt = |key: &str, or: f32| match own.get(key) {
        Some((vals, pos)) => one(vals, *pos),
        None => Ok(or),
    };
    let three = |n: Vec<f32>| match n[..] {
        [a] => Ok(V3::all(a)),
        [a, b] => Ok(v3(a, b, a)),
        [a, b, c] => Ok(v3(a, b, c)),
        _ => err(at, "this takes up to three numbers"),
    };
    let above = |v: f32| v > 0.0;
    let round = opt("round", 0.0)?.max(0.0);
    let (solid, fine) = match kind {
        "ball" => {
            let r = three(need("r")?)?;
            (Solid::Ball(r), above(r.x) && above(r.y) && above(r.z))
        }
        "box" => {
            let s = three(need("size")?)?;
            (Solid::Box(s, round), above(s.x) && above(s.y) && above(s.z))
        }
        "cylinder" => {
            let r = need("r")?;
            let r = (r[0], *r.get(1).unwrap_or(&r[0]));
            let height = opt("height", r.0.max(r.1) * 2.0)?;
            let fine = r.0 >= 0.0 && r.1 >= 0.0 && above(r.0 + r.1) && above(height);
            (Solid::Cylinder { r, height, round }, fine)
        }
        "donut" => {
            let r = need("r")?;
            let thick = *r.get(1).unwrap_or(&(r[0] * 0.25));
            (Solid::Donut(r[0], thick), above(r[0]) && above(thick))
        }
        "limb" => {
            let Some((vals, pos)) = own.get("points") else {
                return err(at, "this `limb` needs `points`");
            };
            let mut points = Vec::new();
            for val in vals {
                let n = numbers(std::slice::from_ref(val), val.pos)?;
                match n[..] {
                    [x, y] => points.push(v3(x, y, 0.0)),
                    [x, y, z] => points.push(v3(x, y, z)),
                    _ => return err(val.pos, "expected a point, like `(10, 20, 5)`"),
                }
            }
            if points.len() < 2 {
                return err(*pos, "write at least two points");
            }
            let width = need("width")?;
            let fine = width.iter().all(|w| *w >= 0.0) && width.iter().any(|w| above(*w));
            (Solid::Limb(points, width), fine)
        }
        "slab" => {
            let depth = opt("depth", 20.0)?;
            (Solid::Slab { depth, round }, above(depth))
        }
        _ => {
            let Some((vals, pos)) = own.get("points") else {
                return err(
                    at,
                    "this `lathe` needs `points`, like `(0, 0), (40, 0), (30, 80)`",
                );
            };
            let half = points(vals, *pos)?;
            if half.iter().any(|p| p.0 < 0.0) {
                return err(
                    *pos,
                    "x is how far from the middle it is, so it can't be below 0",
                );
            }
            // The other half, and y the way flat drawings have it.
            let mut whole: Vec<Point> = half.iter().map(|p| (p.0, -p.1)).collect();
            whole.extend(
                half.iter()
                    .rev()
                    .filter(|p| p.0 > 0.0)
                    .map(|p| (-p.0, -p.1)),
            );
            match shapes::polygon(&whole, round) {
                Some(path) => (Solid::Lathe(path), true),
                None => return err(*pos, "write at least two points"),
            }
        }
    };
    if !fine {
        return err(
            at,
            format!("this `{kind}` has no size. Its numbers have to be above 0"),
        );
    }
    Ok(solid)
}

fn stays_inside(name: &str) -> bool {
    !name.is_empty()
        && FilePath::new(name)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn words(list: &[&str]) -> String {
    let quoted: Vec<String> = list.iter().map(|w| format!("`{w}`")).collect();
    quoted.join(", ")
}

fn number(val: &Val) -> Result<f32> {
    match &val.value {
        Value::Num(n) => Ok(*n),
        Value::Word(w) => err(val.pos, format!("nothing is called `{w}`")),
        other => err(
            val.pos,
            format!("expected a number, found {}", other.what()),
        ),
    }
}

/// All numbers, also those in lists. There's always at least one.
fn numbers(vals: &[Val], pos: Pos) -> Result<Vec<f32>> {
    fn add(value: &Value, pos: Pos, all: &mut Vec<f32>) -> Result<()> {
        match value {
            Value::Num(n) => all.push(*n),
            Value::List(items) => {
                for item in items {
                    add(item, pos, all)?;
                }
            }
            Value::Word(w) => return err(pos, format!("nothing is called `{w}`")),
            other => return err(pos, format!("expected a number, found {}", other.what())),
        }
        Ok(())
    }
    let mut all = Vec::new();
    for val in vals {
        add(&val.value, val.pos, &mut all)?;
    }
    if all.is_empty() {
        return err(pos, "this needs a number");
    }
    Ok(all)
}

fn one(vals: &[Val], pos: Pos) -> Result<f32> {
    match numbers(vals, pos)?[..] {
        [n] => Ok(n),
        _ => err(pos, "this takes one number"),
    }
}

fn pair(n: &[f32], pos: Pos, like: &str) -> Result<Point> {
    match n {
        [x, y] => Ok((*x, *y)),
        _ => err(pos, format!("this takes two numbers, like `{like}`")),
    }
}

fn points(vals: &[Val], pos: Pos) -> Result<Vec<Point>> {
    let n = numbers(vals, pos)?;
    if n.len() < 4 || n.len() % 2 != 0 {
        return err(
            pos,
            "write at least two points, like `points: (0, 0), (50, 80)`",
        );
    }
    Ok(n.chunks(2).map(|p| (p[0], p[1])).collect())
}

fn string(vals: &[Val], pos: Pos) -> Result<String> {
    match vals.first().map(|v| &v.value) {
        Some(Value::Str(s)) => Ok(s.clone()),
        _ => err(pos, "expected text in quotes"),
    }
}

fn truth(vals: &[Val], pos: Pos) -> Result<bool> {
    word(vals, pos, &[("true", true), ("false", false)])
}

fn word<T: Copy>(vals: &[Val], pos: Pos, known: &[(&str, T)]) -> Result<T> {
    if let [val] = vals
        && let Some(written) = &val.word
        && let Some((_, value)) = known.iter().find(|(w, _)| w == written)
    {
        return Ok(*value);
    }
    let found = match vals {
        [val] => match &val.value {
            Value::Word(w) => w.as_str(),
            _ => "",
        },
        _ => "",
    };
    match known.iter().find(|(w, _)| *w == found) {
        Some((_, value)) => Ok(*value),
        None => {
            let list: Vec<&str> = known.iter().map(|(w, _)| *w).collect();
            err(pos, format!("expected one of {}", words(&list)))
        }
    }
}

fn paint(value: &Value, pos: Pos) -> Result<Paint> {
    match value {
        Value::Color(c) => Ok(Paint::Solid(*c)),
        Value::Paint(p) => Ok(p.clone()),
        Value::Word(w) => err(pos, format!("nothing is called `{w}`")),
        other => err(
            pos,
            format!("expected a color or a paint, found {}", other.what()),
        ),
    }
}

/// Paints on top of each other. `none` gives nothing.
fn paints(vals: &[Val]) -> Result<Vec<Paint>> {
    if let [val] = vals
        && matches!(&val.value, Value::Word(w) if w == "none")
    {
        return Ok(vec![Paint::Solid(Color::CLEAR)]);
    }
    vals.iter().map(|v| paint(&v.value, v.pos)).collect()
}

/// Colors, each alone or with its place as `(#fff, 30%)`. The rest is spread evenly.
fn color_stops(vals: &[Val], pos: Pos) -> Result<Vec<(f32, Color)>> {
    if vals.len() < 2 {
        return err(pos, "a gradient needs at least two colors");
    }
    let mut stops = Vec::new();
    for (i, val) in vals.iter().enumerate() {
        let even = i as f32 / (vals.len() - 1) as f32;
        stops.push(match &val.value {
            Value::Color(c) => (even, *c),
            Value::Word(w) => return err(val.pos, format!("nothing is called `{w}`")),
            Value::List(items) => match items[..] {
                [Value::Color(c), Value::Num(at)] => (at, c),
                _ => return err(val.pos, "write a color and its place, like `(#fff, 30%)`"),
            },
            other => {
                return err(val.pos, format!("expected a color, found {}", other.what()));
            }
        });
    }
    if stops.windows(2).any(|w| w[0].0 > w[1].0) {
        return err(pos, "the colors' places have to go up, from 0% to 100%");
    }
    Ok(stops)
}

#[derive(Clone, Debug)]
enum Kind {
    N(f32),
    C(Color),
    /// Two numbers. One alone leaves the second at 0.
    P(f32, f32),
    /// A color or any other paint.
    Any(Paint),
    /// A color that can't be left out.
    Needed,
}
use Kind::{Any, C, N, Needed, P};

/// Values matched to what a setting takes, by name or else by type and order.
struct Params(Vec<(&'static str, Kind)>);

impl Params {
    fn new(vals: Vec<Val>, pos: Pos, spec: &[(&'static str, Kind)]) -> Result<Params> {
        let mut slots = spec.to_vec();
        let mut taken = vec![false; spec.len()];
        let names: Vec<&str> = spec.iter().map(|(n, _)| *n).collect();
        for val in vals {
            let slot = match &val.name {
                Some(name) => match names.iter().position(|n| n == name) {
                    Some(i) => i,
                    None => {
                        let hint = suggest(name, names.iter().copied());
                        let list = words(&names);
                        return err(
                            val.pos,
                            format!("there's no `{name}` here{hint}. It takes {list}"),
                        );
                    }
                },
                None => {
                    let fits = |kind: &Kind| match val.value {
                        Value::Num(_) => matches!(kind, N(_) | P(..)),
                        Value::List(_) => matches!(kind, P(..)),
                        Value::Color(_) => matches!(kind, C(_) | Needed | Any(_)),
                        Value::Paint(_) => matches!(kind, Any(_)),
                        _ => false,
                    };
                    match (0..spec.len()).find(|&i| !taken[i] && fits(&spec[i].1)) {
                        Some(i) => i,
                        None => {
                            if let Value::Word(w) = &val.value {
                                return err(val.pos, format!("nothing is called `{w}`"));
                            }
                            let what = val.value.what();
                            let list = words(&names);
                            return err(
                                val.pos,
                                format!("there's no place for {what} here. It takes {list}"),
                            );
                        }
                    }
                }
            };
            taken[slot] = true;
            slots[slot].1 = match (&spec[slot].1, &val.value) {
                (N(_), _) => N(number(&val)?),
                (P(..), Value::List(items)) => match items[..] {
                    [Value::Num(x), Value::Num(y)] => P(x, y),
                    _ => return err(val.pos, "expected two numbers, like `(1, 2)`"),
                },
                (P(..), _) => P(number(&val)?, 0.0),
                (C(_) | Needed, Value::Color(c)) => C(*c),
                (Any(_), value) => Any(paint(value, val.pos)?),
                (_, Value::Word(w)) => {
                    return err(val.pos, format!("nothing is called `{w}`"));
                }
                (_, other) => {
                    return err(val.pos, format!("expected a color, found {}", other.what()));
                }
            };
        }
        if let Some((name, _)) = slots.iter().find(|(_, k)| matches!(k, Needed)) {
            return err(pos, format!("this needs a color for `{name}`"));
        }
        Ok(Params(slots))
    }

    fn get(&self, name: &str) -> &Kind {
        let slot = self.0.iter().find(|(n, _)| *n == name);
        &slot.expect("a name from the spec").1
    }

    fn n(&self, name: &str) -> f32 {
        match self.get(name) {
            N(n) => *n,
            _ => 0.0,
        }
    }

    fn c(&self, name: &str) -> Color {
        match self.get(name) {
            C(c) => *c,
            _ => Color::CLEAR,
        }
    }

    fn p(&self, name: &str) -> (f32, f32) {
        match self.get(name) {
            P(x, y) => (*x, *y),
            _ => (0.0, 0.0),
        }
    }

    fn paint(&self, name: &str) -> Paint {
        match self.get(name) {
            Any(p) => p.clone(),
            _ => Paint::Solid(self.c(name)),
        }
    }
}

fn new_stroke(paint: Paint) -> Stroke {
    Stroke {
        paint,
        width: 4.0,
        side: Side::Center,
        cap: LineCap::Round,
        join: LineJoin::Round,
        dash: None,
    }
}

fn stroke(vals: Vec<Val>, pos: Pos) -> Result<Option<Stroke>> {
    let mut stroke = new_stroke(Paint::Solid(Color::BLACK));
    for val in vals {
        let at = val.pos;
        let vals = std::slice::from_ref(&val);
        match val.name.as_deref() {
            None => match &val.value {
                Value::Num(n) => stroke.width = *n,
                Value::Word(w) if w == "none" => return Ok(None),
                value => stroke.paint = paint(value, at)?,
            },
            Some("color") => stroke.paint = paint(&val.value, at)?,
            Some("width") => stroke.width = number(&val)?,
            Some("side") => {
                stroke.side = word(
                    vals,
                    at,
                    &[
                        ("center", Side::Center),
                        ("inside", Side::Inside),
                        ("outside", Side::Outside),
                    ],
                )?;
            }
            Some("cap") => {
                stroke.cap = word(
                    vals,
                    at,
                    &[
                        ("round", LineCap::Round),
                        ("flat", LineCap::Butt),
                        ("square", LineCap::Square),
                    ],
                )?;
            }
            Some("join") => {
                stroke.join = word(
                    vals,
                    at,
                    &[
                        ("round", LineJoin::Round),
                        ("sharp", LineJoin::Miter),
                        ("bevel", LineJoin::Bevel),
                    ],
                )?;
            }
            Some("dash") => {
                let mut dash = numbers(vals, at)?;
                if dash.len() % 2 == 1 {
                    dash.extend(dash.clone());
                }
                stroke.dash = Some(dash);
            }
            Some(name) => {
                let known = ["color", "width", "side", "cap", "join", "dash"];
                let hint = suggest(name, known);
                let list = words(&known);
                return err(
                    at,
                    format!("a stroke has no `{name}`{hint}. It takes {list}"),
                );
            }
        }
    }
    if stroke.width <= 0.0 {
        return err(
            pos,
            "a stroke's width has to be above 0. `stroke: none` removes it",
        );
    }
    Ok(Some(stroke))
}

fn effect(key: &str, vals: Vec<Val>, pos: Pos) -> Result<Option<Effect>> {
    let shade = |a| C(Color::BLACK.alpha(a));
    let white = C(Color::WHITE);
    let read = |spec: &[(&'static str, Kind)]| Params::new(vals, pos, spec);
    Ok(Some(match key {
        "shadow" | "inner_shadow" => {
            let p = read(&[
                ("x", N(0.0)),
                ("y", N(12.0)),
                ("blur", N(24.0)),
                ("color", shade(0.45)),
            ])?;
            let (x, y, blur, color) = (p.n("x"), p.n("y"), p.n("blur"), p.c("color"));
            if key == "shadow" {
                Effect::Shadow { x, y, blur, color }
            } else {
                Effect::InnerShadow { x, y, blur, color }
            }
        }
        "glow" | "inner_glow" => {
            let p = read(&[("size", N(30.0)), ("color", white), ("strength", N(1.0))])?;
            let (size, color, strength) = (p.n("size"), p.c("color"), p.n("strength"));
            if key == "glow" {
                Effect::Glow {
                    size,
                    color,
                    strength,
                }
            } else {
                Effect::InnerGlow {
                    size,
                    color,
                    strength,
                }
            }
        }
        "outline" => {
            let black = Any(Paint::Solid(Color::BLACK));
            let p = read(&[("width", N(8.0)), ("color", black)])?;
            Effect::Outline {
                width: p.n("width"),
                paint: p.paint("color"),
            }
        }
        "bevel" => {
            let p = read(&[
                ("size", N(20.0)),
                ("strength", N(0.6)),
                ("angle", N(-120.0)),
                ("soften", N(0.3)),
                ("light", white),
                ("shade", shade(1.0)),
            ])?;
            Effect::Bevel {
                size: p.n("size").max(0.5),
                angle: p.n("angle"),
                strength: p.n("strength"),
                light: p.c("light"),
                shade: p.c("shade"),
                soften: p.n("soften"),
            }
        }
        "extrude" => {
            let p = read(&[
                ("x", N(0.0)),
                ("y", N(20.0)),
                ("color", shade(1.0)),
                ("to", C(Color::CLEAR)),
            ])?;
            let (color, to) = (p.c("color"), p.c("to"));
            Effect::Extrude {
                x: p.n("x"),
                y: p.n("y"),
                color,
                to: if to.a == 0.0 { color } else { to },
            }
        }
        "blur" => Effect::Blur {
            size: read(&[("size", N(10.0))])?.n("size"),
        },
        "grain" | "roughen" => {
            let rough = key == "roughen";
            let p = read(&[
                ("amount", N(if rough { 6.0 } else { 0.1 })),
                ("size", N(if rough { 40.0 } else { 1.0 })),
                ("seed", N(1.0)),
            ])?;
            let (amount, size) = (p.n("amount"), p.n("size").max(0.1));
            let seed = p.n("seed") as u32;
            if rough {
                Effect::Roughen { amount, size, seed }
            } else {
                Effect::Grain { amount, size, seed }
            }
        }
        "pixelate" => Effect::Pixelate {
            size: read(&[("size", N(8.0))])?.n("size").max(1.0),
        },
        "tint" => {
            let p = read(&[("color", Needed), ("amount", N(1.0))])?;
            Effect::Tint {
                color: p.c("color"),
                amount: p.n("amount").clamp(0.0, 1.0),
            }
        }
        "adjust" => {
            let p = read(&[
                ("brightness", N(0.0)),
                ("contrast", N(0.0)),
                ("saturation", N(0.0)),
                ("hue", N(0.0)),
            ])?;
            Effect::Adjust {
                brightness: p.n("brightness"),
                contrast: p.n("contrast"),
                saturation: p.n("saturation"),
                hue: p.n("hue"),
            }
        }
        _ => return Ok(None),
    }))
}

fn sprite(
    rows: Option<(Vec<Val>, Pos)>,
    colors: Option<(Vec<Val>, Pos)>,
    at: Pos,
) -> Result<Picture> {
    let Some((rows, _)) = rows else {
        return err(
            at,
            "this `sprite` needs `rows`, like `rows: \".xx.\", \"xxxx\"`",
        );
    };
    let mut key = HashMap::from([('.', Color::CLEAR), (' ', Color::CLEAR)]);
    for val in colors.map(|c| c.0).unwrap_or_default() {
        let letter = val.name.as_deref().map(|n| n.chars().collect::<Vec<_>>());
        match (letter.as_deref(), &val.value) {
            (Some([letter]), Value::Color(color)) => {
                key.insert(*letter, *color);
            }
            _ => return err(val.pos, "name each color with one letter, like `r=#f00`"),
        }
    }
    let mut lines = Vec::new();
    for val in &rows {
        let Value::Str(row) = &val.value else {
            return err(val.pos, "expected a row of letters in quotes");
        };
        let mut line = Vec::new();
        for letter in row.chars() {
            match key.get(&letter) {
                Some(color) => line.push(*color),
                None => return err(val.pos, format!("`colors` has no `{letter}`")),
            }
        }
        lines.push((line, val.pos));
    }
    let width = lines[0].0.len();
    if width == 0 {
        return err(at, "the rows are empty");
    }
    if let Some((line, pos)) = lines.iter().find(|(line, _)| line.len() != width) {
        let n = line.len();
        return err(
            *pos,
            format!("this row has {n} pixels, while the first has {width}"),
        );
    }
    let height = lines.len();
    let pixels = lines.into_iter().flat_map(|(line, _)| line).collect();
    Ok(Picture::new(width, height, pixels, true))
}
