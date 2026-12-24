//! Points and turns in 3D. x goes right, y up, and z towards the viewer.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}

/// Each part with its own, like light on a color.
impl Mul for V3 {
    type Output = V3;
    fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}

impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        self * -1.0
    }
}

impl V3 {
    pub fn all(v: f32) -> V3 {
        v3(v, v, v)
    }

    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn unit(self) -> V3 {
        self * (1.0 / self.len().max(1e-9))
    }

    pub fn map(self, f: impl Fn(f32) -> f32) -> V3 {
        v3(f(self.x), f(self.y), f(self.z))
    }

    pub fn mix(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }

    pub fn most(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }

    pub fn turned(self, degrees: V3) -> V3 {
        let turn = |a: f32, b: f32, by: f32| {
            let (sin, cos) = by.to_radians().sin_cos();
            (a * cos - b * sin, a * sin + b * cos)
        };
        let (y, z) = turn(self.y, self.z, degrees.x);
        let (z, x) = turn(z, self.x, degrees.y);
        let (x, y) = turn(x, y, degrees.z);
        v3(x, y, z)
    }
}

/// Moves, turns and scales, and can flip. Never stretches, so distances stay right.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Where the three directions go. Each is one unit long.
    axes: [V3; 3],
    at: V3,
    pub scale: f32,
}

impl Place {
    pub const START: Place = Place {
        axes: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)],
        at: v3(0.0, 0.0, 0.0),
        scale: 1.0,
    };

    pub fn new(at: V3, degrees: V3, scale: f32) -> Place {
        Place {
            axes: Place::START.axes.map(|a| a.turned(degrees)),
            at,
            scale,
        }
    }

    pub fn flipped(x: f32, y: f32, z: f32) -> Place {
        let [a, b, c] = Place::START.axes;
        Place {
            axes: [a * x, b * y, c * z],
            ..Place::START
        }
    }

    pub fn out(&self, p: V3) -> V3 {
        self.at + self.direction(p) * self.scale
    }

    fn direction(&self, p: V3) -> V3 {
        self.axes[0] * p.x + self.axes[1] * p.y + self.axes[2] * p.z
    }

    /// Back to the coordinates of what was placed.
    pub fn back(&self, p: V3) -> V3 {
        let p = (p - self.at) * (1.0 / self.scale);
        v3(
            p.dot(self.axes[0]),
            p.dot(self.axes[1]),
            p.dot(self.axes[2]),
        )
    }

    pub fn then(&self, inner: &Place) -> Place {
        Place {
            axes: inner.axes.map(|a| self.direction(a)),
            at: self.out(inner.at),
            scale: self.scale * inner.scale,
        }
    }
}
