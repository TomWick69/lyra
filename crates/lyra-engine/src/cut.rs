//! Cuts: the moves with which one part of a song makes way for the next. Both sides of a cut
//! are finished layers, and one camera move carries the first away and brings the second.

use crate::canvas::{grow, Drawn, Drew, Quad, IMAGE};
use crate::ease::*;
use crate::soul::Lean;
use glam::{vec2, vec3, Affine2, Mat2, Mat3, Vec2, Vec4};
use std::f32::consts::TAU;

/// Moves a finished layer as if it were printed on glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carry {
    /// On pixels of the screen, with the perspective in the last row.
    pub m: Mat3,
    pub alpha: f32,
    /// Pixels, on top of what is there.
    pub blur: f32,
}

impl Carry {
    pub const NONE: Carry = Carry { m: Mat3::IDENTITY, alpha: 1.0, blur: 0.0 };

    pub fn new(m: Mat3) -> Carry {
        Carry { m, ..Carry::NONE }
    }

    /// First this, then the other.
    pub fn then(&self, o: &Carry) -> Carry {
        Carry { m: o.m * self.m, alpha: self.alpha * o.alpha, blur: self.blur + o.blur }
    }

    pub fn point(&self, p: Vec2) -> Vec2 {
        let v = self.m * vec3(p.x, p.y, 1.0);
        vec2(v.x, v.y) / v.z.max(0.05)
    }

    /// Where a point of the screen was before.
    pub fn back(&self, p: Vec2) -> Vec2 {
        if *self == Carry::NONE { p } else { Carry::new(self.m.inverse()).point(p) }
    }

    /// How many pixels beyond what is `own` to a layer it has to be drawn for the camera to find
    /// something in all of the screen.
    pub fn beyond(&self, screen: Vec2, own: Vec2) -> f32 {
        if *self == Carry::NONE {
            return 0.0;
        }
        let back = self.m.inverse();
        let edges = [Vec2::ZERO, vec2(screen.x, 0.0), screen, vec2(0.0, screen.y)].map(|p| {
            let v = back * vec3(p.x, p.y, 1.0);
            let p = vec2(v.x, v.y) / v.z.max(0.2);
            (-p).max(p - own).max_element()
        });
        edges.into_iter().fold(0.0, f32::max).min(screen.x)
    }

    fn quad(&self, q: &mut Quad) {
        let middle = (vec2(q.p[0][0], q.p[0][1]) + vec2(q.p[2][0], q.p[2][1])) * 0.5;
        if q.p[0][3] != 0.0 || q.p[1][3] != 0.0 {
            // The band it is cut to is on the screen too. Over one quad, any move is as good as flat.
            let (to, w) = (self.point(middle), self.depth(middle));
            let side = |axis: glam::Vec3| (vec2(axis.x, axis.y) - to * axis.z) / w;
            let back = Mat2::from_cols(side(self.m.x_axis), side(self.m.y_axis)).inverse().transpose();
            let n = vec2(q.p[0][3], q.p[1][3]);
            let turned = back * n;
            let long = turned.length().max(1e-6);
            let shift = turned.dot(to) - n.dot(middle);
            (q.p[0][3], q.p[1][3]) = (turned.x / long, turned.y / long);
            (q.p[2][3], q.p[3][3]) = ((q.p[2][3] + shift) / long, (q.p[3][3] + shift) / long);
        }
        // All corners at once, as there can be thousands of quads.
        let (x, y) = (Vec4::from_array(q.p.map(|p| p[0])), Vec4::from_array(q.p.map(|p| p[1])));
        let row = |of: fn(glam::Vec3) -> f32| x * of(self.m.x_axis) + y * of(self.m.y_axis) + of(self.m.z_axis);
        let w = row(|v| v.z).max(Vec4::splat(0.05));
        let (x, y) = ((row(|v| v.x) / w).to_array(), (row(|v| v.y) / w).to_array());
        for (i, w) in w.to_array().into_iter().enumerate() {
            q.p[i] = [x[i], y[i], q.p[i][2] * w, q.p[i][3]];
        }
        q.fade(self.alpha);
        // Glass is never out of focus, and has other things where the rest has its blur.
        if q.is_glass() {
            return;
        }
        if q.blur > 0.0 {
            q.blur *= (self.m.determinant().abs() / self.depth(middle).powi(3)).sqrt();
        }
        if self.blur > 0.0 && q.blur >= 0.0 && q.kind != IMAGE {
            q.blur += self.blur;
            let across = vec2(q.p[1][0] - q.p[0][0], q.p[1][1] - q.p[0][1]);
            let down = vec2(q.p[3][0] - q.p[0][0], q.p[3][1] - q.p[0][1]);
            grow(q, across, down, (across.normalize_or_zero() + down.normalize_or_zero()) * self.blur * 2.0);
        }
    }

    /// How far away a place is, next to where it was.
    fn depth(&self, p: Vec2) -> f32 {
        (self.m.x_axis.z * p.x + self.m.y_axis.z * p.y + self.m.z_axis.z).max(0.05)
    }
}

/// Turns and grows around `at`, then moves by `by`.
pub(crate) fn about(at: Vec2, scale: Vec2, turn: f32, by: Vec2) -> Mat3 {
    Mat3::from(Affine2::from_scale_angle_translation(scale, turn, at + by) * Affine2::from_translation(-at))
}

/// A sheet turned in space, seen from 1.6 screens away: `yaw` about the vertical and `pitch` about
/// the level through `at`, on the front of something `deep` pixels from its middle to its sides.
pub fn turned(at: Vec2, yaw: f32, pitch: f32, deep: f32, height: f32) -> Mat3 {
    let focal = height * 1.6;
    let ((sy, cy), (sp, cp)) = (yaw.sin_cos(), pitch.sin_cos());
    // What a pixel right does, a pixel down, and being so far in front of the middle: to the
    // place across and down, and to how far away it is.
    let m = Mat3::from_cols(
        vec3(cy, 0.0, -sy / focal),
        vec3(-sp * sy, cp, -sp * cy / focal),
        vec3(-deep * cp * sy, -deep * sp, 1.0 + deep * (1.0 - cp * cy) / focal),
    );
    Mat3::from_translation(at) * m * Mat3::from_translation(-at)
}

impl Drawn {
    pub(crate) fn carry(&mut self, c: &Carry) {
        if *c == Carry::NONE {
            return;
        }
        self.quads.iter_mut().for_each(|q| c.quad(q));
        self.drew.iter_mut().for_each(|d| d.at = c.point(d.at));
    }

    /// Lets letters, and whatever else is loose, melt away where `own` would carry them up to
    /// `top` and beyond, over the last `soft` pixels.
    pub(crate) fn stay_below(&mut self, own: &Carry, top: f32, soft: f32) {
        for d in self.drew.iter().filter(|d| d.loose) {
            let left = smooth((own.point(d.at).y - top) / soft);
            if left < 1.0 {
                let first = halo(&self.quads, d);
                self.quads[first..(d.first + d.n) as usize].iter_mut().for_each(|q| q.fade(left));
            }
        }
    }

    /// Moves every letter by itself, and whatever else is loose. The scenery stays in one piece.
    fn scatter(&mut self, rest: &Carry, of: impl Fn(u64, Vec2) -> Carry) {
        let mut done = vec![false; self.quads.len()];
        for d in &mut self.drew {
            let c = if d.loose { of(d.key, d.at) } else { *rest };
            d.at = c.point(d.at);
            let first = if d.loose { halo(&self.quads, d) } else { d.first as usize };
            for i in first..(d.first + d.n) as usize {
                c.quad(&mut self.quads[i]);
                done[i] = true;
            }
        }
        for (q, _) in self.quads.iter_mut().zip(done).filter(|q| !q.1) {
            rest.quad(q);
        }
    }

    /// Cuts everything in two along a line, and moves both halves: `n` points across it to the
    /// second, and `at` is how far along `n` it lies.
    fn slice(&mut self, n: Vec2, at: f32, halves: [Carry; 2]) {
        const SECOND: u64 = 0x5bd1_e995_7b7d_159d;
        let mut owner = vec![usize::MAX; self.quads.len()];
        for (i, d) in self.drew.iter().enumerate() {
            owner[d.first as usize..(d.first + d.n) as usize].fill(i);
        }
        let old = std::mem::take(&mut self.drew);
        // Only where things are is known of a moment ago, not which half they were in.
        if self.quads.is_empty() {
            let both = |d: &Drew| [0, 1].map(|k| Drew { key: d.key ^ (SECOND * k as u64), at: halves[k].point(d.at), ..*d });
            self.drew = old.iter().flat_map(both).collect();
            return;
        }
        let quads = std::mem::take(&mut self.quads);
        let mut i = 0;
        while i < quads.len() {
            let end = (i + 1..quads.len()).find(|&k| owner[k] != owner[i] || owner[i] == usize::MAX).unwrap_or(quads.len());
            for (k, half) in halves.iter().enumerate() {
                let first = self.quads.len();
                for q in &quads[i..end] {
                    let beyond = q.p.iter().filter(|p| n.dot(vec2(p[0], p[1])) > at).count();
                    let whole = beyond == 0 || beyond == 4 || q.p[0][3] != 0.0 || q.p[1][3] != 0.0;
                    if whole && (beyond > 1) as usize != k {
                        continue;
                    }
                    let mut q = *q;
                    if !whole {
                        let (from, to) = if k == 0 { (-1.0e5, at) } else { (at, 1.0e5) };
                        (q.p[0][3], q.p[1][3], q.p[2][3], q.p[3][3]) = (n.x, n.y, from, to);
                    }
                    half.quad(&mut q);
                    self.quads.push(q);
                }
                let many = self.quads.len() - first;
                if let Some(d) = old.get(owner[i]).filter(|_| many > 0) {
                    self.drew.push(Drew { key: d.key ^ (SECOND * k as u64), first: first as u32, n: many as u32, at: half.point(d.at), ..*d });
                }
            }
            i = end;
        }
    }
}

/// The first quad of something, with the dark halo behind it, which was drawn just before.
fn halo(quads: &[Quad], d: &Drew) -> usize {
    let first = d.first as usize;
    first - quads[..first.min(quads.len())].iter().rev().take_while(|q| q.blur < 0.0).count()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// The camera flies on, through what was there, to what lies behind it.
    Into,
    /// It pulls back, and the next has been in front of it all the time.
    OutOf,
    /// It whips round to something beside it.
    Pan,
    /// It rolls while it closes in.
    Roll,
    /// Two sides of a block that turns.
    Turn,
    /// All letters let go and fall.
    Fall,
    /// They fly apart, and others come together.
    Burst,
    /// A cut across the screen, and the halves slide away.
    Slice,
    /// A wave runs through, and letters flip over to the next.
    Flip,
    /// Out of focus, and in again on something else.
    Focus,
}

pub const MOVES: [Move; 10] =
    [Move::Into, Move::OutOf, Move::Pan, Move::Roll, Move::Turn, Move::Fall, Move::Burst, Move::Slice, Move::Flip, Move::Focus];

/// One cut: which move, which way, and how far it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub how: Move,
    /// Where the next comes from, as a direction on the screen.
    pub way: Vec2,
    /// 0 is little more than a fade.
    pub strength: f32,
    /// How long it takes: 1 is about eight tenths of a second.
    pub pace: f32,
    pub luck: usize,
}

/// Seconds from a cut's beginning to its middle, and from there to its end.
const BEFORE: f64 = 0.34;
const AFTER: f64 = 0.6;
/// How far the camera has come at the middle.
const HALF: f32 = 0.44;

impl Cut {
    pub fn new(how: Move) -> Cut {
        Cut { how, way: Vec2::X, strength: 0.6, pace: 1.0, luck: 0 }
    }

    /// To a style that was picked by hand, as the `n`th.
    pub fn by_hand(n: usize, strength: f32) -> Cut {
        const HOW: [Move; 7] = [Move::Into, Move::Pan, Move::Flip, Move::OutOf, Move::Turn, Move::Burst, Move::Roll];
        const WAY: [Vec2; 3] = [Vec2::X, Vec2::NEG_Y, Vec2::NEG_X];
        Cut { how: HOW[n % HOW.len()], way: WAY[n % WAY.len()], strength, pace: 0.95, luck: n }
    }

    pub fn before(&self) -> f64 {
        BEFORE * self.pace as f64
    }
    pub fn after(&self) -> f64 {
        AFTER * self.pace as f64
    }

    /// How far the camera has come `x` seconds after the middle. It sets off slowly, is quickest
    /// in the middle, and takes its time to settle.
    fn travel(&self, x: f64) -> f32 {
        if x < 0.0 {
            HALF * in_cubic((1.0 + x / self.before()) as f32)
        } else {
            1.0 - (1.0 - HALF) * (1.0 - sat((x / self.after()) as f32)).powi(4)
        }
    }

    /// Whether the side that leaves, or the one that comes, can be seen at all.
    pub fn shows(&self, leaves: bool, x: f64) -> bool {
        let within = if leaves { x < self.after() } else { x > -self.before() };
        // Letters that come and go by themselves are not done when the rest is.
        within && (matches!(self.how, Move::Fall | Move::Burst | Move::Flip) || self.fade(leaves, self.travel(x)) > 0.004)
    }

    /// How much of the side that leaves, or the one that comes, is left or there.
    fn fade(&self, leaves: bool, u: f32) -> f32 {
        let (from, long) = match (self.how, leaves) {
            (Move::Into | Move::Roll, true) => (0.22, 0.5),
            (Move::Into | Move::Roll, false) => (0.3, 0.42),
            (Move::OutOf, true) => (0.16, 0.5),
            (Move::OutOf, false) => (0.24, 0.44),
            // Far enough apart, they never meet, and need not fade.
            (Move::Pan | Move::Turn, true) => (lerp(0.2, 0.62, self.strength), 0.36),
            (Move::Pan | Move::Turn, false) => (lerp(0.12, 0.04, self.strength), 0.4),
            (Move::Fall, true) => (0.3, 0.5),
            (Move::Burst, true) => (0.22, 0.5),
            (Move::Slice, true) => (0.4, 0.45),
            (Move::Fall | Move::Burst | Move::Slice, false) => (0.24, 0.45),
            // Letter by letter, below.
            (Move::Flip, true) => (0.5, 0.45),
            (Move::Flip, false) => (0.12, 0.4),
            (Move::Focus, true) => (0.2, 0.62),
            (Move::Focus, false) => (0.14, 0.6),
        };
        let k = smooth((u - from) / long);
        if leaves { 1.0 - k } else { k }
    }

    /// Whether the side that leaves is nearer to the camera than the one that comes.
    pub fn leaves_in_front(&self) -> bool {
        matches!(self.how, Move::Into | Move::Roll | Move::Burst | Move::Slice | Move::Fall)
    }

    /// The move of a whole layer, `x` seconds after the middle of the cut. `at` is where its words are.
    fn whole(&self, leaves: bool, x: f64, size: Vec2, at: Vec2) -> Carry {
        let u = self.travel(x);
        // From where it stands on the screen: 0 there, and 1 away.
        let away = if leaves { u } else { 1.0 - u };
        let sign = if leaves { 1.0 } else { -1.0 };
        let s = self.strength;
        let em = size.min_element() * 0.115;
        let zoom = |much: f32| Vec2::splat((lerp(1.12, much, s).ln() * away * sign).exp());
        let m = match self.how {
            Move::Into => about(at, zoom(3.0), 0.0, Vec2::ZERO),
            Move::OutOf => about(at, zoom(2.7).recip(), 0.0, Vec2::ZERO),
            Move::Roll => {
                let turn = lerp(0.05, 0.75, s) * (self.way.x + self.way.y).signum();
                about(at, zoom(2.0), turn * away * sign, Vec2::ZERO)
            }
            Move::Pan => {
                let far = size * vec2(lerp(0.12, 1.12, s), lerp(0.14, 1.1, s));
                // It leans into the turn, and stands back a little to do it.
                let swing = (u * std::f32::consts::PI).sin() * s;
                let mid = size * 0.5;
                let lean = Affine2::from_scale_angle_translation(Vec2::splat(1.0 - 0.1 * swing), 0.035 * swing * (self.way.x - self.way.y), mid);
                Mat3::from(lean * Affine2::from_translation(-mid - self.way * far * away * sign))
            }
            Move::Turn => {
                let turn = lerp(0.35, 1.0, s) * TAU * 0.25 * away * sign;
                let deep = (size * 0.5).dot(self.way.abs()) * lerp(0.6, 1.0, s);
                turned(size * 0.5, turn * self.way.x, turn * self.way.y, deep, size.y)
            }
            Move::Focus => about(at, zoom(1.3), 0.0, Vec2::ZERO),
            // What does not go by itself just goes.
            Move::Fall if leaves => about(at, Vec2::ONE, 0.0, vec2(0.0, away * away * 0.25 * size.y)),
            Move::Burst if leaves => about(at, zoom(2.0), 0.0, Vec2::ZERO),
            Move::Fall | Move::Burst | Move::Slice => about(at, zoom(1.5), 0.0, Vec2::ZERO),
            Move::Flip => Mat3::IDENTITY,
        };
        let blur = match self.how {
            Move::Into | Move::OutOf | Move::Roll => 0.05 * s,
            Move::Focus => 0.16,
            Move::Fall | Move::Burst | Move::Slice if !leaves => 0.05 * s,
            _ => 0.0,
        };
        // In focus again before it has quite come to rest.
        let soft = sat(away * 1.6 - if leaves { 0.1 } else { 0.25 });
        Carry { m, alpha: self.fade(leaves, u), blur: blur * soft * soft * em }
    }

    /// Moves one side of the cut, after the camera of its own. Everything is where it stands
    /// when nothing is being cut.
    pub(crate) fn apply(&self, layer: &mut Drawn, own: &Carry, leaves: bool, x: f64, size: Vec2, at: Vec2) {
        let whole = own.then(&self.whole(leaves, x, size, at));
        let s = self.strength;
        let far = size.length() * 0.5;
        // Nobody is quite like the others.
        let luck = |key: u64, k: usize| hash(key as usize, 900 + k + self.luck);
        let part = |x: f64, late: f32, long: f32| sat(((x / self.pace as f64) as f32 - late) / long);
        match self.how {
            Move::Fall if leaves => {
                let start = x + self.before();
                layer.scatter(&whole, |key, p| {
                    let p = own.point(p);
                    let g = part(start, 0.02 + 0.2 * luck(key, 0), 0.62);
                    let turn = (luck(key, 1) - 0.5) * 2.4 * g * s;
                    let by = vec2((luck(key, 2) - 0.5) * 0.12 * g * size.y * s, lerp(0.12, 1.15, s) * g * g * size.y);
                    let m = about(p, Vec2::ONE, turn, by);
                    own.then(&Carry { m, alpha: 1.0 - smooth((g - 0.45) / 0.45), blur: 0.0 })
                });
            }
            Move::Burst => {
                let away = if leaves { part(x + self.before(), 0.0, 0.62) } else { 1.0 - part(x + 0.1, 0.0, 0.5) };
                let away = if leaves { in_cubic(away.sqrt()) } else { away * away * away };
                layer.scatter(&whole, |key, p| {
                    let p = own.point(p);
                    let out = (p - at) / far;
                    let any = Vec2::from_angle(luck(key, 0) * TAU) * (0.08 + 0.2 * luck(key, 1));
                    let by = (out * lerp(0.4, 1.5, s) + any * lerp(0.4, 1.0, s)) * far * away * if leaves { 1.0 } else { 0.7 };
                    // Some of them fly past the camera, and some away from it.
                    let scale = 1.0 + (luck(key, 2) * 1.5 - 0.35) * away * lerp(0.4, 1.0, s);
                    let turn = (luck(key, 3) - 0.5) * 2.2 * away * s;
                    own.then(&Carry { m: about(p, Vec2::splat(scale), turn, by), alpha: 1.0 - smooth((away - 0.2) / 0.65), blur: 0.0 })
                });
            }
            Move::Flip => {
                // Always along the lines as well, or all of a line would go at once.
                let along = if self.way.x != 0.0 { vec2(0.85, 0.15) } else { vec2(0.45, 0.55) };
                layer.scatter(&whole, |key, p| {
                    let p = own.point(p);
                    // The wave starts on the side the next one comes from.
                    let place = (p / size).dot(along);
                    let place = if self.way.element_sum() > 0.0 { 1.0 - place } else { place };
                    let late = sat(place) * 0.3 + 0.03 * luck(key, 0);
                    let g = part(x + self.before(), late + if leaves { 0.0 } else { 0.13 }, if leaves { 0.17 } else { 0.24 });
                    let open = if leaves { 1.0 - g * g } else { out_back(g, 1.2 * s) };
                    let tall = vec2(1.0 - 0.1 * (1.0 - open), open.max(0.02));
                    let by = vec2(0.0, (1.0 - open) * em_of(size) * if leaves { -0.25 } else { 0.25 });
                    own.then(&Carry { m: about(p, tall, 0.0, by), alpha: if leaves { smooth(open * 1.8) } else { smooth(g * 1.6) }, blur: 0.0 })
                });
            }
            Move::Slice if leaves => {
                layer.carry(own);
                let u = self.travel(x);
                // Never quite level, and never quite through the middle.
                let turn = lerp(-0.34, 0.34, luck(3, 0)) + if self.way.y != 0.0 { TAU * 0.25 } else { 0.0 };
                let along = Vec2::from_angle(turn);
                let n = along.perp();
                let through = at + n * (luck(5, 0) - 0.5) * 0.4 * em_of(size);
                let by = along * u * size.length() * lerp(0.1, 0.75, s) + n * u * 0.5 * em_of(size);
                let alpha = self.fade(true, u);
                layer.slice(n, n.dot(through), [-by, by].map(|by| Carry { m: Mat3::from_translation(by), alpha, blur: 0.0 }));
            }
            _ => layer.carry(&whole),
        }
    }

    /// How far the cut has come `x` seconds after its middle, from 0 to 1.
    pub fn come(&self, x: f64) -> f32 {
        sat(((x + self.before()) / (self.before() + self.after())) as f32)
    }

    /// How hard it hits, from 0 to 1: all at once, and over in a second.
    pub fn hit(&self, x: f64) -> f32 {
        smooth(((x + 0.2) / 0.2) as f32) * (-3.2 * x.max(0.0) as f32).exp() * lerp(0.35, 1.0, self.strength)
    }

    /// How it pushes what is far behind the words. That gives way with the move, and is back
    /// `long` seconds after the middle.
    pub fn push(&self, x: f64, long: f64) -> Lean {
        let much = smooth(((x + self.before()) / (self.before() * 1.25)) as f32) * (1.0 - smooth((x / long) as f32));
        if much <= 0.0 {
            return Lean::default();
        }
        let (across, close) = match self.how {
            Move::Into => (0.0, 0.13),
            Move::OutOf => (0.0, -0.1),
            Move::Pan | Move::Turn => (1.0, 0.03),
            Move::Slice => (0.5, 0.05),
            Move::Roll | Move::Burst => (0.0, 0.09),
            Move::Fall => (0.0, -0.05),
            Move::Flip | Move::Focus => (0.0, 0.04),
        };
        Lean { shift: self.way * -0.04 * across, close }.times(much * lerp(0.3, 1.0, self.strength))
    }

    /// How far beyond the screen one side of the cut has to be drawn.
    pub(crate) fn margin(&self, own: &Carry, leaves: bool, x: f64, screen: Vec2, at: Vec2, layer: Vec2) -> f32 {
        own.then(&self.whole(leaves, x, screen, at)).beyond(screen, layer)
    }
}

fn em_of(size: Vec2) -> f32 {
    size.y * 0.115
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{Canvas, Ink, GLYPH, IMAGE, RECT};
    use crate::frame::{Director, Look, Moment};
    use crate::styles::STYLES;
    use crate::text::Text;
    use glam::Quat;
    use lyra_core::{Rgb, Settings, Theme};

    const SIZE: Vec2 = vec2(1920.0, 1080.0);
    const AT: Vec2 = vec2(960.0, 540.0);

    fn layer(text: &mut Text, ghost: bool, by: f32) -> Drawn {
        let mut c = if ghost { Canvas::ghost(text, SIZE) } else { Canvas::new(text, SIZE) };
        c.shadow = 0.5;
        c.label(0, "Paper boats on a river", AT + vec2(by, 40.0), 124.0, 0.5, Ink::new(Rgb::WHITE));
        c.dot(AT + vec2(by, 200.0), 30.0, [1.0; 4]);
        c.finish()
    }

    fn corners(d: &Drawn) -> Vec<Vec2> {
        d.quads.iter().flat_map(|q| q.p.map(|p| vec2(p[0], p[1]))).collect()
    }

    /// The camera never jumps: one move carries both sides, and at its ends nothing is moved.
    #[test]
    fn every_cut_is_one_smooth_move() {
        let mut text = Text::new();
        let still = corners(&layer(&mut text, false, 0.0));
        for how in MOVES {
            for way in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                for strength in [0.0, 0.6, 1.0] {
                    let cut = Cut { way, strength, ..Cut::new(how) };
                    let at = |text: &mut Text, leaves: bool, x: f64| {
                        let mut d = layer(text, false, 0.0);
                        cut.apply(&mut d, &Carry::NONE, leaves, x, SIZE, AT);
                        d
                    };
                    let start = at(&mut text, true, -cut.before());
                    let end = at(&mut text, false, cut.after());
                    let apart = |d: &Drawn| corners(d).iter().zip(&still).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
                    assert!(start.quads.len() != still.len() / 4 || apart(&start) < 0.5, "{how:?} starts {} off", apart(&start));
                    assert!(apart(&end) < 0.5, "{how:?} ends {} off", apart(&end));
                    assert!(cut.shows(true, -cut.before()) && !cut.shows(false, -cut.before()));
                    assert!(cut.shows(false, cut.after()) && !cut.shows(true, cut.after()), "{how:?} {strength}");
                    // Nothing is left when a side is no longer drawn, or there before it is.
                    let edge = |leaves: bool| (0..400).map(|k| k as f64 / 400.0 * 0.82 - cut.before()).find(|x| cut.shows(leaves, *x) != leaves);
                    for leaves in [true, false] {
                        let x = edge(leaves).unwrap_or(cut.after());
                        let d = at(&mut text, leaves, x);
                        let most = d.quads.iter().map(|q| q.color[3]).fold(0.0, f32::max);
                        assert!(most < 0.12, "{how:?} leaves {most} behind at {x}");
                    }
                    for leaves in [true, false] {
                        let mut last: Option<Drawn> = None;
                        let mut speed: Option<Vec2> = None;
                        for k in 0..=196 {
                            let x = -cut.before() + k as f64 / 240.0;
                            let d = at(&mut text, leaves, x);
                            assert!(d.quads.iter().all(|q| q.p.iter().flatten().chain(&q.color).all(|v| v.is_finite())));
                            let one = &d.drew[0];
                            let alpha = d.quads[one.first as usize].color[3];
                            if let Some(l) = &last {
                                let was = l.quads[l.drew[0].first as usize].color[3];
                                assert!((alpha - was).abs() < 0.16, "{how:?} blinks from {was} to {alpha} at {x}");
                                let v = one.at - l.drew[0].at;
                                if let Some(s) = speed.filter(|_| alpha > 0.1 && one.key == l.drew[0].key) {
                                    assert!((v - s).length() < 26.0, "{how:?} {way} jumps by {} at {x:.3}", (v - s).length());
                                }
                                speed = Some(v);
                            }
                            last = Some(d);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn something_is_there_all_the_time() {
        for how in MOVES {
            for strength in [0.0, 0.5, 1.0] {
                let cut = Cut { strength, ..Cut::new(how) };
                for k in 0..=80 {
                    let x = -cut.before() + (cut.before() + cut.after()) * k as f64 / 80.0;
                    let u = cut.travel(x);
                    let both = cut.fade(true, u) + cut.fade(false, u);
                    assert!(both > 0.45, "{how:?}: {both} at {x}");
                }
            }
        }
    }

    /// Covers are no scenery: they fold away with the card that they are on.
    #[test]
    fn a_wave_takes_the_covers_along() {
        let mut text = Text::new();
        let song = lyra_core::Song::new(&lyra_core::demo::track(), &lyra_core::demo::lyrics());
        let cut = Cut { strength: 1.0, ..Cut::new(Move::Flip) };
        let mut covers = 0;
        for style in STYLES {
            let look = Look::new(&Settings { style: style.id.into(), ..Default::default() }, Theme::default());
            for t in [1.0, 14.2, 26.5, 33.0] {
                let mut d = Director::still(&mut text, &song, &look, &Moment { t, wall: t, size: SIZE.into(), ..Default::default() });
                let there = |d: &Drawn| d.quads.iter().filter(|q| q.kind == IMAGE && q.color[3] > 0.05).count();
                covers += there(&d);
                cut.apply(&mut d, &Carry::NONE, true, 0.165, SIZE, AT);
                assert_eq!(there(&d), 0, "{} at {t}", style.id);
            }
        }
        assert!(covers > 4);
    }

    #[test]
    fn a_move_smears_what_it_moves() {
        let mut text = Text::new();
        for how in [Move::Pan, Move::Into, Move::Fall, Move::Burst, Move::Slice] {
            let cut = Cut { strength: 1.0, ..Cut::new(how) };
            let (mut now, mut before) = (layer(&mut text, false, 0.0), layer(&mut text, true, 0.0));
            assert!(before.quads.is_empty());
            cut.apply(&mut now, &Carry::NONE, true, 0.0, SIZE, AT);
            cut.apply(&mut before, &Carry::NONE, true, -1.0 / 48.0, SIZE, AT);
            let quads = now.blurred(&before);
            let smeared = quads.iter().filter(|q| vec2(q.motion[0], q.motion[1]).length() > 12.0).count();
            assert!(smeared >= 12, "{how:?} smears {smeared} of {}", quads.len());
        }
    }

    #[test]
    fn a_layer_is_carried_whole() {
        let mut text = Text::new();
        let c = Carry::new(turned(SIZE * 0.5, 0.4, -0.2, 0.0, SIZE.y));
        let mut a = Canvas::new(&mut text, SIZE);
        let plan = |c: &mut Canvas| c.rect(vec2(1300.0, 300.0), vec2(80.0, 40.0), crate::canvas::RectLook::fill([1.0; 4]).blur(4.0));
        plan(&mut a);
        let mut a = a.finish();
        a.carry(&c);
        // The same, drawn in space in the first place.
        let mut b = Canvas::new(&mut text, SIZE);
        b.in_space(SIZE * 0.5, Quat::from_rotation_y(0.4) * Quat::from_rotation_x(0.2), 0.0, plan);
        let b = b.finish();
        for (p, q) in a.quads[0].p.iter().zip(&b.quads[0].p) {
            assert!((vec2(p[0], p[1]) - vec2(q[0], q[1])).length() < 0.6 && (p[2] - q[2]).abs() < 0.001, "{p:?} {q:?}");
        }
        assert!(a.quads[0].kind == RECT && a.quads[0].blur != 4.0);
        // What is cut to a band stays cut there.
        let mut d = Canvas::new(&mut text, SIZE);
        d.cut(500.0, 560.0, |c| {
            c.label(0, "Boats", AT, 124.0, 0.5, Ink::new(Rgb::WHITE));
        });
        let mut d = d.finish();
        d.carry(&Carry::new(about(vec2(100.0, 200.0), Vec2::splat(2.0), 0.5, vec2(30.0, -20.0))));
        let c = Carry::new(about(vec2(100.0, 200.0), Vec2::splat(2.0), 0.5, vec2(30.0, -20.0)));
        for q in d.quads.iter().filter(|q| q.kind == GLYPH) {
            let n = vec2(q.p[0][3], q.p[1][3]);
            assert!((n.length() - 1.0).abs() < 1e-4);
            for (y, edge) in [(500.0, q.p[2][3]), (560.0, q.p[3][3])] {
                assert!((n.dot(c.point(vec2(900.0, y))) - edge).abs() < 0.1);
            }
        }
    }

    #[test]
    fn a_slice_parts_letters_and_nothing_else() {
        let mut text = Text::new();
        let mut d = layer(&mut text, false, 0.0);
        let many = d.quads.len();
        let by = [vec2(-300.0, 0.0), vec2(300.0, 0.0)].map(|v| Carry::new(Mat3::from_translation(v)));
        d.slice(Vec2::Y, 540.0, by);
        let (cut, whole): (Vec<Quad>, Vec<Quad>) = d.quads.iter().partition(|q| q.p[1][3] != 0.0);
        assert!(cut.len() >= 30 && cut.len() + whole.len() > many);
        // The dot lies below the line, and is not cut.
        assert!(whole.iter().any(|q| q.kind == RECT && (q.p[0][0] - 960.0).abs() > 200.0));
        let covered: u32 = d.drew.iter().map(|d| d.n).sum();
        assert!(covered as usize <= d.quads.len());
        assert!(d.drew.iter().all(|w| (w.first + w.n) as usize <= d.quads.len()));
    }
}
