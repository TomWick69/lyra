//! The song as the screens of a phone: a chat, a run of payments, a walk across
//! a map, a stack of notifications.

use super::*;
use crate::canvas::RectLook;
use glam::Quat;

const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);

/// Words wrapped to a width, for bubbles and cards.
struct Wrapped {
    rows: Vec<Range<usize>>,
    width: f32,
}

fn wrap(f: &Frame, c: &mut Canvas, line: usize, em: f32, max: f32) -> Wrapped {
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
fn write(f: &Frame, c: &mut Canvas, w: &Wrapped, at: Vec2, em: f32, height: f32, dim: Rgb, lit: Rgb, alpha: f32) {
    for (n, r) in w.rows.iter().enumerate() {
        let (words, _) = row(f, c.text, r.clone(), em, false);
        for p in &words {
            let sw = &f.song.words[p.word];
            let x = f.since(sw.start - 0.04);
            let on = smooth(x / 0.16);
            let hop = if x > 0.0 { (-x * 8.0).exp() * smooth(x / 0.05) } else { 0.0 };
            c.scope(p.word * 8 + 5);
            let shaped = p.shaped.clone();
            let ink = Ink::new(dim.mix(lit, on)).alpha(alpha * lerp(0.55, 1.0, on));
            let y = at.y + (n as f32 + 0.5) * height + shaped.cap * 0.5 * em;
            c.word(&shaped, vec2(at.x + p.text_x, y), em, |_, _| {
                Some(Pose { shift: vec2(0.0, -0.09 * hop), scale: 1.0 + 0.06 * hop, ..Pose::still(ink) })
            });
        }
    }
}

fn shadow(c: &mut Canvas, mid: Vec2, half: Vec2, r: f32, a: f32) {
    let s = r.max(half.y * 0.4);
    c.rect(mid + vec2(0.0, s * 0.35), half, RectLook::fill(Rgb(0.0, 0.0, 0.0).a(a)).radius(r).feather(s * 1.1));
}

/// How far each line has moved in, for lists that make room for the newest.
fn entered(f: &Frame, line: usize, lead: f64) -> f32 {
    spring(f.since(f.song.lines[line].start - lead), 170.0, 21.0)
}

/// A message thread.
pub fn messages(f: &Frame, c: &mut Canvas) {
    // Text on bubbles and cards needs no halo of its own.
    c.shadow = 0.0;
    let song = f.song;
    let Some(now) = song.lines.partition_point(|l| l.start - 0.3 <= f.t).checked_sub(1) else {
        typing(f, c, 0, f.center.y + f.em * 1.4);
        return;
    };
    let em = f.em * 0.54;
    let height = em * 1.3;
    let pad = vec2(em * 0.72, em * 0.42);
    let thread = f.em * 8.0;
    let mut y = f.center.y + f.em * 1.9;
    // Someone is writing: room opens for the dots before the next line lands.
    if let Some(next) = song.lines.get(now + 1) {
        let gap = next.start - song.lines[now].end;
        let from = (next.start - 1.5).max(song.lines[now].end + 0.25);
        if gap > 0.7 && f.t > from {
            y -= typing(f, c, now + 1, y) * em * 2.3;
        }
    }
    for l in (now.saturating_sub(6)..=now).rev() {
        let s = entered(f, l, 0.3);
        let w = wrap(f, c, l, em, thread * 0.68);
        let half = vec2(w.width * 0.5, w.rows.len() as f32 * height * 0.5) + pad;
        let mine = !song.lines[l].other_voice;
        let top = f.center.y - f.em * 3.4;
        let mid_y = y - half.y;
        let fade = smooth((mid_y - top) / (f.em * 1.1));
        if fade <= 0.0 {
            break;
        }
        let side = if mine { 1.0 } else { -1.0 };
        let edge = f.center.x + side * thread * 0.5;
        let mid = vec2(edge - side * half.x, mid_y);
        let grow = out_back(f.since(song.lines[l].start - 0.3) / 0.34, 1.3).max(0.0);
        let corner = vec2(edge, y);
        let old = c.xf;
        c.xf = old * glam::Affine2::from_translation(corner) * glam::Affine2::from_scale(Vec2::splat(lerp(0.4, 1.0, grow))) * glam::Affine2::from_translation(-corner);
        let alpha = fade * smooth(f.since(song.lines[l].start - 0.3) / 0.12);
        let (fill, dim, lit) = if mine {
            (f.theme.highlight, f.theme.ink.mix(f.theme.highlight, 0.45), f.theme.ink)
        } else {
            (Rgb(0.16, 0.16, 0.18), Rgb(0.55, 0.55, 0.58), WHITE)
        };
        c.scope(l * 64 + 1);
        let r = (em * 0.95).min(half.y);
        shadow(c, mid, half, r, 0.28 * alpha);
        // The tail: two circles tucked under the outer corner.
        c.dot(vec2(edge - side * em * 0.22, y - em * 0.2), em * 0.34, fill.a(alpha));
        c.dot(vec2(edge + side * em * 0.2, y - em * 0.02), em * 0.13, fill.a(alpha));
        c.rect(mid, half, RectLook::fill(fill.mix(WHITE, if mine { 0.06 } else { 0.03 }).a(alpha)).to(fill.a(alpha)).radius(r));
        write(f, c, &w, mid - half + pad, em, height, dim, lit, alpha);
        // A heart lands on lines that mention one.
        let loved = song.line_words(l).iter().find(|w| w.icon.is_some_and(|i| i.name == "heart"));
        if let Some(h) = loved {
            let s = spring(f.since(h.end + 0.3), 260.0, 14.0);
            if s > 0.0 {
                c.scope(l * 64 + 40);
                let p = vec2(mid.x - side * half.x, mid.y - half.y);
                c.dot(p, em * 0.62 * s, Rgb(0.2, 0.2, 0.22).a(alpha));
                let pose = Pose { scale: s, turn: -0.15, ..Pose::still(Ink::new(f.theme.lyric).alpha(alpha)) };
                c.icon(Icon { name: "heart", struck: false }, p, em * 0.72, &pose);
            }
        }
        c.xf = old;
        y -= (half.y * 2.0 + em * 0.42) * s;
    }
}

/// The three dots. Returns how far they have opened.
fn typing(f: &Frame, c: &mut Canvas, line: usize, y: f32) -> f32 {
    let Some(l) = f.song.lines.get(line) else { return 0.0 };
    let prev = line.checked_sub(1).map_or(f64::MIN, |p| f.song.lines[p].end + 0.25);
    let open = smooth(f.since((l.start - 1.5).max(prev)) / 0.25) * smooth((l.start - 0.12 - f.t) as f32 / 0.16);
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
        let hop = (f.wall as f32 * 6.0 - i as f32 * 0.9).sin().max(0.0);
        c.dot(mid + vec2((i as f32 - 1.0) * em * 0.55, -hop * em * 0.14) * open, em * 0.15 * open, WHITE.a(0.35 + 0.4 * hop));
    }
    open
}

/// Every line sent as a payment; the price is the time it takes to sing.
pub fn money(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let sans = c.text.font("sans");
    let price = |l: usize| ((song.lines[l].end - song.lines[l].start) * 100.0).round() / 100.0;
    let now = song.lines.partition_point(|l| l.start - 0.3 <= f.t).checked_sub(1);
    let f = &Frame { em: f.em * 0.86, song: f.song, clock: f.clock, ..*f };
    let em = f.em * 0.44;
    let card = f.em * 7.6;
    let left = f.center.x - card * 0.5;
    // The balance counts up while a line is sung.
    let paid: f64 = now.map_or(0.0, |n| {
        (0..n).map(price).sum::<f64>()
            + price(n) * in_out(((f.t - song.lines[n].start) / (song.lines[n].end - song.lines[n].start).max(0.2)) as f32) as f64
    });
    let top = f.center.y - f.em * 3.9;
    c.scope(950_000);
    c.label(sans, "Sent tonight", vec2(f.center.x, top), em * 0.8, 0.5, Ink::new(WHITE).alpha(0.5));
    let total = format!("${:.2}", paid);
    let size = f.em * 1.25;
    // Digits keep their places and roll when they change.
    let step = c.text.shape(sans, "0").width * size;
    let n = total.chars().count() as f32;
    let mut x = f.center.x - (n - 1.6) * step * 0.5;
    for (i, ch) in total.chars().enumerate() {
        let s = c.text.shape(sans, &ch.to_string());
        let wide = if ch == '.' { 0.4 } else { 1.0 };
        c.word(&s, vec2(x - s.width * size * 0.5, top + size * 1.0), size, |_, _| Some(Pose::still(Ink::new(f.theme.lyric))));
        x += step * if i == 0 { 1.04 } else { (wide + if total.chars().nth(i + 1) == Some('.') { 0.4 } else { 1.0 }) * 0.5 };
    }
    let Some(now) = now else { return };
    c.shadow = 0.0;
    let mut y = top + size * 1.75;
    for l in (now.saturating_sub(5)..=now).rev() {
        let s = entered(f, l, 0.3);
        let w = wrap(f, c, l, em, card - em * 7.4);
        let height = em * 1.28;
        let half = vec2(card * 0.5, (w.rows.len() as f32 * height + em * 1.75) * 0.5);
        let age = (now - l) as f32;
        let alpha = smooth(s * 1.4) * (1.0 - smooth((age + s - 2.4) / 1.4));
        let mid = vec2(f.center.x, y + half.y - (1.0 - s) * em * 1.4);
        if alpha > 0.0 {
            c.scope(l * 64 + 1);
            shadow(c, mid, half, em * 0.8, 0.3 * alpha);
            let g = 0.135 + 0.05 * (1.0 - (age).min(1.0));
            c.rect(mid, half, RectLook::fill(Rgb(g + 0.02, g + 0.02, g + 0.03).a(0.94 * alpha)).to(Rgb(g, g, g + 0.012).a(0.94 * alpha)).radius(em * 0.8));
            let badge = vec2(left + em * 1.45, mid.y);
            let icon = song.line_words(l).iter().rev().find_map(|w| w.icon).unwrap_or(Icon { name: "currency-dollar", struck: false });
            c.dot(badge, em * 0.86, f.theme.highlight.a(alpha));
            c.icon(icon, badge, em * 1.0, &Pose::still(Ink::new(f.theme.ink).alpha(alpha)));
            let text = vec2(left + em * 2.8, mid.y - half.y + em * 0.5);
            write(f, c, &w, text, em, height, Rgb(0.6, 0.6, 0.64), WHITE, alpha);
            // Sending, then sent.
            let done = f.since(song.lines[l].end + 0.1);
            let sy = mid.y + half.y - em * 0.62;
            c.scope(l * 64 + 9);
            let small = em * 0.62;
            if done > 0.0 {
                let k = spring(done, 280.0, 16.0);
                let pose = Pose { scale: k, ..Pose::still(Ink::new(f.theme.lyric).alpha(alpha)) };
                c.icon(Icon { name: "check-circle", struck: false }, vec2(text.x + small * 0.5, sy - small * 0.3), small * 1.25, &pose);
                c.label(sans, "Sent", vec2(text.x + small * 1.4, sy), small, 0.0, Ink::new(WHITE).alpha(0.5 * alpha));
            } else {
                c.label(sans, "Sending", vec2(text.x, sy), small, 0.0, Ink::new(WHITE).alpha(0.5 * alpha));
                let through = ((f.t - song.lines[l].start) / (song.lines[l].end - song.lines[l].start).max(0.1)).clamp(0.0, 1.0) as f32;
                let bar = card - em * 9.0;
                let at = vec2(text.x + small * 4.4, sy - small * 0.3);
                c.line(at, at + vec2(bar, 0.0), em * 0.12, WHITE.a(0.12 * alpha));
                c.line(at, at + vec2(bar * through, 0.0), em * 0.12, f.theme.highlight.a(alpha));
            }
            let amount = format!("-${:.2}", price(l));
            c.label(sans, &amount, vec2(left + card - em * 0.9, mid.y + em * 0.35), em * 1.06, 1.0, Ink::new(f.theme.lyric).alpha(alpha));
        }
        y += (half.y * 2.0 + em * 0.4) * s;
    }
}

/// The song as a walk: every word is a corner further on.
pub fn map(f: &Frame, c: &mut Canvas) {
    c.shadow = 0.0;
    let song = f.song;
    let now = song.words.partition_point(|w| w.start - 0.35 <= f.t).checked_sub(1);
    let block = f.em * 2.7;
    // The route, in blocks. Never doubles back.
    let at = |i: usize| -> Vec2 {
        let mut p = Vec2::ZERO;
        for k in 0..i {
            let turn = if hash(k / 2, 91) < 0.5 { -1.0 } else { 1.0 };
            p += if k % 2 == 0 { vec2(1.0, 0.0) } else { vec2(0.0, turn) };
        }
        p
    };
    // Streets are not quite straight or evenly spaced.
    let bend = |p: Vec2| {
        vec2(
            p.x + 0.16 * (p.y * 1.3 + (p.x * 0.7).sin() * 2.0).sin(),
            p.y + 0.13 * (p.x * 1.1 + 0.8 * p.y).sin() + 0.1 * (p.x * 0.37).cos(),
        )
    };
    let n = now.unwrap_or(0);
    let go = now.map_or(0.0, |i| in_out_sine(f.since(song.words[i].start - 0.35) / 0.42));
    let here = if n > 0 { at(n - 1).lerp(at(n), go) } else { Vec2::ZERO };
    let ease = if n > 0 { at(n - 1).lerp(at(n), smooth(f.since(song.words[n].start - 0.5) / 0.9)) } else { Vec2::ZERO };
    let focus = bend(ease);
    let pt = |p: Vec2| f.center + (bend(p) - focus) * block + vec2(0.0, f.em * 0.9);
    let ground = f.theme.secondary.mix(Rgb(0.07, 0.08, 0.1), 0.9);
    let turn = Quat::from_rotation_x(-0.72) * Quat::from_rotation_z(-0.16 + 0.05 * (f.wall as f32 * 0.12).sin());
    let mid = f.center + vec2(0.0, f.em * 0.9);
    let near = |p: Vec2| {
        let d = (p - mid) / vec2(f.em * 7.6, f.em * 5.2);
        1.0 - smooth((d.length() - 0.42) / 0.58)
    };
    let mut labels = Vec::new();
    c.in_space(mid, turn, 0.0, |c| {
        c.scope(960_000);
        let look = RectLook::fill(ground.a(0.95)).radius(f.em * 6.0).feather(f.em * 1.6);
        c.rect(mid, vec2(f.em * 6.6, f.em * 4.4), look);
        let (cx, cy) = (ease.x.round() as i32, ease.y.round() as i32);
        // Blocks with buildings, or a park, or water.
        for gy in cy - 3..=cy + 2 {
            for gx in cx - 4..=cx + 3 {
                let kind = hash((gx + 5000) as usize, (gy + 5000) as usize);
                let o = vec2(gx as f32, gy as f32);
                let m = pt(o + 0.5);
                let a = near(m);
                if a <= 0.0 {
                    continue;
                }
                c.scope(((gx + 5000) * 10_000 + gy + 5000) as usize);
                let (col, k) = if kind < 0.16 {
                    (Rgb::hex(0x2f6b4a), 0.5)
                } else if kind > 0.92 {
                    (Rgb::hex(0x2a5f8f), 0.55)
                } else {
                    (WHITE, 0.045)
                };
                c.rect(m, Vec2::splat(block * 0.4), RectLook::fill(col.a(k * a)).radius(block * 0.07));
                if k < 0.1 {
                    for b in 0..4 {
                        let q = pt(o + vec2(0.28 + 0.44 * (b % 2) as f32, 0.28 + 0.44 * (b / 2) as f32));
                        let s = 0.09 + 0.08 * hash(b + 7, ((gx + 500) * 100 + gy + 500) as usize);
                        c.rect(q, vec2(s, s * 0.85) * block, RectLook::fill(WHITE.a(0.06 * a)).radius(block * 0.02));
                    }
                }
            }
        }
        // Streets.
        for gy in cy - 4..=cy + 3 {
            for gx in cx - 5..=cx + 4 {
                let o = vec2(gx as f32, gy as f32);
                for (k, d) in [vec2(1.0, 0.0), vec2(0.0, 1.0)].into_iter().enumerate() {
                    let (a, b) = (pt(o), pt(o + d));
                    let alpha = near(a).min(near(b));
                    if alpha > 0.0 {
                        c.scope(((gx + 5000) * 10_000 + gy + 5000) as usize + 200_000_000 * (k + 1));
                        let main = (if k == 0 { gy } else { gx }).rem_euclid(3) == 0;
                        c.line(a, b, block * if main { 0.12 } else { 0.065 }, WHITE.a(if main { 0.15 } else { 0.1 } * alpha));
                    }
                }
            }
        }
        // The way so far.
        for i in n.saturating_sub(9)..n {
            let (a, b) = (at(i), at(i + 1));
            let b = if i + 1 == n { here } else { b };
            const PARTS: usize = 4;
            for k in 0..PARTS {
                let (p, q) = (pt(a.lerp(b, k as f32 / PARTS as f32)), pt(a.lerp(b, (k + 1) as f32 / PARTS as f32)));
                c.scope(970_000 + i * 8 + k);
                c.line(p, q, block * 0.13, f.theme.highlight.mix(ground, 1.0 - smooth(near(p).min(near(q)) * 1.7)).a(smooth(near(p).min(near(q)) * 5.0)));
            }
        }
        let me = pt(here);
        c.scope(980_000);
        let pulse = (f.wall as f32 * 0.8).fract();
        c.halo(me, block * (0.25 + 0.75 * pulse), f.theme.highlight.a(0.8 * (1.0 - pulse)));
        c.dot(me, block * 0.15, WHITE.a(1.0));
        c.dot(me, block * 0.105, f.theme.light_b.a(1.0));
        for i in n.saturating_sub(7)..=n {
            if now.is_some() && f.t >= song.words[i].start - 0.08 {
                let p = pt(at(i));
                labels.push((i, c.project(p), near(p)));
            }
        }
    });
    // Signs stand up from the map, facing you.
    for (i, p, near) in labels {
        let sw = &song.words[i];
        let x = f.since(sw.start - 0.08);
        let s = spring(x, 260.0, 17.0);
        let scale = 1.0 / p[2].max(0.4);
        let em = f.em * 0.6 * scale;
        let shaped = c.text.shape(f.font, &sw.text);
        let latest = i == n;
        let foot = vec2(p[0], p[1]);
        let icon = sw.icon.filter(|_| f.icons);
        let w = shaped.width * em + if icon.is_some() { em * 1.1 } else { 0.0 };
        let half = vec2(w * 0.5 + em * 0.5, em * 0.72);
        let mid = foot - vec2(0.0, (em * 1.5 + half.y) * s);
        let alpha = near * smooth(x / 0.1);
        let old = c.alpha;
        c.alpha *= alpha;
        c.scope(985_000 + i);
        c.line(foot, vec2(foot.x, mid.y), em * 0.07, WHITE.a(0.7));
        shadow(c, mid, half * s, em * 0.5, 0.45);
        let (fill, ink) = if latest { (f.theme.highlight, f.theme.ink) } else { (Rgb(0.17, 0.18, 0.21), WHITE) };
        c.rect(mid, half * s, RectLook::fill(fill.a(0.97)).radius(half.y * 0.55));
        if s > 0.5 {
            let mut tx = mid.x - w * 0.5;
            if let Some(ic) = icon {
                c.icon(ic, vec2(tx + em * 0.45, mid.y), em * 0.95, &Pose::still(Ink::new(ink).alpha(0.75)));
                tx += em * 1.1;
            }
            c.word(&shaped, vec2(tx, mid.y + shaped.cap * 0.5 * em), em, |_, _| Some(Pose::still(Ink::new(ink))));
        }
        c.alpha = old;
    }
    // Directions: the whole line, with the way to turn.
    if let Some(l) = song.lines.partition_point(|l| l.start - 0.3 <= f.t).checked_sub(1) {
        let s = entered(f, l, 0.3);
        let em = f.em * 0.44;
        let w = wrap(f, c, l, em, f.em * 6.4);
        let height = em * 1.3;
        let half = vec2(w.width * 0.5 + em * 2.0, w.rows.len() as f32 * height * 0.5 + em * 0.55);
        let mid = vec2(f.center.x, f.center.y - f.em * 3.3 - (1.0 - s) * em);
        c.scope(995_000);
        shadow(c, mid, half, em * 0.8, 0.4);
        c.rect(mid, half, RectLook::fill(Rgb(0.13, 0.14, 0.16).a(0.95)).radius(em * 0.8));
        let arrow = Pose { turn: 0.78 + if hash(l, 3) > 0.5 { 0.9 } else { -0.9 }, ..Pose::still(Ink::new(f.theme.highlight)) };
        c.icon(Icon { name: "navigation-arrow", struck: false }, vec2(mid.x - half.x + em * 1.35, mid.y), em * 1.25, &arrow);
        write(f, c, &w, vec2(mid.x - half.x + em * 2.6, mid.y - half.y + em * 0.55), em, height, Rgb(0.55, 0.56, 0.6), WHITE, smooth(s * 1.5));
    }
}

/// Lines stacking up like alerts under the clock.
pub fn notifications(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let sans = c.text.font("sans");
    let light = c.text.font("sans-medium");
    let f = &Frame { em: f.em * 0.9, song: f.song, clock: f.clock, ..*f };
    let em = f.em * 0.42;
    let card = f.em * 7.2;
    let top = f.center.y - f.em * 3.9;
    c.scope(940_000);
    let clock = if f.clock.is_empty() { "9:41" } else { f.clock };
    c.label(sans, clock, vec2(f.center.x, top + f.em * 0.9), f.em * 1.7, 0.5, Ink::new(f.theme.lyric).alpha(0.92));
    let Some(now) = song.lines.partition_point(|l| l.start - 0.3 <= f.t).checked_sub(1) else { return };
    c.shadow = 0.0;
    let mut y = top + f.em * 1.65;
    let mut drawn = Vec::new();
    for l in (now.saturating_sub(5)..=now).rev() {
        let s = entered(f, l, 0.3);
        let w = wrap(f, c, l, em, card - em * 4.6);
        let height = em * 1.28;
        let half = vec2(card * 0.5, (w.rows.len() as f32 * height + em * 1.95) * 0.5);
        let depth = drawn.iter().map(|d: &(usize, Wrapped, f32, f32, f32)| d.4).sum::<f32>();
        drawn.push((l, w, y, half.y, s));
        // The first three lie flat; the rest tuck in behind the last of them.
        let flat = 1.0 - smooth((depth - 1.4) / 1.0);
        y += (half.y * 2.0 + em * 0.42) * s * lerp(0.2, 1.0, flat);
    }
    let count = drawn.len();
    for (k, (l, w, y, hy, s)) in drawn.into_iter().enumerate().rev() {
        let depth = k as f32 - 1.0 + song.lines.get(now).map_or(1.0, |_| entered(f, now, 0.3));
        let back = smooth((depth - 1.4) / 2.0);
        let alpha = smooth(s * 1.5) * (1.0 - smooth((depth - 3.0) / 1.6));
        if alpha <= 0.0 || k > count {
            continue;
        }
        let half = vec2(card * 0.5, hy);
        let mid = vec2(f.center.x, y + hy - (1.0 - s) * em * 3.0);
        let old = c.xf;
        let size = lerp(1.0, 0.88, back) * lerp(0.9, 1.0, s.min(1.0));
        c.xf = old * glam::Affine2::from_translation(mid) * glam::Affine2::from_scale(Vec2::splat(size)) * glam::Affine2::from_translation(-mid);
        c.scope(l * 64 + 1);
        shadow(c, mid, half, em * 1.1, 0.32 * alpha);
        let glass = f.theme.secondary.mix(Rgb(0.2, 0.2, 0.22), 0.72).mix(Rgb(0.1, 0.1, 0.11), back * 0.6);
        c.rect(mid, half, RectLook::fill(glass.mix(WHITE, 0.07).a(0.95 * alpha)).to(glass.a(0.95 * alpha)).radius(em * 1.1));
        c.rect(mid, half, RectLook::fill(WHITE.a(0.1 * alpha)).radius(em * 1.1).border(em * 0.05));
        let art = vec2(mid.x - half.x + em * 1.65, mid.y);
        c.cover(art, Vec2::splat(em * 0.98), em * 0.42, alpha, false);
        let left = mid.x - half.x + em * 3.2;
        let head = mid.y - half.y + em * 1.12;
        let name = if song.artist.is_empty() { "Lyra" } else { &song.artist };
        c.label(sans, name, vec2(left, head), em * 0.74, 0.0, Ink::new(WHITE).alpha(0.62 * alpha));
        let ago = (f.t - song.lines[l].start).max(0.0);
        let when = if ago < 4.0 { "now".to_string() } else { format!("{}s ago", ago as u32) };
        c.label(light, &when, vec2(mid.x + half.x - em * 1.0, head), em * 0.66, 1.0, Ink::new(WHITE).alpha(0.42 * alpha));
        write(f, c, &w, vec2(left, head + em * 0.3), em, em * 1.28, Rgb(0.66, 0.66, 0.7), WHITE, alpha);
        c.xf = old;
    }
}
