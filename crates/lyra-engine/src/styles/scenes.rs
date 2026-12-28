//! Styles where the words draw something as they arrive.

use super::*;
use crate::canvas::RectLook;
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

/// The song typed out as a program.
fn code(f: &Frame, c: &mut Canvas, icons: bool) {
    let song = f.song;
    let Some(now) = song.lines.partition_point(|l| l.start - 0.3 <= f.t).checked_sub(1) else { return };
    let mono = c.text.font("mono");
    let em = f.em * 0.47;
    let adv = c.text.shape(mono, "m").width * em;
    let height = em * 1.75;
    let cols = 46.0f32;
    let left = f.center.x - adv * cols * 0.5;
    let scroll = 1.0 - in_out(f.since(song.lines[now].start - 0.3) / 0.35);

    let depth = |l: usize| [0, 1, 1, 0][l % 4];
    let color = |t: Tok| match t {
        Tok::Key => f.theme.secondary,
        Tok::Name => f.theme.highlight.mix(Rgb::WHITE, 0.45),
        Tok::Text => f.theme.lyric,
        Tok::Mark => f.theme.lyric.mix(Rgb(0.5, 0.5, 0.5), 0.7),
    };
    let red = Rgb::hex(0xff3b46);
    for l in now.saturating_sub(5)..=now {
        let back = (now - l) as f32;
        let y = f.center.y + (1.2 - back + scroll) * height;
        let fade = if l == now { 1.0 } else { (0.72 - 0.15 * (back - scroll - 1.0)).clamp(0.0, 0.8) };
        let words = song.lines[l].words.clone();
        let (t0, count) = (song.lines[l].start, words.len());
        let first = words.start;
        // Pieces of the statement; words carry the time they are sung.
        let mut out: Vec<(String, Tok, f64, Option<usize>)> = Vec::new();
        let quote = |out: &mut Vec<(String, Tok, f64, Option<usize>)>, range: Range<usize>| {
            out.push(("\"".into(), Tok::Text, song.words[range.start].start - 0.05, None));
            for i in range.clone() {
                let w = &song.words[i];
                let sp = if w.space_after && i + 1 < range.end { " " } else { "" };
                out.push((format!("{}{sp}", w.text), Tok::Text, w.start, Some(i)));
            }
            out.push(("\"".into(), Tok::Text, song.words[range.end - 1].end, None));
        };
        let name = |i: usize| {
            let s: String = song.words[i].text.chars().filter(|c| c.is_alphanumeric()).collect();
            if s.is_empty() { "_".into() } else { s.to_lowercase() }
        };
        let end = song.lines[l].end;
        let pre = t0 - 0.22;
        match l % 4 {
            0 if count > 2 => {
                out.push(("fn ".into(), Tok::Key, pre, None));
                out.push((name(first), Tok::Name, song.words[first].start, Some(first)));
                out.push(("(".into(), Tok::Mark, song.words[first + 1].start - 0.05, None));
                quote(&mut out, first + 1..words.end);
                out.push((") {".into(), Tok::Mark, end + 0.05, None));
            }
            1 if count > 2 => {
                out.push(("let ".into(), Tok::Key, pre, None));
                out.push((name(first), Tok::Name, song.words[first].start, Some(first)));
                out.push((" = ".into(), Tok::Mark, song.words[first + 1].start - 0.05, None));
                quote(&mut out, first + 1..words.end);
                out.push((";".into(), Tok::Mark, end + 0.05, None));
            }
            3 => {
                out.push(("} ".into(), Tok::Mark, pre, None));
                out.push(("// ".into(), Tok::Key, pre + 0.06, None));
                for i in words.clone() {
                    out.push((format!("{} ", song.words[i].text), Tok::Key, song.words[i].start, Some(i)));
                }
            }
            _ => {
                out.push(("sing".into(), Tok::Name, pre, None));
                out.push(("(".into(), Tok::Mark, pre + 0.1, None));
                quote(&mut out, words.clone());
                out.push((");".into(), Tok::Mark, end + 0.05, None));
            }
        }
        // Long lines shrink rather than wrap.
        let mut chars = 5 + depth(l) * 2;
        for (text, _, _, word) in &out {
            chars += text.chars().count();
            chars += 2 * word.is_some_and(|w| icons && f.icons && song.words[w].icon.is_some()) as usize;
        }
        let squeeze = (cols * 0.96 / chars as f32).min(1.0);
        let (e, a) = (em * squeeze, adv * squeeze);
        c.scope(l * 1000);
        let num = format!("{:>3}", l + 1);
        let gutter = Ink::new(f.theme.secondary).alpha(fade * 0.45);
        for (i, ch) in num.chars().enumerate().filter(|(_, ch)| *ch != ' ') {
            let s = c.text.shape(mono, &ch.to_string());
            c.word(&s, vec2(left + i as f32 * adv * 0.8, y), em * 0.8, |_, _| Some(Pose::still(gutter)));
        }
        let mut x = left + adv * 4.0 + depth(l) as f32 * 2.0 * a;
        let mut cursor = x;
        for (n, (text, tok, at, word)) in out.iter().enumerate() {
            c.scope(l * 1000 + n + 1);
            if let Some(icon) = word.filter(|_| icons && f.icons).and_then(|w| song.words[w].icon) {
                let s = spring(f.since(*at), 240.0, 16.0);
                if s > 0.0 {
                    let pose = Pose { scale: s, ..Pose::still(Ink::new(f.theme.secondary).alpha(fade)) };
                    c.icon(icon, vec2(x + e * 0.55, y - e * 0.34), e * 1.05, &pose);
                    x += e * 1.25 * smooth(s);
                }
            }
            let letters: Vec<char> = text.chars().collect();
            let step = match word {
                Some(w) => ((song.words[*w].end - song.words[*w].start) * 0.7 / letters.len() as f64).min(0.05),
                None => 0.02,
            };
            for (i, ch) in letters.iter().enumerate() {
                let age = f.since(at + i as f64 * step);
                if age >= 0.0 {
                    if *ch != ' ' {
                        let s = c.text.shape(mono, &ch.to_string());
                        let hot = (-age * 5.0).exp();
                        let ink = Ink::new(color(*tok).mix(Rgb::WHITE, hot * 0.6)).alpha(fade);
                        c.word(&s, vec2(x, y), e, |_, _| Some(Pose::still(ink)));
                    }
                    cursor = x + a;
                }
                x += a;
            }
        }
        if l == now {
            let typing = song.words[words.clone()].iter().any(|w| f.t > w.start && f.t < w.end);
            let on = typing || (f.wall * 1.9).fract() < 0.55;
            if on {
                c.scope(l * 1000 + 999);
                let at = vec2(cursor + e * 0.09, y - e * 0.36);
                c.rect(at, vec2(e * 0.055, e * 0.62), RectLook::fill(red.a(1.0)).radius(e * 0.03));
                c.rect(at, vec2(e * 0.055, e * 0.62), RectLook::fill(red.a(0.35)).radius(e * 0.1).feather(e * 0.3));
            }
        }
    }
}

/// A line draws itself across the screen, and each word lights a node on it.
pub fn branches(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.35 <= f.t).checked_sub(1) else { return };
    let em = f.em * 0.8;
    let step = |c: &mut Canvas, i: usize| {
        let w = c.text.shape(f.font, &song.words[i].text).width;
        let new_line = i > 0 && song.words[i].line != song.words[i - 1].line;
        (w * 0.62 + if new_line { 2.2 } else { 1.35 }) * em
    };
    let height = |i: usize| ((i as f32 * 1.9).sin() * 0.7 + (hash(i, 11) - 0.5) * 1.5) * em;
    let (lo, hi) = (now.saturating_sub(9), (now + 1).min(song.words.len() - 1));
    let mut pts = vec![vec2(0.0, height(lo))];
    for i in lo + 1..=hi {
        let x = pts.last().unwrap().x + step(c, i);
        pts.push(vec2(x, height(i)));
    }
    let grow = |i: usize| in_out_sine(f.since(song.words[i].start - 0.35) / 0.38);
    // The view follows the tip of the line.
    let mut cam = pts[now - lo].x;
    if now > lo {
        cam = lerp(pts[now - lo - 1].x, cam, in_out_sine(f.since(song.words[now].start - 0.4) / 0.6));
    }
    let quiet = (f.t - song.words[now].end) as f32;
    let hush = 1.0 - 0.75 * smooth((quiet - 3.0) / 1.0);
    let shift = vec2(f.center.x + f.size.x * 0.12 - cam, f.center.y);
    let seen = |x: f32| {
        smooth((x - f.size.x * 0.03) / (f.size.x * 0.2)) * (1.0 - smooth((x - f.size.x * 0.86) / (f.size.x * 0.12))) * hush
    };
    let line = f.theme.secondary;
    for i in lo + 1..=now {
        let (a, b) = (pts[i - lo - 1] + shift, pts[i - lo] + shift);
        let g = grow(i);
        let curve = |t: f32| {
            let m = (b.x - a.x) * 0.5;
            let (p1, p2) = (a + vec2(m, 0.0), b - vec2(m, 0.0));
            let u = 1.0 - t;
            a * u * u * u + p1 * 3.0 * u * u * t + p2 * 3.0 * u * t * t + b * t * t * t
        };
        c.scope(100_000 + i);
        const N: usize = 14;
        for k in 0..N {
            let (t0, t1) = (k as f32 / N as f32, ((k + 1) as f32 / N as f32).min(g));
            if t1 <= t0 {
                break;
            }
            let (p, q) = (curve(t0), curve(t1));
            c.line(p, q, em * 0.055, line.a(0.85 * seen(q.x)));
        }
        // Twigs, with a bud at the end of each.
        for k in 0..2 {
            let t = 0.3 + 0.4 * hash(i, k + 40);
            let s = out_cubic((g - t) / 0.4);
            if s <= 0.0 {
                continue;
            }
            let p = curve(t);
            let side = if (i + k) % 2 == 0 { -1.0 } else { 1.0 };
            let sway = 0.08 * (f.wall as f32 * 1.1 + i as f32).sin();
            let dir = Vec2::from_angle(side * (0.8 + 0.5 * hash(i, k + 60)) + sway);
            let q = p + dir * em * (0.45 + 0.4 * hash(i, k + 80)) * s;
            c.line(p, q, em * 0.032, line.a(0.55 * seen(q.x)));
            c.dot(q, em * 0.06 * s, f.theme.lyric.a(0.75 * seen(q.x)));
        }
    }
    for i in lo..=now {
        let p = pts[i - lo] + shift;
        let sw = &song.words[i];
        let x = f.since(sw.start - 0.04);
        if x <= 0.0 {
            continue;
        }
        let alpha = seen(p.x);
        let s = spring(x, 300.0, 16.0);
        let flash = (-x * 3.0).exp();
        c.scope(200_000 + i);
        c.halo(p, em * 1.2 * (0.6 + flash), f.theme.highlight.a(0.5 * alpha * (0.35 + flash)));
        c.rect(p, Vec2::splat(em * (0.18 + 0.75 * out_cubic(x / 0.6))), RectLook::fill(f.theme.highlight.a(0.7 * alpha * (1.0 - smooth(x / 0.6)))).radius(em * 2.0).border(em * 0.035));
        c.dot(p, em * 0.135 * s, f.theme.highlight.mix(Rgb::WHITE, flash * 0.7).a(alpha));
        let below = pts[i - lo].y > 0.0;
        let shaped = c.text.shape(f.font, &sw.text);
        let y = if below { p.y + em * (0.5 + shaped.cap) } else { p.y - em * 0.46 };
        let color = f.theme.secondary.mix(f.theme.lyric, 0.45 + 0.55 * (1.0 - smooth((now - i) as f32 / 5.0)));
        let step = stagger(sw, shaped.letters.len());
        if let Some(icon) = sw.icon.filter(|_| f.icons) {
            let iy = if below { y + em * 0.72 } else { y - (shaped.cap + 0.6) * em };
            let pose = Pose { scale: spring(x - 0.06, 240.0, 15.0), ..Pose::still(Ink::new(f.theme.secondary).alpha(alpha)) };
            c.icon(icon, vec2(p.x, iy), em * 0.8, &pose);
        }
        c.word(&shaped, vec2(p.x - shaped.width * em * 0.5, y), em, |k, _| {
            let mut q = pop(x - (k as f64 * step) as f32);
            q.shift.y *= if below { -0.7 } else { 0.7 };
            q.ink = Ink { color, right: color, ..q.ink }.alpha(alpha);
            q.ink.blur *= em * 0.06;
            Some(q)
        });
    }
}

/// Each line is spun into a web, a strand for every word.
pub fn web(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.4 <= f.t);
    for (n, p) in song.phrases[next.saturating_sub(2)..next].iter().enumerate() {
        let id = next.saturating_sub(2) + n;
        let out = smooth(f.since(p.leave - 0.2) / 0.5);
        if out >= 1.0 {
            continue;
        }
        let words = p.words();
        let count = words.len();
        let spokes = count.max(3) + 3;
        let radius = vec2(f.size.x * 0.27, f.size.y * 0.3).min(Vec2::splat(f.em * 4.6)) * vec2(1.25, 1.0);
        let sway = 0.03 * (f.wall as f32 * 0.7 + id as f32).sin();
        let start = -TAU * 0.25 + (hash(id, 5) - 0.5) * 0.5 + sway;
        // Words take every other strand first, so neighbours do not collide.
        let angle = |k: usize| start + TAU * k as f32 / spokes as f32 + (hash(id * 31 + k, 2) - 0.5) * 0.16;
        let slot = |w: usize| (w * spokes) / count;
        let center = f.center + vec2(0.0, out * f.em * 1.2);
        let size = 1.0 - out * 0.12;
        let tip = |k: usize| center + Vec2::from_angle(angle(k)) * radius * size * (0.88 + 0.16 * hash(id * 17 + k, 9));
        let owner: Vec<Option<usize>> = (0..spokes).map(|k| (0..count).find(|&w| slot(w) == k)).collect();
        // A strand with no word follows the one before it.
        let when = |k: usize| {
            let w = (0..=k).rev().find_map(|j| owner[j]).unwrap_or(0);
            song.words[words.start + w].start + if owner[k].is_some() { -0.3 } else { 0.12 }
        };
        let thread = f.theme.secondary;
        let alpha = 1.0 - out;
        for k in 0..spokes {
            let g = out_cubic(f.since(when(k)) / 0.36);
            c.scope(id * 1000 + k);
            let end = center.lerp(tip(k), g);
            c.line(center, end, f.em * 0.022, thread.a(0.75 * alpha * smooth(g * 4.0)));
        }
        // The rings are laid behind the strands, sagging between them.
        for ring in 1..=5 {
            for k in 0..spokes {
                let j = (k + 1) % spokes;
                let from = when(k).max(when(j)) + 0.2 + ring as f64 * 0.06;
                let g = smooth(f.since(from) / 0.35);
                if g <= 0.0 {
                    continue;
                }
                let r = ring as f32 / 5.4;
                let (a, b) = (center.lerp(tip(k), r), center.lerp(tip(j), r));
                let sag = (a + b) * 0.5 + (center - (a + b) * 0.5) * 0.16;
                c.scope(id * 1000 + 100 + ring * 40 + k);
                let mut last = a;
                for s in 1..=6 {
                    let t = s as f32 / 6.0 * g;
                    let q = a.lerp(sag, t).lerp(sag.lerp(b, t), t);
                    c.line(last, q, f.em * 0.014, thread.a(0.5 * alpha));
                    last = q;
                }
            }
        }
        let mut spider = center;
        let mut heading = 0.0;
        for w in 0..count {
            let i = words.start + w;
            let sw = &song.words[i];
            let k = slot(w);
            let x = f.since(sw.start - 0.05);
            let go = in_out(f.since(sw.start - 0.32) / 0.32);
            let perch = center.lerp(tip(k), 0.74);
            if go > 0.0 {
                heading = (perch - spider).y.atan2((perch - spider).x);
                spider = spider.lerp(perch, go);
            }
            if x <= 0.0 {
                continue;
            }
            let shaped = c.text.shape(f.font, &sw.text);
            let em = f.em * 0.86;
            let dir = Vec2::from_angle(angle(k));
            let half = shaped.width * em * 0.5;
            let mut at = tip(k) + dir * em * vec2(0.42, 0.72) + vec2(dir.x * half, 0.0);
            at.x = at.x.clamp(half + em * 0.3, f.size.x - half - em * 0.3);
            let glint = (-x * 2.0).exp();
            c.scope(id * 1000 + 600 + w);
            c.dot(tip(k), em * 0.085, f.theme.highlight.a(alpha));
            c.halo(tip(k), em * (0.4 + glint), f.theme.highlight.a(0.6 * alpha * glint));
            let step = stagger(sw, shaped.letters.len());
            let color = f.theme.lyric.mix(Rgb::WHITE, glint * 0.4);
            c.word(&shaped, at + vec2(-half, shaped.cap * 0.5 * em), em, |k, _| {
                let mut q = pop(x - (k as f64 * step) as f32);
                q.ink = Ink { color, right: color, ..q.ink }.alpha(alpha);
                q.ink.blur = q.ink.blur * em * 0.06 + out * em * 0.06;
                Some(q)
            });
        }
        // The one doing the work.
        c.scope(id * 1000 + 900);
        let s = f.em * 0.15;
        let ahead = Vec2::from_angle(heading);
        let body = f.theme.lyric.a(alpha);
        for leg in 0..8 {
            let side = if leg % 2 == 0 { 1.0 } else { -1.0 };
            let pair = (leg / 2) as f32;
            let walk = 0.18 * (f.t as f32 * 26.0 + pair * 1.7 + side).sin() * smooth(1.0 - 2.0 * (f.since(p.start) % 0.5));
            let a = heading + side * (0.6 + pair * 0.5 + walk);
            let knee = spider + Vec2::from_angle(a) * s * 1.7;
            c.line(spider, knee, s * 0.16, body);
            c.line(knee, knee + Vec2::from_angle(a + side * 0.75) * s * 1.2, s * 0.13, body);
        }
        c.dot(spider - ahead * s * 0.7, s * 0.82, body);
        c.dot(spider + ahead * s * 0.45, s * 0.5, body);
    }
}

/// Each line traced across the sky, star by star.
pub fn constellation(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let w = f.wall as f32;
    for i in 0..90 {
        let p = vec2(hash(i, 1), hash(i, 2)) * f.size;
        let deep = 0.3 + 0.7 * hash(i, 3);
        let x = (p.x + w * f.em * 0.03 * deep).rem_euclid(f.size.x);
        let twinkle = 0.55 + 0.45 * (w * (0.6 + 1.6 * hash(i, 4)) + i as f32).sin();
        c.scope(700_000 + i);
        c.dot(vec2(x, p.y), f.em * 0.016 * (1.0 + 1.3 * deep), f.theme.lyric.mix(Rgb::WHITE, 0.5).a(0.5 * deep * twinkle));
    }
    let next = song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    for (n, p) in song.phrases[next.saturating_sub(2)..next].iter().enumerate() {
        let id = next.saturating_sub(2) + n;
        let out = smooth(f.since(p.leave - 0.3) / 0.7);
        if out >= 1.0 {
            continue;
        }
        let words = p.words();
        let count = words.len();
        let em = f.em * 0.76;
        let span = (f.size.x * 0.74).min(em * 3.1 * count as f32);
        let lean = (hash(id, 8) - 0.5) * 0.12 + 0.012 * (w * 0.5).sin();
        let place = |k: usize| {
            let t = if count > 1 { k as f32 / (count - 1) as f32 - 0.5 } else { 0.0 };
            let zig = if k % 2 == 0 { -1.0 } else { 1.0 };
            let up = zig * (0.55 + 0.75 * hash(id * 13 + k, 6)) * em * 1.35;
            let q = Vec2::from_angle(lean).rotate(vec2(t * span, up + (t * 3.0 + id as f32).sin() * em * 0.8));
            // An old constellation recedes into the sky.
            f.center + q * (1.0 - out * 0.16) + vec2(0.0, -out * em * 0.8)
        };
        let alpha = 1.0 - out;
        for k in 1..count {
            let g = in_out_sine(f.since(song.words[words.start + k].start - 0.34) / 0.34);
            if g > 0.0 {
                let (a, b) = (place(k - 1), place(k));
                let d = (b - a).normalize_or_zero() * em * 0.2;
                let tip = (a + d).lerp(b - d, g);
                c.scope(id * 1000 + k);
                c.line(a + d, tip, em * 0.026, f.theme.secondary.a(0.85 * alpha));
                if g < 1.0 {
                    c.dot(tip, em * 0.05, Rgb::WHITE.a(alpha));
                }
            }
        }
        for k in 0..count {
            let i = words.start + k;
            let sw = &song.words[i];
            let x = f.since(sw.start - 0.05);
            let q = place(k);
            c.scope(id * 1000 + 300 + k);
            if x <= 0.0 {
                // Waiting to be reached.
                let soon = smooth(f.since(p.start - 0.3) / 0.4);
                c.dot(q, em * 0.035, f.theme.secondary.a(0.6 * soon));
                continue;
            }
            let flare = (-x * 3.2).exp();
            let shimmer = 1.0 + 0.12 * (w * 3.0 + i as f32 * 2.0).sin();
            let size = em * (0.13 + 0.12 * flare) * out_back(x / 0.3, 2.2) * shimmer;
            c.halo(q, size * 5.0, f.theme.highlight.a((0.35 + 0.5 * flare) * alpha));
            // Four thin rays.
            for r in 0..2 {
                let d = Vec2::from_angle(r as f32 * TAU * 0.25 + 0.1) * size * (1.7 + 5.0 * flare);
                c.line(q - d, q + d, em * 0.022, f.theme.lyric.mix(Rgb::WHITE, 0.6).a((0.45 + 0.5 * flare) * alpha));
            }
            c.dot(q, size * 0.72, f.theme.lyric.mix(Rgb::WHITE, 0.55 + 0.4 * flare).a(alpha));
            let shaped = c.text.shape(f.font, &sw.text);
            let under = k % 2 == 1;
            let y = if under { q.y + em * (0.42 + shaped.cap) } else { q.y - em * 0.42 };
            let step = stagger(sw, shaped.letters.len());
            if let Some(icon) = sw.icon.filter(|_| f.icons) {
                let iy = if under { y + em * 0.68 } else { y - (shaped.cap + 0.55) * em };
                let pose = Pose { scale: spring(x - 0.1, 200.0, 15.0), ..Pose::still(Ink::new(f.theme.secondary).alpha(alpha * 0.9)) };
                c.icon(icon, vec2(q.x, iy), em * 0.72, &pose);
            }
            c.word(&shaped, vec2(q.x - shaped.width * em * 0.5, y), em, |j, _| {
                let mut o = pop(x - 0.05 - (j as f64 * step) as f32);
                o.shift.y *= if under { -0.6 } else { 0.6 };
                o.turn *= 0.4;
                o.ink = Ink { color: f.theme.lyric, right: f.theme.lyric, ..o.ink }.alpha(alpha);
                o.ink.blur = o.ink.blur * em * 0.08 + out * em * 0.05;
                Some(o)
            });
        }
    }
}
