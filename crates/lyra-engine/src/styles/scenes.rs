//! Styles where the words draw something as they arrive.

use super::*;
use crate::canvas::RectLook;
use glam::Affine2;
use std::f32::consts::TAU;

pub fn codestyle(f: &Frame, c: &mut Canvas) {
    code(f, c, false)
}
pub fn codestyle_visual(f: &Frame, c: &mut Canvas) {
    code(f, c, true)
}

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Key,
    Name,
    Text,
    Mark,
}

/// Part of a statement.
#[derive(Clone, Copy)]
struct Piece<'a> {
    text: &'a str,
    tok: Tok,
    /// When it is typed.
    at: f64,
    word: Option<usize>,
    space: bool,
}

impl<'a> Piece<'a> {
    fn mark(text: &'a str, tok: Tok, at: f64) -> Self {
        Piece { text, tok, at, word: None, space: false }
    }

    fn sung(song: &'a Song, i: usize, tok: Tok, space: bool) -> Self {
        let w = &song.words[i];
        Piece { text: &w.text, tok, at: w.start, word: Some(i), space }
    }

    /// Names in code have no commas or capitals.
    fn spell(&self, out: &mut String) {
        out.clear();
        if self.word.is_some() && self.tok == Tok::Name {
            // Signs that belong to a letter stay with it.
            let sign = |c: char| matches!(c as u32, 0x300..=0x36f | 0x900..=0x963 | 0x971..=0xdff | 0xe31..=0xe4e | 0x200c | 0x200d);
            out.extend(self.text.chars().filter(|&c| c.is_alphanumeric() || sign(c)).flat_map(char::to_lowercase));
            if out.is_empty() {
                out.push('_');
            }
        } else {
            out.push_str(self.text);
        }
    }
}

/// A piece on its line: how far its icon has popped up, and, in pixels, where it is and
/// where the caret goes from there once the space after it is typed.
struct Typed {
    shaped: Arc<Shaped>,
    pop: f32,
    x: f32,
    wide: f32,
    next: f32,
}

/// A line of the song as a line of code.
fn statement<'a>(song: &'a Song, l: usize, out: &mut Vec<Piece<'a>>) {
    out.clear();
    let line = &song.lines[l];
    let words = line.words.clone();
    let (first, count) = (words.start, words.len());
    let say = |i: usize| song.words[i].start;
    let (pre, end) = (line.start - 0.22, line.end + 0.05);
    let quote = |out: &mut Vec<Piece<'a>>, range: Range<usize>| {
        out.push(Piece::mark("\"", Tok::Text, say(range.start) - 0.05));
        for i in range.clone() {
            out.push(Piece::sung(song, i, Tok::Text, song.words[i].space_after && i + 1 < range.end));
        }
        out.push(Piece::mark("\"", Tok::Text, song.words[range.end - 1].end));
    };
    match l % 4 {
        0 | 1 if count > 2 => {
            let (open, mid, close) = if l % 4 == 0 { ("fn ", "(", ") {") } else { ("let ", " = ", ";") };
            out.push(Piece::mark(open, Tok::Key, pre));
            out.push(Piece::sung(song, first, Tok::Name, false));
            out.push(Piece::mark(mid, Tok::Mark, say(first + 1) - 0.05));
            quote(out, first + 1..words.end);
            out.push(Piece::mark(close, Tok::Mark, end));
        }
        3 => {
            out.push(Piece::mark("} ", Tok::Mark, pre));
            out.push(Piece::mark("// ", Tok::Key, pre + 0.06));
            out.extend(words.map(|i| Piece::sung(song, i, Tok::Key, true)));
        }
        _ => {
            out.push(Piece::mark("sing", Tok::Name, pre));
            out.push(Piece::mark("(", Tok::Mark, pre + 0.1));
            quote(out, words);
            out.push(Piece::mark(");", Tok::Mark, end));
        }
    }
}

/// The song typed out as a program.
fn code(f: &Frame, c: &mut Canvas, icons: bool) {
    let song = f.song;
    // Before the first line, the title is typed as a comment.
    let head = song.intro(4.5).is_some() as usize * 2;
    let begin = |l: usize| match l {
        0 | 1 if l < head => 0.4 + l as f64 * (0.3 + song.title.chars().count() as f64 * 0.045),
        l => song.lines[l - head].start - 0.3,
    };
    let Some(now) = (song.lines.partition_point(|l| l.start - 0.3 <= f.t) + (0..head).filter(|&h| begin(h) <= f.t).count()).checked_sub(1)
    else {
        return;
    };
    let mono = c.text.font("mono");
    let em = f.em * 0.47;
    let cell = c.text.shape(mono, "m").width;
    let adv = cell * em;
    let height = em * 1.75;
    let cols = 46.0f32;
    let left = f.center.x - adv * cols * 0.5;
    let scroll = 1.0 - in_out(f.since(begin(now)) / 0.35);

    let depth = |l: usize| if l < head { 0 } else { [0, 1, 1, 0][(l - head) % 4] };
    let color = |t: Tok| match t {
        Tok::Key => f.theme.secondary,
        Tok::Name => f.theme.highlight.mix(Rgb::WHITE, 0.45),
        Tok::Text => f.theme.lyric,
        Tok::Mark => f.theme.lyric.mix(Rgb(0.5, 0.5, 0.5), 0.7),
    };
    let red = Rgb::hex(0xff3b46);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut typed: Vec<Typed> = Vec::new();
    let mut spelt = String::new();
    let mut caret: Option<Vec2> = None;
    let mut busy = 0.0f32;
    let mut spots = Vec::new();
    for l in now.saturating_sub(7)..=now {
        // How many lines back it is, on its way there while the page scrolls.
        let back = ((now - l) as f32 - scroll).max(0.0);
        let y = f.center.y + (1.2 - (now - l) as f32 + scroll) * height;
        let fade = 1.0 - 0.28 * smooth(back) - 0.15 * (back - 1.0).max(0.0);
        if fade <= 0.0 {
            continue;
        }
        if l < head {
            pieces.clear();
            pieces.push(Piece::mark(["// ", "// by "][l], Tok::Key, begin(l)));
            let mut at = begin(l) + 0.12;
            for word in [&song.title, &song.artist][l].split_whitespace() {
                pieces.push(Piece { space: true, ..Piece::mark(word, Tok::Key, at) });
                at += (word.chars().count() + 1) as f64 * 0.045;
            }
        } else {
            statement(song, l - head, &mut pieces);
        }
        let icon_of = |p: &Piece| p.word.filter(|_| icons && f.icons).and_then(|w| song.words[w].icon);
        // Long lines shrink rather than wrap.
        let mut wide = cell * (5 + depth(l) * 2) as f32;
        typed.clear();
        for (n, p) in pieces.iter().enumerate() {
            p.spell(&mut spelt);
            let shaped = c.text.shape(mono, &spelt);
            let icon = icon_of(p).is_some();
            wide += shaped.width + cell * (p.space as u8 + 2 * icon as u8) as f32;
            let pop = if icon { spring(f.since(p.at), 240.0, lerp(12.0, 18.0, hash(l, n))) } else { 0.0 };
            typed.push(Typed { shaped, pop, x: 0.0, wide: 0.0, next: 0.0 });
        }
        let squeeze = (cols * 0.96 * cell / wide).min(1.0);
        let (e, a) = (em * squeeze, adv * squeeze);
        let room = |t: &Typed| e * 1.25 * smooth(t.pop);
        let start = left + adv * 4.0 + depth(l) as f32 * 2.0 * a;
        let mut x = start;
        for (p, t) in pieces.iter().zip(&mut typed) {
            t.x = x;
            t.wide = room(t) + t.shaped.width * e;
            x += t.wide + if p.space { a } else { 0.0 };
            t.next = x;
        }
        // Words that are read from right to left are laid out that way too.
        for run in typed.chunk_by_mut(|a, b| a.shaped.rtl && b.shaped.rtl).filter(|run| run[0].shaped.rtl) {
            let (count, from, last) = (run.len(), run[0].x, &run[run.len() - 1]);
            let ends = from + last.x + last.wide;
            for (i, t) in run.iter_mut().enumerate() {
                t.x = ends - t.x - t.wide;
                // What follows them stands on their right again.
                t.next = if i + 1 < count { ends - t.next } else { t.next };
            }
        }
        c.scope(l * 1000);
        let gutter = Ink::new(f.theme.secondary).alpha(fade * 0.45 * smooth(f.since(begin(l)) / 0.2));
        for (place, unit) in [100, 10, 1].into_iter().enumerate().filter(|(_, unit)| l + 1 >= *unit) {
            let d = (l + 1) / unit % 10;
            let digit = c.text.shape(mono, &"0123456789"[d..d + 1]);
            c.word(&digit, vec2(left + place as f32 * adv * 0.8, y), em * 0.8, |_, _| Some(Pose::still(gutter)));
        }
        // The caret glides after what is typed instead of hopping from letter to letter.
        let mut cursor = start;
        for (n, (p, t)) in pieces.iter().zip(&typed).enumerate() {
            let (s, rtl) = (&t.shaped, t.shaped.rtl);
            if let Some(w) = p.word.filter(|w| close_by(f, *w)) {
                // Only along the line: the page scrolls by itself.
                spots.push((w, vec2(t.x + t.wide * 0.5, f.center.y)));
            }
            // From the end where the typing starts, `d` along.
            let along = |d: f32| if rtl { t.x + t.wide - d } else { t.x + d };
            c.scope(l * 1000 + n * 40 + 10);
            if let Some(icon) = icon_of(p) {
                if t.pop > 0.0 {
                    let pose = Pose { scale: t.pop, turn: (1.0 - t.pop) * 0.6, ..Pose::still(Ink::new(f.theme.secondary).alpha(fade)) };
                    c.icon(icon, vec2(along(e * 0.55), y - e * 0.34), e * 1.05, &pose);
                    cursor = lerp(cursor, along(room(t)), smooth(t.pop));
                } else {
                    c.skip(1);
                }
            }
            let count = s.letters.len();
            let strokes = count + p.space as usize;
            let step = match p.word {
                Some(w) => ((song.words[w].end - song.words[w].start) * 0.7 / strokes as f64).min(0.05),
                None if l < head => 0.045,
                None => 0.02,
            };
            // Nobody types like a metronome.
            let age = |i: usize| f.since(p.at + (i as f64 + 0.7 * hash(l * 131 + n * 17 + i, 960) as f64) * step);
            let mut done = room(t);
            for i in 0..strokes {
                done += if i < count { s.letters[s.read(i)].w * e } else { 0.0 };
                let to = if i < count { along(done) } else { t.next };
                let age = age(i);
                if age >= -0.05 {
                    cursor = lerp(cursor, to, smooth((age + 0.05) / 0.06));
                    busy = busy.max(smooth((age + 0.05) / 0.04) * (1.0 - smooth((age - 0.4) / 0.12)));
                }
            }
            c.word(s, vec2(if rtl { t.x } else { along(room(t)) }, y), e, |k, _| {
                let age = age(k);
                let hot = (-age * 5.0).exp();
                let ink = Ink::new(color(p.tok).mix(Rgb::WHITE, hot * 0.6)).alpha(fade * smooth((age + 0.003) / 0.04));
                (age >= 0.0).then(|| Pose::still(ink))
            });
        }
        let here = vec2(cursor + e * 0.09, y - e * 0.36);
        if l == now {
            // Down to the new line from the end of the last.
            let at = caret.map_or(here, |old| old.lerp(here, in_out(f.since(begin(now)) / 0.16)));
            let blink = (f.wall * 1.1).fract() as f32;
            let blink = smooth(blink / 0.12) * (1.0 - smooth((blink - 0.52) / 0.12));
            let on = busy.max(blink) * smooth(f.since(begin(0)) / 0.1);
            c.scope(usize::MAX - 20);
            c.rect(at, vec2(e * 0.055, e * 0.62), RectLook::fill(red.a(on)).radius(e * 0.03));
            c.rect(at, vec2(e * 0.055, e * 0.62), RectLook::fill(red.a(0.35 * on)).radius(e * 0.1).feather(e * 0.3));
        }
        caret = Some(here);
    }
    follow(f, c, 0.2, 0.13, 0.36, &spots);
}

/// The first `t` of a curve.
pub fn part([a, b, c]: [Vec2; 3], t: f32) -> [Vec2; 3] {
    let (ab, bc) = (a.lerp(b, t), b.lerp(c, t));
    [a, ab, ab.lerp(bc, t)]
}

/// A branch grows across the screen, and each word lights a node on it.
pub fn branches(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.35 <= f.t).checked_sub(1) else { return };
    let em = f.em * 0.8;
    let height = |i: usize| ((i as f32 * 1.9).sin() * 0.7 + (hash(i, 11) - 0.5) * 1.5) * em;
    let width = |c: &mut Canvas, i: usize| c.text.shape(f.font, &song.words[i].text).width;
    let free = |c: &mut Canvas, i: usize| {
        let new_line = i > 0 && song.words[i].line != song.words[i - 1].line;
        width(c, i) * 0.62 + if new_line { 2.2 } else { lerp(1.15, 1.6, hash(i, 10)) }
    };
    let step = |c: &mut Canvas, i: usize| {
        let mut step = free(c, i);
        // Words on the same side of the branch do not run into each other.
        for back in 1..=2.min(i) {
            if (height(i) > 0.0) == (height(i - back) > 0.0) {
                let apart = (width(c, i) + width(c, i - back)) * 0.5 + 0.35;
                step = step.max(apart - if back == 2 { free(c, i - 1) } else { 0.0 });
            }
        }
        step * em
    };
    let lo = now.saturating_sub(11);
    let mut nodes = Vec::with_capacity(12);
    nodes.push(vec2(0.0, height(lo)));
    for i in lo + 1..=now {
        let x = nodes[i - lo - 1].x + step(c, i);
        nodes.push(vec2(x, height(i)));
    }
    let grow = |i: usize| in_out_sine(f.since(song.words[i].start - 0.35) / lerp(0.34, 0.44, hash(i, 12)));
    // The camera follows the tip, and is still catching up from the words before.
    let mut cam = nodes[0] * vec2(1.0, 0.3);
    for i in lo + 1..=now {
        cam = cam.lerp(nodes[i - lo] * vec2(1.0, 0.3), in_out_sine(f.since(song.words[i].start - 0.42) / 0.75));
    }
    // It comes a little closer while a note is held, and backs away for the next one.
    let held = (0..3).filter_map(|k| now.checked_sub(k)).map(|i| {
        let x = f.since(song.words[i].start);
        smooth(x / 0.9) * (1.0 - smooth(f.since(song.words[i].end + 0.1) / 0.6))
    });
    let zoom = 1.0 + 0.045 * held.sum::<f32>().min(1.0) + 0.02 * f.wave(0.37, 0.0);
    let old = c.xf;
    c.xf = old
        * Affine2::from_translation(f.center)
        * Affine2::from_scale_angle_translation(Vec2::splat(zoom), 0.014 * f.wave(0.29, 1.0), Vec2::ZERO)
        * Affine2::from_translation(-f.center);

    // In a long silence it steps back, and comes forward again for the next word.
    let still = |quiet: f64| smooth((quiet - 3.0) as f32);
    let woken = 1.0 - smooth(f.since(song.words[now].start - 0.35) / 0.4);
    let before = now.checked_sub(1).map_or(0.0, |p| still(song.words[now].start - 0.35 - song.words[p].end));
    let hush = 1.0 - 0.6 * still(f.t - song.words[now].end).max(before * woken);
    let shift = vec2(f.center.x + f.size.x * 0.12 - cam.x, f.center.y - cam.y);
    let seen = |x: f32| {
        smooth((x - f.size.x * 0.03) / (f.size.x * 0.2)) * (1.0 - smooth((x - f.size.x * 0.86) / (f.size.x * 0.12))) * hush
    };
    let bark = f.theme.secondary;
    // Thin where it is young.
    let thick = |i: usize| em * lerp(0.035, 0.078, smooth(f.since(song.words[i].start) / 5.0));
    for i in lo + 1..=now {
        let (a, b) = (nodes[i - lo - 1] + shift, nodes[i - lo] + shift);
        let g = grow(i);
        // Each node has a slope of its own, which the pieces on both sides share.
        let slope = |i: usize| vec2(1.0, (hash(i, 14) - 0.5) * 0.7);
        let bend = (b.x - a.x) * lerp(0.22, 0.32, hash(i, 13));
        let (p, q) = (a + slope(i - 1) * bend, b - slope(i) * bend);
        let mid = (p + q) * 0.5;
        let halves = [[a, p, mid], [mid, q, b]];
        let along = |t: f32| if t < 0.5 { part(halves[0], t * 2.0)[2] } else { part(halves[1], t * 2.0 - 1.0)[2] };
        c.scope(100_000 + i * 32);
        for (k, h) in halves.into_iter().enumerate() {
            let g = sat(g * 2.0 - k as f32);
            if g > 0.0 {
                let [p, q, r] = part(h, g);
                let w = [k as f32 * 0.5, k as f32 * 0.5 + g * 0.5].map(|t| lerp(thick(i - 1), thick(i), t));
                c.curve([p, q, r], w, [p, r].map(|p| bark.a(0.85 * seen(p.x))), 0.0);
            } else {
                c.skip(1);
            }
        }
        // Twigs, each with a leaf that opens after the words have passed.
        for k in 0..2 {
            let t = lerp(0.24, 0.78, (k as f32 + hash(i, k + 40)) * 0.5);
            let s = out_cubic((g - t) / 0.4);
            if s <= 0.0 {
                c.skip(3);
                continue;
            }
            let p = along(t);
            let side = if (i + k) % 2 == 0 { -1.0 } else { 1.0 };
            let sway = 0.07 * f.wave(1.1, i as f32 + k as f32) + 0.03 * f.wave(2.3, i as f32 * 2.0);
            let a = side * lerp(0.7, 1.25, hash(i, k + 60)) + sway;
            let long = em * lerp(0.42, 0.8, hash(i, k + 80)) * s;
            let q = p + Vec2::from_angle(a) * long;
            let by = p + Vec2::from_angle(a + side * 0.45) * long * 0.55;
            let alpha = seen(q.x);
            c.curve([p, by, q], [em * 0.036, em * 0.018], [bark.a(0.6 * alpha); 2], 0.0);
            if hash(i, k + 95) < 0.66 {
                let open = out_back(f.since(song.words[i].start + 0.2 + 0.5 * hash(i, k + 90) as f64) / 0.7, 1.4).max(0.0);
                let way = Vec2::from_angle(a - side * 0.4 + sway * 2.0) * em * lerp(0.3, 0.46, hash(i, k + 97)) * open;
                let leaf = f.theme.lyric.mix(bark, 0.45).a(0.85 * alpha);
                c.leaf([q, q + way * 0.5 + way.perp() * side * 0.16, q + way], em * 0.15 * open, leaf);
                c.skip(1);
            } else {
                c.skip(1);
                c.dot(q, em * 0.055 * s, f.theme.lyric.a(0.75 * alpha));
            }
        }
    }
    for i in lo..=now {
        let p = nodes[i - lo] + shift;
        let sw = &song.words[i];
        let own = |k: usize| hash(i, 970 + k);
        let x = f.since(sw.start - 0.04);
        if x <= 0.0 {
            continue;
        }
        let alpha = seen(p.x);
        let s = spring(x, 300.0, 16.0);
        let flash = (-x * 3.0).exp();
        c.scope(200_000 + i);
        c.halo(p, em * 1.2 * (0.6 + flash), f.theme.highlight.a(0.5 * alpha * (0.35 + flash) * smooth(x / 0.05)));
        let ring = RectLook::fill(f.theme.highlight.a(0.7 * alpha * smooth(x / 0.05) * (1.0 - smooth(x / 0.6)))).radius(em * 2.0).border(em * 0.035);
        c.rect(p, Vec2::splat(em * (0.1 + 0.83 * out_cubic(x / 0.6))), ring);
        // The word that matters most turns into a flower.
        if sw.emphasis {
            let open = out_back((x - 0.2) / 0.8, 1.2).max(0.0);
            for k in 0..6 {
                let d = Vec2::from_angle(k as f32 / 6.0 * TAU + own(0) + 0.12 * f.wave(0.7, i as f32)) * em * open;
                let petal = f.theme.lyric.mix(f.theme.highlight, 0.3).a(0.9 * alpha);
                c.leaf([p + d * 0.06, p + d * 0.24, p + d * 0.42], em * 0.2 * open, petal);
            }
        }
        c.dot(p, em * 0.135 * s, f.theme.highlight.mix(Rgb::WHITE, flash * 0.7).a(alpha));
        let below = nodes[i - lo].y > 0.0;
        let shaped = c.text.shape(f.font, &sw.text);
        let gap = if sw.emphasis { 0.2 } else { 0.0 };
        let y = if below { p.y + em * (0.5 + gap + shaped.cap) } else { p.y - em * (0.46 + gap) };
        // Words lose their colour, and tip over, as they are left behind.
        let behind = (cam.x + f.size.x * 0.05 - nodes[i - lo].x) / (f.size.x * 0.5);
        let color = f.theme.secondary.mix(f.theme.lyric, 0.45 + 0.55 * (1.0 - smooth(behind)));
        let tip = Pose {
            turn: (own(1) - 0.5) * 0.24 * smooth(behind - 0.1),
            skew: (own(2) - 0.5) * 0.5 * smooth(behind - 0.1),
            ..Pose::still(Ink::new(color))
        };
        let step = stagger(sw, shaped.letters.len());
        let mood = Mood::of(i);
        c.posed(&tip, p, em, |c| {
            c.scope(300_000 + i);
            c.stay(i, x);
            if let Some(icon) = sw.icon.filter(|_| f.icons) {
                let iy = if below { y + em * 0.72 } else { y - (shaped.cap + 0.6) * em };
                let s = spring(x - 0.06, lerp(200.0, 280.0, own(3)), lerp(12.0, 17.0, own(4)));
                let pose = Pose { scale: s, turn: (1.0 - s) * (own(5) - 0.5) * 1.6, ..Pose::still(Ink::new(f.theme.secondary).alpha(alpha)) };
                c.icon(icon, vec2(p.x, iy), em * 0.8, &pose);
            } else {
                c.skip(1);
            }
            c.word(&shaped, vec2(p.x - shaped.width * em * 0.5, y), em, |k, _| {
                let mut q = mood.enter(i, k, x - (k as f64 * step) as f32);
                // Out of the node, whichever side that is.
                q.shift.y = q.shift.y.abs() * if below { -0.7 } else { 0.7 };
                q.ink = q.ink.paint(color).alpha(alpha).blur(q.ink.blur * em * 0.06);
                Some(q)
            });
        });
    }
    c.xf = old;
}

/// Each line traced across the sky, star by star.
pub fn constellation(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let em = f.em * 0.76;
    // Where star `k` of phrase `id` stands. An old constellation recedes, and the sky carries it round.
    let gone = |id: usize| smooth(f.since(song.phrases[id].leave - 0.36) / 0.44);
    let place = |id: usize, k: usize| {
        let (count, out) = (song.phrases[id].words().len(), gone(id));
        let own = |k: usize| hash(id, 980 + k);
        let span = (f.size.x * 0.74).min(em * 3.1 * count as f32);
        let lean = (hash(id, 8) - 0.5) * 0.12 + 0.012 * f.wave(0.5, 0.0) + (own(0) - 0.5) * 0.3 * out * out;
        let away = vec2((own(1) - 0.5) * 1.6, lerp(-1.2, 0.5, own(2))) * em * out;
        let far = 1.0 - out * lerp(0.1, 0.24, own(3));
        let t = if count > 1 { k as f32 / (count - 1) as f32 - 0.5 } else { 0.0 } * if song.rtl { -1.0 } else { 1.0 };
        let zig = if k % 2 == 0 { -1.0 } else { 1.0 };
        let up = zig * (0.55 + 0.75 * hash(id * 13 + k, 6)) * em * 1.35;
        let q = Vec2::from_angle(lean).rotate(vec2(t * span, up + (t * 3.0 + id as f32).sin() * em * 0.8));
        f.center + q * far + away
    };
    let next = song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    let ahead = song.phrases.partition_point(|p| p.start - 0.6 <= f.t);
    let spots: Vec<(usize, Vec2)> = (next.saturating_sub(4)..ahead)
        .flat_map(|id| song.phrases[id].words().enumerate().map(move |(k, i)| (id, k, i)))
        .map(|(id, k, i)| (i, place(id, k)))
        .collect();
    follow(f, c, 0.45, 0.13, 0.28, &spots);
    for i in 0..90 {
        let deep = 0.3 + 0.7 * hash(i, 3);
        // The sky turns, slowly. Stars set on one side and rise on the other.
        let drift = (f.wall * (f.em * 0.03 * deep) as f64 / f.size.x as f64).fract() as f32;
        let across = (hash(i, 1) + drift).fract();
        // The deeper it is in the sky, the less it moves when the camera does.
        let p = c.afar(vec2(across, hash(i, 2)) * f.size, 0.1 + 0.5 * deep * deep);
        let twinkle = 0.55 + 0.45 * f.wave(0.6 + 1.6 * hash(i, 4) as f64, i as f32);
        let edge = smooth(across / 0.05) * smooth((1.0 - across) / 0.05);
        c.scope(700_000 + i);
        c.dot(p, f.em * 0.016 * (1.0 + 1.3 * deep), f.theme.lyric.mix(Rgb::WHITE, 0.5).a(0.5 * deep * twinkle * edge));
    }
    // Now and then one falls.
    let turn = (f.wall / 9.0).floor();
    let n = turn as usize % 100_000;
    let x = ((f.wall / 9.0 - turn) * 9.0) as f32 - 7.0 * hash(n, 31);
    if (0.0..0.9).contains(&x) {
        let from = vec2(lerp(0.1, 0.7, hash(n, 32)), lerp(0.05, 0.4, hash(n, 33))) * f.size;
        let way = Vec2::from_angle(lerp(0.2, 0.7, hash(n, 34))) * if hash(n, 35) < 0.5 { vec2(-1.0, 1.0) } else { Vec2::ONE };
        let head = from + way * f.em * 9.0 * out_cubic(x / 0.9);
        let tail = from + way * f.em * 9.0 * out_cubic((x - 0.16) / 0.9);
        let light = Rgb::WHITE.a(0.8 * smooth(x / 0.1) * (1.0 - smooth((x - 0.45) / 0.45)));
        c.scope(690_000);
        c.curve([tail, (tail + head) * 0.5, head], [0.0, f.em * 0.03], [Rgb::WHITE.a(0.0), light], 0.0);
    }
    for id in next.saturating_sub(2)..next {
        let p = &song.phrases[id];
        let out = gone(id);
        if out >= 1.0 {
            continue;
        }
        let own = |k: usize| hash(id, 980 + k);
        let words = p.words();
        let count = words.len();
        let place = |k: usize| place(id, k);
        let alpha = 1.0 - out;
        for k in 1..count {
            let g = in_out_sine(f.since(song.words[words.start + k].start - 0.34) / 0.34);
            if g > 0.0 {
                let (a, b) = (place(k - 1), place(k));
                let d = (b - a).normalize_or_zero() * em * 0.2;
                let tip = (a + d).lerp(b - d, g);
                c.scope(400_000 + id * 64 + k);
                c.line(a + d, tip, em * 0.026, f.theme.secondary.a(0.85 * alpha));
                c.dot(tip, em * 0.05, Rgb::WHITE.a(alpha * smooth(g / 0.1) * (1.0 - smooth((g - 0.8) / 0.2))));
            }
        }
        let mood = Mood::of(id);
        for k in 0..count {
            let i = words.start + k;
            let sw = &song.words[i];
            let x = f.since(sw.start - 0.05);
            let q = place(k);
            c.scope(1_000_000 + i);
            // Waiting to be reached.
            let soon = smooth(f.since(p.start - 0.3) / 0.4) * (1.0 - smooth(x / 0.15));
            c.dot(q, em * 0.035, f.theme.secondary.a(0.6 * soon * alpha));
            if x <= 0.0 {
                continue;
            }
            let flare = (-x * 3.2).exp();
            let shimmer = 1.0 + 0.12 * f.wave(3.0, i as f32 * 2.0);
            let size = em * (0.13 + 0.12 * flare) * out_back(x / 0.3, 2.2) * shimmer;
            c.halo(q, size * 5.0, f.theme.highlight.a((0.35 + 0.5 * flare) * alpha * smooth(x / 0.05)));
            // Four thin rays.
            for r in 0..2 {
                let d = Vec2::from_angle(r as f32 * TAU * 0.25 + 0.1 + hash(i, 985) * 0.5) * size * (1.7 + 5.0 * flare);
                let ray = f.theme.lyric.mix(Rgb::WHITE, 0.6);
                c.line(q - d, q + d, em * 0.022, ray.a((0.45 + 0.5 * flare) * alpha * smooth(x / 0.05)));
            }
            c.dot(q, size * 0.72, f.theme.lyric.mix(Rgb::WHITE, 0.55 + 0.4 * flare).a(alpha));
            let shaped = c.text.shape(f.font, &sw.text);
            let under = k % 2 == 1;
            let y = if under { q.y + em * (0.42 + shaped.cap) } else { q.y - em * 0.42 };
            let step = stagger(sw, shaped.letters.len());
            c.scope(2_000_000 + i);
            c.stay(i, x);
            if let Some(icon) = sw.icon.filter(|_| f.icons) {
                let iy = if under { y + em * 0.68 } else { y - (shaped.cap + 0.55) * em };
                let s = spring(x - 0.1, 200.0, lerp(12.0, 17.0, hash(i, 986)));
                let pose = Pose { scale: s, turn: (1.0 - s) * 0.5, ..Pose::still(Ink::new(f.theme.secondary).alpha(alpha * 0.9)) };
                c.icon(icon, vec2(q.x, iy), em * 0.72, &pose);
            } else {
                c.skip(1);
            }
            c.word(&shaped, vec2(q.x - shaped.width * em * 0.5, y), em, |j, _| {
                let mut o = mood.enter(i, j, x - 0.05 - (j as f64 * step) as f32);
                o.shift.y = o.shift.y.abs() * if under { -0.6 } else { 0.6 };
                o.turn = o.turn * 0.4 + (hash(i * 41 + j, 987) - 0.5) * 0.3 * out;
                o.skew += (own(4) - 0.5) * 0.7 * out;
                o.ink = o.ink.paint(f.theme.lyric).alpha(alpha).blur(o.ink.blur * em * 0.08 + out * em * 0.05);
                Some(o)
            });
        }
    }
}
