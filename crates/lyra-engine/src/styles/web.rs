//! One great web, and a camera that crosses it from strand to strand. The words hang
//! where they are sung, strung up by the spider that runs ahead of them.
//!
//! The web is measured in ems from its hub. Words are too, but they stay upright while
//! the web behind them turns.

use super::scenes::part;
use super::*;
use crate::canvas::RectLook;
use glam::{vec4, Affine2, Vec4, Vec4Swizzles};
use lyra_core::prepare::Phrase;
use std::f32::consts::TAU;

const SPOKES: usize = 23;
const TURNS: usize = 17;
/// The camera leaves for the next phrase this long before it is sung.
const AHEAD: f64 = 0.42;

/// Where the spider waits, out of the way of the title and the dots.
const PERCH: Vec2 = vec2(1.1, 1.5);

/// Where the camera looks: a place, how far it is turned, and how close it is.
const HOME: Vec4 = vec4(0.0, 0.0, 0.0, 1.12);

fn view_of(phrase: usize) -> Vec4 {
    let r = |k: usize| hash(phrase, 920 + k);
    let around = phrase as f32 * 0.74 + (r(0) - 0.5) * 0.5 - 1.2;
    let out = Vec2::from_angle(around) * lerp(3.4, 6.2, r(1));
    vec4(out.x, out.y * 0.94, (r(2) - 0.5) * 0.24, lerp(0.92, 1.12, r(3)))
}

/// Which way a spoke points.
fn spoke(k: usize) -> Vec2 {
    let a = (k as f32 + 0.5 * (hash(k, 930) - 0.5)) / SPOKES as f32 * TAU;
    Vec2::from_angle(a) * vec2(1.0, 0.94)
}

/// How far from the hub the spiral is after so many turns: tight at first, then open.
fn radius(turns: f32) -> f32 {
    if turns < 3.0 { 0.3 + 0.24 * turns } else { 1.02 + 0.74 * (turns - 3.0) }
}

/// One row of words and the strand it hangs from. Pixels, from the middle of the phrase.
struct Strand {
    words: Vec<Placed>,
    left: f32,
    full: f32,
    /// Height of the strand, and of the middle of the letters.
    line: f32,
    text: f32,
    /// The ends, on the spokes to either side: which spoke, and how far out along it.
    ends: [(usize, f32); 2],
}

struct Hung<'a> {
    id: usize,
    phrase: &'a Phrase,
    em: f32,
    at: Vec2,
    strands: Vec<Strand>,
}

/// A thread and its shadow, which is all that is seen of one on a bright desktop. Two shapes.
fn silk(c: &mut Canvas, em: f32, along: [Vec2; 3], width: f32, color: [[f32; 4]; 2]) {
    let dark = (c.shadow * 1.2).min(0.7);
    if dark > 0.0 {
        let under = along.map(|p| p + vec2(0.008, 0.02) * em);
        c.curve(under, [width * 1.8; 2], color.map(|k| [0.0, 0.0, 0.0, k[3] * dark]), em * 0.012);
    } else {
        c.skip(1);
    }
    c.curve(along, [width; 2], color, 0.0);
}

/// How long the spider takes over a word.
fn pass(w: &lyra_core::prepare::SongWord) -> f32 {
    ((w.end - w.start) as f32 * 0.9).clamp(0.1, 0.5)
}

fn hang<'a>(f: &Frame<'a>, c: &mut Canvas, id: usize) -> Hung<'a> {
    let phrase = &f.song.phrases[id];
    let view = view_of(id);
    let mut em = f.em * 0.98;
    for r in &phrase.rows {
        em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.74);
    }
    let height = em * 1.6;
    let turned = Vec2::from_angle(view.z);
    let mut strands = Vec::with_capacity(phrase.rows.len());
    for (n, r) in phrase.rows.iter().enumerate() {
        let (words, full) = row(f, c.text, r.clone(), em, f.icons);
        let text = (n as f32 - (phrase.rows.len() as f32 - 1.0) * 0.5) * height + em * 0.24;
        let line = text - em * 0.66;
        // The first spokes the strand meets beyond its words, seen from where the camera rests.
        let mut ends = [(0, 0.0, f32::MAX); 2];
        for k in 0..SPOKES {
            let hub = turned.rotate(-view.xy()) * view.w * f.em;
            let along = turned.rotate(spoke(k)) * view.w * f.em;
            let out = (line - hub.y) / along.y;
            let x = hub.x + along.x * out;
            if !(0.4..radius(TURNS as f32)).contains(&out) {
                continue;
            }
            for (side, end) in [-1.0, 1.0].into_iter().zip(&mut ends) {
                let beyond = x * side - full * 0.5 - em * 0.35;
                if beyond > 0.0 && beyond < end.2 {
                    *end = (k, out, beyond);
                }
            }
        }
        strands.push(Strand { words, left: -full * 0.5, full, line, text, ends: ends.map(|e| (e.0, if e.2 < em * 4.0 { e.1 } else { -1.0 })) });
    }
    Hung { id, phrase, em, at: view.xy() * f.em, strands }
}

impl Strand {
    /// How far below its ends the strand hangs at `x`: its own weight, and that of the
    /// words already on it, each of which sets it bouncing.
    fn sag(&self, f: &Frame, em: f32, x: f32) -> f32 {
        let half = self.full * 0.5 + em;
        let mut y = em * 0.15 * (1.0 - (x / half).powi(2)).max(0.0);
        for w in &self.words {
            let since = f.since(f.song.words[w.word].start);
            if since > 0.0 {
                let d = (x - self.left - w.x - w.width * 0.5) / (em * 1.5 + w.width * 0.3);
                let heavy = 0.06 + 0.05 * (w.width / em).min(3.0) / 3.0;
                y += em * heavy * spring(since, 190.0, 6.5) * (-d * d).exp();
            }
        }
        y
    }
}

pub fn web(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let em = f.em;
    let (Some(first), Some(last)) = (song.phrases.first(), song.phrases.last()) else { return };
    let begun = song.phrases.partition_point(|p| p.start - AHEAD <= f.t);
    let line_of = |id: usize| song.words[song.phrases[id].rows[0].start].line;
    let rest_before = |id: usize| {
        let l = line_of(id).checked_sub(1)?;
        (id > 0 && line_of(id - 1) == l).then(|| pause(song, l)).flatten()
    };

    // From phrase to phrase, and home to the hub whenever there is time.
    let mut view = HOME;
    for id in begun.saturating_sub(4)..(begun + 1).min(song.phrases.len()) {
        if let Some((from, _)) = rest_before(id) {
            view = view.lerp(HOME, in_out(f.since(from - 0.5) / 1.2));
        }
        if id < begun {
            view = view.lerp(view_of(id), in_out(f.since(song.phrases[id].start - AHEAD) / lerp(0.56, 0.7, hash(id, 925))));
        }
    }
    view = view.lerp(HOME, in_out(f.since(last.leave + 0.5) / 1.6));
    view += vec4(0.09 * f.wave(0.41, 0.0), 0.07 * f.wave(0.33, 1.0), 0.016 * f.wave(0.23, 2.0), 0.02 * f.wave(0.29, 3.0));
    let turned = Vec2::from_angle(view.z);
    let see = |p: Vec2| f.center + turned.rotate(p - view.xy()) * view.w * em;

    let near: Vec<Hung> = (begun.saturating_sub(3)..(begun + 1).min(song.phrases.len())).map(|id| hang(f, c, id)).collect();
    // Where a phrase is on the screen now.
    let place = |h: &Hung| f.center + h.at - view.xy() * em;

    // Every word that lands sends a shiver through the web.
    let mut plucks = [(Vec2::ZERO, 9.0f32); 3];
    let mut n = 0;
    for h in near.iter().rev() {
        for s in h.strands.iter().rev() {
            for w in s.words.iter().rev() {
                let x = f.since(song.words[w.word].start);
                if x > 0.0 && n < plucks.len() {
                    plucks[n] = (place(h) + vec2(s.left + w.x + w.width * 0.5, s.line), x);
                    n += 1;
                }
            }
        }
    }
    // The threads step back behind the words, and fade out all round.
    let reach = (vec2(5.8, 3.8) * em).min(f.size * 0.62);
    let title = smooth(f.since(0.3) / 0.4) * (1.0 - smooth(f.since((first.start - 1.0).min(4.6)) / 0.4));
    let title = (first.start > 4.5 && title > 0.0).then_some((f.center, vec2(2.8, 0.7) * em, title));
    let boxes: Vec<(Vec2, Vec2, f32)> = near
        .iter()
        .filter_map(|h| {
            let there = smooth(f.since(h.phrase.start - 0.35) / 0.3) * (1.0 - smooth(f.since(h.phrase.leave - 0.1) / 0.3));
            let wide = h.strands.iter().fold(0.0f32, |w, s| w.max(s.full)) * 0.5;
            (there > 0.0).then(|| (place(h), vec2(wide, h.strands.len() as f32 * h.em * 0.7), there))
        })
        .chain(title)
        .collect();
    let edge = |p: Vec2| 1.0 - smooth((((p - f.center) / reach).length() - 0.42) / 0.58);
    let level = |p: Vec2| {
        boxes.iter().fold(edge(p), |a, (mid, half, there)| {
            let d = ((p - *mid).abs() - *half).max(Vec2::ZERO).length();
            a * (1.0 - 0.66 * there * (1.0 - smooth(d / (em * 0.9))))
        })
    };
    // Something to stand out from on a bright desktop.
    c.scope(5_000_000);
    let dusk = Rgb(0.0, 0.0, 0.0).a((c.shadow * 0.75).min(0.5));
    c.rect(f.center, reach * 0.5, RectLook::fill(dusk).radius(em * 6.0).feather(em * 1.9));

    // It is spun as the song begins: spokes first, then round and round.
    let age = f.since((first.start - 3.4).min(0.3));
    let laid = in_out_sine((age - 0.5) / 2.9) * (SPOKES * TURNS) as f32;
    let white = Rgb::WHITE.mix(f.theme.secondary, 0.3);
    #[derive(Clone, Copy)]
    struct Knot {
        at: Vec2,
        /// How visible it is, and how brightly the shiver lights it.
        level: f32,
        lit: f32,
    }
    let dirs: [Vec2; SPOKES] = std::array::from_fn(spoke);
    let knots: Vec<Knot> = (0..SPOKES * (TURNS + 2))
        .map(|s| {
            let turns = s as f32 / SPOKES as f32;
            let out = radius(turns) * (1.0 + 0.05 * (hash(s, 931) - 0.5));
            let mut at = see(dirs[s % SPOKES] * out);
            let mut level = level(at);
            let mut lit = 0.0;
            if level > 0.0 {
                for (from, x) in &plucks {
                    let away = at - *from;
                    let far = away.length() / em;
                    let crest = (far - x * 12.0) / 1.1;
                    let k = (-crest * crest).exp() * (-x * 2.6).exp() * smooth(x / 0.07);
                    at += away / far.max(0.3) * k * 0.09;
                    lit += k;
                }
                let grown = out_cubic((age - (s % SPOKES) as f32 * 0.037) / 0.8) * radius(TURNS as f32 + 2.0);
                level *= smooth((grown - out) / 0.8);
            }
            Knot { at, level, lit }
        })
        .collect();
    let paint = |k: &Knot, a: f32| white.mix(Rgb::WHITE, k.lit).a(k.level * (a + 0.5 * k.lit).min(1.0));
    let hub = see(Vec2::ZERO);
    for s in 0..knots.len() - SPOKES {
        let a = &knots[s];
        // Outwards along the spoke.
        let b = &knots[s + SPOKES];
        c.scope(5_000_001 + s);
        if a.level.max(b.level) > 0.004 {
            let last = s >= SPOKES * TURNS;
            let end = if last { paint(b, 0.0) } else { paint(b, 0.52) };
            silk(c, em, [a.at, (a.at + b.at) * 0.5, b.at], em * 0.015, [paint(a, 0.52), end]);
        } else {
            c.skip(2);
        }
        // And round to the next, sagging towards the hub. A few have been torn.
        let b = &knots[s + 1];
        let done = (laid - s as f32).clamp(0.0, 1.0);
        if s < SPOKES * TURNS && a.level.max(b.level) > 0.004 && done > 0.0 && hash(s, 932) > 0.035 {
            let mid = (a.at + b.at) * 0.5;
            let pull = mid + (hub - mid).normalize_or_zero() * (b.at - a.at).length() * lerp(0.14, 0.24, hash(s, 933));
            silk(c, em, part([a.at, pull, b.at], done), em * 0.0115, [paint(a, 0.4), paint(b, 0.4)]);
            // Dew.
            let size = hash(s, 934);
            if size > 0.8 {
                let r = em * lerp(0.016, 0.036, (size - 0.8) * 5.0);
                let glimmer = (0.6 + 0.4 * f.wave(0.9 + size as f64, s as f32)) * smooth((laid - s as f32) / 40.0);
                c.dot(a.at, r, Rgb::WHITE.a(a.level * glimmer));
                c.halo(a.at, r * 6.0, f.theme.highlight.a(a.level * (0.16 * glimmer + 0.6 * a.lit)));
            }
        }
    }

    for h in &near {
        phrase(f, c, h, place(h), &see, &|p| smooth(edge(p) * 2.5));
    }
    spider(f, c, &near, rest_before, f.center - view.xy() * em);
}

fn phrase(f: &Frame, c: &mut Canvas, h: &Hung, mid: Vec2, see: &dyn Fn(Vec2) -> Vec2, edge: &dyn Fn(Vec2) -> f32) {
    let going = f.since(h.phrase.leave - 0.22);
    if going > 0.55 || f.since(h.phrase.start - AHEAD) < 0.0 {
        return;
    }
    let em = h.em;
    let mood = Mood::of(h.id);
    let white = Rgb::WHITE.mix(f.theme.secondary, 0.2);
    for (n, s) in h.strands.iter().enumerate() {
        let begin = f.song.words[s.words[0].word].start;
        let slack = going.max(0.0);
        // The strand: thrown across just ahead of the first word, and dropped at the end.
        let thrown = in_out_sine(f.since(begin - 0.36) / 0.36);
        let there = 1.0 - smooth((slack - 0.1) / 0.3);
        let sag = |x: f32| s.sag(f, em, x) + slack * slack * em * 9.0 * (1.0 - (x / (s.full * 0.5 + em)).powi(2)).max(0.0);
        let end = |side: usize| {
            let (k, out) = s.ends[side];
            if out < 0.0 {
                mid + vec2((s.full * 0.5 + em) * [-1.0, 1.0][side], s.line)
            } else {
                see(spoke(k) * out)
            }
        };
        c.scope(6_000_000 + h.id * 512 + n * 16);
        if thrown > 0.0 && there > 0.0 {
            // A smooth curve through points along the row.
            const PIECES: usize = 7;
            let point = |k: usize| match k {
                0 => end(0),
                PIECES => end(1),
                k => {
                    let x = lerp(-0.5, 0.5, (k as f32 - 0.5) / (PIECES - 1) as f32) * (s.full + em * 0.6);
                    mid + vec2(x, s.line + sag(x))
                }
            };
            let mut from = point(0);
            for k in 1..PIECES {
                let shown = (thrown * (PIECES - 1) as f32 - (k - 1) as f32).clamp(0.0, 1.0);
                let by = point(k);
                let to = if k == PIECES - 1 { point(PIECES) } else { by.lerp(point(k + 1), 0.5) };
                if shown > 0.0 {
                    let color = [from, to].map(|p| white.a(0.85 * there * edge(p)));
                    silk(c, em, part([from, by, to], shown), em * 0.022, color);
                } else {
                    c.skip(2);
                }
                from = to;
            }
        }
        for w in &s.words {
            let sw = &f.song.words[w.word];
            let own = |k: usize| hash(w.word, 940 + k);
            let x = f.since(sw.start - 0.02);
            // Cut loose, one end first.
            let loose = (going - own(0) * 0.1).max(0.0);
            let alpha = 1.0 - smooth((loose - 0.05) / 0.22);
            if x <= 0.0 || alpha <= 0.0 {
                continue;
            }
            let half = w.width * 0.5;
            let middle = s.left + w.x + half;
            let grip = half * lerp(0.55, 0.8, own(1));
            let side = if own(2) < 0.5 { -1.0 } else { 1.0 };
            let top = mid + vec2(middle, s.line);
            let about = |p: Vec2, a: f32| Affine2::from_translation(p) * Affine2::from_angle(a) * Affine2::from_translation(-p);
            let swing = (own(3) - 0.5) * 0.2 * (-x * 3.4).exp() * (x * 10.0).sin() + 0.011 * f.wave(1.3, w.word as f32);
            let fall = vec2(-side * loose * 0.4, loose * loose * 7.0) * em;
            let m = Affine2::from_translation(vec2(0.0, sag(middle)) + fall)
                * about(top + vec2(side * grip, 0.0), side * (loose * 3.2).powi(2) * lerp(0.5, 0.9, own(4)))
                * about(top, swing);
            c.with(m, |c| {
                c.scope(7_000_000 + w.word * 4);
                c.stay(w.word, x);
                for (k, d) in [-1.0f32, 1.0].into_iter().enumerate() {
                    let held = if d == side { 1.0 } else { 1.0 - smooth(loose / 0.03) };
                    let a = top + vec2(d * grip, 0.0);
                    let seen = smooth((x - pass(sw) * w.along(k as f32)) / 0.08);
                    let b = a + vec2(0.0, em * 0.3 * seen);
                    silk(c, em, [a, (a + b) * 0.5, b], em * 0.016, [white.a(0.7 * alpha * held * seen); 2]);
                }
                let glint = (-x * 2.4).exp();
                let place = |k: usize, along: f32| {
                    let mut p = mood.enter(w.word, k, x - pass(sw) * along);
                    // They come down from the strand.
                    p.shift = vec2(p.shift.x, -p.shift.y.abs()) * 0.8;
                    p.ink = p.ink.alpha(alpha).blur(p.ink.blur * em * 0.06);
                    p
                };
                let y = mid.y + s.text;
                if let Some((icon, ix)) = w.icon {
                    let mut p = place(30, 0.0);
                    p.ink = p.ink.paint(f.theme.secondary.mix(f.theme.highlight, 0.4 * glint));
                    c.icon(icon, vec2(mid.x + s.left + ix, y), ICON * em, &p);
                } else {
                    c.skip(1);
                }
                let at = vec2(mid.x + s.left + w.text_x, y + w.shaped.cap * 0.5 * em);
                let color = f.theme.lyric.mix(Rgb::WHITE, glint * 0.5);
                c.word(&w.shaped, at, em, |k, lx| {
                    let mut p = place(k, w.along((w.text_x - w.x + lx * em) / w.width.max(1.0)));
                    p.ink = p.ink.paint(color);
                    Some(p)
                });
            });
        }
    }
}

/// The way the spider has come: where it is, which way it faces, and how busy its legs are.
struct Walk {
    at: Vec2,
    faces: f32,
    busy: f32,
}

impl Walk {
    fn go(&mut self, f: &Frame, to: Vec2, from: f64, until: f64) {
        let u = sat(f.since(from) / (until - from) as f32);
        if u <= 0.0 {
            return;
        }
        // It turns first, runs, and looks along the strand again.
        let way = to - self.at;
        if way.length() > f.em * 0.05 {
            self.faces = lerp(self.faces, way.y.atan2(way.x), smooth(f.since(from) / 0.12));
        }
        self.faces = lerp(self.faces, 0.0, smooth(f.since(until - 0.06) / 0.14));
        self.busy = self.busy.max(smooth(u.min(1.0 - u) * 6.0));
        self.at = self.at.lerp(to, in_out_sine(u));
    }
}

/// Runs along the strand as the words are sung, and goes home when there is nothing to do.
fn spider(f: &Frame, c: &mut Canvas, near: &[Hung], rest_before: impl Fn(usize) -> Option<(f64, f64)>, hub: Vec2) {
    let words = &f.song.words;
    let perch = PERCH * f.em;
    let mut way = Walk { at: perch, faces: 0.0, busy: 0.0 };
    let mut free = f64::MIN;
    for h in near {
        let mut lead = 0.34;
        if let Some((from, _)) = rest_before(h.id) {
            way.go(f, perch, from - 0.2, from + 0.8);
            free = from + 0.9;
            lead = 0.7;
        }
        for s in &h.strands {
            for (n, w) in s.words.iter().enumerate() {
                let sw = &words[w.word];
                let due = sw.start - 0.03;
                let on = |x: f32| h.at + vec2(x, s.line + s.sag(f, h.em, x) - h.em * 0.02);
                let along = |run: f32| on(s.left + w.x + w.width * w.along(run));
                // On to the next word when it is done with this one, but it leaves early for
                // another strand: that is a long way.
                let leave = if n > 0 { free.max(due - lead).min(due - 0.05) } else { due - lead };
                way.go(f, along(0.0), leave, due);
                lead = 0.34;
                let run = sat(f.since(due) / pass(sw));
                if run > 0.0 {
                    way.at = along(run);
                    way.busy = way.busy.max(smooth(run.min(1.0 - run) * 6.0));
                }
                free = due + pass(sw) as f64;
            }
        }
    }
    if near.last().is_some_and(|h| h.id + 1 == f.song.phrases.len()) {
        way.go(f, perch, free + 1.6, free + 3.0);
    }
    let Walk { at, faces, busy } = way;
    let em = f.em;
    let u = em * 0.105;
    let ahead = Vec2::from_angle(faces);
    let pos = hub + at - vec2(0.0, u * 0.2);
    let body = f.theme.lyric;
    c.scope(8_000_000);
    c.halo(pos, u * 4.5, Rgb(0.0, 0.0, 0.0).a(0.5));
    // Eight legs, moved four at a time by the distance it has covered.
    let stride = (at.x + at.y * 0.8) / (u * 7.0);
    for leg in 0..8 {
        let side = if leg % 2 == 0 { 1.0 } else { -1.0 };
        let pair = (leg / 2) as f32;
        let beat = stride + if (leg / 2 + leg % 2) % 2 == 0 { 0.0 } else { 0.5 };
        let reach = 0.34 * busy * (beat * TAU).sin() + 0.05 * f.wave(1.7, leg as f32 * 1.9);
        let a = 0.55 + pair * 0.62 + reach;
        let dir = |a: f32| ahead.rotate(Vec2::from_angle(a * side));
        let root = pos + ahead * u * (0.55 - pair * 0.16) + dir(1.57) * u * 0.3;
        let long = u * [3.0, 2.5, 2.4, 3.1][leg / 2];
        let knee = root + dir(a) * long * 0.72 + dir(a - 0.9) * long * 0.2;
        let foot = root + dir(a + if pair < 1.5 { -0.28 } else { 0.28 }) * long;
        c.curve([root, knee, foot], [u * 0.3, u * 0.13], [body.a(1.0); 2], 0.0);
    }
    c.dot(pos - ahead * u * 0.95, u * 1.02, body.a(1.0));
    c.dot(pos - ahead * u * 0.35, u * 0.7, body.a(1.0));
    c.dot(pos + ahead * u * 0.45, u * 0.66, body.a(1.0));
    // The mark on its back.
    c.dot(pos - ahead * u * 1.15, u * 0.34, f.theme.highlight.mix(f.theme.ink, 0.35).a(1.0));
    c.dot(pos - ahead * u * 0.72, u * 0.22, f.theme.highlight.mix(f.theme.ink, 0.35).a(1.0));
}
