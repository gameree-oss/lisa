//! Colors, and mixing them the way eyes expect (in OKLab).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Color { r, g, b, a }
    }

    pub const CLEAR: Color = Color::new(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Color = Color::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Color = Color::new(1.0, 1.0, 1.0, 1.0);

    pub fn from_hex(hex: &str) -> Option<Color> {
        let digits: Vec<f32> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|d| d as f32))
            .collect::<Option<_>>()?;
        let v: Vec<f32> = match digits.len() {
            3 | 4 => digits.iter().map(|d| d / 15.0).collect(),
            6 | 8 => digits
                .chunks(2)
                .map(|d| (d[0] * 16.0 + d[1]) / 255.0)
                .collect(),
            _ => return None,
        };
        Some(Color::new(
            v[0],
            v[1],
            v[2],
            v.get(3).copied().unwrap_or(1.0),
        ))
    }

    /// Hue in degrees, the rest from 0 to 1.
    pub fn from_hsl(h: f32, s: f32, l: f32, a: f32) -> Color {
        let part = |n: f32| {
            let k = (n + h / 30.0).rem_euclid(12.0);
            l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        Color::new(part(0.0), part(8.0), part(4.0), a).clamped()
    }

    pub fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }

    pub fn clamped(self) -> Color {
        let c = |v: f32| v.clamp(0.0, 1.0);
        Color::new(c(self.r), c(self.g), c(self.b), c(self.a))
    }

    pub fn mix(self, other: Color, t: f32) -> Color {
        if t <= 0.0 || self == other {
            return self;
        }
        if t >= 1.0 {
            return other;
        }
        // Clear has no color of its own, so fading to it keeps the other's.
        let (mut a, mut b) = (self, other);
        if a.a == 0.0 {
            a = b.alpha(0.0);
        }
        if b.a == 0.0 {
            b = a.alpha(0.0);
        }
        let (x, y) = (a.lab(), b.lab());
        let lab = std::array::from_fn(|i| x[i] + (y[i] - x[i]) * t);
        Color::from_lab(lab, a.a + (b.a - a.a) * t)
    }

    pub fn lighten(self, amount: f32) -> Color {
        let [l, a, b] = self.lab();
        // Colors lose some of their strength on the way to white or black.
        let to = if amount > 0.0 { 1.0 } else { 0.0 };
        let t = amount.abs().min(1.0);
        let keep = 1.0 - t * t;
        Color::from_lab([l + (to - l) * t, a * keep, b * keep], self.a)
    }

    pub fn saturate(self, amount: f32) -> Color {
        let [l, a, b] = self.lab();
        let k = (1.0 + amount).max(0.0);
        Color::from_lab([l, a * k, b * k], self.a)
    }

    pub fn turn_hue(self, degrees: f32) -> Color {
        let [l, a, b] = self.lab();
        let (sin, cos) = degrees.to_radians().sin_cos();
        Color::from_lab([l, a * cos - b * sin, a * sin + b * cos], self.a)
    }

    pub fn lab(self) -> [f32; 3] {
        let lin = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (lin(self.r), lin(self.g), lin(self.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    }

    pub fn from_lab([l, a, b]: [f32; 3], alpha: f32) -> Color {
        let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let gamma = |v: f32| {
            if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            }
        };
        Color::new(
            gamma(4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z),
            gamma(-1.268_438 * x + 2.609_757_4 * y - 0.341_319_38 * z),
            gamma(-0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z),
            alpha,
        )
        .clamped()
    }
}
