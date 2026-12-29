//! Pictures made of small dots. The dots leave the picture to spell the words,
//! go back afterwards, and part around the pointer.

use super::*;
use crate::canvas::{lean, RectLook};
use glam::Affine2;
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

/// Pushes a dot away from the pointer.
fn part(f: &Frame, p: Vec2) -> Vec2 {
    let Some(m) = f.pointer else { return p };
    let d = p - m;
    let r = f.em * 1.7;
    let near = (-d.length_squared() / (r * r)).exp();
    p + d.normalize_or(vec2(0.0, -1.0)) * near * r * 0.85
}

/// How each dot of a word differs from the others: how late it comes and goes, how far it
/// swings out, how hard it is blown, and which way it shivers.
struct Whim {
    comes: f32,
    goes: f32,
    swings: f32,
    blown: f32,
    phase: Vec2,
}
static WHIMS: LazyLock<Vec<Whim>> = LazyLock::new(|| {
    let whim = |k| Whim {
        comes: hash(k, 21) * 0.07,
        goes: hash(k, 22) * 0.12,
        swings: hash(k, 23) - 0.5,
        blown: lerp(0.4, 1.3, hash(k, 25)),
        phase: Vec2::from_angle(hash(k, 24) * TAU),
    };
    (0..2048).map(whim).collect()
});

/// The dots of a picture: where each belongs, and how far it is away at its word.
struct Lent<'a> {
    home: &'a dyn Fn(usize) -> Vec2,
    gone: Vec<f32>,
}

/// A word for them to spell.
struct Spelled<'a> {
    id: usize,
    text: &'a str,
    /// Its left end on the baseline, and its size.
    origin: Vec2,
    em: f32,
    at: f64,
    /// When the phrase starts to go, and the phrase it is in.
    leave: f64,
    phrase: usize,
    /// How the whole phrase is turned at the moment.
    pose: Affine2,
}

impl Lent<'_> {
    fn word(&mut self, f: &Frame, c: &mut Canvas, w: &Spelled) {
        if f.t < w.at - 0.5 {
            return;
        }
        let em = w.em;
        let r = em * 0.027;
        let dots = c.text.dots(f.font, w.text, 0.056);
        let shaped = c.text.shape(f.font, w.text);
        let width = shaped.width.max(0.1);
        let x = f.since(w.at);
        let glint = (-x.max(0.0) * 2.2).exp() * smooth((x + 0.1) / 0.1);
        let color = f.theme.lyric.mix(Rgb::WHITE, 0.45 * glint);
        let own = |k: usize| hash(w.phrase, 990 + k);
        // They are blown off to one side, one end first.
        let side = if own(0) < 0.5 { -1.0 } else { 1.0 };
        let gust = vec2(side * lerp(0.5, 1.5, own(1)), lerp(-1.0, 0.35, own(2))) * em;
        let (a, b) = (f.wave(2.0, 0.0), f.wave(1.7, 0.6));
        let (coming, going) = ((x + 0.34) / 0.42, f.since(w.leave - 0.05));
        let whims = &*WHIMS;
        c.scope(w.id);
        for (k, d) in dots.iter().enumerate() {
            let own = &whims[k % whims.len()];
            let across = if shaped.rtl { 1.0 - d.x / width } else { d.x / width };
            // Snaps into place as the word is sung.
            let come = in_out(coming - across * 0.1 - own.comes);
            let end = if side < 0.0 { across } else { 1.0 - across };
            let go = in_out((going - end * 0.07 - own.goes) / 0.45);
            let there = come * (1.0 - go);
            if there <= 0.001 {
                // Still at home, where the picture draws it.
                c.skip(1);
                continue;
            }
            let which = (hash(w.id * 977 + k, 21) * self.gone.len() as f32) as usize % self.gone.len();
            self.gone[which] = self.gone[which].max(there);
            // Never quite still.
            let live = 0.012 * vec2(a * own.phase.x + b * own.phase.y, b * own.phase.x - a * own.phase.y);
            let target = w.pose.transform_point2(w.origin + (*d + live) * em);
            let from = (self.home)(which);
            let swing = there * (1.0 - there) * 4.0;
            let bend = (target - from).perp() * 0.22 * own.swings * swing;
            let blown = gust * (go * (1.0 - go) * 4.0) * own.blown;
            let at = part(f, from.lerp(target, there) + bend + blown);
            let col = f.theme.secondary.mix(color, there);
            c.rect(at, Vec2::splat(r * (1.0 + 0.35 * glint)), RectLook::fill(col.a(smooth(there * 3.0))).radius(r * 2.0));
        }
    }

    /// Spells the phrases of the moment around `middle`, or the title before they begin.
    fn spell(&mut self, f: &Frame, c: &mut Canvas, middle: Vec2, em: f32) {
        let song = f.song;
        if let Some(leave) = title_leaves(song).filter(|t| f.t < t + 0.75) {
            let wide = c.measure(f.font, &song.title);
            let em = em.min(f.size.x * 0.84 / wide.max(0.1));
            let rtl = c.text.line(f.font, &song.title).rtl;
            let mut x = 0.0;
            for (i, text) in song.title.split(' ').enumerate() {
                let at = 0.9 + i as f64 * 0.14;
                let w = c.measure(f.font, text);
                let left = middle.x + (if rtl { wide - x - w } else { x } - wide * 0.5) * em;
                let w = Spelled { id: 700_000 + i, text, origin: vec2(left, middle.y + em * 0.3), em, at, leave, phrase: 77, pose: Affine2::IDENTITY };
                self.word(f, c, &w);
                x += c.measure(f.font, text) + SPACE;
            }
            let shown = smooth(f.since(1.5) / 0.4) * (1.0 - smooth(f.since(leave) / 0.3));
            c.scope(709_000);
            c.label(f.font, &song.artist, middle + vec2(0.0, em * 1.05), f.em * 0.4, 0.5, Ink::new(f.theme.lyric).alpha(0.8 * shown));
        }
        let next = song.phrases.partition_point(|p| p.start - 0.5 <= f.t);
        for id in song.phrases.partition_point(|p| p.leave + 0.75 < f.t)..next {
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
            for (n, rng) in p.rows.iter().enumerate() {
                let y = middle.y + (n as f32 - (p.rows.len() as f32 - 1.0) * 0.5) * height;
                let (words, full) = row(f, c.text, rng.clone(), em, false);
                for w in &words {
                    let sw = &song.words[w.word];
                    let origin = vec2(middle.x - full * 0.5 + w.text_x, y + w.shaped.cap * 0.5 * em);
                    self.word(f, c, &Spelled { id: 1_000_000 + w.word, text: &sw.text, origin, em, at: sw.start, leave: p.leave, phrase: id, pose });
                }
            }
        }
    }
}

/// When the title makes way for the first line, if there is time to show it at all.
fn title_leaves(song: &Song) -> Option<f64> {
    let first = song.lines.first().filter(|l| l.start > 4.5 && !song.title.is_empty())?;
    Some((first.start - 1.1).min(4.8))
}

/// How much there is in front of the picture: it steps back for words.
fn busy(f: &Frame) -> f32 {
    let there = |from: f64, to: f64| smooth(f.since(from - 0.3) / 0.4) * (1.0 - smooth(f.since(to) / 0.5));
    let next = f.song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    // From one phrase to the next it stays back.
    let phrases = f.song.phrases[next.saturating_sub(2)..next].iter().map(|p| there(p.start, p.leave));
    phrases.chain(title_leaves(f.song).map(|to| there(0.9, to))).fold(0.0, f32::max)
}

const RINGS: usize = 13;
const TILT: f32 = 0.9;

/// Every dot of the record, on a disc of radius 1. The last number is how warped the vinyl
/// is there: none is perfectly flat.
static GROOVES: LazyLock<Vec<(Vec2, f32)>> = LazyLock::new(|| {
    let mut out = Vec::with_capacity(1100);
    for ring in 0..RINGS {
        let r = 0.36 + 0.64 * ring as f32 / (RINGS - 1) as f32;
        let n = (r * 118.0) as usize;
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU + ring as f32 * 0.7;
            out.push((Vec2::from_angle(a) * r, 0.022 * r * (a - 0.8).cos()));
        }
    }
    out
});

/// A spinning record, drawn in dots along its grooves.
pub fn record(f: &Frame, c: &mut Canvas) {
    let radius = f.unit(0.36);
    let center = f.center;
    // 33 and a third turns a minute, once it is up to speed.
    let t = f.t.max(0.0);
    let turns = (t - 0.9 * (1.0 - (-t / 0.9).exp())) * (100.0 / 3.0) / 60.0;
    let spin = Vec2::from_angle((turns.fract() * std::f64::consts::TAU) as f32);
    let grooves = &*GROOVES;
    let home = |i: usize| {
        let (p, warp) = grooves[i];
        let p = spin.rotate(p);
        center + vec2(p.x, p.y * TILT + warp) * radius
    };
    let mut lent = Lent { home: &home, gone: vec![0.0; grooves.len()] };
    let em = f.em * 1.12;
    // The words come first, to know which dots they need, and end up on top.
    let from = c.mark();
    lent.spell(f, c, center, em);
    let words = c.mark();
    let dim = busy(f);
    // Dots right behind the words nearly vanish.
    let clear = |p: Vec2| 1.0 - 0.8 * dim * (1.0 - smooth(((p.y - center.y).abs() - em * 0.45) / (em * 0.5)));
    let wedge = Vec2::from_angle(-0.9);
    for (i, gone) in lent.gone.iter().enumerate() {
        c.scope(800_000 + i);
        if *gone > 0.99 {
            continue;
        }
        let p = home(i);
        let d = p - center;
        // Light catches the grooves in two opposite wedges: the cosine of twice the angle.
        let d = vec2(d.x, d.y / TILT);
        let twice = vec2(d.x * d.x - d.y * d.y, 2.0 * d.x * d.y) / d.length_squared();
        let shine = (twice.dot(wedge) * 0.5 + 0.5).powi(3);
        let alpha = (0.5 + 0.5 * shine) * (1.0 - gone) * clear(p);
        let bounce = 1.0 + f.beat * 0.6 * shine;
        c.dot(part(f, p), f.em * 0.027 * bounce, f.theme.secondary.mix(f.theme.lyric, shine * 0.8).a(alpha));
    }
    c.scope(799_000);
    let label = radius * 0.27;
    let hide = 1.0 - 0.72 * dim;
    c.cover(center, vec2(label, label * TILT), label, hide);
    c.dot(center, label * 0.09, Rgb(0.0, 0.0, 0.0).a(hide));

    // The arm. Its needle creeps inwards as the song goes by, on a circle about the pivot.
    const PIVOT: Vec2 = vec2(1.25, -0.8);
    const LONG: f32 = 1.35;
    let through = (f.t / (f.song.end() + 6.0)).clamp(0.0, 1.0) as f32;
    let r = lerp(0.985, 0.42, through);
    let far = PIVOT.length();
    let turn = ((r * r + far * far - LONG * LONG) / (2.0 * r * far)).clamp(-1.0, 1.0).acos();
    let needle = Vec2::from_angle(turn).rotate(PIVOT / far) * r;
    // It swings over from its rest at the start, and rides the warp of the vinyl.
    let over = in_out(f.since(0.15) / 1.0);
    let ride = 0.004 * f.wave(0.9, 0.0) * over;
    let arm = Vec2::from_angle((1.0 - over) * -0.42 + ride).rotate(needle - PIVOT);
    let place = |p: Vec2| part(f, center + vec2(p.x, p.y * TILT) * radius);
    let steel = f.theme.lyric.mix(f.theme.secondary, 0.35);
    const DOTS: usize = 34;
    for k in 0..DOTS + 12 {
        let (p, size) = if k < DOTS {
            let u = k as f32 / (DOTS - 1) as f32 * 1.12 - 0.12;
            // A slight S, as good arms have.
            (PIVOT + arm * u + arm.perp() * 0.035 * (u * TAU).sin(), if u > 0.93 { 0.05 } else { 0.03 })
        } else {
            (PIVOT + Vec2::from_angle((k - DOTS) as f32 / 12.0 * TAU) * 0.075, 0.03)
        };
        let at = place(p);
        c.scope(798_000 + k);
        c.dot(at, f.em * size, steel.a(0.95 * clear(at)));
    }
    c.beneath(from, words);
}

/// The dots of the bloom, in units from its middle, with how light each is: petals wound in
/// a golden spiral, wider and flatter outwards.
static PETALS: LazyLock<Vec<(Vec2, f32)>> = LazyLock::new(|| {
    let mut out = Vec::with_capacity(1500);
    const COUNT: usize = 21;
    for p in 0..COUNT {
        let k = p as f32 / (COUNT - 1) as f32;
        let a = p as f32 * 2.399_963;
        let reach = 2.2 + 14.0 * k.powf(0.72);
        let wide = 2.4 + 8.2 * k;
        let n = 16 + (46.0 * k) as usize;
        for i in 0..n {
            let s = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
            // The curled rim of the petal, and a fainter fold inside it.
            for fold in 0..2 {
                let lift = (1.0 - s * s).max(0.0).sqrt();
                let out_by = reach - wide * 0.55 * (1.0 - lift) - fold as f32 * wide * 0.17;
                let q = Vec2::from_angle(a).rotate(vec2(out_by, s * wide * 0.92));
                let q = vec2(q.x, q.y * 0.86 - 1.6 * (1.0 - k));
                if fold == 0 || i % 2 == 0 {
                    out.push((q, (k * 0.8 + 0.2 * lift - fold as f32 * 0.16).clamp(0.0, 1.0)));
                }
            }
        }
    }
    out
});

/// The dots of one leaf, with how bright each is.
static LEAF: LazyLock<Vec<(Vec2, f32)>> = LazyLock::new(|| {
    let mut out = Vec::with_capacity(110);
    for i in 0..22 {
        let t = i as f32 / 21.0;
        let half = (t * PI).sin().powf(0.8) * 3.1;
        let across = (half * 1.15) as i32;
        for j in -across..=across {
            let y = if across == 0 { 0.0 } else { j as f32 / across as f32 * half };
            out.push((vec2(t * 13.0, y), if j == 0 { 1.0 } else { 0.62 }));
        }
    }
    out
});

/// A rose of dots, swaying on its stem.
pub fn rose(f: &Frame, c: &mut Canvas) {
    let u = f.unit(0.0112);
    let root = f.center + vec2(0.0, 43.0 * u);
    let wind = f.wave(0.9, 0.0) * 2.6 + f.wave(0.47, 1.0) * 1.8;
    let sway = |h: f32| wind * h * h * u;
    let head = 64.0;
    let open = 1.0 + 0.025 * f.wave(0.8, 0.0) + 0.05 * f.beat;
    let bloom = root + vec2(sway(1.0), -head * u);
    let nod = Vec2::from_angle(0.05 * f.wave(0.9, 0.5)) * u * open;
    let petals = &*PETALS;
    let home = |i: usize| bloom + nod.rotate(petals[i].0);
    let mut lent = Lent { home: &home, gone: vec![0.0; petals.len()] };
    let words_at = f.center + vec2(0.0, 11.0 * u);
    let from = c.mark();
    lent.spell(f, c, words_at, f.em * 1.08);
    let words = c.mark();

    // The part behind the words is faint, but only while there are some.
    let dim = busy(f);
    let band = 1.0 / (f.em * 0.9);
    let clear = |p: Vec2| 1.0 - lerp(0.35, 0.8, dim) * (-((p.y - words_at.y) * band).powi(2)).exp();
    let size = f.em * 0.024;
    // Stem and leaves.
    let stem = f.theme.secondary.mix(Rgb::hex(0x3f8f5a), 0.62);
    for i in 0..58 {
        let h = i as f32 / 57.0;
        for side in 0..2 {
            let x = (side as f32 - 0.5) * 0.9 + 1.6 * (h * 3.0).sin();
            let p = root + vec2(sway(h) + x * u * (1.0 - 0.3 * h), -h * (head - 8.0) * u);
            c.scope(810_000 + i * 2 + side);
            c.dot(part(f, p), size * 0.92, stem.a(0.85 * clear(p)));
        }
    }
    for (leaf, (h, dir)) in [(0.3f32, 1.0f32), (0.46, -1.0)].into_iter().enumerate() {
        let base = root + vec2(sway(h) + 1.6 * (h * 3.0).sin() * u, -h * (head - 8.0) * u);
        let turn = Vec2::from_angle(-0.62 + 0.1 * f.wave(1.4, leaf as f32 * 2.0));
        for (n, (q, bright)) in LEAF.iter().enumerate() {
            let q = turn.rotate(*q);
            let p = base + vec2(q.x * dir, q.y) * u;
            c.scope(820_000 + leaf * 1000 + n);
            c.dot(part(f, p), size * 0.85, stem.a(bright * clear(p)));
        }
    }
    let (gust, quarter) = (f.wave(1.6, 0.0), f.wave(1.6, PI * 0.5));
    for (i, (q, shade)) in petals.iter().enumerate() {
        c.scope(830_000 + i);
        let gone = lent.gone[i];
        if gone > 0.99 {
            continue;
        }
        let p = home(i);
        // Light runs over it like wind over grass.
        let (s, k) = (q.x * 0.25 - q.y * 0.1).sin_cos();
        let light = 0.5 + 0.5 * (gust * k - quarter * s);
        let col = f.theme.secondary.mix(f.theme.lyric, (shade * 0.85 + light * 0.2).min(1.0));
        c.dot(part(f, p), size * (0.85 + 0.35 * shade), col.a((0.5 + 0.5 * shade) * (1.0 - gone) * clear(p)));
    }
    // Every now and then it loses a petal.
    const EVERY: f64 = 6.5;
    let n = (f.wall / EVERY).floor();
    let x = (f.wall - n * EVERY) as f32;
    let own = |k: usize| hash(n as usize % 100_000, 995 + k);
    let side = if own(0) < 0.5 { -1.0 } else { 1.0 };
    let life = lerp(4.2, 5.6, own(1));
    let shown = smooth(x / 0.4) * (1.0 - smooth((x - life + 1.0) / 1.0));
    if shown > 0.0 {
        let swing = (x * lerp(1.7, 2.3, own(2))).sin();
        let at = bloom + vec2(side * (9.0 + x * 3.2) + swing * 5.0, 6.0 + x * x * 1.1 + x * 5.5 + swing * swing * 2.0) * u;
        let turn = Vec2::from_angle(own(3) * TAU + swing * 0.9 + x * 0.35 * side);
        for k in 0..26 {
            let t = k as f32 / 25.0 * TAU;
            // It turns over as it falls.
            let q = vec2(t.cos() * 3.4, t.sin() * 2.1 * (0.35 + 0.65 * (x * 1.9 + own(4) * 3.0).cos().abs()));
            let p = at + turn.rotate(q) * u;
            c.scope(840_000 + n as usize % 1000 * 32 + k);
            c.dot(part(f, p), size, f.theme.secondary.mix(f.theme.lyric, 0.6).a(0.85 * shown * clear(p)));
        }
    }
    c.beneath(from, words);
}
