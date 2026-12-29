//! A record on its turntable, seen from the listener's chair. Its grooves are drawn in small
//! dots. Under the needle they rise with every word, which flies off from there, and comes down
//! on the record again in the end.

use super::magnetic::{busy, part, Flight};
use super::sheet::{odd, Ramp};
use super::*;
use glam::{vec3, Affine2, Quat, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// 33 and a third turns a minute, in radians a second.
const PACE: f64 = 100.0 / 3.0 / 60.0 * std::f64::consts::TAU;
/// From how high above its edge we look on it.
const UP: f32 = 0.53;
/// How far the paper in the middle reaches. All sizes are in radii of the record.
const LABEL: f32 = 0.335;

/// The record in space: x to the right, y away from us, and z up.
struct Deck {
    middle: Vec2,
    radius: f32,
    up: Vec2,
    roll: Vec2,
    /// How far away we are.
    far: f32,
}

impl Deck {
    fn new(f: &Frame, middle: Vec2, radius: f32, up: f32, roll: f32) -> Deck {
        Deck { middle, radius, up: Vec2::from_angle(up), roll: Vec2::from_angle(-roll), far: f.size.y * 1.6 / radius }
    }

    /// Where a place on it is on the screen, and how large things are there.
    #[inline]
    fn at(&self, p: Vec3) -> (Vec2, f32) {
        let (high, deep) = (p.z * self.up.x + p.y * self.up.y, p.y * self.up.x - p.z * self.up.y);
        let near = self.far / (self.far + deep);
        (self.middle + self.roll.rotate(vec2(p.x, -high)) * near * self.radius, near)
    }

    /// Draws `f` as if it lay on the record, upright when seen from above.
    fn flat(&self, c: &mut Canvas, f: impl FnOnce(&mut Canvas)) {
        let turn = Quat::from_rotation_z(self.roll.to_angle()) * Quat::from_rotation_x(self.up.to_angle() - PI * 0.5);
        c.in_space(self.middle, turn, 0.0, f);
    }
}

/// How far the record has turned after `t` seconds: it takes a moment to get up to speed.
fn turned(t: f64) -> f64 {
    let t = t.max(0.0);
    (t - 0.8 * (1.0 - (-t / 0.8).exp())) * PACE
}

/// A groove: its radius, where its dots begin in the list of all, and which song it belongs to.
struct Groove {
    r: f32,
    dots: Range<usize>,
    band: usize,
}

struct Vinyl {
    grooves: Vec<Groove>,
    /// The direction from the middle in which each dot is.
    ways: Vec<Vec2>,
    /// What is recorded, once around, for each song on it: 0 is silence.
    sound: Vec<[f32; ROUND]>,
}
const ROUND: usize = 1024;

static VINYL: LazyLock<Vinyl> = LazyLock::new(|| {
    let (mut grooves, mut ways) = (Vec::new(), Vec::new());
    let mut r = 0.985;
    // The rim, four songs with a little nothing between them, and the way out.
    for (band, rings) in [1, 7, 6, 8, 5].into_iter().enumerate() {
        for ring in 0..rings {
            let n = (r * TAU / 0.0215) as usize;
            let first = ways.len();
            ways.extend((0..n).map(|k| Vec2::from_angle((k as f32 + (ring % 2) as f32 * 0.5) / n as f32 * TAU)));
            grooves.push(Groove { r, dots: first..ways.len(), band });
            r -= 0.0192;
        }
        r -= if band == 0 { 0.012 } else { 0.026 };
    }
    let sound = (0..5)
        .map(|band| {
            let waves: Vec<[f32; 3]> = (0..14).map(|k| [2.0 + (odd(k, 40 + band) * 34.0).floor(), odd(k, 50 + band) * TAU, 0.4 + odd(k, 60 + band)]).collect();
            std::array::from_fn(|i| {
                let a = i as f32 / ROUND as f32 * TAU;
                let all: f32 = waves.iter().map(|[n, at, much]| (a * n + at).sin() * much).sum();
                (all / 4.4).clamp(0.0, 1.0).powi(2)
            })
        })
        .collect();
    Vinyl { grooves, ways, sound }
});

/// Cuts the grooves, which would take too long while they are drawn.
pub fn warm() {
    LazyLock::force(&VINYL);
}

/// Something sung a moment ago, on its way round: where it is, how wide and how high.
struct Wave {
    way: Vec2,
    wide: f32,
    high: f32,
    r: f32,
}

/// Where the arm turns, and how long it is.
const PIVOT: Vec3 = vec3(1.3, 0.42, 0.15);
const ARM: f32 = 1.3;

/// Where the needle is when it is that far from the middle.
fn needle(r: f32) -> Vec2 {
    let pivot = PIVOT.truncate();
    let far = pivot.length();
    let turn = ((r * r + far * far - ARM * ARM) / (2.0 * r * far)).clamp(-1.0, 1.0).acos();
    Vec2::from_angle(-turn).rotate(pivot / far) * r
}

/// A record that plays the words.
pub fn record(f: &Frame, c: &mut Canvas) {
    let all = f.unit(1.0);
    let radius = (all * 0.448).min(f.size.x * 0.34);
    let few = all < 420.0;
    let grain = radius * if few { 0.0085 } else { 0.0046 };
    let words = f.center - vec2(0.0, all * 0.125);
    let em = f.em * 1.08;
    let dim = busy(f);
    let deck = Deck::new(f, f.center + vec2(0.004 * all, all * 0.2), radius, UP + 0.012 * f.wave(0.31, 0.0), -0.055 + 0.012 * f.wave(0.23, 1.0));
    // What the words reach down to is faint.
    let clear = |p: Vec2| 1.0 - 0.8 * dim * (1.0 - smooth((p.y - words.y - em * 1.1) / (em * 0.5)));

    // The needle creeps inwards as the song goes by. It swings over from its rest at the start.
    let through = (f.t / (f.song.finale() + 6.0)).clamp(0.0, 1.0) as f32;
    let over = in_out(f.since(0.1) / 1.1);
    let playing = needle(lerp(0.955, 0.43, through));
    let tip = playing.lerp(needle(1.2), 1.0 - over);
    let ink = |c: Rgb, k: f32| c.mix(Rgb(0.0, 0.0, 0.0), k);
    let light = f.theme.lyric.mix(Rgb::WHITE, 0.7);
    let ramp = Ramp::new(ink(f.theme.secondary, 0.32), f.theme.lyric.mix(f.theme.secondary, 0.25), light);

    let there = smooth(f.since(-0.2) / 0.5);
    // What was sung in the last second or two, going round.
    let spin = turned(f.t);
    let round = (spin % std::f64::consts::TAU) as f32;
    let last = f.song.words.partition_point(|w| w.start <= f.t);
    let sung: Vec<Wave> = f.song.words[last.saturating_sub(7)..last]
        .iter()
        .filter_map(|w| {
            let x = f.since(w.start);
            let high = smooth(x / 0.09) * (-x * 1.15).exp() * if w.emphasis { 1.25 } else { 1.0 };
            let long = ((w.end - w.start) as f32 * PACE as f32 * 0.32).clamp(0.09, 0.3);
            let gone = (spin - turned(w.start)) as f32;
            (high > 0.03).then(|| Wave { way: Vec2::from_angle(playing.to_angle() - gone).normalize(), wide: long, high, r: playing.length() })
        })
        .collect();

    c.flock(797_000, deck.middle, |c| {
        // The vinyl itself: black, and not quite solid.
        deck.flat(c, |c| {
            let black = f.theme.secondary.mix(Rgb(0.0, 0.0, 0.0), 0.93);
            c.rect(deck.middle, Vec2::splat(radius * 1.05), RectLook::fill(black.a(0.3 * c.shadow * there)).radius(radius * 1.05).feather(radius * 0.09));
            c.rect(deck.middle, Vec2::splat(radius), RectLook::fill(black.a(0.66 * there)).radius(radius));
        });
        grooves(f, c, &deck, &sung, &Turning { round, over, few, grain, there }, &ramp, clear);

        // The paper in the middle has the cover on it, and turns with the rest.
        let label = Vec2::splat(LABEL * radius);
        let hide = there * (1.0 - 0.35 * dim * (1.0 - smooth((deck.middle.y - LABEL * radius * 0.5 - words.y - em) / em)));
        deck.flat(c, |c| {
            let spun = Affine2::from_translation(deck.middle) * Affine2::from_angle(round) * Affine2::from_translation(-deck.middle);
            c.with(spun, |c| c.cover(deck.middle, label, label.x, hide));
            c.rect(deck.middle, label, RectLook::fill(Rgb(0.0, 0.0, 0.0).a(0.35 * hide)).radius(label.x).border(radius * 0.012));
            c.dot(deck.middle, radius * 0.026, Rgb(0.02, 0.02, 0.03).a(hide));
            c.rect(deck.middle, Vec2::splat(radius * 0.026), RectLook::fill(light.a(0.5 * hide)).radius(radius * 0.026).border(radius * 0.005));
        });
    });
    arm(f, c, &deck, tip, over, grain, &ramp, there);

    // The words come off the needle like sparks, go round with the record a little, and rise.
    // In the end they come down on it, and are carried along.
    let flight = Flight {
        from: &|_, k| {
            let own = |n: usize| hash(k, 41 + n) - 0.5;
            let at = Vec2::from_angle(own(0) * 0.2).rotate(playing) * (1.0 + own(1) * 0.1);
            let along = -at.perp().normalize_or(Vec2::X);
            let start = deck.at(at.extend(0.03)).0;
            (start, deck.at((at + along * (0.5 + own(2) * 0.3)).extend(0.3 + own(1) * 0.3)).0 - start)
        },
        to: &|_, k, at| {
            let own = |n: usize| hash(k, 51 + n);
            // Where it comes down, not far from under where it was.
            let x = ((at.x - deck.middle.x) / radius).clamp(-0.85, 0.85);
            let deep = (0.96 - x * x).max(0.05).sqrt();
            let down = vec2(x, lerp(-0.75, 0.9, own(0)) * deep);
            let on = Vec2::from_angle(-0.55).rotate(down);
            [at + vec2(0.0, 0.25) * em, deck.at(down.extend(0.25 + 0.2 * own(1))).0, deck.at(on.extend(0.0)).0]
        },
        gone: 0.78,
        color: [light, f.theme.lyric.mix(f.theme.secondary, 0.4)],
        tumble: false,
    };
    flight.spell(f, c, words, em);
}

/// The record as it is just now.
struct Turning {
    /// How far round it is, and how much of the needle is on it.
    round: f32,
    over: f32,
    /// Only a few dots, for a small picture, and how large they are.
    few: bool,
    grain: f32,
    /// How much of it can be seen yet.
    there: f32,
}

/// The dots along the grooves.
fn grooves(f: &Frame, c: &mut Canvas, deck: &Deck, sung: &[Wave], now: &Turning, ramp: &Ramp, clear: impl Fn(Vec2) -> f32) {
    let vinyl = &*VINYL;
    // Light catches the grooves in two opposite wedges, which stay where they are.
    let wedge = Vec2::from_angle(2.25 + 0.16 * f.wave(0.41, 0.0));
    let ripple = 0.0035 + 0.011 * f.beat;
    for (n, g) in vinyl.grooves.iter().enumerate() {
        if now.few && n % 2 == 1 {
            continue;
        }
        let sound = &vinyl.sound[g.band];
        let begin = now.round / TAU * ROUND as f32 + n as f32 * 4.0;
        let step = ROUND as f32 / g.dots.len() as f32;
        // How much of each word is in this groove.
        let mut near = [(Vec2::ZERO, 0.0f32, 0.0f32); 7];
        let mut count = 0;
        for w in sung {
            let across = (g.r - w.r) / 0.085;
            let much = w.high * (-across * across).exp();
            if much > 0.02 {
                near[count] = (w.way, much, 0.5 / (w.wide * w.wide));
                count += 1;
            }
        }
        let lift = ripple * (g.r * 24.0 - f.wall.rem_euclid(TAU as f64 / 7.0 * 100.0) as f32 * 7.0).sin();
        for (k, way) in vinyl.ways[g.dots.clone()].iter().enumerate() {
            if now.few && k % 2 == 1 {
                continue;
            }
            let sound = sound[(begin + k as f32 * step) as usize % ROUND] * now.over;
            // How far apart two directions are, from how far apart their ends are.
            let voice = near[..count].iter().map(|(w, much, narrow)| much * (-w.distance_squared(*way) * narrow).exp()).sum::<f32>();
            let (at, size) = deck.at((*way * g.r).extend(0.011 * sound * (0.6 + f.beat) + lift + 0.125 * voice));
            let shine = way.dot(wedge).powi(2);
            let shine = shine * shine * shine * shine * shine;
            let t = 0.1 + 0.62 * shine * (0.7 + 0.3 * sound) + (0.2 + 0.2 * f.beat) * sound + 0.95 * voice.min(1.0) + if n == 0 { 0.2 } else { 0.0 };
            let r = now.grain * size * (0.62 + 0.62 * t.min(1.0));
            c.speck(part(f, at), r, ramp.at(t, (0.3 + 0.95 * t).min(1.0) * clear(at) * now.there));
        }
    }
}

/// The arm, a tube from its pivot to the needle at `tip`, with a weight behind it.
#[allow(clippy::too_many_arguments)]
fn arm(f: &Frame, c: &mut Canvas, deck: &Deck, tip: Vec2, over: f32, grain: f32, ramp: &Ramp, there: f32) {
    // It is let down when it has got there, and rides the record, which is never quite flat.
    let high = 0.012 + 0.075 * (1.0 - smooth((over - 0.86) / 0.14)) + 0.003 * f.wave(PACE, 0.0) * over;
    let tip = tip.extend(high);
    let pivot = PIVOT;
    let dot = |c: &mut Canvas, p: Vec3, size: f32, t: f32| {
        let (at, near) = deck.at(p);
        c.speck(part(f, at), grain * near * size * (0.62 + 0.55 * t.min(1.0)), ramp.at(t, there * (0.35 + 0.75 * t).min(1.0)));
    };
    let ring = |c: &mut Canvas, r: f32, z: f32, n: usize, bright: f32| {
        for k in 0..n {
            let way = Vec2::from_angle(k as f32 / n as f32 * TAU);
            let lit = way.dot(Vec2::from_angle(2.4)).max(0.0);
            dot(c, pivot.truncate().extend(z) + (way * r).extend(0.0), 1.0, bright * (0.3 + 0.75 * lit));
        }
    };
    // `rows` lines of dots along a tube, lit from above on the left.
    let tube = |c: &mut Canvas, from: Vec3, to: Vec3, wide: f32, n: usize, rows: usize, bend: f32| {
        let along = (to - from).normalize_or(Vec3::X);
        let side = along.cross(Vec3::Z).normalize_or(Vec3::X);
        let top = side.cross(along);
        for i in 0..n {
            let u = i as f32 / (n - 1).max(1) as f32;
            let mid = from.lerp(to, u) + side * bend * (u * TAU).sin() * 0.5 + Vec3::Z * 0.03 * (u * PI).sin();
            for j in 0..rows {
                let a = (j as f32 / (rows - 1) as f32 - 0.5) * 2.5;
                let lit = (a + 0.55).cos().max(0.0).powi(2);
                dot(c, mid + (side * a.sin() + top * a.cos()) * wide, 0.95, 0.16 + 0.7 * lit);
            }
        }
    };
    let back = (pivot - tip).truncate().normalize_or(Vec2::X);
    let behind = |x: f32| pivot + (back * x).extend(0.02);
    let neck = tip + (pivot - tip) * 0.095 + Vec3::Z * 0.03;
    c.flock(798_000, deck.at(pivot.lerp(tip, 0.5)).0, |c| {
        for (r, z, n, bright) in [(0.17, 0.0, 62, 0.55), (0.14, 0.012, 52, 0.65), (0.1, 0.05, 42, 0.7), (0.1, 0.085, 42, 0.85), (0.065, 0.12, 28, 0.95)] {
            ring(c, r, z, n, bright);
        }
        tube(c, pivot, behind(0.29), 0.014, 20, 3, 0.0);
        tube(c, behind(0.15), behind(0.28), 0.05, 9, 9, 0.0);
        tube(c, pivot, neck, 0.0135, 82, 3, 0.085);
        // The head, and the needle in it, which glows with what it finds.
        tube(c, neck, tip + Vec3::Z * 0.018, 0.03, 11, 6, 0.0);
        let (at, near) = deck.at(tip);
        c.speck(part(f, at), grain * 1.7 * near, ramp.at(1.0, there));
    });
}
