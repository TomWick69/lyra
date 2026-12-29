//! Words that grains fly together for, out of a picture: they land where the letters will be,
//! melt into them, and are carried off when the phrase is over. Next to the pointer the letters
//! are grains again, and part around it.

use super::*;
use crate::canvas::lean;
use glam::Affine2;
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// How far around the pointer things make way, in ems.
const NEAR: f32 = 1.4;

/// Pushes a grain away from the pointer.
pub fn part(f: &Frame, p: Vec2) -> Vec2 {
    let Some(m) = f.pointer else { return p };
    let d = p - m;
    let r = f.em * NEAR;
    let near = (-d.length_squared() / (r * r)).exp();
    if near < 0.002 { p } else { p + d.normalize_or(vec2(0.0, -1.0)) * near * r * 0.85 }
}

/// How each grain differs from the others: how late it comes and goes, how long it is in the
/// air, how far from the middle of the swarm it flies, and how it turns.
struct Whim {
    comes: f32,
    goes: f32,
    flies: f32,
    off: Vec2,
    phase: f32,
}
static WHIMS: LazyLock<Vec<Whim>> = LazyLock::new(|| {
    let whim = |k| Whim {
        comes: hash(k, 21),
        goes: hash(k, 22),
        flies: lerp(0.46, 0.74, hash(k, 23)),
        off: Vec2::from_angle(hash(k, 24) * TAU) * hash(k, 25).sqrt(),
        phase: hash(k, 26) * TAU,
    };
    (0..2048).map(whim).collect()
});

/// A curve through the air that starts at the first of these and ends at the last, and is only
/// drawn to the others: where something is on it, and which way it goes.
fn fly(p: [Vec2; 4], t: f32) -> (Vec2, Vec2) {
    let s = 1.0 - t;
    let at = p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t);
    let way = (p[1] - p[0]) * (s * s) + (p[2] - p[1]) * (2.0 * s * t) + (p[3] - p[2]) * (t * t);
    (at, way * 3.0)
}

/// How the grains get from the picture to the words, and what becomes of them.
pub struct Flight<'a> {
    /// Where a grain sets off, and which way it is thrown. The first number is its word, whose
    /// grains keep together.
    pub from: &'a dyn Fn(usize, usize) -> (Vec2, Vec2),
    /// Where one that was at a place goes in the end: what it is drawn to on the way, and where
    /// it is lost. The first number is the phrase.
    pub to: &'a dyn Fn(usize, usize, Vec2) -> [Vec2; 3],
    /// Seconds that takes.
    pub gone: f32,
    /// What colour they are in the air, on their way there and in the end.
    pub color: [Rgb; 2],
    /// They turn over in the air, as petals do. Others lie along their way, as sparks do.
    pub tumble: bool,
}

/// A word for them to spell.
struct Spelled<'a> {
    id: usize,
    text: &'a str,
    /// Its left end on the baseline, and its size.
    origin: Vec2,
    em: f32,
    at: f64,
    /// Seconds from the first letter to the last.
    spread: f32,
    /// When it starts to go, and the phrase it is in.
    leave: f64,
    phrase: usize,
    /// How the whole phrase is turned at the moment.
    pose: Affine2,
}

/// The longest a grain is under way before its word is sung.
const EARLY: f64 = 0.8;

/// What a letter of a word is just now.
struct Melted {
    left: f32,
    /// How much of it is a letter, and how much is grains; seconds since it became one.
    solid: f32,
    since: f32,
    /// How near the pointer is.
    near: f32,
}

impl Flight<'_> {
    fn word(&self, f: &Frame, c: &mut Canvas, w: &Spelled) {
        if f.t < w.at - EARLY {
            return;
        }
        let em = w.em;
        let shaped = c.text.shape(f.font, w.text);
        let width = shaped.width.max(0.1);
        let (x, going) = (f.since(w.at) + 0.03, f.since(w.leave - 0.05));
        // They are taken from one end first.
        let side = if hash(w.phrase, 990) < 0.5 { -1.0 } else { 1.0 };
        let read = |x: f32| if shaped.rtl { 1.0 - x / width } else { x / width };
        let wait = |x: f32| if side < 0.0 { x / width } else { 1.0 - x / width } * 0.1;
        let reach = f.em * NEAR;
        let letters: Vec<Melted> = shaped.letters.iter().map(|l| {
            let mid = l.x + l.w * 0.5;
            let since = x - read(mid) * w.spread - 0.045;
            let at = w.pose.transform_point2(w.origin + vec2(mid, -shaped.cap * 0.5) * em);
            let near = f.pointer.map_or(0.0, |m| smooth((reach * 1.3 - at.distance(m)) / (reach * 0.5)));
            let gone = smooth((going - wait(mid)) / 0.07);
            Melted { left: l.x, solid: smooth(since / 0.15) * (1.0 - gone) * (1.0 - near), since, near }
        }).collect();

        c.scope(w.id);
        c.stay(w.id, x);
        c.with(w.pose, |c| {
            // The letters by their number from the left, which is not always how they are read.
            let mut order = [0; 64];
            (0..letters.len().min(64)).for_each(|i| order[shaped.read(i).min(63)] = i);
            c.word(&shaped, w.origin, em, |i, _| {
                let l = &letters[if i < 64 { order[i] } else { i }];
                if l.solid <= 0.004 {
                    return None;
                }
                // It takes the weight of the grains as they land, and lights up for a moment.
                let glint = (-l.since.max(0.0) * 4.5).exp();
                let come = smooth(l.since / 0.15);
                let mut p = Pose::still(Ink::new(f.theme.lyric.mix(Rgb::WHITE, 0.6 * glint)).alpha(l.solid));
                p.ink.weight = -0.05 * (1.0 - come) + 0.016 * glint * come;
                p.ink.glow = 0.35 * glint * come;
                p.scale = 1.0 + 0.045 * (-l.since.max(0.0) * 9.0).exp() * (l.since.max(0.0) * 16.0).cos() * come;
                Some(p)
            });
        });
        if c.is_ghost() || letters.iter().all(|l| l.solid > 0.996) {
            return;
        }

        let r = em * 0.0275;
        let whims = &*WHIMS;
        let dots = c.text.dots(f.font, w.text, 0.056);
        let ahead = if shaped.rtl { -1.0 } else { 1.0 };
        let (a, b) = (f.wave(2.0, 0.0), f.wave(1.7, 0.6));
        for (k, d) in dots.iter().enumerate() {
            let l = &letters[letters.partition_point(|l| l.left <= d.x).saturating_sub(1)];
            if l.solid > 0.996 {
                continue;
            }
            let own = &whims[(w.id * 389 + k) % whims.len()];
            let home = w.pose.transform_point2(w.origin + *d * em);
            // On its way, from 0, when it leaves the picture, to 1, when it lands.
            let come = (x - read(d.x) * w.spread - own.comes * 0.055) / own.flies + 1.0;
            if come <= 0.0 {
                continue;
            }
            if come < 1.0 && going <= 0.0 {
                let (start, thrown) = (self.from)(w.id, w.id * 977 + k);
                let last = home + (vec2(0.85 * ahead, -0.95) + own.off * 0.4) * em;
                let t = 0.45 * smooth(come) + 0.55 * come * come;
                let (at, way) = fly([start, start + thrown + own.off * em * 0.35, last, home], t);
                let color = self.color[0].mix(f.theme.lyric, smooth(come * 1.4 - 0.4));
                self.grain(c, part(f, at), way / own.flies, r, 1.0 - smooth((come - 0.8) / 0.2), own, come * 6.0, color.a(smooth(come / 0.2)));
                continue;
            }
            let color = f.theme.lyric.mix(Rgb::WHITE, 0.35 * (-l.since.max(0.0) * 4.5).exp());
            let go = (going - wait(d.x) - own.goes * 0.09) / (self.gone * lerp(0.75, 1.1, own.comes));
            if go >= 1.0 {
                continue;
            }
            // Nothing under a letter that covers it.
            let there = smooth(1.0 - (l.solid - 0.55) / 0.45);
            if go <= 0.0 {
                // Never quite still.
                let live = vec2(a * own.off.x + b * own.off.y, b * own.off.x - a * own.off.y) * 0.013 * em * l.near;
                c.speck(part(f, home + live), r, color.a(there));
                continue;
            }
            // Most of them are gone at once, or nobody could read what comes next.
            if own.goes > 0.42 {
                if go < 0.3 {
                    c.speck(part(f, home), r * (1.0 - go / 0.3), color.a(there * (1.0 - go / 0.3)));
                }
                continue;
            }
            let [one, two, end] = (self.to)(w.phrase, w.id * 977 + k, home);
            let (at, way) = fly([home, one, two, end], lerp(go * go, go, 0.35));
            let color = color.mix(self.color[1], smooth(go * 2.0)).a((1.0 - smooth((go - 0.35) / 0.65)) * there);
            self.grain(c, part(f, at), way / self.gone, r * lerp(1.0, 0.75, go), smooth(go * 5.0), own, go * 7.0, color);
        }
    }

    /// One grain in the air. `way` is where it goes in a second, and `free` how little it has to
    /// do with a letter yet: 0 is a round dot.
    #[allow(clippy::too_many_arguments)]
    fn grain(&self, c: &mut Canvas, at: Vec2, way: Vec2, r: f32, free: f32, own: &Whim, turn: f32, mut color: [f32; 4]) {
        let (half, along) = if self.tumble {
            // A small petal, now flat and in the light, and now on edge.
            let flat = (own.phase + turn).sin().abs();
            let long = lerp(1.0, lerp(0.95, 2.0, own.goes), free);
            color[3] *= lerp(1.0, 0.42 + 0.58 * flat, free);
            (vec2(long, long * lerp(1.0, 0.24 + 0.4 * flat, free)) * r, Vec2::from_angle(way.to_angle() + ((own.phase + turn) * 0.7).sin() * 0.9 * free))
        } else {
            // As long as the way it goes while the eye blinks.
            let long = (way.length() / 110.0).min(r * 6.0) * free;
            (vec2(r * (1.0 - 0.45 * free) + long, r * (1.0 - 0.5 * free)), way.normalize_or(Vec2::X))
        };
        c.grain(at, half, along, color);
    }

    /// Spells the phrases of the moment around `middle`, or the title before they begin.
    pub fn spell(&self, f: &Frame, c: &mut Canvas, middle: Vec2, em: f32) {
        let song = f.song;
        if let Some(leave) = title_leaves(song).filter(|t| f.t < t + 0.75) {
            let wide = c.measure(f.font, &song.title);
            let em = em.min(f.size.x * 0.84 / wide.max(0.1));
            let rtl = c.text.line(f.font, &song.title).rtl;
            let mut x = 0.0;
            for (i, text) in song.title.split(' ').enumerate() {
                let at = 0.9 + i as f64 * 0.16;
                let w = c.measure(f.font, text);
                let left = middle.x + (if rtl { wide - x - w } else { x } - wide * 0.5) * em;
                let origin = vec2(left, middle.y + em * 0.3);
                self.word(f, c, &Spelled { id: 700_000 + i, text, origin, em, at, spread: 0.16, leave, phrase: 77, pose: Affine2::IDENTITY });
                x += c.measure(f.font, text) + SPACE;
            }
            let shown = smooth(f.since(1.5) / 0.4) * (1.0 - smooth(f.since(leave) / 0.3));
            c.scope(709_000);
            c.label(f.font, &song.artist, middle + vec2(0.0, em * 1.05), f.em * 0.4, 0.5, Ink::new(f.theme.lyric).alpha(0.8 * shown));
        }
        let next = song.phrases.partition_point(|p| p.start - EARLY <= f.t);
        for id in song.phrases.partition_point(|p| p.leave + 1.0 < f.t)..next {
            let p = &song.phrases[id];
            let mut em = em;
            for r in &p.rows {
                em = fit(f, c.text, r.clone(), em, false, f.size.x * 0.86);
            }
            let height = em * 1.12;
            let mood = Mood::of(id);
            // The phrase lands a little crooked, and tips and leans as it goes.
            let mut gone = Pose::still(Ink::new(Rgb::WHITE));
            mood.leave(&mut gone, 0, 0.0, f.since(p.leave - 0.05));
            let half = p.rows.iter().map(|r| row(f, c.text, r.clone(), em, false).1).fold(0.0, f32::max) * 0.5;
            let body = mood.body(middle, half, f.since(p.start), f.since(p.leave - 0.05));
            let pose = body * Affine2::from_translation(middle) * lean(gone.skew) * Affine2::from_translation(-middle);
            // The first word goes first and makes room for the next phrase, while the last one,
            // which was only just sung, stays a moment longer.
            let (first, last) = (p.rows.first().map_or(0, |r| r.start), p.rows.last().map_or(0, |r| r.end));
            let sweep = ((p.leave - p.start) / 1.2).clamp(0.0, 1.0);
            let leave = |word: usize| match last - first {
                0 | 1 => p.leave,
                n => p.leave + sweep * lerp(-0.15, 0.08, (word - first) as f32 / (n - 1) as f32) as f64,
            };
            for (n, rng) in p.rows.iter().enumerate() {
                let y = middle.y + (n as f32 - (p.rows.len() as f32 - 1.0) * 0.5) * height;
                let (words, full) = row(f, c.text, rng.clone(), em, false);
                for w in &words {
                    let sw = &song.words[w.word];
                    let origin = vec2(middle.x - full * 0.5 + w.text_x, y + w.shaped.cap * 0.5 * em);
                    let spread = ((sw.end - sw.start) as f32 * 0.5).clamp(0.05, 0.24);
                    self.word(f, c, &Spelled { id: 1_000_000 + w.word, text: &sw.text, origin, em, at: sw.start, spread, leave: leave(w.word), phrase: id, pose });
                }
            }
        }
    }
}

/// The way the wind takes a grain that was `at` a place, in phrase `phrase`.
pub fn wind(phrase: usize, k: usize, at: Vec2, em: f32) -> [Vec2; 3] {
    let own = |n: usize| hash(phrase, 991 + n);
    let side = if hash(phrase, 990) < 0.5 { -1.0 } else { 1.0 };
    let (hard, rise) = (lerp(1.8, 3.2, own(0)), lerp(0.9, 2.2, own(1)));
    let whim = &WHIMS[k % WHIMS.len()];
    let hard = hard * lerp(0.65, 1.35, whim.flies * 3.0 % 1.0);
    [
        at + vec2(side * 0.1 * hard, 0.16) * em,
        at + (vec2(side * 0.6 * hard, 0.0) + whim.off * 0.3) * em,
        at + (vec2(side * hard, -rise) + whim.off * 0.7) * em,
    ]
}

/// When the title makes way for the first line, if there is time to show it at all.
fn title_leaves(song: &Song) -> Option<f64> {
    song.intro(4.5).map(|first| (first - 1.1).min(4.8))
}

/// How much there is in front of the picture: it steps back for words.
pub fn busy(f: &Frame) -> f32 {
    let there = |from: f64, to: f64| smooth(f.since(from - 0.3) / 0.4) * (1.0 - smooth(f.since(to) / 0.5));
    let next = f.song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    // From one phrase to the next it stays back.
    let phrases = f.song.phrases[next.saturating_sub(2)..next].iter().map(|p| there(p.start, p.leave));
    phrases.chain(title_leaves(f.song).map(|to| there(0.9, to))).fold(0.0, f32::max)
}
