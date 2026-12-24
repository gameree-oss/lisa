//! A picture, ready to be drawn.

use tiny_skia::{LineCap, LineJoin, Path};

use crate::color::Color;
use crate::error::Pos;
use crate::paint::Paint;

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
    pub scale: f32,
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
