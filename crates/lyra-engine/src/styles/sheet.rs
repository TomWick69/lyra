//! Curved sheets in space, a petal or a leaf, drawn in rows of small dots that run along them.

use crate::canvas::Canvas;
use crate::ease::*;
use glam::{vec2, vec3, Mat3, Vec2, Vec3};
use lyra_core::Rgb;

/// One dot of a sheet, in the sheet's own space.
#[derive(Clone, Copy)]
pub struct Dot {
    pub at: Vec3,
    /// Which way the sheet faces there.
    pub face: Vec3,
    /// How much of the light gets there, and how much brighter it is than that, as at a rim.
    pub open: f32,
    pub rim: f32,
    /// Also drawn when there is only room for a few.
    pub first: bool,
}

/// Colours from shade to light.
pub struct Ramp([[f32; 3]; 65]);

impl Ramp {
    pub fn new(shade: Rgb, middle: Rgb, light: Rgb) -> Ramp {
        Ramp(std::array::from_fn(|i| {
            let t = i as f32 / 64.0;
            let c = if t < 0.6 { shade.mix(middle, t / 0.6) } else { middle.mix(light, (t - 0.6) / 0.4) };
            [c.0, c.1, c.2]
        }))
    }
    #[inline]
    pub fn at(&self, t: f32, alpha: f32) -> [f32; 4] {
        let [r, g, b] = self.0[(sat(t) * 64.0) as usize];
        [r, g, b, alpha]
    }
}

/// From where we look, and where the light is. In all of these x is to the right, y up, and z
/// towards us.
#[derive(Clone, Copy)]
pub struct Sight {
    /// What a sheet has to be turned by to be seen.
    pub turn: Mat3,
    pub lamp: Vec3,
}

/// Where a sheet is on the screen, and how it is drawn.
pub struct Laid<'a> {
    pub at: Vec2,
    /// Pixels for each of its own units, and how large its dots are, in pixels.
    pub scale: f32,
    pub dot: f32,
    pub ramp: &'a Ramp,
    /// How much it shines, and how bright it is where no light falls.
    pub gloss: f32,
    pub dark: f32,
    /// Only a few dots, for a small picture.
    pub few: bool,
}

/// Draws dots of a sheet, each with how much there is of it. `fade` says how much is left of
/// what is at a place on the screen.
#[inline]
pub fn lay<'a>(c: &mut Canvas, dots: impl Iterator<Item = (&'a Dot, f32)>, from: &Sight, l: &Laid, fade: impl Fn(Vec2) -> f32) {
    // Everything in the sheet's own space, where it does not move.
    let back = from.turn.transpose();
    let (right, up, near) = (back * Vec3::X * l.scale, back * Vec3::NEG_Y * l.scale, back * Vec3::Z * 7.0);
    let lamp = from.lamp.normalize_or(Vec3::Z);
    let half = back * (lamp + Vec3::Z).normalize_or(Vec3::Z);
    let lamp = back * lamp;
    for (d, much) in dots {
        if l.few && !d.first {
            continue;
        }
        let at = l.at + vec2(right.dot(d.at), up.dot(d.at));
        let left = much * fade(at);
        if left <= 0.03 {
            continue;
        }
        // Both sides of it can be seen, and it turns from one to the other without a jump.
        let side = d.face.dot(near).clamp(-1.0, 1.0);
        let lit = (d.face.dot(lamp) * side).max(0.0);
        let shine = (d.face.dot(half) * side).max(0.0);
        let shine = shine * shine;
        let shine = shine * shine * shine * shine * shine;
        let t = (l.dark + 0.72 * lit + l.gloss * shine) * d.open + d.rim;
        c.speck(at, l.dot * (0.62 + 0.72 * t.min(1.0)), l.ramp.at(t, left * (0.34 + 0.9 * t).min(1.0)));
    }
}

/// A sheet as a net of points, `across` by `along`, from which its dots are taken.
pub struct Net {
    pub across: usize,
    pub along: usize,
    pub points: Vec<Vec3>,
}

impl Net {
    /// `at` is given how far across a point is, from -1 to 1, and how far along, from 0 to 1.
    pub fn new(across: usize, along: usize, mut row: impl FnMut(f32, usize) -> Vec<Vec3>) -> Net {
        let mut points = Vec::with_capacity((across + 1) * (along + 1));
        for i in 0..=across {
            let all = row(i as f32 / across as f32 * 2.0 - 1.0, along);
            debug_assert_eq!(all.len(), along + 1);
            points.extend(all);
        }
        Net { across, along, points }
    }

    pub fn node(&self, i: usize, j: usize) -> Vec3 {
        self.points[i * (self.along + 1) + j]
    }

    /// The point at `s` across, from -1 to 1, and `v` along, from 0 to 1.
    pub fn at(&self, s: f32, v: f32) -> Vec3 {
        let (x, y) = (sat(s * 0.5 + 0.5) * self.across as f32, sat(v) * self.along as f32);
        let (i, j) = ((x as usize).min(self.across - 1), (y as usize).min(self.along - 1));
        let (u, w) = (x - i as f32, y - j as f32);
        let side = |i: usize| self.node(i, j).lerp(self.node(i, j + 1), w);
        side(i).lerp(side(i + 1), u)
    }

    /// Which way it faces there.
    pub fn face(&self, s: f32, v: f32) -> Vec3 {
        let (ds, dv) = (2.0 / self.across as f32, 1.0 / self.along as f32);
        let across = self.at((s + ds).min(1.0), v) - self.at((s - ds).max(-1.0), v);
        let along = self.at(s, (v + dv).min(1.0)) - self.at(s, (v - dv).max(0.0));
        across.cross(along).normalize_or(Vec3::Z)
    }

    /// Dots along a line on it, as far from each other as `step`. `line` is given how far along
    /// it is, from 0 to 1, and says where that is on the sheet.
    pub fn row(&self, step: f32, line: impl Fn(f32) -> (f32, f32)) -> Vec<(f32, f32)> {
        const PARTS: usize = 96;
        let place = |t: f32| line(t);
        let point = |t: f32| {
            let (s, v) = place(t);
            self.at(s, v)
        };
        let mut long = [0.0f32; PARTS + 1];
        let mut last = point(0.0);
        for k in 1..=PARTS {
            let p = point(k as f32 / PARTS as f32);
            long[k] = long[k - 1] + p.distance(last);
            last = p;
        }
        let n = ((long[PARTS] / step) as usize).max(2);
        let mut k = 0;
        (0..=n)
            .map(|i| {
                let want = long[PARTS] * i as f32 / n as f32;
                while k + 1 < PARTS && long[k + 1] < want {
                    k += 1;
                }
                let t = (k as f32 + sat((want - long[k]) / (long[k + 1] - long[k]).max(1e-6))) / PARTS as f32;
                place(t)
            })
            .collect()
    }
}

/// The same numbers every time, whatever the song: `k` tells one kind from another.
pub fn odd(i: usize, k: usize) -> f32 {
    let x = (i as f64 * 127.1 + k as f64 * 311.7).sin() * 43758.5453;
    (x - x.floor()) as f32
}

/// A turn about the vertical, and then a look down on it by `down`.
pub fn from_above(turn: f32, down: f32) -> Mat3 {
    let ((s, c), (sd, cd)) = (turn.sin_cos(), down.sin_cos());
    // Rows: what is to the right, up, and towards us of a point whose third part is its height.
    Mat3::from_cols(vec3(c, s * sd, -s * cd), vec3(-s, c * sd, -c * cd), vec3(0.0, cd, sd))
}
