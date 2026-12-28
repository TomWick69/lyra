//! What styles draw on: letters, boxes, lines and pictures, each a quad for the GPU.

use crate::text::{Entry, FontId, Shape, Shaped, Text, SPREAD};
use bytemuck::{Pod, Zeroable};
use glam::{vec2, vec3, Affine2, Mat4, Quat, Vec2};
use lyra_core::icons::Icon;
use lyra_core::Rgb;

pub const GLYPH: f32 = 0.0;
pub const RECT: f32 = 1.0;
pub const IMAGE: f32 = 2.0;
pub const LIGHT: f32 = 3.0;
pub const BACKDROP: f32 = 4.0;

/// One instance for the shader. Corners go clockwise from the top left; `z` is
/// the perspective divisor.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Quad {
    pub p: [[f32; 4]; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub color2: [f32; 4],
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub motion: [f32; 2],
    pub blur: f32,
    pub kind: f32,
}

/// How a letter is coloured.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub color: Rgb,
    /// Colour of the letter's right edge, or of everything right of `split`.
    pub right: Rgb,
    /// Where the colour changes, in pixels from the letter's origin.
    pub split: Option<f32>,
    pub alpha: f32,
    /// Extra boldness, in ems.
    pub weight: f32,
    /// Pixels.
    pub blur: f32,
    pub glow: f32,
    /// How much of the dark halo it keeps.
    pub shadow: f32,
}

impl Ink {
    pub fn new(color: Rgb) -> Self {
        Ink { color, right: color, split: None, alpha: 1.0, weight: 0.0, blur: 0.0, glow: 0.0, shadow: 1.0 }
    }
    pub fn alpha(mut self, a: f32) -> Self {
        self.alpha *= a;
        self
    }
    pub fn blur(mut self, px: f32) -> Self {
        self.blur = px;
        self
    }
    pub fn weight(mut self, em: f32) -> Self {
        self.weight = em;
        self
    }
    pub fn glow(mut self, g: f32) -> Self {
        self.glow = g;
        self
    }
}

/// Where a letter is, relative to its place in the word.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// Ems.
    pub shift: Vec2,
    pub turn: f32,
    pub scale: f32,
    pub ink: Ink,
}

impl Pose {
    pub fn still(ink: Ink) -> Self {
        Pose { shift: Vec2::ZERO, turn: 0.0, scale: 1.0, ink }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RectLook {
    pub color: [f32; 4],
    /// Bottom colour of a top-to-bottom blend.
    pub color2: [f32; 4],
    pub radius: f32,
    /// Above zero draws only an outline this wide.
    pub border: f32,
    /// Softness of the edge, for shadows and glows.
    pub feather: f32,
    pub turn: f32,
    pub blur: f32,
}

impl RectLook {
    pub fn fill(color: [f32; 4]) -> Self {
        RectLook { color, color2: color, radius: 0.0, border: 0.0, feather: 0.0, turn: 0.0, blur: 0.0 }
    }
    pub fn radius(mut self, r: f32) -> Self {
        self.radius = r;
        self
    }
    pub fn feather(mut self, f: f32) -> Self {
        self.feather = f;
        self
    }
    pub fn border(mut self, b: f32) -> Self {
        self.border = b;
        self
    }
    pub fn to(mut self, c: [f32; 4]) -> Self {
        self.color2 = c;
        self
    }
    pub fn turn(mut self, t: f32) -> Self {
        self.turn = t;
        self
    }
    pub fn blur(mut self, b: f32) -> Self {
        self.blur = b;
        self
    }
}

/// Bulges what is drawn around a point, as a glass ball would.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    pub center: Vec2,
    pub radius: Vec2,
    pub power: f32,
}

impl Lens {
    fn bend(&self, p: Vec2) -> Vec2 {
        let d = (p - self.center) / self.radius;
        let r = d.length();
        // Magnify the middle, squeeze the rim, and never fold over.
        let k = self.power;
        let f = (1.0 + k) / (1.0 + k * (r * r).min(9.0));
        self.center + d * f * self.radius
    }
}

pub struct Canvas<'a> {
    pub text: &'a mut Text,
    pub quads: Vec<Quad>,
    keys: Vec<u64>,
    scope: u64,
    count: u64,
    pub size: Vec2,
    pub xf: Affine2,
    camera: Option<Mat4>,
    pub depth: f32,
    pub lens: Option<Lens>,
    pub alpha: f32,
    /// Dark halo behind letters, 0 to 1.
    pub shadow: f32,
    /// Added to every letter's own glow.
    pub glow: f32,
}

impl<'a> Canvas<'a> {
    pub fn new(text: &'a mut Text, size: Vec2) -> Self {
        Canvas {
            text,
            quads: Vec::new(),
            keys: Vec::new(),
            scope: 0,
            count: 0,
            size,
            xf: Affine2::IDENTITY,
            camera: None,
            depth: 0.0,
            lens: None,
            alpha: 1.0,
            shadow: 0.0,
            glow: 0.0,
        }
    }

    /// Names what is drawn next, so motion blur can find the same thing a moment ago.
    pub fn scope(&mut self, id: usize) {
        self.scope = (id as u64).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.count = 0;
    }

    /// Draws `f` tilted in space: `turn` about `center`, `away` pixels back.
    pub fn in_space(&mut self, center: Vec2, turn: Quat, away: f32, f: impl FnOnce(&mut Self)) {
        let focal = self.size.y * 1.6;
        let mut lens = Mat4::IDENTITY;
        lens.z_axis.w = 1.0 / focal;
        let c = vec3(center.x, center.y, 0.0);
        let m = Mat4::from_translation(c)
            * lens
            * Mat4::from_translation(vec3(0.0, 0.0, away))
            * Mat4::from_quat(turn)
            * Mat4::from_translation(-c);
        let old = self.camera.replace(m);
        f(self);
        self.camera = old;
        self.depth = 0.0;
    }

    /// Where a point ends up on screen.
    pub fn project(&self, p: Vec2) -> [f32; 4] {
        let p = self.xf.transform_point2(p);
        let p = self.lens.map_or(p, |l| l.bend(p));
        match self.camera {
            None => [p.x, p.y, 1.0, 0.0],
            Some(m) => {
                let v = m * vec3(p.x, p.y, self.depth).extend(1.0);
                let w = v.w.max(0.05);
                [v.x / w, v.y / w, w, 0.0]
            }
        }
    }

    fn push(&mut self, mut q: Quad, corners: [Vec2; 4]) {
        q.p = corners.map(|c| self.project(c));
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        for p in q.p {
            lo = lo.min(vec2(p[0], p[1]));
            hi = hi.max(vec2(p[0], p[1]));
        }
        self.count += 1;
        // Off screen, with room for blur.
        let m = self.size.y * 0.1;
        if hi.x < -m || hi.y < -m || lo.x > self.size.x + m || lo.y > self.size.y + m {
            return;
        }
        self.keys.push(self.scope ^ self.count.wrapping_mul(0xff51_afd7_ed55_8ccd));
        self.quads.push(q);
    }

    /// One letter or icon. `at` is its origin on the baseline, `pivot` what it
    /// turns and grows around, both in pixels.
    pub fn shape(&mut self, shape: Shape, at: Vec2, pivot: Vec2, em: f32, pose: &Pose) {
        let alpha = pose.ink.alpha * self.alpha;
        if alpha < 0.004 || pose.scale < 0.004 {
            return;
        }
        let Some(e) = self.text.entry(shape) else { return };
        let xf = Affine2::from_scale_angle_translation(Vec2::splat(pose.scale), pose.turn, pivot + pose.shift * em)
            * Affine2::from_translation(-pivot);
        if self.shadow * pose.ink.shadow > 0.01 {
            let mut s = pose.ink;
            s.color = Rgb(0.0, 0.0, 0.0);
            s.right = s.color;
            s.split = None;
            self.glyph_quads(&e, at, em, &xf, &s, alpha * self.shadow * s.shadow, true);
        }
        self.glyph_quads(&e, at, em, &xf, &pose.ink, alpha, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn glyph_quads(&mut self, e: &Entry, at: Vec2, em: f32, xf: &Affine2, ink: &Ink, alpha: f32, halo: bool) {
        let to_uv = |px: f32| e.uv[0] + (px / em - e.min.x) * crate::text::EM;
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: e.uv,
            color: ink.color.a(alpha),
            color2: ink.right.a(alpha),
            a: [
                ink.weight * crate::text::EM,
                SPREAD,
                if halo { 1.0 } else { ink.glow + self.glow },
                ink.split.map_or(-1.0e4, to_uv),
            ],
            b: e.uv,
            motion: [0.0; 2],
            blur: if halo { -1.0 } else { ink.blur },
            kind: GLYPH,
        };
        let n = if self.lens.is_some() { 5 } else { 1 };
        for j in 0..n {
            for i in 0..n {
                let f = |k: usize| k as f32 / n as f32;
                let (u0, u1, v0, v1) = (f(i), f(i + 1), f(j), f(j + 1));
                let mut part = q;
                let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
                part.uv = [
                    mix(e.uv[0], e.uv[2], u0),
                    mix(e.uv[1], e.uv[3], v0),
                    mix(e.uv[0], e.uv[2], u1),
                    mix(e.uv[1], e.uv[3], v1),
                ];
                let c = |u: f32, v: f32| {
                    xf.transform_point2(at + vec2(mix(e.min.x, e.max.x, u), mix(e.min.y, e.max.y, v)) * em)
                };
                self.push(part, [c(u0, v0), c(u1, v0), c(u1, v1), c(u0, v1)]);
            }
        }
    }

    /// A word, letter by letter. `at` is its left end on the baseline.
    pub fn word(&mut self, s: &Shaped, at: Vec2, em: f32, mut pose: impl FnMut(usize, f32) -> Option<Pose>) {
        for (i, l) in s.letters.iter().enumerate() {
            let Some(p) = pose(i, l.x) else { continue };
            let left = at + vec2(l.x * em, 0.0);
            let pivot = left + vec2(l.w * 0.5, -s.cap * 0.5) * em;
            for (shape, d) in &l.glyphs {
                let mut p = p;
                p.ink.split = p.ink.split.map(|x| x - (l.x + d.x) * em);
                self.shape(*shape, left + *d * em, pivot, em, &p);
            }
        }
    }

    pub fn icon(&mut self, icon: Icon, center: Vec2, size: f32, pose: &Pose) {
        self.shape(Shape::Icon(icon), center, center, size, pose);
    }

    /// Text that just sits there. Returns its width in pixels.
    pub fn label(&mut self, font: FontId, text: &str, at: Vec2, em: f32, align: f32, ink: Ink) -> f32 {
        let mut width = 0.0;
        let space = 0.26;
        let words: Vec<_> = text.split(' ').map(|w| self.text.shape(font, w)).collect();
        for (i, s) in words.iter().enumerate() {
            width += s.width + if i > 0 { space } else { 0.0 };
        }
        let mut x = at.x - width * em * align;
        for s in &words {
            self.word(s, vec2(x, at.y), em, |_, _| Some(Pose::still(ink)));
            x += (s.width + space) * em;
        }
        width * em
    }

    pub fn measure(&mut self, font: FontId, text: &str) -> f32 {
        let words: Vec<_> = text.split(' ').map(|w| self.text.shape(font, w).width).collect();
        words.iter().sum::<f32>() + 0.26 * (words.len() as f32 - 1.0)
    }

    pub fn rect(&mut self, center: Vec2, half: Vec2, look: RectLook) {
        let mut look = look;
        look.color[3] *= self.alpha;
        look.color2[3] *= self.alpha;
        if look.color[3].max(look.color2[3]) < 0.004 || half.x <= 0.0 || half.y <= 0.0 {
            return;
        }
        let pad = look.feather + look.blur * 1.6 + 1.5;
        let out = half + Vec2::splat(pad);
        let r = Affine2::from_angle_translation(look.turn, center);
        let c = |x: f32, y: f32| r.transform_point2(vec2(x * out.x, y * out.y));
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [-out.x, -out.y, out.x, out.y],
            color: look.color,
            color2: look.color2,
            a: [half.x, half.y, look.radius.min(half.x).min(half.y), look.border],
            b: [look.feather, 0.0, 0.0, 0.0],
            motion: [0.0; 2],
            blur: look.blur,
            kind: RECT,
        };
        self.push(q, [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)]);
    }

    pub fn dot(&mut self, center: Vec2, r: f32, color: [f32; 4]) {
        self.rect(center, Vec2::splat(r), RectLook::fill(color).radius(r));
    }

    /// A soft spot of light that fades out at `r`.
    pub fn halo(&mut self, center: Vec2, r: f32, color: [f32; 4]) {
        let core = r * 0.18;
        self.rect(center, Vec2::splat(core), RectLook::fill(color).radius(core).feather(r * 0.82));
    }

    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: [f32; 4]) {
        let d = b - a;
        let half = vec2(d.length() * 0.5 + width * 0.5, width * 0.5);
        self.rect((a + b) * 0.5, half, RectLook::fill(color).radius(width * 0.5).turn(d.y.atan2(d.x)));
    }

    /// The album cover. `soft` uses the blurred copy.
    pub fn cover(&mut self, center: Vec2, half: Vec2, radius: f32, alpha: f32, soft: bool) {
        self.cover_part(center, half, [0.0, 0.0, 1.0, 1.0], radius, alpha, soft, Vec2::ZERO)
    }

    /// `fade` melts the left and right sides, and the bottom, over so many pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn cover_part(&mut self, center: Vec2, half: Vec2, uv: [f32; 4], radius: f32, alpha: f32, soft: bool, fade: Vec2) {
        let c = |x: f32, y: f32| center + vec2(x * half.x, y * half.y);
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [-half.x, -half.y, half.x, half.y],
            color: [1.0, 1.0, 1.0, alpha * self.alpha],
            color2: [fade.x, fade.y, 0.0, 0.0],
            a: [half.x, half.y, radius, soft as u8 as f32],
            b: uv,
            motion: [0.0; 2],
            blur: 0.0,
            kind: IMAGE,
        };
        self.push(q, [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)]);
    }

    pub fn raw(&mut self, q: Quad, lo: Vec2, hi: Vec2) {
        self.push(q, [lo, vec2(hi.x, lo.y), hi, vec2(lo.x, hi.y)]);
    }

    pub fn finish(self) -> Drawn {
        Drawn { quads: self.quads, keys: self.keys }
    }
}

pub struct Drawn {
    pub quads: Vec<Quad>,
    keys: Vec<u64>,
}

impl Drawn {
    /// Smears everything that moved since `before`, by how far it moved.
    pub fn blurred(mut self, before: &Drawn) -> Vec<Quad> {
        let old: std::collections::HashMap<u64, &Quad> = before.keys.iter().copied().zip(&before.quads).collect();
        let mid = |q: &Quad| {
            q.p.iter().fold(Vec2::ZERO, |s, p| s + vec2(p[0], p[1])) * 0.25
        };
        for (q, key) in self.quads.iter_mut().zip(&self.keys) {
            if q.kind != GLYPH && q.kind != RECT {
                continue;
            }
            let Some(o) = old.get(key).filter(|o| o.kind == q.kind) else { continue };
            let m = mid(q) - mid(o);
            let len = m.length();
            // Under half a pixel is standing still; very long is a cut, not a move.
            if len < 0.5 {
                continue;
            }
            let across = vec2(q.p[1][0] - q.p[0][0], q.p[1][1] - q.p[0][1]);
            let down = vec2(q.p[3][0] - q.p[0][0], q.p[3][1] - q.p[0][1]);
            let limit = (across.length() + down.length()) * 0.75;
            let m = m * (limit.min(len) / len);
            q.motion = m.to_array();
            // Pieces of a bent letter share edges; growing them would overlap.
            if q.kind == RECT || q.uv == q.b {
                grow(q, across, down, m * 0.5);
            }
        }
        self.quads
    }
}

/// Makes a quad big enough to hold its own smear.
fn grow(q: &mut Quad, across: Vec2, down: Vec2, m: Vec2) {
    let part = |axis: Vec2| (m.dot(axis).abs() + 1.0) / axis.length_squared().max(1.0);
    let (fx, fy) = (part(across), part(down));
    let signs = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (p, (sx, sy)) in q.p.iter_mut().zip(signs) {
        let d = across * fx * sx + down * fy * sy;
        p[0] += d.x;
        p[1] += d.y;
    }
    let (w, h) = (q.uv[2] - q.uv[0], q.uv[3] - q.uv[1]);
    q.uv = [q.uv[0] - w * fx, q.uv[1] - h * fy, q.uv[2] + w * fx, q.uv[3] + h * fy];
}
