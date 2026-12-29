//! The song as the screens of a phone: a chat, a run of payments, a stack of notifications.

use super::*;
use crate::canvas::{Glass, RectLook};
use crate::stage::{figures, Time};
use glam::Affine2;

pub const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);

/// A line comes in this long before it is sung.
const LEAD: f64 = 0.3;

/// The lines in the order they come in, after the title where there is time for one.
pub struct Feed<'a> {
    song: &'a Song,
    pub titled: bool,
}

impl<'a> Feed<'a> {
    pub fn new(song: &'a Song) -> Feed<'a> {
        Feed { song, titled: song.intro(2.5).is_some() }
    }

    /// The line it is, or nothing for the title.
    pub fn line(&self, k: usize) -> Option<usize> {
        if self.titled { k.checked_sub(1) } else { Some(k) }
    }

    pub fn start(&self, k: usize) -> f64 {
        self.line(k).map_or(0.4, |l| self.song.lines[l].start - LEAD)
    }

    /// The newest one at time `t`.
    pub fn last(&self, t: f64) -> Option<usize> {
        let lines = self.song.lines.partition_point(|l| l.start - LEAD <= t);
        (lines + (self.titled && t >= self.start(0)) as usize).checked_sub(1)
    }

    /// The title and the artist.
    fn names(&self) -> [&'a str; 2] {
        [&self.song.title, &self.song.artist]
    }
}

/// Words wrapped to a width, for bubbles and cards.
pub struct Wrapped {
    pub rows: Vec<Range<usize>>,
    pub width: f32,
}

pub fn wrap(f: &Frame, c: &mut Canvas, line: usize, em: f32, max: f32) -> Wrapped {
    let words = f.song.lines[line].words.clone();
    let mut rows = Vec::new();
    let (mut from, mut x, mut width) = (words.start, 0.0f32, 0.0f32);
    for i in words.clone() {
        let w = c.text.shape(f.font, &f.song.words[i].text).width * em;
        if x > 0.0 && x + w > max {
            rows.push(from..i);
            from = i;
            x = 0.0;
        }
        x += w;
        width = width.max(x);
        x += SPACE * em;
    }
    rows.push(from..words.end);
    Wrapped { rows, width }
}

/// Draws wrapped words, each lighting as it is sung.
#[allow(clippy::too_many_arguments)]
pub fn write(f: &Frame, c: &mut Canvas, w: &Wrapped, at: Vec2, em: f32, height: f32, dim: Rgb, lit: Rgb, alpha: f32) {
    for (n, r) in w.rows.iter().enumerate() {
        let (words, full) = row(f, c.text, r.clone(), em, false);
        let left = at.x + if f.song.rtl { w.width - full } else { 0.0 };
        for p in &words {
            let sw = &f.song.words[p.word];
            let x = f.since(sw.start - 0.04);
            let on = smooth(x / 0.16);
            // It hops as it is sung, some words higher than others.
            let hop = if x > 0.0 { (-x * 8.0).exp() * smooth(x / 0.05) } else { 0.0 };
            let high = if sw.emphasis { 0.16 } else { lerp(0.05, 0.12, hash(p.word, 950)) };
            let tip = (hash(p.word, 951) - 0.5) * 0.12 * hop;
            c.scope(p.word * 8 + 5);
            let ink = Ink::new(dim.mix(lit, on)).alpha(alpha * lerp(0.55, 1.0, on));
            let y = at.y + (n as f32 + 0.5) * height + p.shaped.cap * 0.5 * em;
            c.word(&p.shaped, vec2(left + p.text_x, y), em, |_, _| {
                Some(Pose { shift: vec2(0.0, -high * hop), turn: tip, scale: 1.0 + 0.06 * hop, ..Pose::still(ink) })
            });
        }
    }
}

pub fn shadow(c: &mut Canvas, mid: Vec2, half: Vec2, r: f32, a: f32) {
    let s = r.max(half.y * 0.4);
    c.rect(mid + vec2(0.0, s * 0.35), half, RectLook::fill(Rgb(0.0, 0.0, 0.0).a(a)).radius(r).feather(s * 1.1));
}

/// Turns and scales about a point.
fn about(p: Vec2, turn: f32, scale: f32) -> Affine2 {
    Affine2::from_translation(p) * Affine2::from_scale_angle_translation(Vec2::splat(scale), turn, Vec2::ZERO) * Affine2::from_translation(-p)
}

/// How far everything has made room for a line `x` seconds after it came in. The further
/// away something is, the later it hears of it, so a thread moves like a spring and not like
/// a board.
fn room(x: f32, away: usize) -> f32 {
    spring(x - 0.026 * away as f32, 190.0, 20.0)
}

/// A message thread.
pub fn messages(f: &Frame, c: &mut Canvas) {
    // Text on bubbles and cards needs no halo of its own.
    c.shadow = 0.0;
    let song = f.song;
    let em = f.em * 0.54;
    let height = em * 1.3;
    let pad = vec2(em * 0.72, em * 0.42);
    let thread = f.em * 8.0;
    let floor = f.center.y + f.em * 2.3;
    let begun = song.lines.partition_point(|l| l.start - LEAD <= f.t);
    // Someone is writing: the dots for the next line, and those the newest line is replacing.
    let writing = typing(f, c, begun, floor);
    let written = begun.checked_sub(1).map_or(0.0, |l| typing(f, c, l, floor));
    let mut below: Vec<(f32, f32)> = Vec::with_capacity(8);
    let mut spots = Vec::new();
    for l in (begun.saturating_sub(8)..begun).rev() {
        let line = &song.lines[l];
        let x = f.since(line.start - LEAD);
        let own = |k: usize| hash(l, 960 + k);
        let mut y = floor - (writing + if l + 1 < begun { written } else { 0.0 }) * em * 1.95;
        for (n, (h, x)) in below.iter().rev().enumerate() {
            y -= h * room(*x, n);
        }
        let w = wrap(f, c, l, em, thread * 0.68);
        let half = vec2(w.width * 0.5, w.rows.len() as f32 * height * 0.5) + pad;
        below.push((half.y * 2.0 + em * 0.42, x));
        let depth = below.iter().skip(1).map(|b| room(b.1, 0)).sum::<f32>();
        let top = f.center.y - f.em * 3.9;
        let fade = smooth((y - half.y - top) / (f.em * 1.1)) * (1.0 - smooth((depth - 5.6) / 1.2));
        if fade <= 0.0 {
            continue;
        }
        let mine = !line.other_voice;
        let side = if mine { 1.0 } else { -1.0 };
        let edge = f.center.x + side * thread * 0.5;
        let mid = vec2(edge - side * half.x, y - half.y);
        spots.extend(line.words.clone().map(|i| (i, mid - vec2(0.0, f.em * 0.8))));
        // It swells out of its corner, rocks a little, and tilts again as it is carried off.
        let grow = out_back(x / lerp(0.3, 0.38, own(0)), lerp(1.0, 1.9, own(1))).max(0.0);
        let rock = side * 0.16 * (1.0 - grow) + (own(2) - 0.5) * 0.09 * (-x * 7.0).exp() * (x * 17.0).sin();
        let turn = rock + (own(3) - 0.5) * 0.09 * (1.0 - fade);
        let alpha = fade * smooth(x / 0.12);
        let (fill, dim, lit) = if mine {
            (f.theme.highlight, f.theme.ink.mix(f.theme.highlight, 0.45), f.theme.ink)
        } else {
            (Rgb(0.16, 0.16, 0.18), Rgb(0.55, 0.55, 0.58), WHITE)
        };
        c.with(about(vec2(edge, y), turn, lerp(0.35, 1.0, grow)), |c| {
            c.scope(l * 64 + 1);
            let r = (em * 0.95).min(half.y);
            shadow(c, mid, half, r, 0.28 * alpha);
            // The tail: two circles tucked under the outer corner.
            c.dot(vec2(edge - side * em * 0.22, y - em * 0.2), em * 0.34, fill.a(alpha));
            c.dot(vec2(edge + side * em * 0.2, y - em * 0.02), em * 0.13, fill.a(alpha));
            c.rect(mid, half, RectLook::fill(fill.mix(WHITE, if mine { 0.06 } else { 0.03 }).a(alpha)).to(fill.a(alpha)).radius(r));
            write(f, c, &w, mid - half + pad, em, height, dim, lit, alpha);
            // Some lines get a reaction: always those with a heart in them.
            let sung = song.line_words(l);
            let heart = sung.iter().find(|w| w.icon.is_some_and(|i| i.name == "heart"));
            let other = sung.iter().rev().find(|w| w.icon.is_some_and(|i| !i.struck)).filter(|_| f.icons && own(4) < 0.4);
            if let Some((w, icon)) = heart.or(other).and_then(|w| Some((w, w.icon?))) {
                let s = spring(f.since(w.end + 0.3), 260.0, 14.0);
                c.scope(l * 64 + 40);
                let p = vec2(mid.x - side * half.x, mid.y - half.y);
                c.dot(p, em * 0.62 * s, Rgb(0.2, 0.2, 0.22).a(alpha));
                let pose = Pose { scale: s, turn: -0.15 + (1.0 - s) * 0.7, ..Pose::still(Ink::new(f.theme.lyric).alpha(alpha)) };
                c.icon(icon, p, em * 0.72, &pose);
            }
            // The last one of yours has been seen.
            let seen = smooth(f.since(line.end + 0.45) / 0.25) * (1.0 - writing) * if l + 1 == begun { 1.0 } else { 1.0 - smooth(depth / 0.5) };
            if mine && seen > 0.0 {
                let sans = c.text.font("sans-medium");
                c.scope(l * 64 + 44);
                c.label(sans, "Read", vec2(edge - em * 0.5, y + em * 0.62), em * 0.5, 1.0, Ink::new(WHITE).alpha(0.45 * seen * alpha));
            }
        });
    }
    follow(f, c, 0.2, 0.1, 0.28, &spots);
}

/// The three dots for `line`. Returns how far they are open.
fn typing(f: &Frame, c: &mut Canvas, line: usize, y: f32) -> f32 {
    let Some(l) = f.song.lines.get(line) else { return 0.0 };
    let prev = line.checked_sub(1).map_or(f64::MIN, |p| f.song.lines[p].end + 0.25);
    let window = |from: f64, to: f64| smooth(f.since(from) / 0.25) * smooth((to - f.t) as f32 / 0.16);
    let mut open = if l.start - prev > 0.6 { window((l.start - 1.5).max(prev), l.start - 0.1) } else { 0.0 };
    // In a long silence they start to write, and think better of it.
    let from = if line == 0 { 5.4 } else { prev + 1.6 };
    if l.start - from > 6.0 {
        open = open.max(window(from, from + 2.4));
    }
    if open <= 0.0 {
        return 0.0;
    }
    let em = f.em * 0.54;
    let side = if l.other_voice { -1.0 } else { 1.0 };
    let half = vec2(em * 1.15, em * 0.72) * open;
    let mid = vec2(f.center.x + side * (f.em * 4.0 - half.x), y - half.y);
    c.scope(990_000 + line);
    c.rect(mid, half, RectLook::fill(Rgb(0.16, 0.16, 0.18).a(open)).radius(em));
    for i in 0..3 {
        let hop = f.wave(6.0, i as f32 * -0.9).max(0.0);
        c.dot(mid + vec2((i as f32 - 1.0) * em * 0.55, -hop * em * 0.14) * open, em * 0.15 * open, WHITE.a((0.35 + 0.4 * hop) * open));
    }
    open
}

/// An amount of money whose digits each roll to the next one shown. `cents` are the last few
/// amounts, oldest first, with how far the digits have got on the way to each.
fn meter(c: &mut Canvas, id: usize, cents: &[(u64, f32)], at: Vec2, align: f32, size: f32, sign: &str, ink: Ink) {
    let sans = c.text.font("sans");
    let nought = c.text.shape(sans, "0");
    let (wide, cap) = (nought.width, nought.cap);
    // Where the wheel of each place stands, and how far places beyond the first dollar are open.
    let place = |k: u32| {
        let unit = 10u64.pow(k);
        let digit = |v: u64| (v / unit % 10) as f32;
        let used = |v: u64| (k < 3 || v >= unit) as u8 as f32;
        let (mut wheel, mut open) = (digit(cents[0].0), used(cents[0].0));
        for pair in cents.windows(2) {
            let ((a, _), (b, s)) = (pair[0], pair[1]);
            wheel += (digit(b) - digit(a)).rem_euclid(10.0) * s;
            open += (used(b) - used(a)) * s;
        }
        (wheel, open.clamp(0.0, 1.0))
    };
    let lead = c.text.line(sans, sign);
    let point = c.text.shape(sans, ".");
    let places = (3..8).map(|k| place(k).1).sum::<f32>();
    let width = lead.width + 0.04 + point.width + wide * (3.0 + places);
    let mut x = at.x - width * align * size;
    c.scope(id);
    c.word(&lead, vec2(x, at.y), size, |_, _| Some(Pose::still(ink)));
    x += (lead.width + 0.04) * size;
    for k in (0..8).rev() {
        let (wheel, open) = place(k);
        if open <= 0.0 {
            continue;
        }
        let past = wheel.fract();
        c.cut(at.y - (cap + 0.16) * size, at.y + 0.16 * size, |c| {
            for (digit, y) in [(wheel as usize, -past), (wheel as usize + 1, 1.0 - past)] {
                let d = digit % 10;
                c.scope(id + 1 + k as usize * 10 + d);
                if y < 0.99 {
                    let s = c.text.shape(sans, &"0123456789"[d..d + 1]);
                    let at = vec2(x + (wide * open - s.width) * 0.5 * size, at.y + y * size * 1.05);
                    let edge = 1.0 - smooth((y.abs() - 0.5) / 0.5);
                    c.word(&s, at, size, |_, _| Some(Pose::still(ink.alpha(open * edge))));
                }
            }
        });
        x += wide * size * open;
        if k == 2 {
            c.scope(id + 99);
            c.word(&point, vec2(x, at.y), size, |_, _| Some(Pose::still(ink)));
            x += point.width * size;
        }
    }
}

/// Every line sent as a payment; the price is the time it takes to sing.
pub fn money(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let sans = c.text.font("sans");
    let feed = Feed::new(song);
    let f = &Frame { em: f.em * 0.86, song: f.song, ..*f };
    let em = f.em * 0.44;
    let card = f.em * 7.6;
    let left = f.center.x - card * 0.5;
    let cents = |l: usize| ((song.lines[l].end - song.lines[l].start) * 100.0).round() as u64;
    // Every word pays for its share of the line.
    let sung = song.words.partition_point(|w| w.start <= f.t);
    let share = |words: usize| {
        let Some(i) = words.checked_sub(1) else { return 0 };
        let line = song.words[i].line;
        let all = &song.lines[line].words;
        cents(line) * (i + 1 - all.start) as u64 / all.len() as u64
    };
    let paid = |words: usize| (0..words.checked_sub(1).map_or(0, |i| song.words[i].line)).map(cents).sum::<u64>() + share(words);
    let moved = |words: usize| spring(f.since(song.words[words - 1].start), 430.0, 36.0);
    let top = f.center.y - f.em * 3.9;
    c.scope(950_000);
    c.label(sans, "Sent tonight", vec2(f.center.x, top), em * 0.8, 0.5, Ink::new(WHITE).alpha(0.5));
    let size = f.em * 1.25;
    let total: Vec<(u64, f32)> = (sung.saturating_sub(6)..=sung).map(|n| (paid(n), if n == 0 { 1.0 } else { moved(n) })).collect();
    meter(c, 951_000, &total, vec2(f.center.x, top + size), 0.5, size, "$", Ink::new(f.theme.lyric));
    let Some(now) = feed.last(f.t) else { return };
    c.shadow = 0.0;
    let mut above: Vec<(f32, f32)> = Vec::with_capacity(7);
    for k in (now.saturating_sub(6)..=now).rev() {
        let x = f.since(feed.start(k));
        let own = |n: usize| hash(k, 970 + n);
        let mut y = top + size * 1.75;
        for (n, (h, x)) in above.iter().rev().enumerate() {
            y += h * room(*x, n);
        }
        let depth = above.iter().map(|a| room(a.1, 0)).sum::<f32>();
        let line = feed.line(k);
        let words = line.map(|l| wrap(f, c, l, em, card - em * 7.4));
        let height = em * 1.28;
        let rows = words.as_ref().map_or(1, |w| w.rows.len());
        let half = vec2(card * 0.5, (rows as f32 * height + em * 1.75) * 0.5);
        above.push((half.y * 2.0 + em * 0.4, x));
        let s = room(x, 0);
        let old = smooth((depth - 2.1) / 1.2);
        let alpha = smooth(s * 1.4) * (1.0 - old);
        if alpha <= 0.0 {
            continue;
        }
        // It is dealt onto the pile, not quite straight, and slips off it crooked at the end.
        let mid = vec2(f.center.x, y + half.y - (1.0 - s) * em * 1.6);
        let turn = (own(0) - 0.5) * (0.13 * (1.0 - s) + 0.12 * old);
        let m = Affine2::from_translation(vec2((own(1) - 0.5) * 1.6, 0.7) * em * old) * about(mid, turn, lerp(0.94, 1.0, s) - 0.05 * old);
        c.with(m, |c| {
            c.scope(k * 64 + 1);
            shadow(c, mid, half, em * 0.8, 0.3 * alpha);
            let g = 0.135 + 0.05 * (1.0 - smooth(depth));
            c.rect(mid, half, RectLook::fill(Rgb(g + 0.02, g + 0.02, g + 0.03).a(0.94 * alpha)).to(Rgb(g, g, g + 0.012).a(0.94 * alpha)).radius(em * 0.8));
            let badge = vec2(left + em * 1.45, mid.y);
            let text = vec2(left + em * 2.8, mid.y - half.y + em * 0.5);
            let sy = mid.y + half.y - em * 0.62;
            let small = em * 0.62;
            let (Some(l), Some(words)) = (line, &words) else {
                // Who it is all for.
                c.cover(badge, Vec2::splat(em * 0.88), em * 0.88, alpha);
                let [title, artist] = feed.names();
                let fits = ((card - em * 4.0) / c.measure(f.font, title).max(0.1)).min(em);
                c.label(f.font, title, vec2(text.x, text.y + height * 0.76), fits, 0.0, Ink::new(WHITE).alpha(alpha));
                c.label(sans, artist, vec2(text.x, sy), small, 0.0, Ink::new(WHITE).alpha(0.5 * alpha));
                return;
            };
            let icon = song.line_words(l).iter().rev().find_map(|w| w.icon).unwrap_or(Icon { name: "currency-dollar", struck: false });
            c.dot(badge, em * 0.86, f.theme.highlight.a(alpha));
            let pop = spring(x - 0.08, 230.0, lerp(12.0, 17.0, own(2)));
            c.icon(icon, badge, em, &Pose { scale: pop, turn: (1.0 - pop) * (own(3) - 0.5) * 1.6, ..Pose::still(Ink::new(f.theme.ink).alpha(alpha)) });
            write(f, c, words, text, em, height, Rgb(0.6, 0.6, 0.64), WHITE, alpha);
            // Sending, then sent.
            let done = f.since(song.lines[l].end + 0.1);
            let (busy, sent) = (alpha * (1.0 - smooth(done / 0.14)), alpha * smooth((done - 0.06) / 0.14));
            c.scope(k * 64 + 9);
            c.label(sans, "Sending", vec2(text.x, sy), small, 0.0, Ink::new(WHITE).alpha(0.5 * busy));
            let at = vec2(text.x + small * 4.4, sy - small * 0.3);
            let bar = vec2(card - em * 9.0, 0.0);
            c.scope(k * 64 + 10);
            c.line(at, at + bar, em * 0.12, WHITE.a(0.12 * busy));
            let all = &song.lines[l].words;
            let through = ((f.t - song.lines[l].start) / (song.lines[l].end - song.lines[l].start).max(0.1)).clamp(0.0, 1.0) as f32;
            c.line(at, at + bar * through, em * 0.12, f.theme.highlight.a(busy));
            c.scope(k * 64 + 11);
            let tick = spring(done, 280.0, 14.0);
            c.icon(Icon { name: "check-circle", struck: false }, vec2(text.x + small * 0.5, sy - small * 0.3), small * 1.25, &Pose { scale: tick, turn: (1.0 - tick) * 0.8, ..Pose::still(Ink::new(f.theme.lyric).alpha(sent)) });
            c.label(sans, "Sent", vec2(text.x + small * 1.4, sy), small, 0.0, Ink::new(WHITE).alpha(0.5 * sent));
            let here = sung.clamp(all.start, all.end);
            let own: Vec<(u64, f32)> = (here.saturating_sub(6).max(all.start)..=here)
                .map(|n| if n == all.start { (0, 1.0) } else { (share(n), moved(n)) })
                .collect();
            let at = vec2(left + card - em * 0.9, mid.y + em * 0.35);
            meter(c, 952_000 + k * 128, &own, at, 1.0, em * 1.06, "-$", Ink::new(f.theme.lyric).alpha(alpha));
        });
    }
}

/// Lines stacking up like alerts under the clock.
pub fn notifications(f: &Frame, c: &mut Canvas) {
    let sans = c.text.font("sans");
    let medium = c.text.font("sans-medium");
    let feed = Feed::new(f.song);
    let f = &Frame { em: f.em * 0.9, song: f.song, ..*f };
    let em = f.em * 0.42;
    let card = f.em * 7.2;
    let top = f.center.y - f.em * 3.9;
    c.scope(940_000);
    let time = f.time.unwrap_or(Time { hour: 9, minute: 41, second: 30.0, ..Default::default() });
    figures(c, &time, vec2(f.center.x, top + f.em * 0.9), f.em * 1.7, f.theme.lyric, f.glass.as_ref());
    let Some(now) = feed.last(f.t) else { return };
    c.shadow = 0.0;
    struct Alert {
        k: usize,
        words: Option<Wrapped>,
        half: f32,
        x: f32,
        y: f32,
        depth: f32,
    }
    let mut alerts: Vec<Alert> = Vec::with_capacity(7);
    for k in (now.saturating_sub(6)..=now).rev() {
        let words = feed.line(k).map(|l| wrap(f, c, l, em, card - em * 4.6));
        let half = (words.as_ref().map_or(1, |w| w.rows.len()) as f32 * em * 1.28 + em * 1.95) * 0.5;
        let depth = alerts.iter().map(|a| room(a.x, 0)).sum::<f32>();
        // The first three lie flat. Of the rest only a strip shows, beneath the one before.
        let tuck = |depth: f32| smooth((depth - 2.0) / 0.9);
        let half = alerts.last().map_or(half, |a| lerp(half, half.min(a.half), tuck(depth)));
        let mut y = top + f.em * 1.65;
        for (n, a) in alerts.iter().enumerate() {
            let (below, depth) = alerts.get(n + 1).map_or((half, depth), |b| (b.half, b.depth));
            let step = lerp(a.half * 2.0 + em * 0.42, (a.half - below) * 2.0 + em * 0.56, tuck(depth));
            y += step * room(a.x, alerts.len() - 1 - n);
        }
        alerts.push(Alert { k, words, half, x: f.since(feed.start(k)), y, depth });
    }
    for a in alerts.iter().rev() {
        let own = |n: usize| hash(a.k, 980 + n);
        let s = room(a.x, 0);
        let back = smooth((a.depth - 1.4) / 2.0);
        // Some are swiped off the pile, and the rest sink into it.
        let side = if own(0) < 0.5 { -1.0 } else { 1.0 };
        let swiped = if own(1) < 0.45 { in_cubic((a.depth - 1.9) / 1.1) } else { 0.0 };
        let alpha = smooth(s * 1.5) * (1.0 - smooth((a.depth - 3.0) / 1.6)) * (1.0 - smooth((swiped - 0.15) / 0.7));
        if alpha <= 0.0 {
            continue;
        }
        let half = vec2(card * 0.5, a.half);
        let mid = vec2(f.center.x, a.y + a.half - (1.0 - s) * em * 3.0);
        let turn = (own(2) - 0.5) * 0.1 * (1.0 - s) + side * 0.07 * swiped;
        let size = lerp(1.0, 0.88, back) * lerp(0.88, 1.0, s);
        let m = Affine2::from_translation(vec2(side * card * 0.55 * swiped, 0.0)) * about(mid, turn, size);
        c.with(m, |c| {
            c.scope(a.k * 64 + 1);
            match f.glass {
                Some(g) => {
                    let shade = 0.12 + 0.4 * back;
                    c.pane(mid, half, em * 1.1, em * 0.5, &Glass { frost: 0.8, milk: 0.1, shade, ..g }.alpha(alpha));
                }
                None => {
                    shadow(c, mid, half, em * 1.1, 0.32 * alpha);
                    let card = f.theme.secondary.mix(Rgb(0.2, 0.2, 0.22), 0.72).mix(Rgb(0.1, 0.1, 0.11), back * 0.6);
                    c.rect(mid, half, RectLook::fill(card.mix(WHITE, 0.07).a(0.95 * alpha)).to(card.a(0.95 * alpha)).radius(em * 1.1));
                    c.rect(mid, half, RectLook::fill(WHITE.a(0.1 * alpha)).radius(em * 1.1).border(em * 0.05));
                }
            }
            // What is on a card that lies under others does not show through between them.
            let ink = alpha * (1.0 - smooth((a.depth - 2.1) / 0.8));
            let art = vec2(mid.x - half.x + em * 1.65, mid.y);
            c.cover(art, Vec2::splat(em * 0.98), em * 0.42, ink);
            let left = mid.x - half.x + em * 3.2;
            let head = mid.y - half.y + em * 1.12;
            let [title, artist] = feed.names();
            let name = if a.words.is_none() || artist.is_empty() { "Lyra" } else { artist };
            c.label(sans, name, vec2(left, head), em * 0.74, 0.0, Ink::new(WHITE).alpha(0.62 * ink));
            // How long ago it came, each time fading into the next.
            let ago = (a.x as f64 - LEAD).max(0.0);
            let step = |s: usize| match s {
                0..4 => 0,
                4..60 => s,
                s => 59 + s / 60,
            };
            let (old, new) = (step(ago as usize), step(ago as usize + 1));
            let next = if old == new { 0.0 } else { smooth((ago.fract() as f32 - 0.8) / 0.2) };
            for (n, shown) in [(old, 1.0 - next), (new, next)] {
                let when = match n {
                    0 => "now".to_string(),
                    1..60 => format!("{n}s ago"),
                    n => format!("{}m ago", n - 59),
                };
                if shown <= 0.0 {
                    continue;
                }
                c.scope(942_000 + a.k * 128 + n % 128);
                c.label(medium, &when, vec2(mid.x + half.x - em, head), em * 0.66, 1.0, Ink::new(WHITE).alpha(0.42 * ink * shown));
            }
            match &a.words {
                Some(w) => write(f, c, w, vec2(left, head + em * 0.3), em, em * 1.28, Rgb(0.66, 0.66, 0.7), WHITE, ink),
                None => {
                    let fits = ((card - em * 4.4) / c.measure(f.font, title).max(0.1)).min(em);
                    c.scope(a.k * 64 + 62);
                    c.label(f.font, title, vec2(left, head + em * 1.28), fits, 0.0, Ink::new(WHITE).alpha(ink));
                }
            }
        });
    }
}
