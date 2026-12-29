//! Kinetic type after the portfolio sites that win the awards: the endless marquee, letters
//! that stretch and snap, echoes, type wound round a drum, and lines rising from behind an
//! edge.

use super::*;
use crate::canvas::lean;
use crate::text::{FontId, Shaped};
use glam::{vec3, Affine2, Quat};
use lyra_core::prepare::Phrase;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Carries a strip along so that every stop, a time and a place, is under the mark at its
/// moment. It slows down for each and hurries in between. Returns the place, and the speed
/// in places a second.
fn glide(stops: &[(f64, f32)], t: f64) -> (f32, f32) {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else { return (0.0, 0.0) };
    let pace = |k: usize| ((stops[k + 1].1 - stops[k].1) as f64 / (stops[k + 1].0 - stops[k].0).max(1e-3)) as f32;
    let through = |k: usize| {
        let (a, b) = (k.checked_sub(1).map_or(0.0, pace), if k + 1 < stops.len() { pace(k) } else { 0.0 });
        if a <= 0.0 || b <= 0.0 { a.max(b) * 0.3 } else { 0.5 * 2.0 * a * b / (a + b) }
    };
    if t <= first.0 {
        let v = through(0);
        return (first.1 + v * (t - first.0) as f32, v);
    }
    if t >= last.0 {
        let v = through(stops.len() - 1);
        return (last.1 + v * (t - last.0) as f32, v);
    }
    let k = stops.partition_point(|s| s.0 <= t) - 1;
    let ((t0, a), (t1, b)) = (stops[k], stops[k + 1]);
    let h = (t1 - t0).max(1e-3) as f32;
    let u = (t - t0) as f32 / h;
    let (m0, m1) = (through(k) * h, through(k + 1) * h);
    let (u2, u3) = (u * u, u * u * u);
    let at = (2.0 * u3 - 3.0 * u2 + 1.0) * a + (u3 - 2.0 * u2 + u) * m0 + (3.0 * u2 - 2.0 * u3) * b + (u3 - u2) * m1;
    let v = (6.0 * u2 - 6.0 * u) * (a - b) + (3.0 * u2 - 4.0 * u + 1.0) * m0 + (3.0 * u2 - 2.0 * u) * m1;
    (at, v / h)
}

/// When a word should be in its place: just after it starts.
fn mark(w: &lyra_core::prepare::SongWord) -> f64 {
    w.start + (w.end - w.start).min(0.5) * 0.3
}

/// How far a letter has been sung, and the kick it gives when it is.
fn sung(f: &Frame, w: &lyra_core::prepare::SongWord, letter: usize, of: usize) -> (f32, f32) {
    let step = ((w.end - w.start) * 0.7 / of.max(1) as f64).min(0.07);
    let x = f.since(w.start - 0.03 + letter as f64 * step);
    (smooth(x / 0.13), if x > 0.0 { (-x * 8.0).exp() * smooth(x / 0.04) } else { 0.0 })
}

/// One endless line, as large as it will go. It leans with its speed, and smaller rows run
/// the other way.
pub fn marquee(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let words = &song.words;
    if words.is_empty() {
        return;
    }
    let now = words.partition_point(|w| w.start <= f.t).max(1) - 1;
    let em = f.em * 2.15;
    let (lo, hi) = (now.saturating_sub(9), (now + 12).min(words.len() - 1));
    let icon = |i: usize| words[i].icon.filter(|_| f.icons);
    let mut wide = |i: usize| (c.text.shape(f.font, &words[i].text).width + if icon(i).is_some() { 1.0 } else { 0.0 }) * em;
    let gap = |i: usize| match () {
        _ if words[i + 1].line != words[i].line => 1.75 * em,
        _ if words[i].space_after => 0.24 * em,
        _ => 0.0,
    };
    // Places along the strip, from the left end of the word being sung.
    let mut strip = vec![(0.0f32, 0.0f32); hi + 1 - lo];
    strip[now - lo] = (0.0, wide(now));
    for i in now + 1..=hi {
        let (x, w) = strip[i - 1 - lo];
        strip[i - lo] = (x + w + gap(i - 1), wide(i));
    }
    for i in (lo..now).rev() {
        let w = wide(i);
        strip[i - lo] = (strip[i + 1 - lo].0 - gap(i) - w, w);
    }
    let mut stops: Vec<(f64, f32)> = (lo..=hi).map(|i| (mark(&words[i]), strip[i - lo].0 + strip[i - lo].1 * 0.5)).collect();
    if lo == 0 {
        stops.insert(0, (stops[0].0 - 1.9, stops[0].1 - f.size.x * 0.9));
    }
    if hi == words.len() - 1 {
        let (t, x) = *stops.last().unwrap();
        stops.push((t + 5.0, x + f.size.x * 1.4));
    }
    let (scroll, speed) = glide(&stops, f.t);
    // What is read from right to left runs the other way.
    let dir = if song.rtl { -1.0 } else { 1.0 };
    // It is pulled by its feet.
    let slant = lean((speed / em * 0.036).clamp(-0.4, 0.4) * dir);
    let line_now = words[now].line;
    let begin = |l: usize| song.lines[l].start - 0.3;
    let slope: f32 = chase(line_now, |l| (hash(l, 640) - 0.5) * 0.12, |l| if l == 0 { 1.0 } else { smooth(f.since(begin(l)) / 0.9) });
    let mid = f.center;
    let about = |a: Affine2| Affine2::from_translation(mid) * a * Affine2::from_translation(-mid);
    let turn = about(Affine2::from_angle(slope + 0.006 * f.wave(0.31, 0.0)));

    c.with(turn, |c| {
        // The rows above and below repeat the line, and change with it behind a slit.
        let small = f.em * 0.5;
        let shown = smooth(f.since(begin(0)) / 0.4) * (1.0 - smooth(f.since(song.end() + 1.5) / 0.8));
        for (row, way) in [-1.0f32, 1.0].into_iter().enumerate() {
            let y = mid.y + way * f.em * 1.55;
            let on = -way * dir;
            c.cut(y - small * 0.75, y + small * 0.75, |c| {
                for l in line_now.saturating_sub(1)..(line_now + 2).min(song.lines.len()) {
                    let come = spring(f.since(begin(l) - 0.04 * row as f64), 130.0, 20.0);
                    let go = if l + 1 < song.lines.len() { spring(f.since(begin(l + 1) - 0.04 * row as f64), 130.0, 20.0) } else { 0.0 };
                    if come <= 0.0 || go > 0.995 {
                        continue;
                    }
                    let text = song.line_text(l);
                    let line = c.text.line(f.font, &text);
                    let every = (line.width + 1.5) * small;
                    let drift = ((f.wall * 0.42) as f32 % 4096.0 * small * on).rem_euclid(every);
                    let ink = Ink::new(f.theme.secondary).alpha(0.85 * shown).hollow(1.0);
                    let base = y + (way * (1.0 - come) - way * go) * small * 1.5 + line.cap * 0.5 * small;
                    let copies = (f.size.x * 1.15 / every).ceil() as usize + 2;
                    for k in 0..copies {
                        let x = mid.x - f.size.x * 0.575 + drift + (k as f32 - 1.0) * every;
                        c.scope(610_000 + ((l * 2 + row) * 64 + k) * 512);
                        c.word(&line, vec2(x, base), small, |_, _| Some(Pose::still(ink)));
                        c.scope(610_000 + ((l * 2 + row) * 64 + k) * 512 + 511);
                        star(c, vec2(x + every - small * 0.75, y + base - y - line.cap * 0.5 * small), small * 0.6, f.wall as f32 % 1000.0 * -on, Ink::new(f.theme.highlight).alpha(0.8 * shown));
                    }
                }
            });
        }
        c.with(about(slant), |c| {
            for i in lo..=hi {
                let (x, w) = strip[i - lo];
                let place = |along: f32| mid.x + (x + along - scroll) * dir;
                let left = place(0.0).min(place(w));
                // Between two lines, a star that rolls along.
                if i < hi && words[i + 1].line != words[i].line {
                    let at = vec2(place(w + 0.875 * em), mid.y);
                    c.scope(600_000 + i);
                    star(c, at, em * 0.62, (x - scroll) / (em * 0.9) * dir, Ink::new(f.theme.highlight));
                }
                if left > f.size.x * 1.1 || left + w < f.size.x * -0.1 {
                    continue;
                }
                let sw = &words[i];
                let past = 1.0 - 0.45 * smooth(f.since(sw.end + 0.25) / 0.9);
                let shaped = c.text.shape(f.font, &sw.text);
                let n = shaped.letters.len();
                let mut at = vec2(left, mid.y + shaped.cap * 0.5 * em);
                c.scope(620_000_000 + i);
                c.stay(i, f.since(sw.start));
                if let Some(ic) = icon(i) {
                    let (on, kick) = sung(f, sw, 0, n);
                    let pose = Pose {
                        scale: lerp(0.8, 1.0, on) * (1.0 + 0.14 * kick),
                        turn: 0.3 * kick * (hash(i, 641) - 0.5),
                        ..Pose::still(Ink::new(f.theme.secondary).alpha(lerp(0.45, past, on)))
                    };
                    c.icon(ic, vec2(place(em * 0.42), mid.y), em * 0.86, &pose);
                    at.x += if song.rtl { 0.0 } else { em };
                } else {
                    c.skip(1);
                }
                let full = if sw.emphasis { f.theme.highlight } else { f.theme.lyric };
                c.word(&shaped, at, em, |k, _| {
                    let (on, kick) = sung(f, sw, k, n);
                    // An outline until it is sung.
                    let ink = Ink::new(f.theme.secondary.mix(full, on)).alpha(lerp(0.8, past, on)).hollow(1.0 - on);
                    Some(Pose { shift: vec2(0.0, -0.07 * kick), turn: 0.09 * kick * (hash(i * 41 + k, 642) - 0.5), scale: 1.0 + 0.05 * kick, ..Pose::still(ink) })
                });
            }
        });
    });
}

fn star(c: &mut Canvas, at: Vec2, size: f32, turn: f32, ink: Ink) {
    c.icon(Icon { name: "star", struck: false }, at, size, &Pose { turn: turn % TAU, ..Pose::still(ink) });
}

/// One phrase as a solid block of type, about its own middle.
struct Block {
    size: Vec2,
    rows: Vec<Bar>,
}

struct Bar {
    base: f32,
    em: f32,
    width: f32,
    /// The word, its place from the left end of the row, and its width.
    words: Vec<(usize, Arc<Shaped>, f32, f32)>,
}

/// How far a word has shoved its way in: 0 to 1, and a little over before it settles.
fn shove(f: &Frame, word: usize) -> f32 {
    let (stiff, damp) = spring_of(word);
    spring(f.since(f.song.words[word].start - 0.1), stiff, damp)
}

/// How far it has shoved out what was in its way, which does not come back.
fn cleared(f: &Frame, word: usize) -> f32 {
    let (stiff, damp) = spring_of(word);
    let (slow, turn) = (damp * 0.5, (stiff - damp * damp * 0.25).sqrt());
    let across = (PI - (turn / slow).atan()) / turn;
    if f.since(f.song.words[word].start - 0.1) >= across { 1.0 } else { shove(f, word).clamp(0.0, 1.0) }
}

/// Stiffness and damping, a little different for every word.
fn spring_of(word: usize) -> (f32, f32) {
    (lerp(230.0, 310.0, hash(word, 656)), lerp(18.0, 23.0, hash(word, 657)))
}

/// `whole` if the first word is to take up its room at once.
fn block(f: &Frame, c: &mut Canvas, font: FontId, p: &Phrase, whole: bool) -> Block {
    let song = f.song;
    let words = &song.words;
    let all = p.words();
    let came = |i: usize| if whole && i == all.start { 1.0 } else { shove(f, i) };
    // How much a word is the one being sung.
    let lead = |i: usize| came(i) - if i + 1 < all.end { came(i + 1) } else { 0.75 * smooth(f.since(words[i].end) / 0.7) };
    let open: Vec<f32> = p.rows.iter().map(|r| came(r.start)).collect();
    let tall: Vec<f32> = (0..open.len())
        .map(|r| open[r] * 0.8 + (open[r] - open.get(r + 1).copied().unwrap_or(0.0)).max(0.0) * 0.55)
        .collect();
    let height = f.em * (1.25 + 0.95 * open.iter().sum::<f32>());
    let share = height / tall.iter().sum::<f32>().max(0.01);
    let room = (f.size.x * 0.68).min(f.em * 10.0);
    let slit = f.em * 0.14;
    let space = f.em * 0.2;
    let mut size = vec2(0.0, height);
    let mut y = -height * 0.5;
    let mut rows = Vec::with_capacity(p.rows.len());
    for (r, range) in p.rows.iter().enumerate() {
        let h = (tall[r] * share - slit).max(0.0);
        let top = y + slit * 0.5;
        y += tall[r] * share;
        if h < 1.0 {
            continue;
        }
        // Natural widths at this height, and how much of the row each word claims.
        let shaped: Vec<_> = range.clone().map(|i| c.text.shape(font, &bare(&words[i].text).to_uppercase())).collect();
        // The letters fill the row, with the signs that some have above or below them.
        let (over, under) = reach(&shaped);
        let em = h / (over + under).max(0.1);
        let claim: Vec<f32> = range.clone().zip(&shaped).map(|(i, s)| s.width * (0.5 * came(i) + 1.25 * lead(i)).max(0.0)).collect();
        let total = claim.iter().sum::<f32>().max(0.001);
        let natural: f32 = range.clone().zip(&shaped).map(|(i, s)| s.width * came(i) * em).sum();
        let gaps: f32 = range.clone().skip(1).map(|i| space * came(i)).sum();
        // As wide as it may be, but a short word does not turn into a bar.
        let most = natural * 2.6 + gaps;
        let width = room * most / (room.powi(3) + most.powi(3)).cbrt();
        let mut x = 0.0;
        let mut placed = Vec::with_capacity(shaped.len());
        for ((i, s), claim) in range.clone().zip(shaped).zip(claim) {
            if i > range.start {
                x += space * came(i);
            }
            let w = (width - gaps).max(1.0) * claim / total;
            placed.push((i, s, x, w));
            x += w;
        }
        if song.rtl || placed.iter().any(|w| w.1.rtl) {
            let mut places: Vec<_> = placed.iter().map(|(_, s, x, w)| (*x, *w, s.rtl)).collect();
            settle(&mut places, song.rtl);
            placed.iter_mut().zip(places).for_each(|(word, place)| word.2 = place.0);
        }
        size.x = size.x.max(width);
        rows.push(Bar { base: top + h - under * em, em, width, words: placed });
    }
    Block { size, rows }
}

/// Every phrase a block that is always full: a new word shoves the others narrow, the row
/// it is on squeezes the rest flat, and the next phrase flattens it all against a wall.
pub fn stretch(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let sans = c.text.font("sans");
    let font = if f.font == sans { c.text.font("condensed") } else { f.font };
    let begun = song.phrases.partition_point(|p| p.start - 0.1 <= f.t);
    // Whether a phrase comes right behind another, and pushes it out.
    let pushes = |id: usize| id > 0 && song.phrases.get(id).is_some_and(|p| p.start - song.phrases[id - 1].leave < 0.03);
    let first = song.phrases.partition_point(|p| p.leave + 0.45 < f.t).min(begun);
    let blocks: Vec<Block> = (first..begun).map(|id| block(f, c, font, &song.phrases[id], pushes(id) && id > first)).collect();

    // Where each block ends up. All of them together fill one frame, which every newcomer
    // divides into its own part and a part for what was there before.
    let mut maps: Vec<Affine2> = Vec::with_capacity(blocks.len());
    let mut frame = Vec2::ZERO;
    for (n, b) in blocks.iter().enumerate() {
        let id = first + n;
        let (mut own, mut whole) = (Affine2::IDENTITY, b.size);
        if n > 0 && pushes(id) {
            let word = song.phrases[id].words().start;
            let (e, old) = (shove(f, word), cleared(f, word));
            whole = frame.lerp(b.size, e);
            let from = hash(id, 650);
            // Across or up and down, and from which end.
            let (axis, side) = (if from < 0.6 { Vec2::X } else { Vec2::Y }, if (from * 10.0) as u32 % 2 == 0 { 1.0 } else { -1.0 });
            let slit = f.em * 0.16 * 4.0 * old * (1.0 - old);
            let squeeze = |of: Vec2, share: f32, end: f32| {
                let part = (whole * share - slit * 0.5).max(Vec2::ZERO);
                let across = whole / of.max(Vec2::ONE);
                let scale = axis * part / of.max(Vec2::ONE) + (Vec2::ONE - axis) * across;
                Affine2::from_scale_angle_translation(scale, 0.0, axis * end * (whole - part) * 0.5)
            };
            own = squeeze(b.size, e, side);
            let rest = squeeze(frame, 1.0 - old, -side);
            for m in &mut maps {
                *m = rest * *m;
            }
        }
        maps.push(own);
        frame = whole;
    }

    for (n, b) in blocks.iter().enumerate() {
        let id = first + n;
        let p = &song.phrases[id];
        let own = |k: usize| hash(id, 650 + k);
        let map = maps[n];
        if (map.matrix2.x_axis.x * b.size.x).min(map.matrix2.y_axis.y * b.size.y) < 1.0 {
            continue;
        }
        // With nobody behind, it snaps shut by itself: flat, to one side, or row past row.
        let side = if own(1) < 0.5 { -1.0 } else { 1.0 };
        let shut = if pushes(id + 1) { 0.0 } else { in_cubic(f.since(p.leave - 0.05) / 0.32) };
        let how = (own(2) * 3.0) as usize;
        let pushed = if n + 1 < blocks.len() && pushes(id + 1) { cleared(f, song.phrases[id + 1].words().start) } else { 0.0 };
        let fade = (1.0 - smooth((shut - 0.6) / 0.4)) * smooth((1.0 - pushed) / 0.2);
        if fade <= 0.0 {
            continue;
        }
        let flat = if how == 0 { vec2(1.0 + 0.25 * shut, 1.0 - 0.97 * shut) } else { Vec2::ONE };
        let place = Affine2::from_translation(f.center) * map * Affine2::from_scale(flat);
        let end = p.words().end;
        for (r, bar) in b.rows.iter().enumerate() {
            let way = if r % 2 == 0 { side } else { -side };
            let (narrow, slide, slant) = match how {
                1 => (1.0 - 0.95 * shut, side * bar.width * 0.5 * shut, -side * 0.4 * shut),
                2 => (1.0, way * f.em * 4.0 * shut, -way * 0.5 * smooth(shut * 2.0)),
                _ => (1.0, 0.0, 0.0),
            };
            for (i, s, x, width) in &bar.words {
                let sw = &song.words[*i];
                c.scope(630_000_000 + i);
                let sung = f.since(sw.start - 0.1);
                c.stay(*i, sung);
                let width = width * narrow;
                if width < 0.5 || sung <= 0.0 {
                    continue;
                }
                let next = if i + 1 < end { shove(f, i + 1) } else { pushed.max(0.6 * smooth(f.since(sw.end) / 0.7)) };
                let hot = (smooth(sung / 0.08) - next).clamp(0.0, 1.0);
                // A swell runs through the letters of a word that is held.
                let (count, long) = (s.letters.len() as f32, (sw.end - sw.start) as f32);
                let through = f.since(sw.start) / long.max(0.15) * (count + 1.0) - 1.0;
                let force = if s.joined { 0.0 } else { 0.7 * hot * smooth((long - 0.12) / 0.5) };
                let swell = |k: usize| force * (-((k as f32 - through) / 1.3).powi(2)).exp();
                let sum: f32 = s.letters.iter().enumerate().map(|(k, l)| l.w * (1.0 + swell(s.read(k)))).sum();
                let color = f.theme.secondary.mix(if sw.emphasis { f.theme.highlight } else { f.theme.lyric }, 0.42 + 0.58 * hot);
                let ink = Ink::new(color).alpha(smooth(sung / 0.05) * fade);
                let em = bar.em;
                let at = vec2(slide + (x - bar.width * 0.5) * narrow, bar.base);
                let mut edge = at.x;
                c.with(place, |c| {
                    c.word(s, at, em, |k, lx| {
                        let l = &s.letters[s.read(k)];
                        let w = width * l.w * (1.0 + swell(k)) / sum.max(0.001);
                        let wide = (w / (l.w * em).max(0.01)).clamp(0.01, 40.0);
                        let shift = (edge + w * 0.5 - (at.x + (lx + l.w * 0.5) * em)) / em;
                        edge += w;
                        let root = wide.sqrt();
                        Some(Pose { shift: vec2(shift, 0.0), scale: root, stretch: 1.0 / root - 1.0, skew: slant, ..Pose::still(ink) })
                    });
                });
            }
        }
    }
}

/// The phrase, and copies of it that repeat every move a moment later and further out.
pub fn echo(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    const COPIES: usize = 4;
    const LAG: f64 = 0.05;
    let begun = song.phrases.partition_point(|p| p.start - 0.1 <= f.t);
    for id in song.phrases.partition_point(|p| p.leave + 0.55 < f.t)..begun {
        let p = &song.phrases[id];
        let mood = Mood::of(id);
        let own = |k: usize| hash(id, 660 + k);
        let mut em = f.em * 1.3;
        for r in &p.rows {
            em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.7);
        }
        let height = em * 1.1;
        let rows: Vec<(Vec<Placed>, f32)> = p.rows.iter().map(|r| row(f, c.text, r.clone(), em, f.icons)).collect();
        let half = rows.iter().map(|r| r.1).fold(1.0, f32::max) * 0.5;
        // They fan out with every word, close up again, and burst apart at the end.
        let fan: f32 = p.words().map(|i| f.since(song.words[i].start - 0.04)).filter(|x| *x > 0.0).map(|x| (-x * 3.4).exp() * smooth(x / 0.1)).sum();
        let burst = smooth(f.since(p.leave - 0.24) / 0.42);
        let gap = em * (0.13 + 0.34 * fan.min(1.15) + 0.6 * burst);
        // Which way: up and down, tilting slowly.
        let way = Vec2::from_angle(PI * 0.5 + (own(0) - 0.5) * 1.1 + 0.22 * f.wave(0.41, id as f32));
        for copy in (0..=2 * COPIES).rev() {
            let k = copy.div_ceil(2);
            let side = if copy % 2 == 0 { 1.0 } else { -1.0 };
            let late = k as f64 * LAG;
            let far = k as f32 / COPIES as f32;
            let ripple = 0.09 * em * f.wave(1.9, k as f32 * -0.8 * side) * far;
            let off = way * side * k as f32 * gap + way.perp() * ripple;
            let main = k == 0;
            let tint = f.theme.highlight.mix(f.theme.secondary, far);
            let level = if main { 1.0 } else { 0.62 * (1.0 - 0.72 * far) };
            // The outermost copies see the end last.
            let go = f.since(p.leave - 0.21 + late);
            let body = mood.body(f.center, half, f.since(p.start + late), go) * Affine2::from_translation(off);
            c.with(body, |c| {
                for (n, (placed, full)) in rows.iter().enumerate() {
                    let mid = f.center.y + (n as f32 - (rows.len() as f32 - 1.0) * 0.5) * height;
                    let left = f.center.x - full * 0.5;
                    for w in placed {
                        let sw = &song.words[w.word];
                        let x = f.since(sw.start - 0.06 + late);
                        c.scope(640_000_000 + w.word * 16 + copy);
                        c.stay_behind(w.word, x, late);
                        if x <= 0.0 {
                            continue;
                        }
                        let step = stagger(sw, w.shaped.letters.len()) as f32;
                        let color = if !main { tint } else if sw.emphasis { f.theme.highlight } else { f.theme.lyric };
                        let look = |mut p: Pose, g: f32| {
                            p.ink = p.ink.paint(color).alpha(level).blur((p.ink.blur * 0.06 + g * 0.05) * em);
                            if !main {
                                p.ink = p.ink.hollow(1.0);
                                p.ink.shadow = 0.0;
                            }
                            p
                        };
                        if let Some((icon, ix)) = w.icon {
                            let mut q = mood.enter(w.word, 30, x);
                            let g = mood.leave(&mut q, w.word * 41, (ix + left - f.center.x) / half, go);
                            c.icon(icon, vec2(left + ix, mid), ICON * em, &look(q, g));
                        } else {
                            c.skip(1);
                        }
                        c.word(&w.shaped, vec2(left + w.text_x, mid + w.shaped.cap * 0.5 * em), em, |i, lx| {
                            let mut q = mood.enter(w.word, i, x - i as f32 * step);
                            let g = mood.leave(&mut q, w.word * 41 + i, (left + w.text_x + lx * em - f.center.x) / half, go);
                            Some(look(q, g))
                        });
                    }
                }
            });
        }
    }
}

/// Lines wound round a turning drum, the word being sung always at the front.
pub fn cylinder(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(first) = song.lines.first() else { return };
    let radius = (f.em * 5.0).min(f.size.x * 0.34);
    let round = radius * TAU;
    let begin = |l: usize| song.lines[l].start - 0.35;
    let now = song.lines.partition_point(|l| l.start - 0.35 <= f.t).max(1) - 1;
    let level: f32 = chase(now, |l| l as f32, |l| if l == 0 { 1.0 } else { spring(f.since(begin(l)), 85.0, 15.5) });
    let shown = smooth(f.since(first.start - 0.9) / 0.6) * (1.0 - smooth(f.since(song.end() + 2.5) / 0.8));
    if shown <= 0.0 {
        return;
    }
    struct Turned {
        /// Which way it faces: 0 is towards us.
        angle: f32,
        y: f32,
        em: f32,
        letter: usize,
        word: usize,
        copy: usize,
        alpha: f32,
    }
    let mut all: Vec<Turned> = Vec::with_capacity(300);
    for l in now.saturating_sub(3)..(now + 5).min(song.lines.len()) {
        let away = l as f32 - level;
        let alpha = shown * (1.0 - smooth((away.abs() - 0.2) / 3.0)).powf(1.4);
        if alpha <= 0.004 {
            continue;
        }
        let words = song.lines[l].words.clone();
        let big = f.em * 1.2;
        let (placed, full) = row(f, c.text, words, big, false);
        // At least once round, with a gap; short lines go round several times.
        let em = big * (round * 0.86 / full).min(1.0);
        let k = em / big;
        let every = round / (round / (full * k + em * 0.9)).floor().max(1.0);
        let copies = (round / every).round() as usize;
        let place = |w: &Placed| (w.x + w.width * 0.5) * k;
        let mut stops: Vec<(f64, f32)> = placed.iter().map(|w| (mark(&song.words[w.word]), place(w))).collect();
        // It is already turning when its line comes, and goes on after it, slowly.
        let (a, b) = (stops[0], stops[stops.len() - 1]);
        let on = em * if song.rtl { -2.6 } else { 2.6 };
        stops.insert(0, (a.0 - 2.4, a.1 - on));
        stops.push((b.0 + 4.0, b.1 + on));
        let scroll = glide(&stops, f.t).0;
        for (n, w) in placed.iter().enumerate() {
            for (i, letter) in w.shaped.letters.iter().enumerate() {
                let x = (placed[n].text_x + (letter.x + letter.w * 0.5) * big) * k - scroll;
                for copy in 0..copies {
                    let angle = ((x + copy as f32 * every) / radius + PI).rem_euclid(TAU) - PI;
                    all.push(Turned { angle, y: away * f.em * 1.42, em, letter: i, word: w.word, copy, alpha });
                }
            }
        }
    }
    // Seen from a little above, so the line at the front sits lower than the middle.
    let tilt = 0.3 + 0.07 * f.wave(0.31, 1.0);
    let view = Quat::from_rotation_z(-0.1 + 0.035 * f.wave(0.23, 0.0)) * Quat::from_rotation_x(tilt);
    let center = f.center - vec2(0.0, radius * tilt.sin() * 0.6);
    c.in_space(center, view, radius, |c| {
        // The far side first, through the gaps.
        for front in [false, true] {
            for t in all.iter().filter(|t| (t.angle.cos() > 0.0) == front) {
                let sw = &song.words[t.word];
                let shaped = c.text.shape(f.font, &sw.text);
                let letter = &shaped.letters[t.letter];
                let (on, kick) = sung(f, sw, shaped.read(t.letter), shaped.letters.len());
                let facing = t.angle.cos();
                let main = t.copy == 0 && t.angle.abs() < 1.7;
                let on = if main { on } else { 0.0 };
                let light = if front { lerp(0.3, 1.0, smooth(facing * 1.3)) } else { 0.2 + 0.12 * -facing };
                let color = f.theme.secondary.mix(if sw.emphasis { f.theme.highlight } else { f.theme.lyric }, on);
                let ink = Ink::new(color).alpha(t.alpha * light * lerp(0.6, 1.0, on));
                // Sung letters jump off the drum.
                let out = radius + if main { t.em * (0.05 * on + 0.22 * kick) } else { 0.0 };
                let by = vec3(out * t.angle.sin(), t.y, radius - out * facing);
                c.scope(650_000_000 + (t.word * 32 + t.copy.min(31)) * 64 + t.letter.min(63));
                c.placed(center, Quat::from_rotation_y(-t.angle), by - vec3(0.0, 0.0, radius), |c| {
                    let em = t.em;
                    let at = center + vec2(-letter.w * 0.5, shaped.cap * 0.5) * em;
                    for (shape, d) in &letter.glyphs {
                        c.shape(*shape, at + *d * em, center, em, &Pose::still(ink));
                    }
                });
            }
        }
    });
}

/// Large lines that rise from behind an edge and leave over it, above a rule with the
/// number of the line and how far the song has come.
pub fn reveal(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let sans = c.text.font("sans");
    let font = if f.font == sans { c.text.font("serif") } else { f.font };
    let f = &Frame { font, song: f.song, ..*f };
    let Some(first) = song.lines.first() else { return };
    let room = (f.size.x * 0.64).min(f.em * 11.0);
    let left = f.center.x - room * 0.5;
    let begun = song.phrases.partition_point(|p| p.start - 0.2 <= f.t);
    let mut spots = Vec::new();
    for id in song.phrases.partition_point(|p| p.leave + 1.2 < f.t)..begun {
        let p = &song.phrases[id];
        let own = |k: usize| hash(id, 670 + k);
        let side = if own(0) < 0.5 { -1.0 } else { 1.0 };
        let mut em = f.em * 1.62;
        for r in &p.rows {
            em = fit(f, c.text, r.clone(), em, f.icons, room);
        }
        // Room for all that the letters have above and below them.
        let words = c.text.line(font, &song.words[p.words()].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
        let (top, low) = (words.top.max(0.87) + 0.03, words.low.max(0.27) + 0.03);
        let height = em * (top + low - 0.03).max(1.06);
        let rows = p.rows.len();
        // Some phrases step to the right row by row, as a poem would.
        let step = if own(1) < 0.4 { em * 0.55 } else { 0.0 };
        // The next phrase pushes it out from the left, where that one begins. Otherwise it
        // may go from either end.
        let pushed = song.phrases.get(id + 1).is_some_and(|n| n.start - p.leave < 0.03);
        let backwards = if pushed { song.rtl } else { side < 0.0 };
        for (n, r) in p.rows.iter().enumerate() {
            let (words, full) = row(f, c.text, r.clone(), em, f.icons);
            // The last row stands above the rule.
            let base = f.center.y + f.em * 0.42 - (rows - 1 - n) as f32 * height;
            let x0 = (step * n as f32).min(room - full);
            let x0 = left + if song.rtl { room - full - x0 } else { x0 };
            spots.extend(words.iter().map(|w| (w.word, vec2(x0 + w.x + w.width * 0.5, base - em * 0.3))));
            let rest = |x: f32| if x <= 0.0 { 1.0 } else { (-x * 8.5).exp() * (1.0 + x * 2.0) };
            let going = f.since(p.leave - 0.2) - n as f32 * 0.03;
            c.cut(base - em * top, base + em * low, |c| {
                for w in &words {
                    let sw = &song.words[w.word];
                    let x = f.since(sw.start - 0.17);
                    c.scope(660_000_000 + w.word);
                    c.stay(w.word, x);
                    if x <= 0.0 {
                        continue;
                    }
                    let rise = |x: f32, k: usize, along: f32, ink: Ink| {
                        // From below, turning upright; away over the top, leaning.
                        let come = rest(x);
                        let g = 1.0 - rest(going - 0.09 * if backwards { 1.0 - along } else { along });
                        Pose {
                            shift: vec2(-0.05 * side * come, (top + low + 0.05) * (come - g)),
                            turn: 0.2 * side * come * lerp(0.6, 1.4, hash(w.word * 41 + k, 675)),
                            skew: side * (0.34 * (g * 1.6).min(1.0) - 0.25 * come),
                            ..Pose::still(ink)
                        }
                    };
                    let letters = w.shaped.letters.len();
                    let step = stagger(sw, letters) as f32 * 0.9;
                    if let Some((icon, ix)) = w.icon {
                        let ink = Ink::new(f.theme.secondary);
                        c.icon(icon, vec2(x0 + ix, base - em * 0.33), ICON * em * 0.86, &rise(x, 40, ix / full, ink));
                    } else {
                        c.skip(1);
                    }
                    let color = if sw.emphasis { f.theme.highlight } else { f.theme.lyric };
                    c.word(&w.shaped, vec2(x0 + w.text_x, base), em, |k, lx| {
                        Some(rise(x - k as f32 * step, k, (w.text_x + lx * em) / full, Ink::new(color)))
                    });
                }
            });
        }
    }

    follow(f, c, 0.2, 0.12, 0.3, &spots);

    // The rule, drawn as the song begins.
    let start = (first.start - 1.2).max(0.1);
    let y = f.center.y + f.em * 1.55;
    let drawn = in_out(f.since(start) / 1.1);
    let gone = in_out(f.since(song.end() + 2.0) / 0.9);
    if drawn <= 0.0 || gone >= 1.0 {
        return;
    }
    let (a, b) = (left + room * gone, left + room * drawn);
    let thin = (f.em * 0.012).max(1.0);
    c.scope(670_000);
    c.line(vec2(a, y), vec2(b, y), thin, f.theme.secondary.a(0.55));
    let through = (f.t / song.finale().max(1.0)).clamp(0.0, 1.0) as f32;
    c.line(vec2(a, y), vec2((left + room * through).clamp(a, b), y), thin * 2.0, f.theme.lyric.a(0.95));
    let small = f.em * 0.27;
    let medium = c.text.font("sans-medium");
    let there = smooth((drawn - 0.5) * 2.0) * (1.0 - smooth(gone * 2.0));
    let base = y + small * 1.75;
    let now = song.lines.partition_point(|l| l.start - 0.2 <= f.t);
    let quiet = Ink::new(f.theme.lyric).alpha(0.62 * there);
    // The number rolls over as the line changes.
    c.cut(base - small * 1.0, base + small * 0.35, |c| {
        for l in now.saturating_sub(2)..=now {
            let come = if l == 0 { 1.0 } else { out_expo(f.since(song.lines[l - 1].start - 0.2) / 0.5) };
            let go = if l < now { out_expo(f.since(song.lines[l].start - 0.2) / 0.5) } else { 0.0 };
            if go < 1.0 {
                c.scope(671_000 + l);
                c.label(medium, &format!("{l:02}"), vec2(left, base + (1.0 - come - go) * small * 1.4), small, 0.0, quiet);
            }
        }
    });
    c.scope(670_001);
    let far = c.measure(medium, "000") * small;
    c.label(medium, &format!("/ {:02}", song.lines.len()), vec2(left + far, base), small, 0.0, quiet.alpha(0.6));
    c.scope(670_002);
    let name = if song.artist.is_empty() { song.title.clone() } else { format!("{} \u{2014} {}", song.title, song.artist) };
    c.label(medium, &name, vec2(left + room, base), small, 1.0, quiet);
}
