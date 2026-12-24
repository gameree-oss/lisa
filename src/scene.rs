//! A picture, ready to be drawn.

use tiny_skia::{LineCap, LineJoin, Path};

use crate::color::Color;
use crate::error::Pos;
use crate::paint::Paint;
use crate::space::V3;

#[derive(Debug)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    /// Whether 0, 0 is the middle of the canvas instead of its top left.
    pub centered: bool,
    pub background: Option<Paint>,
    /// Files to write, and how wide each one is.
    pub exports: Vec<(String, Option<u32>)>,
    pub items: Vec<Item>,
}

/// A shape or a group.
#[derive(Clone, Debug)]
pub struct Item {
    pub kind: String,
    pub name: Option<String>,
    pub pos: Pos,
    pub at: (f32, f32),
    pub rotate: f32,
    pub scale: (f32, f32),
    pub skew: (f32, f32),
    pub mirror: Mirror,
    pub repeat: Option<Repeat>,
    /// Groups have none.
    pub shape: Option<Shape>,
    pub fill: Vec<Paint>,
    pub stroke: Option<Stroke>,
    pub effects: Vec<Effect>,
    pub opacity: f32,
    pub blend: Blend,
    pub role: Role,
    pub hidden: bool,
    /// Set on items in a model, which are solid.
    pub at3: V3,
    pub rotate3: V3,
    pub mirror3: Option<(f32, f32, f32)>,
    pub solid: Option<Solid>,
    pub look: Look,
    /// How far the items in a group melt into each other.
    pub smooth: f32,
    /// Set on the model itself.
    pub model: Option<Model>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub path: Path,
    /// Lines have no inside to fill.
    pub open: bool,
    pub even_odd: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mirror {
    None,
    X,
    Y,
    Both,
}

#[derive(Clone, Copy, Debug)]
pub struct Repeat {
    pub count: u32,
    pub rotate: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub enum Solid {
    Ball(V3),
    Box(V3, f32),
    /// The radius at the bottom and at the top.
    Cylinder {
        r: (f32, f32),
        height: f32,
        round: f32,
    },
    Donut(f32, f32),
    Limb(Vec<V3>, Vec<f32>),
    /// The items in it are flat, and get a thickness.
    Slab {
        depth: f32,
        round: f32,
    },
    /// Spun around the y axis.
    Lathe(Path),
}

/// What a solid is made of. Nothing means the same as what it's in.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub color: Option<Paint>,
    pub material: Option<Material>,
    pub shine: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Material {
    Plastic,
    Matte,
    Skin,
    Metal,
    Stone,
    Wood,
    Cloth,
    Glass,
    Light,
}

/// How a model is looked at.
#[derive(Clone, Debug)]
pub struct Model {
    pub size: (f32, f32),
    pub turn: f32,
    pub tilt: f32,
    /// How wide the lens is, in degrees. 0 has no perspective.
    pub lens: f32,
    /// Where the light comes from, seen from the front: around, and up.
    pub light: (f32, f32),
    pub light_color: Color,
    pub rim: Color,
    /// A floor that only shows shadows, at a height or under everything.
    pub floor: Option<Option<f32>>,
    /// Flat colors with one shade, like in a cartoon.
    pub toon: bool,
    /// Lines around everything, and how wide they are.
    pub ink: Option<(f32, Color)>,
    /// Pixels for one unit. Without it, the model fills its size.
    pub unit: Option<f32>,
}

/// What an item does to what's already there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    Paint,
    /// Paint only where there's something already.
    Inside,
    /// Take away.
    Cut,
    /// Keep only what's under this.
    Mask,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Center,
    Inside,
    Outside,
}

#[derive(Clone, Debug)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    pub side: Side,
    pub cap: LineCap,
    pub join: LineJoin,
    pub dash: Option<Vec<f32>>,
}

macro_rules! blends {
    ($($name:ident $word:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Blend { $($name),* }

        impl Blend {
            pub const ALL: &[(&str, Blend)] = &[$(($word, Blend::$name)),*];
        }
    };
}

blends! {
    Normal "normal",
    Multiply "multiply",
    Screen "screen",
    Overlay "overlay",
    Add "add",
    SoftLight "soft_light",
    HardLight "hard_light",
    Darken "darken",
    Lighten "lighten",
    Dodge "dodge",
    Burn "burn",
    Difference "difference",
}

#[derive(Clone, Debug)]
pub enum Effect {
    Shadow {
        x: f32,
        y: f32,
        blur: f32,
        color: Color,
    },
    InnerShadow {
        x: f32,
        y: f32,
        blur: f32,
        color: Color,
    },
    Glow {
        size: f32,
        color: Color,
        strength: f32,
    },
    InnerGlow {
        size: f32,
        color: Color,
        strength: f32,
    },
    Outline {
        width: f32,
        paint: Paint,
    },
    Bevel {
        size: f32,
        angle: f32,
        strength: f32,
        light: Color,
        shade: Color,
        soften: f32,
    },
    Extrude {
        x: f32,
        y: f32,
        color: Color,
        to: Color,
    },
    Blur {
        size: f32,
    },
    Grain {
        amount: f32,
        size: f32,
        seed: u32,
    },
    Roughen {
        amount: f32,
        size: f32,
        seed: u32,
    },
    Pixelate {
        size: f32,
    },
    Tint {
        color: Color,
        amount: f32,
    },
    Adjust {
        brightness: f32,
        contrast: f32,
        saturation: f32,
        hue: f32,
    },
}
