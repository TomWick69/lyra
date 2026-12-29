//! What styles draw on: letters, boxes, lines and pictures, each a quad for the GPU.

use crate::cut::{about, Carry};
use crate::ease::{lerp, smooth};
use crate::soul::tremble;
use crate::text::{Entry, FontId, Shape, Shaped, Text, EM, SPREAD};
use bytemuck::{Pod, Zeroable};
use glam::{vec2, vec3, Affine2, Mat2, Mat4, Quat, Vec2, Vec3};
use lyra_core::icons::Icon;
use lyra_core::quick::QuickMap;
use lyra_core::Rgb;

pub const GLYPH: f32 = 0.0;
/// Part of a letter bent by a lens, with its motion in atlas texels instead of pixels.
const BENT: f32 = 0.25;
pub const RECT: f32 = 1.0;
pub const IMAGE: f32 = 2.0;
pub const LIGHT: f32 = 3.0;
pub const BACKDROP: f32 = 4.0;
pub const THREAD: f32 = 5.0;
/// A slab of glass, and a letter made of it.
pub const PANE: f32 = 6.0;
pub const GLASS: f32 = 7.0;

/// One instance for the shader. Corners go clockwise from the top left: x, y, the
/// perspective divisor, and one number each of the band the quad is cut to.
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
    /// 1 draws only the outline, 0 the whole letter.
    pub hollow: f32,
    /// Pixels.
    pub blur: f32,
    pub glow: f32,
    /// How much of the dark halo it keeps.
    pub shadow: f32,
}

impl Ink {
    pub fn new(color: Rgb) -> Self {
        Ink { color, right: color, split: None, alpha: 1.0, weight: 0.0, hollow: 0.0, blur: 0.0, glow: 0.0, shadow: 1.0 }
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
    pub fn hollow(mut self, h: f32) -> Self {
        self.hollow = h;
        self
    }
    pub fn glow(mut self, g: f32) -> Self {
        self.glow = g;
        self
    }
    /// One colour from edge to edge.
    pub fn paint(mut self, c: Rgb) -> Self {
        self.color = c;
        self.right = c;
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
    /// How far the top leans right for every em of height.
    pub skew: f32,
    /// Taller and thinner above zero, squashed below it.
    pub stretch: f32,
    pub ink: Ink,
}

impl Pose {
    pub fn still(ink: Ink) -> Self {
        Pose { shift: Vec2::ZERO, turn: 0.0, scale: 1.0, skew: 0.0, stretch: 0.0, ink }
    }

    fn about(&self, pivot: Vec2, em: f32) -> Affine2 {
        let tall = 1.0 + self.stretch;
        let size = vec2(self.scale / tall, self.scale * tall);
        let mut m = Affine2::from_scale_angle_translation(size, self.turn, pivot + self.shift * em);
        if self.skew != 0.0 {
            m *= lean(self.skew);
        }
        m * Affine2::from_translation(-pivot)
    }
}

/// Leans what is drawn: tops go right, by `skew` for every pixel of height.
pub fn lean(skew: f32) -> Affine2 {
    Affine2::from_mat2(Mat2::from_cols(Vec2::X, vec2(-skew, 1.0)))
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

/// Glass as on a Mac: an even sheet with a round rim and a fine line of light along its edge.
/// The picture behind the stage shows through it, bent at the rim.
#[derive(Clone, Copy, Debug)]
pub struct Glass {
    pub tint: Rgb,
    pub alpha: f32,
    /// How milky it is; 0 is as clear as water.
    pub milk: f32,
    /// How much it scatters what is behind it. Letters always do, a little.
    pub frost: f32,
    /// 0 to 1. Above 0.6 it bulges and gathers light, and below 0 it is no glass, but only light
    /// added to what is behind it.
    pub thick: f32,
    /// Where the light comes from, as an angle on the screen.
    pub lamp: f32,
    /// How much of the light is taken away from it.
    pub shade: f32,
    /// How dark its own shadow is. Only for a [`pane`](Canvas::pane): letters have one where it is
    /// so bright behind them that they need it.
    pub shadow: f32,
}

impl Glass {
    pub fn alpha(mut self, a: f32) -> Self {
        self.alpha *= a;
        self
    }
    pub fn tint(mut self, c: Rgb, milk: f32) -> Self {
        self.tint = c;
        self.milk = milk;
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
    drew: Vec<Drew>,
    scope: u64,
    count: u64,
    pub size: Vec2,
    pub xf: Affine2,
    camera: Option<Mat4>,
    band: [f32; 4],
    pub depth: f32,
    pub lens: Option<Lens>,
    pub alpha: f32,
    /// Dark halo behind letters, 0 to 1.
    pub shadow: f32,
    /// Added to every letter's own glow.
    pub glow: f32,
    /// How restless words get that stay up long, and the time they go by.
    pub fidget: f32,
    pub wall: f64,
    /// For the word drawn next: how restless it is, which one it is, and when.
    sway: Option<(f32, usize, f64)>,
    /// Only notes where things are, for motion blur.
    ghost: bool,
    /// What is drawn is part of something that has been noted as a whole.
    flocked: bool,
    /// How far beyond the screen things are drawn, for a camera that will find them there.
    pub(crate) margin: f32,
    /// How readily the camera follows what the style tells it to look at, and where it goes.
    pub(crate) keen: f32,
    pub(crate) eye: Carry,
}

impl<'a> Canvas<'a> {
    pub fn new(text: &'a mut Text, size: Vec2) -> Self {
        let room = text.room;
        Canvas {
            text,
            quads: Vec::with_capacity(room),
            drew: Vec::with_capacity(room),
            scope: 0,
            count: 0,
            size,
            xf: Affine2::IDENTITY,
            camera: None,
            band: [0.0; 4],
            depth: 0.0,
            lens: None,
            alpha: 1.0,
            shadow: 0.0,
            glow: 0.0,
            fidget: 0.0,
            wall: 0.0,
            sway: None,
            ghost: false,
            flocked: false,
            margin: 0.0,
            keen: 0.0,
            eye: Carry::NONE,
        }
    }

    /// Draws nothing, and only remembers where everything would have been.
    pub fn ghost(text: &'a mut Text, size: Vec2) -> Self {
        let mut c = Canvas::new(text, size);
        c.quads = Vec::new();
        c.ghost = true;
        c
    }

    pub fn is_ghost(&self) -> bool {
        self.ghost
    }

    /// Turns the camera towards `at`, `pull` of the way to where it would stand in `middle`, and
    /// brings it closer by `close`, as a logarithm.
    pub fn look(&mut self, middle: Vec2, at: Vec2, close: f32, pull: f32) {
        let much = self.keen;
        self.eye = Carry::new(about(at, Vec2::splat((close * much).exp()), 0.0, (middle - at) * (pull * much).min(0.8)));
    }

    /// Where to draw something far behind what the camera follows, so that it only moves by
    /// `part` of what the rest does.
    pub fn afar(&self, p: Vec2, part: f32) -> Vec2 {
        self.eye.back(p.lerp(self.eye.point(p), part))
    }

    /// Names what is drawn next, so motion blur can find the same thing a moment ago.
    pub fn scope(&mut self, id: usize) {
        self.scope = (id as u64).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.count = 0;
        self.sway = None;
    }

    /// Says that the word drawn next has been up for so many seconds. The longer, the less
    /// still it and its letters stand: a hint of life where nothing else moves. Called after
    /// [`scope`](Self::scope), which ends it.
    pub fn stay(&mut self, word: usize, seconds: f32) {
        self.stay_behind(word, seconds, 0.0);
    }

    /// The same, for a copy that does everything `late` seconds after the word itself.
    pub fn stay_behind(&mut self, word: usize, seconds: f32, late: f64) {
        let much = self.fidget * (0.85 * smooth((seconds - 0.4) / 1.3) + 0.4 * smooth((seconds - 2.0) / 4.0));
        self.sway = (much > 0.004).then_some((much, word, self.wall - late));
    }

    /// The name of the next shape. Taken by every shape, drawn or not, so one that is
    /// invisible for a moment does not pass its name on to its neighbour.
    fn name(&mut self) -> u64 {
        self.count += 1;
        self.scope ^ self.count.wrapping_mul(0xff51_afd7_ed55_8ccd)
    }

    /// Counts shapes that are not drawn this time, so the ones after keep their names.
    pub fn skip(&mut self, shapes: usize) {
        self.count += shapes as u64;
    }

    /// Draws `f` with everything moved by `m`.
    pub fn with(&mut self, m: Affine2, f: impl FnOnce(&mut Self)) {
        let old = self.xf;
        self.xf = old * m;
        f(self);
        self.xf = old;
    }

    /// Draws `f` the way a letter with this pose would be: moved, turned and leaning.
    pub fn posed(&mut self, pose: &Pose, pivot: Vec2, em: f32, f: impl FnOnce(&mut Self)) {
        self.with(pose.about(pivot, em), f);
    }

    /// Draws `f` cut off above `top` and below `bottom`.
    pub fn cut(&mut self, top: f32, bottom: f32, f: impl FnOnce(&mut Self)) {
        let old = self.band;
        // The edges as lines on the screen, wherever `xf` has turned them.
        let along = self.xf.transform_vector2(Vec2::X).normalize_or(Vec2::X);
        let n = vec2(-along.y, along.x);
        let at = |y: f32| n.dot(self.xf.transform_point2(vec2(0.0, y)));
        let (a, b) = (at(top), at(bottom));
        self.band = [n.x, n.y, a.min(b), a.max(b)];
        f(self);
        self.band = old;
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

    /// Inside [`in_space`](Self::in_space): draws `f` turned and moved in space, about `center`.
    pub fn placed(&mut self, center: Vec2, turn: Quat, by: Vec3, f: impl FnOnce(&mut Self)) {
        let old = self.camera;
        let c = vec3(center.x, center.y, 0.0);
        let m = Mat4::from_translation(c + by) * Mat4::from_quat(turn) * Mat4::from_translation(-c);
        self.camera = Some(old.unwrap_or(Mat4::IDENTITY) * m);
        f(self);
        self.camera = old;
    }

    /// Where a point ends up on screen.
    pub fn project(&self, p: Vec2) -> [f32; 4] {
        let p = self.xf.transform_point2(p);
        let p = self.lens.as_ref().map_or(p, |l| l.bend(p));
        match &self.camera {
            None => [p.x, p.y, 1.0, 0.0],
            Some(m) => {
                let v = *m * vec3(p.x, p.y, self.depth).extend(1.0);
                let w = v.w.max(0.05);
                [v.x / w, v.y / w, w, 0.0]
            }
        }
    }

    /// Where the corners of a box end up: one at `o`, with sides `u` across and `v` down.
    fn corners(&self, o: Vec2, u: Vec2, v: Vec2) -> [[f32; 4]; 4] {
        if self.camera.is_some() || self.lens.is_some() {
            return [o, o + u, o + u + v, o + v].map(|p| self.project(p));
        }
        let (o, u, v) = (self.xf.transform_point2(o), self.xf.transform_vector2(u), self.xf.transform_vector2(v));
        [o, o + u, o + u + v, o + v].map(|p| [p.x, p.y, 1.0, 0.0])
    }

    /// Adds a quad with these corners unless it is off the screen.
    #[inline(always)]
    fn push(&mut self, mut p: [[f32; 4]; 4], q: Quad) {
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        for (p, cut) in p.iter_mut().zip(self.band) {
            lo = lo.min(vec2(p[0], p[1]));
            hi = hi.max(vec2(p[0], p[1]));
            p[3] = cut;
        }
        // With room for blur.
        let m = self.size.y * 0.1 + self.margin;
        if hi.x < -m || hi.y < -m || lo.x > self.size.x + m || lo.y > self.size.y + m {
            return;
        }
        self.quads.push(Quad { p, ..q });
    }

    /// Remembers a shape for motion blur: its name, a point that moves with it, and its quads.
    fn note(&mut self, key: u64, first: usize, middle: Vec2, loose: bool) {
        let n = self.quads.len() - first;
        if (n > 0 || self.ghost) && !self.flocked {
            let p = self.project(middle);
            self.drew.push(Drew { key, first: first as u32, n: n as u32, at: vec2(p[0], p[1]), loose, apart: false });
        }
    }

    /// One letter or icon. `at` is its origin on the baseline, `pivot` what it
    /// turns and grows around, both in pixels.
    pub fn shape(&mut self, shape: Shape, at: Vec2, pivot: Vec2, em: f32, pose: &Pose) {
        let key = self.name();
        let alpha = pose.ink.alpha * self.alpha;
        if alpha < 0.004 || pose.scale < 0.004 {
            return;
        }
        if self.ghost {
            return self.note(key, 0, pivot + pose.shift * em, true);
        }
        let Some(e) = self.text.entry(shape) else { return };
        let xf = pose.about(pivot, em);
        if self.shadow * pose.ink.shadow > 0.01 {
            let ink = pose.ink.paint(Rgb(0.0, 0.0, 0.0));
            self.glyph_quads(&e, at, em, &xf, &ink, alpha * self.shadow * ink.shadow, true);
        }
        let first = self.quads.len();
        self.glyph_quads(&e, at, em, &xf, &pose.ink, alpha, false);
        self.note(key, first, pivot + pose.shift * em, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn glyph_quads(&mut self, e: &Entry, at: Vec2, em: f32, xf: &Affine2, ink: &Ink, alpha: f32, halo: bool) {
        let to_uv = |px: f32| e.uv[0] + (px / em - e.min.x) * EM;
        let glow = if halo { 1.0 } else { ink.glow + self.glow };
        let mut o = xf.transform_point2(at + e.min * em);
        let size = (e.max - e.min) * em;
        let (mut u, mut v) = (xf.matrix2.x_axis * size.x, xf.matrix2.y_axis * size.y);
        let mut corners = self.corners(o, u, v);
        let mut uv = e.uv;
        // The distances reach far past the letter, but only light and shade need all of that.
        if glow <= 0.0 && self.lens.is_none() {
            let texels = vec2(uv[2] - uv[0], uv[3] - uv[1]);
            let far = |a: usize, b: usize| vec2(corners[a][0] - corners[b][0], corners[a][1] - corners[b][1]).length();
            let pixels = vec2(far(1, 0).min(far(2, 3)), far(3, 0).min(far(2, 1)));
            let need = texels / pixels.max(Vec2::splat(0.1)) * (1.5 + 2.0 * ink.blur) + 1.0 + ink.weight.max(0.0) * EM;
            let rim = (Vec2::splat(SPREAD) - need).max(Vec2::ZERO);
            let part = rim / texels;
            o += u * part.x + v * part.y;
            (u, v) = (u * (1.0 - 2.0 * part.x), v * (1.0 - 2.0 * part.y));
            corners = self.corners(o, u, v);
            uv = [uv[0] + rim.x, uv[1] + rim.y, uv[2] - rim.x, uv[3] - rim.y];
        }
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv,
            color: ink.color.a(alpha),
            color2: ink.right.a(alpha),
            a: [
                ink.weight * EM,
                ink.hollow,
                glow,
                ink.split.map_or(-1.0e4, to_uv),
            ],
            b: e.uv,
            motion: [0.0; 2],
            blur: if halo { -1.0 } else { ink.blur },
            kind: GLYPH,
        };
        let Some(lens) = &self.lens else {
            return self.push(corners, q);
        };
        // A lens bends what is drawn, but a quad is flat: the larger the letter, the more of them.
        let n = ((u.length().max(v.length()) / lens.radius.min_element() * 11.0) as usize).clamp(4, 9);
        let part = |k: usize| k as f32 / n as f32;
        let mut above = [[0.0; 4]; 10];
        for j in 0..=n {
            let mut row = [[0.0; 4]; 10];
            for (i, p) in row[..=n].iter_mut().enumerate() {
                *p = self.project(o + u * part(i) + v * part(j));
            }
            for i in 0..if j > 0 { n } else { 0 } {
                let (w, h) = (uv[2] - uv[0], uv[3] - uv[1]);
                let uv = [uv[0] + w * part(i), uv[1] + h * part(j - 1), uv[0] + w * part(i + 1), uv[1] + h * part(j)];
                self.push([above[i], above[i + 1], row[i + 1], row[i]], Quad { uv, ..q });
            }
            above = row;
        }
    }

    /// A word, letter by letter. `at` is its left end on the baseline. `pose` is given which
    /// letter it is in the order they are read, and where it is from the left end, in ems.
    pub fn word(&mut self, s: &Shaped, at: Vec2, em: f32, mut pose: impl FnMut(usize, f32) -> Option<Pose>) {
        // The word sways as one, and its letters each a little more by themselves.
        let sway = self.sway.map(|(much, word, t)| (much, tremble(word * 64, t), word * 64 + 1, t));
        for (i, l) in s.letters.iter().enumerate() {
            let Some(mut p) = pose(s.read(i), l.x) else {
                self.skip(l.glyphs.len());
                continue;
            };
            if let Some((much, [x, y, turn], id, t)) = sway {
                // Joined letters would come apart.
                let own = if s.joined { [0.0; 3] } else { tremble(id + i, t).map(|v| v * much) };
                let turn = turn * much * 0.006;
                p.shift += vec2(x * 0.009, y * 0.009) * much + vec2(own[0] * 0.007, own[1] * 0.012);
                p.shift.y += turn * (l.x + l.w * 0.5 - s.width * 0.5);
                p.turn += turn + own[2] * 0.013;
            }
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
        let mut pose = *pose;
        if let Some((much, word, t)) = self.sway {
            let [x, y, turn] = tremble(word * 64 + 63, t);
            pose.shift += vec2(x * 0.009, y * 0.013) * much;
            pose.turn += turn * 0.022 * much;
        }
        self.shape(Shape::Icon(icon), center, center, size, &pose);
    }

    /// Text that just sits there. Returns its width in pixels.
    pub fn label(&mut self, font: FontId, text: &str, at: Vec2, em: f32, align: f32, ink: Ink) -> f32 {
        let line = self.text.line(font, text);
        let width = line.width * em;
        self.word(&line, vec2(at.x - width * align, at.y), em, |_, _| Some(Pose::still(ink)));
        width
    }

    pub fn measure(&mut self, font: FontId, text: &str) -> f32 {
        self.text.line(font, text).width
    }

    /// Whether a box of that size is a thing of its own, and not part of the scenery.
    fn loose(&self, half: Vec2) -> bool {
        self.camera.is_none() && half.x < self.size.x * 0.22 && half.y < self.size.y * 0.15
    }

    pub fn rect(&mut self, center: Vec2, half: Vec2, look: RectLook) {
        let key = self.name();
        let mut look = look;
        look.color[3] *= self.alpha;
        look.color2[3] *= self.alpha;
        if look.color[3].max(look.color2[3]) < 0.004 || half.x <= 0.0 || half.y <= 0.0 {
            return;
        }
        let loose = self.loose(half);
        if self.ghost {
            return self.note(key, 0, center, loose);
        }
        let pad = look.feather + look.blur * 1.6 + 1.5;
        let out = half + Vec2::splat(pad);
        let (u, v) = if look.turn == 0.0 {
            (vec2(out.x, 0.0), vec2(0.0, out.y))
        } else {
            let x = Vec2::from_angle(look.turn);
            (x * out.x, x.perp() * out.y)
        };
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
        let first = self.quads.len();
        self.push(self.corners(center - u - v, u * 2.0, v * 2.0), q);
        self.note(key, first, center, loose);
    }

    /// A slab of glass with round corners.
    pub fn pane(&mut self, center: Vec2, half: Vec2, radius: f32, rim: f32, g: &Glass) {
        let key = self.name();
        let alpha = g.alpha * self.alpha;
        if alpha < 0.004 || half.x <= 0.0 || half.y <= 0.0 {
            return;
        }
        // Glass does not smear, so nobody asks where it was.
        if self.ghost {
            return;
        }
        // Its shadow falls a little below it.
        let out = half + Vec2::splat(rim * 2.4 + 2.0);
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [-out.x, -out.y, out.x, out.y],
            color: g.tint.a(alpha),
            color2: [g.frost, g.shadow, 0.0, 0.0],
            a: [half.x, half.y, radius.min(half.x).min(half.y), rim],
            b: [g.milk, 0.0, 0.0, 0.0],
            motion: [g.lamp, g.thick],
            blur: g.shade,
            kind: PANE,
        };
        let first = self.quads.len();
        self.push(self.corners(center - out, vec2(out.x * 2.0, 0.0), vec2(0.0, out.y * 2.0)), q);
        self.note(key, first, center, self.loose(half));
    }

    /// A letter of glass on its way from one shape, at 0, to another, at 1. Either may be
    /// missing: then it grows out of nothing, or thins away. Each has its origin on the
    /// baseline, in pixels. `weight` is extra boldness, in ems.
    pub fn glass(&mut self, from: Option<(Shape, Vec2)>, to: Option<(Shape, Vec2)>, turn: f32, em: f32, weight: f32, g: &Glass) {
        let key = self.name();
        let alpha = g.alpha * self.alpha;
        let Some(((a, at), (b, there))) = from.or(to).zip(to.or(from)) else { return };
        if alpha < 0.004 || self.ghost {
            return;
        }
        let (Some(a), Some(b)) = (self.text.entry(a), self.text.entry(b)) else { return };
        // What is missing is the other one, so thin that nothing is left of it.
        let gone = |o: &Option<_>| if o.is_some() { weight * EM } else { -9.0 };
        let bold = lerp(gone(&from), gone(&to), turn);
        let alpha = alpha * smooth(lerp(from.is_some() as u8 as f32, to.is_some() as u8 as f32, turn) * 1.7);
        // Both boxes in pixels, and one around them.
        let (lo, hi) = ((at + a.min * em).min(there + b.min * em), (at + a.max * em).max(there + b.max * em));
        let texel = |e: &Entry, o: Vec2, p: Vec2| vec2(e.uv[0], e.uv[1]) + ((p - o) / em - e.min) * EM;
        let (first, last, other) = (texel(&a, at, lo), texel(&a, at, hi), texel(&b, there, lo));
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [first.x, first.y, last.x, last.y],
            color: g.tint.a(alpha),
            color2: b.uv,
            a: [bold, turn, other.x - first.x, other.y - first.y],
            b: a.uv,
            // Which leaves no room for how milky it is but beside the shade.
            motion: [g.lamp, g.thick],
            blur: (g.shade.clamp(0.0, 0.99) * 100.0).floor() + g.milk.clamp(0.0, 0.99),
            kind: GLASS,
        };
        let start = self.quads.len();
        self.push(self.corners(lo, vec2(hi.x - lo.x, 0.0), vec2(0.0, hi.y - lo.y)), q);
        self.note(key, start, (lo + hi) * 0.5, true);
    }

    /// Inside [`in_space`](Self::in_space): a box standing on the ground. `foot` goes clockwise
    /// from the far left corner, and so do the colours of the walls behind, right, in front, left.
    pub fn tower(&mut self, foot: [Vec2; 4], height: f32, roof: [f32; 4], walls: [[f32; 4]; 4]) {
        let key = self.name();
        let middle = (foot[0] + foot[2]) * 0.5;
        if roof[3] * self.alpha < 0.004 {
            return;
        }
        if self.ghost {
            return self.note(key, 0, middle, false);
        }
        let first = self.quads.len();
        let low = foot.map(|p| self.project(p));
        self.depth -= height;
        let high = foot.map(|p| self.project(p));
        self.depth += height;
        for i in 0..4 {
            let j = (i + 1) % 4;
            let (a, b, up) = (low[i], low[j], high[i]);
            // Walls that face away are behind the others.
            if (b[0] - a[0]) * (up[1] - a[1]) - (b[1] - a[1]) * (up[0] - a[0]) > 0.5 {
                self.face([high[i], high[j], b, a], walls[i], 0.6);
            }
        }
        self.face(high, roof, 1.0);
        self.note(key, first, middle, false);
    }

    /// One side of a box, already projected; `foot` darkens its lower edge.
    fn face(&mut self, p: [[f32; 4]; 4], color: [f32; 4], foot: f32) {
        let at = p.map(|p| vec2(p[0], p[1]));
        let (u, v) = ((at[1] - at[0] + at[2] - at[3]) * 0.5, (at[3] - at[0] + at[2] - at[1]) * 0.5);
        let (w, h) = (u.length(), v.length());
        if w < 0.5 || h < 0.5 {
            return;
        }
        let (u, v) = (u / w * 1.5, v / h * 1.5);
        let half = vec2(w, h) * 0.5;
        let out = half + Vec2::splat(1.5);
        let color = [color[0], color[1], color[2], color[3] * self.alpha];
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [-out.x, -out.y, out.x, out.y],
            color,
            color2: [color[0] * foot, color[1] * foot, color[2] * foot, color[3]],
            // A little over the edge, so that no light comes through where two sides meet.
            a: [half.x + 0.4, half.y + 0.4, 0.0, 0.0],
            b: [0.0; 4],
            motion: [0.0; 2],
            blur: 0.0,
            kind: RECT,
        };
        let c = |p: Vec2| [p.x, p.y, 1.0, 0.0];
        self.push([c(at[0] - u - v), c(at[1] + u - v), c(at[2] + u + v), c(at[3] - u + v)], q);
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
        self.curve([a, (a + b) * 0.5, b], [width; 2], [color; 2], 0.0);
    }

    /// A thread from the first point to the last, pulled towards the middle one. Width and
    /// colour are given for both ends, and `blur` in pixels.
    pub fn curve(&mut self, along: [Vec2; 3], width: [f32; 2], color: [[f32; 4]; 2], blur: f32) {
        self.thread(along, width, color, blur, 0.0);
    }

    /// The same with pointed ends: a leaf, or a petal.
    pub fn leaf(&mut self, along: [Vec2; 3], width: f32, color: [f32; 4]) {
        self.thread(along, [width; 2], [color; 2], 0.0, 1.0);
    }

    fn thread(&mut self, [a, by, b]: [Vec2; 3], width: [f32; 2], color: [[f32; 4]; 2], blur: f32, leaf: f32) {
        let key = self.name();
        let color = color.map(|c| [c[0], c[1], c[2], c[3] * self.alpha]);
        if color[0][3].max(color[1][3]) < 0.004 || width[0].max(width[1]) <= 0.0 {
            return;
        }
        let middle = a.lerp(by, 0.5).lerp(by.lerp(b, 0.5), 0.5);
        if self.ghost {
            return self.note(key, 0, middle, false);
        }
        // In a frame where it starts at the origin and ends on the x axis.
        let u = (b - a).normalize_or(Vec2::X);
        let v = u.perp();
        let (len, pull) = ((b - a).length(), vec2((by - a).dot(u), (by - a).dot(v)));
        let pad = Vec2::splat(width[0].max(width[1]) * 0.5 + blur * 1.2 + 1.5);
        let lo = vec2(pull.x.min(0.0), pull.y.min(0.0) * 0.5) - pad;
        let hi = vec2(pull.x.max(len), pull.y.max(0.0) * 0.5) + pad;
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [lo.x, lo.y, hi.x, hi.y],
            color: color[0],
            color2: color[1],
            a: [len, pull.x, pull.y, 0.0],
            b: [width[0], width[1], leaf, 0.0],
            motion: [0.0; 2],
            blur,
            kind: THREAD,
        };
        let first = self.quads.len();
        self.push(self.corners(a + u * lo.x + v * lo.y, u * (hi.x - lo.x), v * (hi.y - lo.y)), q);
        self.note(key, first, middle, false);
    }

    /// The album cover.
    pub fn cover(&mut self, center: Vec2, half: Vec2, radius: f32, alpha: f32) {
        self.cover_part(center, half, [0.0, 0.0, 1.0, 1.0], radius, alpha, Vec2::ZERO)
    }

    /// `fade` melts the left and right sides, and the bottom, over so many pixels.
    pub fn cover_part(&mut self, center: Vec2, half: Vec2, uv: [f32; 4], radius: f32, alpha: f32, fade: Vec2) {
        let key = self.name();
        // A picture does not smear, so nobody asks where it was.
        if self.ghost {
            return;
        }
        let q = Quad {
            p: [[0.0; 4]; 4],
            uv: [-half.x, -half.y, half.x, half.y],
            color: [1.0, 1.0, 1.0, alpha * self.alpha],
            color2: [fade.x, fade.y, 0.0, 0.0],
            a: [half.x, half.y, radius, 0.0],
            b: uv,
            motion: [0.0; 2],
            blur: 0.0,
            kind: IMAGE,
        };
        let first = self.quads.len();
        self.push(self.corners(center - half, vec2(half.x * 2.0, 0.0), vec2(0.0, half.y * 2.0)), q);
        self.note(key, first, center, self.loose(half));
    }

    pub fn raw(&mut self, q: Quad, lo: Vec2, hi: Vec2) {
        if self.ghost {
            return;
        }
        self.push(self.corners(lo, vec2(hi.x - lo.x, 0.0), vec2(0.0, hi.y - lo.y)), q);
    }

    /// Draws `f` as one thing made of many small parts: it smears, and takes part in a cut, as a
    /// whole. `middle` is a point that moves with it.
    pub fn flock(&mut self, id: usize, middle: Vec2, f: impl FnOnce(&mut Self)) {
        self.scope(id);
        let (key, first) = (self.name(), self.quads.len());
        if !self.ghost {
            // Nothing in it has a name of its own.
            self.flocked = true;
            f(self);
            self.flocked = false;
        }
        let n = self.quads.len() - first;
        if n > 0 || self.ghost {
            let p = self.project(middle);
            self.drew.push(Drew { key, first: first as u32, n: n as u32, at: vec2(p[0], p[1]), loose: true, apart: true });
        }
    }

    /// A round grain. There may be thousands of them, so nobody asks where each was a moment ago.
    #[inline]
    pub fn speck(&mut self, at: Vec2, r: f32, color: [f32; 4]) {
        self.grain(at, Vec2::splat(r), Vec2::X, color);
    }

    /// A grain that is `half` as long and as wide, and lies along `way`, which is one long.
    #[inline]
    pub fn grain(&mut self, at: Vec2, half: Vec2, way: Vec2, color: [f32; 4]) {
        let color = [color[0], color[1], color[2], color[3] * self.alpha];
        if self.ghost || color[3] < 0.01 {
            return;
        }
        let at = self.xf.transform_point2(at);
        let far = half.x + 2.0 + self.margin;
        if at.x < -far || at.y < -far || at.x > self.size.x + far || at.y > self.size.y + far {
            return;
        }
        let out = half + Vec2::ONE;
        let (u, v) = (way * out.x, vec2(-way.y, way.x) * out.y);
        let (a, b) = (u + v, u - v);
        let [n0, n1, n2, n3] = self.band;
        self.quads.push(Quad {
            p: [[at.x - a.x, at.y - a.y, 1.0, n0], [at.x + b.x, at.y + b.y, 1.0, n1], [at.x + a.x, at.y + a.y, 1.0, n2], [at.x - b.x, at.y - b.y, 1.0, n3]],
            uv: [-out.x, -out.y, out.x, out.y],
            color,
            color2: color,
            a: [half.x, half.y, half.y, 0.0],
            b: [0.0; 4],
            motion: [0.0; 2],
            blur: 0.0,
            kind: RECT,
        });
    }

    /// How much has been drawn so far, for [`beneath`](Self::beneath).
    pub fn mark(&self) -> usize {
        self.quads.len()
    }

    /// Puts all that was drawn since `to` beneath what was drawn between `from` and `to`.
    pub fn beneath(&mut self, from: usize, to: usize) {
        let (over, under) = ((to - from) as u32, (self.quads.len() - to) as u32);
        self.quads[from..].rotate_left(over as usize);
        for d in self.drew.iter_mut().filter(|d| d.first as usize >= from) {
            d.first = if (d.first as usize) < to { d.first + under } else { d.first - over };
        }
    }

    pub fn finish(self) -> Drawn {
        if !self.ghost {
            self.text.room = self.quads.len() + 16;
        }
        Drawn { quads: self.quads, drew: self.drew, height: self.size.y }
    }
}

/// One shape as it was drawn.
#[derive(Clone, Copy)]
pub(crate) struct Drew {
    pub key: u64,
    pub first: u32,
    pub n: u32,
    pub at: Vec2,
    /// It can go its own way: a letter, an icon, or a box that is no larger than a few words
    /// and not part of the ground.
    pub loose: bool,
    /// Its parts do not touch.
    pub apart: bool,
}

pub struct Drawn {
    pub quads: Vec<Quad>,
    pub(crate) drew: Vec<Drew>,
    /// Of the screen, in pixels.
    height: f32,
}

impl Drawn {
    /// Smears everything that moved since `before`, by how far it moved.
    pub fn blurred(mut self, before: &Drawn) -> Vec<Quad> {
        let old = &before.drew;
        let mut next = 0;
        let mut lost: Option<QuickMap<u64, u32>> = None;
        for d in &self.drew {
            // Both were drawn by the same code, so the partner is nearly always next in line.
            let ahead = old[next..].iter().take(6).position(|o| o.key == d.key).map(|k| next + k);
            let Some(i) = ahead.or_else(|| {
                let map = lost.get_or_insert_with(|| old.iter().enumerate().map(|(i, o)| (o.key, i as u32)).collect());
                map.get(&d.key).map(|i| *i as usize)
            }) else {
                continue;
            };
            next = i + 1;
            // The eye follows what moves slowly, and sees it sharp. Only quick moves smear.
            let m = d.at - old[i].at;
            let m = m * smooth((m.length() / self.height - 0.0025) / 0.0135);
            let len = m.length();
            if len < 0.5 {
                continue;
            }
            let quads = &mut self.quads[d.first as usize..(d.first + d.n) as usize];
            let whole = quads.len() == 1;
            let sides = |q: &Quad| {
                let across = vec2(q.p[1][0] - q.p[0][0], q.p[1][1] - q.p[0][1]);
                let down = vec2(q.p[3][0] - q.p[0][0], q.p[3][1] - q.p[0][1]);
                (across, down)
            };
            if d.apart {
                for q in quads {
                    let (across, down) = sides(q);
                    let m = m * (((across.length() + down.length()) * 0.75).min(len) / len);
                    q.motion = m.to_array();
                    grow(q, across, down, m * 0.5);
                }
                continue;
            }
            // Longer than the shape itself is a cut, not a move. A letter counts with its rim.
            let around = |q: &Quad| {
                let (a, d) = sides(q);
                let all = |i: usize| if whole && q.kind == GLYPH { (q.b[i + 2] - q.b[i]) / (q.uv[i + 2] - q.uv[i]) } else { 1.0 };
                a.length() * all(0) + d.length() * all(1)
            };
            let reach = quads.iter().map(around).sum::<f32>() / (quads.len() as f32).sqrt();
            let m = m * ((reach * 0.75).min(len) / len);
            if whole {
                let q = &mut quads[0];
                let (across, down) = sides(q);
                q.motion = m.to_array();
                grow(q, across, down, m * 0.5);
                continue;
            }
            // Pieces share edges, so growing them would overlap.
            if quads[0].kind != GLYPH {
                for q in quads {
                    q.motion = m.to_array();
                }
                continue;
            }
            // All pieces of a bent letter smear alike, or it would come apart in bands.
            let (across, down) = quads.iter().fold((Vec2::ZERO, Vec2::ZERO), |s, q| {
                let (a, d) = sides(q);
                (s.0 + a / (q.uv[2] - q.uv[0]), s.1 + d / (q.uv[3] - q.uv[1]))
            });
            let to_texels = Mat2::from_cols(across, down) * (quads.len() as f32).recip();
            if to_texels.determinant().abs() < 1e-4 {
                continue;
            }
            let way = to_texels.inverse() * m;
            for q in quads {
                q.motion = way.to_array();
                q.kind = BENT;
            }
        }
        self.quads
    }
}

impl Quad {
    /// Whether it shows what is behind everything through itself.
    pub(crate) fn is_glass(&self) -> bool {
        self.kind == PANE || self.kind == GLASS
    }

    /// Leaves only `alpha` of it. Glass and pictures have something else where the rest has a
    /// second colour.
    pub(crate) fn fade(&mut self, alpha: f32) {
        self.color[3] *= alpha;
        if !self.is_glass() && self.kind != IMAGE {
            self.color2[3] *= alpha;
        }
    }
}

/// Makes a quad big enough to hold its own smear.
pub(crate) fn grow(q: &mut Quad, across: Vec2, down: Vec2, m: Vec2) {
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

#[cfg(test)]
impl Quad {
    /// The corners of what can be seen: of a letter, or a piece of one, without the empty rim, of
    /// a box without its soft edge, and of glass without its shadow.
    pub(crate) fn ink(&self) -> [Vec2; 4] {
        let p = self.p.map(|p| vec2(p[0], p[1]));
        let ([x0, y0, x1, y1], b, a) = (self.uv, self.b, self.a);
        let (b, rim) = match self.kind {
            GLYPH => (b, SPREAD),
            GLASS => (b, SPREAD - a[0]),
            RECT | PANE => ([-a[0], -a[1], a[0], a[1]], 0.0),
            _ => return p,
        };
        let at = |x: f32, y: f32| {
            let (s, t) = ((x - x0) / (x1 - x0), (y - y0) / (y1 - y0));
            // As it is drawn: what is further away is closer together.
            let v = self.p.map(|p| vec3(p[0], p[1], 1.0) * p[2]);
            let v = v[0].lerp(v[1], s).lerp(v[3].lerp(v[2], s), t);
            vec2(v.x, v.y) / v.z
        };
        if self.kind == RECT && a[2] >= 0.99 * a[0].max(a[1]) {
            // Nothing of a disc is in its corners.
            let round = (0..24).map(|k| Vec2::from_angle(k as f32 / 24.0 * std::f32::consts::TAU) * a[0]);
            let (lo, hi) = round.map(|p| at(p.x, p.y)).fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
            return [lo, vec2(hi.x, lo.y), hi, vec2(lo.x, hi.y)];
        }
        let (l, r) = ((b[0] + rim).clamp(x0, x1), (b[2] - rim).clamp(x0, x1));
        let (t, b) = ((b[1] + rim).clamp(y0, y1), (b[3] - rim).clamp(y0, y1));
        [at(l, t), at(r, t), at(r, b), at(l, b)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `f` draws, smeared by having been `by` pixels to the left a moment ago.
    fn moved(by: f32, f: impl Fn(&mut Canvas)) -> Vec<Quad> {
        let mut text = Text::new();
        let size = vec2(1600.0, 900.0);
        let mut now = Canvas::new(&mut text, size);
        f(&mut now);
        let now = now.finish();
        let mut before = Canvas::ghost(&mut text, size);
        before.xf = Affine2::from_translation(vec2(-by, 0.0));
        f(&mut before);
        now.blurred(&before.finish())
    }

    #[test]
    fn a_bent_letter_smears_as_one() {
        let quads = moved(60.0, |c| {
            c.lens = Some(Lens { center: vec2(800.0, 450.0), radius: vec2(500.0, 300.0), power: 0.0 });
            c.label(0, "S", vec2(760.0, 500.0), 160.0, 0.0, Ink::new(Rgb(1.0, 1.0, 1.0)));
        });
        assert!(quads.len() >= 16 && quads.iter().all(|q| q.kind == BENT && q.motion == quads[0].motion));
        // Sixty pixels at a size of 160 are 36 of the letter's 96.
        let [x, y] = quads[0].motion;
        assert!((x - 36.0).abs() < 0.5 && y.abs() < 0.01, "{x} {y}");
    }

    #[test]
    fn letters_take_no_more_room_than_they_need() {
        let mut text = Text::new();
        for (em, ink) in [(20.0, Ink::new(Rgb::WHITE)), (160.0, Ink::new(Rgb::WHITE)), (160.0, Ink::new(Rgb::WHITE).blur(6.0)), (160.0, Ink::new(Rgb::WHITE).glow(1.0))] {
            let mut c = Canvas::new(&mut text, vec2(1600.0, 900.0));
            c.label(0, "g", vec2(760.0, 500.0), em, 0.0, ink);
            let q = c.finish().quads[0];
            let (all, letter) = (q.p.map(|p| vec2(p[0], p[1])), q.ink());
            let rim = (letter[0] - all[0]).min(all[2] - letter[2]).min_element();
            let widest = (letter[0] - all[0]).max(all[2] - letter[2]).max_element();
            // Enough for a soft edge and for the blur, but the whole field only for a glow.
            assert!(rim > 1.4 + ink.blur * 1.35, "{rim} at {em}");
            assert!(ink.glow > 0.0 || widest < 5.0 + ink.blur * 2.0, "{widest} at {em}");
            assert!(ink.glow == 0.0 || widest > 0.24 * em);
        }
    }

    #[test]
    fn a_house_stays_a_house_when_the_camera_moves() {
        let foot = [vec2(700.0, 400.0), vec2(900.0, 400.0), vec2(900.0, 600.0), vec2(700.0, 600.0)];
        let quads = moved(60.0, |c| {
            c.in_space(vec2(800.0, 450.0), Quat::from_rotation_x(0.6), 0.0, |c| {
                c.tower(foot, 120.0, [1.0; 4], [[0.5, 0.5, 0.5, 1.0]; 4]);
            });
        });
        assert!(quads.len() > 1 && quads.iter().all(|q| q.kind == RECT && q.motion[0] > 20.0));
    }
}
