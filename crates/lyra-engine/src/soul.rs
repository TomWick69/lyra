//! What keeps the motion alive: no two phrases come and go quite alike, and a camera
//! that moves is held by a hand. It is all drawn from the phrase's number, so a song
//! still plays the same way every time.

use crate::canvas::{Ink, Pose};
use crate::cut::{turned, Carry};
use crate::ease::*;
use crate::frame::Frame;
use glam::{vec2, Affine2, Mat3, Vec2};
use lyra_core::Rgb;
use std::f32::consts::TAU;

/// Which letters leave first.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    Middle,
    Ends,
    Left,
    Right,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Lifts off, from the middle outwards.
    Rise,
    /// Leans into a slide to one side.
    Slide,
    /// Lets go, letter by letter.
    Fall,
    /// Tips over on one end.
    Tip,
    /// Drifts apart.
    Scatter,
}

/// How often each is picked.
const WAYS: [Way; 12] = [
    Way::Rise, Way::Slide, Way::Fall, Way::Rise, Way::Tip, Way::Slide,
    Way::Scatter, Way::Rise, Way::Slide, Way::Tip, Way::Fall, Way::Scatter,
];

impl Way {
    /// Never the same twice running. Each eight begin with the first, so that finding
    /// out what came before does not mean going back to the start of the song.
    fn of(phrase: usize) -> Way {
        let mut way = WAYS[0];
        for k in phrase - phrase % 8 + 1..=phrase {
            let mut n = (hash(k, 760) * WAYS.len() as f32) as usize % WAYS.len();
            while WAYS[n] == way || k % 8 == 7 && WAYS[n] == WAYS[0] {
                n = (n + 1) % WAYS.len();
            }
            way = WAYS[n];
        }
        way
    }
}

/// How one phrase comes and goes.
#[derive(Clone, Copy, Debug)]
pub struct Mood {
    /// Where its letters come from, in ems.
    from: Vec2,
    turn: f32,
    skew: f32,
    pace: f32,
    /// 1 stops dead; less than that overshoots by a hair.
    firm: f32,
    /// It lands a little crooked, and straightens.
    crooked: f32,
    way: Way,
    order: Order,
    /// Where they go.
    to: Vec2,
    spin: f32,
    lean: f32,
    tip: f32,
    /// -1 left, 1 right.
    side: f32,
}

/// A phrase is gone this long after it starts to leave.
pub const GONE: f32 = 0.31;

impl Mood {
    pub fn of(phrase: usize) -> Mood {
        let r = |k: usize| hash(phrase, 700 + k);
        let side = if r(0) < 0.5 { -1.0 } else { 1.0 };
        let way = Way::of(phrase);
        let from = match (r(1) * 10.0) as usize {
            0 => vec2(0.1 * side, -0.42),
            1 | 2 => vec2(0.32 * side, 0.26),
            _ => vec2(0.1 * (r(2) - 0.5), lerp(0.38, 0.62, r(3))),
        };
        let (order, to, spin, lean, tip) = match way {
            Way::Rise => {
                let order = if r(10) < 0.75 { Order::Middle } else { Order::Ends };
                let lean = if r(13) < 0.3 { 0.14 * side } else { 0.0 };
                (order, vec2(0.04 * (r(11) - 0.5), -lerp(0.11, 0.2, r(12))), 0.05, lean, 0.0)
            }
            // Pulled off by one end, so the tops trail behind. Mostly to the left: that end
            // was read first, and the next phrase wants the room.
            Way::Slide => {
                let side = if r(15) < 0.65 { -1.0 } else { 1.0 };
                let order = if side > 0.0 { Order::Right } else { Order::Left };
                (order, vec2(lerp(0.2, 0.42, r(11)) * side, -0.05 * r(12)), 0.02, -lerp(0.2, 0.42, r(13)) * side, 0.0)
            }
            Way::Fall => (Order::Any, vec2(0.0, lerp(0.2, 0.36, r(11))), 0.3, 0.0, 0.0),
            Way::Tip => {
                let order = if side > 0.0 { Order::Left } else { Order::Right };
                (order, vec2(0.0, 0.03), 0.04, lerp(0.06, 0.2, r(11)) * side, lerp(0.028, 0.07, r(12)) * side)
            }
            Way::Scatter => (Order::Any, vec2(0.05 * side, -0.16), 0.22, 0.08 * side, 0.0),
        };
        Mood {
            from,
            turn: lerp(0.14, 0.38, r(4)) * if r(5) < 0.3 { -1.0 } else { 1.0 },
            skew: if r(6) < 0.4 { (r(7) - 0.5) * 0.8 } else { 0.0 },
            pace: lerp(12.0, 15.5, r(8)),
            firm: lerp(0.74, 1.0, r(9)),
            crooked: (r(14) - 0.5) * 0.045,
            way,
            order,
            to,
            spin,
            lean,
            tip,
            side,
        }
    }

    /// A letter, `x` seconds after its turn came. Blur is 0 to 1.
    pub fn enter(&self, word: usize, letter: usize, x: f32) -> Pose {
        let id = word * 41 + letter;
        let mut p = Pose::still(Ink::new(Rgb::WHITE));
        // Fingers are never quite even.
        let x = x + (hash(id, 731) - 0.5) * 0.02;
        if x <= 0.0 {
            p.ink.alpha = 0.0;
            return p;
        }
        let pace = self.pace * lerp(0.93, 1.07, hash(word, 732));
        let left = 1.0 - spring(x, pace * pace, 2.0 * self.firm * pace);
        p.shift = self.from * left * lerp(0.82, 1.18, hash(id, 733));
        p.turn = self.turn * left * lerp(0.7, 1.3, hash(id, 734));
        p.skew = self.skew * left;
        p.scale = 1.0 - 0.14 * left;
        p.ink.alpha = smooth(x / 0.2);
        p.ink.blur = (left * left).min(1.0);
        p
    }

    /// Takes a letter away. `id` tells it from the others, `u` is its place across the
    /// phrase from -1 to 1, and `x` the seconds since the phrase started to go. Returns
    /// how far gone it is.
    pub fn leave(&self, p: &mut Pose, id: usize, u: f32, x: f32) -> f32 {
        if x <= 0.0 {
            return 0.0;
        }
        let u = u.clamp(-1.0, 1.0);
        let wait = match self.order {
            Order::Middle => u.abs(),
            Order::Ends => 1.0 - u.abs(),
            Order::Left => (u + 1.0) * 0.5,
            Order::Right => (1.0 - u) * 0.5,
            Order::Any => hash(id, 741),
        };
        let g = smooth((x - wait * 0.115 - hash(id, 742) * 0.02) / 0.17);
        let mut to = self.to * lerp(0.7, 1.3, hash(id, 743));
        if self.way == Way::Scatter {
            to += Vec2::from_angle(hash(id, 744) * TAU) * 0.16;
        }
        p.shift += to * g;
        p.turn += self.spin * g * (hash(id, 745) * 2.0 - 1.0);
        // The lean starts before anything fades, or nobody would see it.
        p.skew += self.lean * smooth(x / 0.18);
        p.ink.alpha *= 1.0 - g;
        g
    }

    /// Moves the phrase as one: a crooked landing, and tipping over at the end. `half` is
    /// half its width, `come` the seconds since it began and `go` since it started to leave.
    pub fn body(&self, center: Vec2, half: f32, come: f32, go: f32) -> Affine2 {
        let land = self.crooked * (1.0 - spring(come, 60.0, 13.0));
        let tip = self.tip * smooth(go / 0.29);
        if land.abs() < 1e-5 && tip == 0.0 {
            return Affine2::IDENTITY;
        }
        let hinge = center + vec2(self.side * half, 0.0) * smooth(go / 0.05);
        Affine2::from_translation(hinge) * Affine2::from_angle(land + tip) * Affine2::from_translation(-hinge)
    }
}

/// Three slow, uneven waves from -1 to 1, different for every `id`: nobody holds quite still.
/// `t` is in seconds.
pub fn tremble(id: usize, t: f64) -> [f32; 3] {
    let mut h = (id as u64).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    let own = |k: usize| ((h >> (k * 10)) & 1023) as f64 / 1024.0;
    // As good as a sine, and there may be a hundred letters.
    let wave = |x: f64| {
        let up = ((x.rem_euclid(1.0) - 0.5).abs() * 4.0 - 1.0) as f32;
        up * (1.5 - 0.5 * up * up)
    };
    std::array::from_fn(|k| {
        let slow = wave(t * (1.4 + 0.9 * own(k)) + own(k + 3));
        let quick = wave(t * (4.1 + 1.9 * own((k + 1) % 3)) + own((k + 4) % 6));
        0.66 * slow + 0.34 * quick
    })
}

/// A camera held by hand. It sways a little, and every word that lands knocks it.
/// `amount` 1 is barely there.
pub fn handheld(f: &Frame, amount: f32) -> Affine2 {
    // Waves that never line up, so the path does not repeat.
    let sway = |a: f64, b: f64, at: f32| 0.62 * f.wave(a, at) + 0.38 * f.wave(b, at * 2.3);
    let mut shift = vec2(sway(0.83, 2.07, 0.4), sway(0.71, 2.39, 2.1)) * 0.015;
    let mut turn = sway(0.57, 1.71, 4.2) * 0.0026;
    if let Some(i) = f.song.word_at(f.t) {
        for k in i.saturating_sub(2)..=i {
            let x = f.since(f.song.words[k].start);
            let hard = if f.song.words[k].emphasis { 1.3 } else { 0.5 + 0.5 * hash(k, 750) };
            // The knock and its ring are over in a third of a second.
            let ring = (-x * 10.0).exp() * (x * 36.0).sin() * hard;
            shift += Vec2::from_angle(hash(k, 751) * TAU) * ring * 0.021;
            turn += ring * 0.0032 * (hash(k, 752) * 2.0 - 1.0);
        }
    }
    let mid = f.size * 0.5;
    Affine2::from_translation(mid + shift * f.em * amount) * Affine2::from_angle(turn * amount) * Affine2::from_translation(-mid)
}

/// Where the camera stands: how close, as a logarithm, how far across and down in shares of the
/// screen, and in radians its roll, and how far it looks from the side and from below.
type View = [f32; 6];

fn mix(a: View, b: View, t: f32) -> View {
    std::array::from_fn(|k| lerp(a[k], b[k], t))
}

/// How phrase `i` is framed when it is `through` from 0, when it begins, to 1, when it goes.
fn framing(i: usize, through: f32) -> View {
    let r = |k: usize| hash(i, 770 + k);
    let side = if r(0) < 0.5 { -1.0 } else { 1.0 };
    // Two phrases in a row are never framed alike.
    let (a, b): (View, View) = match (i * 2 + (r(1) < 0.5) as usize) % 5 {
        // It closes in,
        0 => ([-0.1, 0.0, 0.0, 0.0, 0.07 * side, 0.0], [0.13, 0.0, 0.0, 0.0, -0.03 * side, 0.0]),
        // or pulls back.
        1 => ([0.17, 0.0, 0.0, 0.0, 0.0, 0.1], [-0.06, 0.0, 0.0, 0.0, 0.04 * side, -0.02]),
        // It goes past,
        2 => ([0.02, 0.035 * side, 0.0, 0.0, 0.2 * side, 0.0], [0.09, -0.035 * side, 0.0, 0.0, -0.17 * side, 0.0]),
        // or round to one side,
        3 => ([-0.05, 0.0, 0.0, 0.0, 0.32 * side, 0.03], [0.11, 0.0, 0.0, 0.0, -0.06 * side, -0.04]),
        // or looks up, or down.
        _ => ([-0.05, 0.0, 0.03 * side, 0.0, 0.0, 0.32 * side], [0.12, 0.0, -0.012 * side, 0.0, 0.0, -0.05 * side]),
    };
    let mut v = mix(a, b, through);
    v[3] = lerp((r(2) - 0.5) * 0.09, (r(3) - 0.5) * 0.035, through);
    v
}

/// The camera of an edit: it frames every phrase in its own way, never quite rests, and closes
/// in on the words that count. It does more where more is going on.
fn stand(f: &Frame, amount: f32) -> View {
    let phrases = &f.song.phrases;
    let now = phrases.partition_point(|p| p.start - 0.12 <= f.t).max(1) - 1;
    let Some(p) = phrases.get(now) else { return [0.0; 6] };
    let much = amount * lerp(0.72, 1.3, f.level);
    let settle = lerp(0.75, 0.38, f.level);
    let come = |k: usize| if k == 0 { 1.0 } else { in_out(f.since(phrases[k].start - 0.12) / settle) };
    let view = |k: usize| {
        let x = f.since(phrases[k].start) / ((phrases[k].leave - phrases[k].start) as f32 + 0.5).clamp(1.6, 6.0);
        // Afterwards it goes on, ever more slowly.
        framing(k, if x < 1.0 { x.max(-0.2) } else { 2.0 - 1.0 / x })
    };
    // It may still be on its way from the phrase before, or even from the one before that.
    let first = (0..=now).rev().take(5).find(|k| come(*k) >= 1.0).unwrap_or(now.saturating_sub(4));
    let mut v = (first + 1..=now).fold(view(first), |v, k| mix(v, view(k), come(k)));
    let kick = |x: f32, long: f32| smooth(x / 0.1) * (-(x - 0.1).max(0.0) * long).exp();
    for i in p.words().start.saturating_sub(3)..p.words().end {
        let w = &f.song.words[i];
        let x = f.since(w.start - 0.03);
        if x > 0.0 && x < 2.5 {
            v[0] += if w.emphasis { 0.08 * kick(x, 3.2) } else { 0.02 * f.level * kick(x, 7.0) };
        }
    }
    v[0] += 0.008 * f.wave(0.37, 0.0) + 0.02 * f.beat;
    // Whatever comes together, nothing leaves the screen.
    let turn = |a: f32| 0.55 * (a * much / 0.55).tanh();
    [0.26 * (v[0] * much / 0.26).tanh(), v[1] * much, v[2] * much, turn(v[3]), turn(v[4]), turn(v[5])]
}

/// What that camera does to the words.
pub fn rig(f: &Frame, amount: f32) -> Carry {
    let [close, x, y, roll, yaw, pitch] = stand(f, amount);
    let flat = Affine2::from_scale_angle_translation(Vec2::splat(close.exp()), roll, f.center + vec2(x, y) * f.size);
    Carry::new(Mat3::from(flat * Affine2::from_translation(-f.center)) * turned(f.center, yaw, pitch, 0.0, f.size.y))
}

/// What a camera does to a picture far behind the words: the same, but less of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lean {
    /// How far across and down it moves, in shares of the screen.
    pub shift: Vec2,
    /// How much closer it comes, as a logarithm.
    pub close: f32,
}

impl Lean {
    pub fn of(f: &Frame, amount: f32) -> Lean {
        let [close, x, y, _, yaw, pitch] = stand(f, amount);
        Lean { shift: vec2(x, y) * 0.4 + vec2(yaw, pitch) * 0.05, close: close * 0.32 }
    }

    pub fn mix(self, o: Lean, t: f32) -> Lean {
        Lean { shift: self.shift.lerp(o.shift, t), close: lerp(self.close, o.close, t) }
    }

    pub fn plus(self, o: Lean) -> Lean {
        Lean { shift: self.shift + o.shift, close: self.close + o.close }
    }

    pub fn times(self, k: f32) -> Lean {
        Lean { shift: self.shift * k, close: self.close * k }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_arrive_and_leave_completely_whatever_the_mood() {
        for phrase in 0..300 {
            let m = Mood::of(phrase);
            let start = m.enter(3, 2, -0.02);
            assert_eq!(start.ink.alpha, 0.0);
            let there = m.enter(3, 2, 1.2);
            assert!(there.shift.length() < 0.004 && there.turn.abs() < 0.004 && there.ink.alpha == 1.0, "{m:?}");
            for u in [-1.0, -0.3, 0.0, 0.8, 1.0] {
                let mut p = there;
                assert_eq!(m.leave(&mut p, 5, u, 0.0), 0.0);
                m.leave(&mut p, 5, u, GONE);
                assert_eq!(p.ink.alpha, 0.0);
                assert!(p.shift.length() < 0.7 && p.skew.abs() < 0.5);
            }
            assert!(phrase == 0 || Mood::of(phrase - 1).way != m.way);
        }
    }

    #[test]
    fn trembling_is_smooth_and_all_its_own() {
        for id in 0..60 {
            let mut last = tremble(id, 7000.0);
            let mut most = [0.0f32; 3];
            for i in 1..4000 {
                let now = tremble(id, 7000.0 + i as f64 / 240.0);
                for k in 0..3 {
                    assert!((now[k] - last[k]).abs() < 0.11 && now[k].abs() <= 1.0);
                    most[k] = most[k].max(now[k].abs());
                }
                last = now;
            }
            assert!(most.iter().all(|m| *m > 0.6));
            assert_ne!(tremble(id, 3.0), tremble(id + 1, 3.0));
        }
    }

    #[test]
    fn some_leave_leaning_and_some_do_not() {
        let leaning = (0..400).filter(|&i| Mood::of(i).lean.abs() > 0.13).count();
        assert!((120..240).contains(&leaning), "{leaning}");
    }
}
