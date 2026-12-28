//! Styles where the words themselves are the picture.

use super::*;
use crate::canvas::Lens;
use glam::{EulerRot, Quat};

/// Words land one by one on a wall of type that drifts in space.
pub fn ship(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    // Every phrase row is stretched to the width of the wall.
    let rows: Vec<Range<usize>> = {
        let now = song.phrases.partition_point(|p| p.start - 0.2 <= f.t);
        song.phrases[now.saturating_sub(5)..now].iter().flat_map(|p| p.rows.clone()).collect()
    };
    let Some(newest) = rows.iter().rposition(|r| song.words[r.start].start - 0.2 <= f.t) else { return };
    let width = f.em * 6.6;
    let w = f.wall as f32;
    // Each landing knocks the wall back a little.
    let mut knock = 0.0;
    if let Some(i) = song.word_at(f.t) {
        for k in i.saturating_sub(2)..=i {
            let x = f.since(song.words[k].start + 0.05);
            if x > 0.0 {
                knock += (-x * 9.0).exp() * (x * 30.0).sin() * 0.5;
            }
        }
    }
    let turn = Quat::from_euler(
        EulerRot::YXZ,
        0.36 * (w * 0.31).sin(),
        -0.13 + 0.11 * (w * 0.23).cos() + knock * 0.02,
        0.05 * (w * 0.19).sin(),
    );
    let mut placed = Vec::new();
    for r in &rows[..=newest] {
        let (_, natural) = row(f, c.text, r.clone(), f.em, false);
        let em = (f.em * width / natural.max(1.0)).clamp(f.em * 0.62, f.em * 2.1);
        placed.push((r.clone(), em, em * 0.93));
    }
    // The wall rises as each new row begins.
    let rise = |r: &Range<usize>| in_out(f.since(song.words[r.start].start - 0.2) / 0.38);
    let mut y = f.center.y + f.em * 2.1;
    y += placed[newest].2 * (1.0 - rise(&placed[newest].0));
    let mid = f.center;
    c.in_space(mid, turn, f.em * (1.4 + 0.5 * (w * 0.17).sin()) + knock * f.em * 0.7, |c| {
        for (n, (r, em, height)) in placed.iter().enumerate().rev() {
            let age = newest - n;
            let (words, full) = row(f, c.text, r.clone(), *em, false);
            let left = f.center.x - full * 0.5;
            let above = (f.center.y + f.em * 2.6 - y) / (f.em * 6.8);
            let fade = 1.0 - smooth((above - 0.35) / 0.6);
            for p in &words {
                let sw = &song.words[p.word];
                let x = f.since(sw.start - 0.13);
                if x <= 0.0 {
                    continue;
                }
                let land = in_cubic(x / 0.17);
                let after = f.since(sw.start + 0.04);
                let hot = (-after.max(0.0) * 2.4).exp();
                let base = if age == 0 { f.theme.lyric } else { f.theme.lyric.mix(f.theme.secondary, (age as f32 * 0.45).min(1.0)) };
                let color = base.mix(Rgb::WHITE, hot * 0.45);
                c.depth = -(1.0 - land) * f.size.y * 0.85;
                c.scope(p.word * 2);
                let ink = Ink::new(color).alpha(smooth(x / 0.1) * fade).blur((1.0 - land) * em * 0.1).weight(0.012);
                let spin = (hash(p.word, 3) - 0.5) * 0.35 * (1.0 - land);
                let shaped = p.shaped.clone();
                c.word(&shaped, vec2(left + p.text_x, y), *em, |_, _| Some(Pose { turn: spin, ..Pose::still(ink) }));
            }
            c.depth = 0.0;
            y -= height * if n > 0 { 1.0 } else { 0.0 };
        }
    });
}

pub fn fisheye(f: &Frame, c: &mut Canvas) {
    bulge(f, c, false)
}
pub fn fisheye_visual(f: &Frame, c: &mut Canvas) {
    bulge(f, c, true)
}

/// Three words stacked tight, rolling up through a glass ball.
fn bulge(f: &Frame, c: &mut Canvas, icons: bool) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.12 <= f.t).checked_sub(1) else { return };
    let quiet = (f.t - song.words[now].end) as f32;
    let fade = 1.0 - smooth((quiet - 1.6) / 0.5);
    let em = f.em * 1.95;
    let height = em * 0.98;
    let at = (0..=now).rev().take(4).fold(now as f32, |s, i| {
        s - (1.0 - in_out(f.since(song.words[i].start - 0.12) / 0.3))
    });
    c.lens = Some(Lens { center: f.center, radius: vec2(em * 3.4, em * 1.55), power: 0.62 });
    for i in now.saturating_sub(4)..(now + 3).min(song.words.len()) {
        let d = i as f32 - at;
        if d.abs() > 2.6 {
            continue;
        }
        // Do not show words from a line that is still far off.
        let soon = 1.0 - smooth(((song.words[i].start - f.t) as f32 - 1.4) / 0.6);
        let near = 1.0 - smooth((d.abs() - 0.15) / 0.85);
        let edge = 1.0 - smooth((d.abs() - 0.9) / 0.9);
        let show = icons && f.icons;
        let e = fit(f, c.text, i..i + 1, em, show, em * 5.4);
        let (words, full) = row(f, c.text, i..i + 1, e, show);
        let p = &words[0];
        let left = f.center.x - full * 0.5;
        let y = f.center.y + d * height;
        let color = f.theme.secondary.mix(f.theme.lyric, near);
        let alpha = edge * soon * fade * lerp(0.75, 1.0, near);
        let ink = Ink::new(color).alpha(alpha).weight(near * 0.018);
        c.scope(i);
        if let Some((icon, x)) = p.icon {
            let mut pose = Pose::still(Ink::new(f.theme.secondary.mix(f.theme.highlight, near * 0.35)).alpha(alpha));
            pose.scale = lerp(0.7, 1.0, near) * (1.0 + 0.12 * (f.since(song.words[i].start) * 14.0).sin() * (-f.since(song.words[i].start).max(0.0) * 6.0).exp() * near);
            c.icon(icon, vec2(left + x, y), ICON * e, &pose);
        }
        let shaped = p.shaped.clone();
        c.word(&shaped, vec2(left + p.text_x, y + shaped.cap * 0.5 * e), e, |_, _| Some(Pose::still(ink)));
    }
    c.lens = None;
}

/// A centred stack, small words sharing a row with the word they lead to.
pub fn visual(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.2 <= f.t);
    for p in &song.phrases[next.saturating_sub(2)..next] {
        let out = smooth(f.since(p.leave - 0.16) / 0.3);
        if out >= 1.0 {
            continue;
        }
        let mut rows: Vec<Range<usize>> = Vec::new();
        let mut from = p.words().start;
        for i in p.words() {
            let long = song.words[i].text.chars().count() > 3 || song.words[i].icon.is_some();
            if long || i + 1 == p.words().end {
                rows.push(from..i + 1);
                from = i + 1;
            }
        }
        while rows.len() > 4 {
            // Join the two shortest neighbours.
            let k = (0..rows.len() - 1).min_by_key(|&k| rows[k].len() + rows[k + 1].len()).unwrap();
            rows[k].end = rows[k + 1].end;
            rows.remove(k + 1);
        }
        let em = f.em * 1.25;
        let height = em * 1.1;
        let arrived = |r: &Range<usize>| in_out_sine(f.since(song.words[r.start].start - 0.14) / 0.34);
        let open: f32 = rows.iter().map(arrived).sum();
        let mut y = f.center.y - (open - 1.0) * 0.5 * height - out * em * 0.5;
        for r in &rows {
            let e = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.8);
            let (words, full) = row(f, c.text, r.clone(), e, f.icons);
            let left = f.center.x - full * 0.5;
            for w in &words {
                let sw = &song.words[w.word];
                let x = f.since(sw.start - 0.05);
                let sung = 1.0 - smooth(f.since(sw.end + 0.1) / 0.5);
                c.scope(w.word * 2);
                if let Some((icon, ix)) = w.icon {
                    // The icon is the event: it springs in and stays lively.
                    let s = spring(x, 260.0, 15.0);
                    let mut pose = Pose::still(Ink::new(f.theme.secondary.mix(f.theme.highlight, 0.35 * sung)));
                    pose.scale = s.max(0.0);
                    pose.turn = (1.0 - s) * -0.9 + 0.05 * (f.wall as f32 * 2.0 + w.word as f32).sin();
                    pose.ink.alpha = smooth(x / 0.1) * (1.0 - out);
                    c.icon(icon, vec2(left + ix, y), ICON * e, &pose);
                }
                c.scope(w.word * 2 + 1);
                let step = stagger(sw, w.shaped.letters.len());
                let shaped = w.shaped.clone();
                c.word(&shaped, vec2(left + w.text_x, y + shaped.cap * 0.5 * e), e, |i, _| {
                    let mut p = pop(x - (i as f64 * step) as f32 - 0.04);
                    p.shift *= 0.6;
                    p.ink.blur = p.ink.blur * 0.06 * e + out * 0.08 * e;
                    p.ink.alpha *= 1.0 - out;
                    p.ink.color = f.theme.lyric;
                    p.ink.right = f.theme.lyric;
                    Some(p)
                });
            }
            y += height * arrived(r).max(0.02);
        }
    }
}

/// The whole song on one rising wall; each word turns bold as it is sung.
pub fn wall(f: &Frame, c: &mut Canvas) {
    let light = c.text.font("sans-light");
    let font = if f.font == c.text.font("sans") { light } else { f.font };
    let f = &Frame { font, song: f.song, clock: f.clock, ..*f };
    let em = f.em * 0.72;
    let width = f.size.x * 0.62;
    let height = em * 1.24;
    let song = f.song;
    let now = song.line_at(f.t + 0.25).unwrap_or(0);
    let rows_of = |text: &mut Text, l: usize| -> Vec<Range<usize>> {
        let words = song.lines[l].words.clone();
        let mut rows = Vec::new();
        let (mut from, mut x) = (words.start, 0.0);
        for i in words.clone() {
            let w = text.shape(f.font, &song.words[i].text).width * em;
            if x > 0.0 && x + w > width {
                rows.push(from..i);
                from = i;
                x = 0.0;
            }
            x += w + SPACE * em;
        }
        rows.push(from..words.end);
        rows
    };
    let (lo, hi) = (now.saturating_sub(6), (now + 8).min(song.lines.len()));
    let rows: Vec<Vec<Range<usize>>> = (lo..hi).map(|l| rows_of(c.text, l)).collect();
    let gap = height * 0.34;
    let tall = |l: usize| rows[l - lo].len() as f32 * height + gap;
    // Glide so the line being sung sits in the middle.
    let mut y = f.center.y - tall(now) * 0.5;
    if now > lo {
        let go = in_out(f.since(song.lines[now].start - 0.25) / 0.7);
        y += (1.0 - go) * (tall(now) + tall(now - 1)) * 0.5;
    }
    for l in lo..now {
        y -= tall(l);
    }
    let left = f.center.x - width * 0.5;
    let reach = f.size.y * 0.5;
    for l in lo..hi {
        for r in &rows[l - lo] {
            let mid = y + height * 0.5;
            let edge = 1.0 - smooth(((mid - f.center.y).abs() / reach - 0.45) / 0.5);
            if edge > 0.0 {
                let (words, _) = row(f, c.text, r.clone(), em, false);
                for w in &words {
                    let sw = &song.words[w.word];
                    c.scope(w.word);
                    let n = w.shaped.letters.len().max(1) as f64;
                    let step = ((sw.end - sw.start) / n).min(0.09);
                    let shaped = w.shaped.clone();
                    c.word(&shaped, vec2(left + w.text_x, mid + shaped.cap * 0.5 * em), em, |i, _| {
                        let x = f.since(sw.start + i as f64 * step);
                        let on = smooth(x / 0.12);
                        let kick = if x > 0.0 { (-x * 7.0).exp() * smooth(x / 0.05) } else { 0.0 };
                        let color = f.theme.secondary.mix(f.theme.lyric, on);
                        let mut p = Pose::still(Ink::new(color).alpha(lerp(0.5, 1.0, on) * edge).weight(on * 0.022 + kick * 0.02));
                        p.shift.y = -0.06 * kick;
                        p.scale = 1.0 + 0.1 * kick;
                        Some(p)
                    });
                }
            }
            y += height;
        }
        y += gap;
    }
}

/// Three reels of words, and a picture that changes with them.
pub fn slot_machine(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.18 <= f.t).checked_sub(1) else { return };
    let quiet = (f.t - song.words[now].end) as f32;
    let fade = 1.0 - smooth((quiet - 1.8) / 0.5);
    let em = f.em * 1.3;
    let height = em * 1.12;
    let icon_size = em * 2.3;
    let left = f.center.x - em * 2.6 + if f.icons { icon_size * 0.55 } else { 0.0 };
    let roll = |i: usize| f.since(song.words[i].start - 0.18);
    // One turn of a reel: fast, then a clunk into place.
    let turn_in = |x: f32| spring(x, 210.0, 21.0);
    let reel = |c: &mut Canvas, i: usize, d: f32, y: f32, alpha: f32| {
        // Rows seen on the side of a drum.
        let a = d * 1.15;
        if a.abs() > 1.5 || alpha <= 0.0 {
            return;
        }
        let e = fit(f, c.text, i..i + 1, em, false, em * 5.6);
        let shaped = c.text.shape(f.font, &song.words[i].text);
        let fresh = (-(f.t - song.words[i].start).max(0.0) as f32 * 1.6).exp();
        let color = f.theme.secondary.mix(f.theme.lyric, 0.45 + 0.55 * fresh.max(if i == now { 1.0 } else { 0.0 }));
        let ink = Ink::new(color).alpha(a.cos().max(0.0).powi(2) * alpha).weight(0.008);
        let y = y + a.sin() * height * 0.72;
        c.scope(i);
        c.word(&shaped, vec2(left, y + shaped.cap * 0.5 * e), e, |_, _| Some(Pose { scale: 0.7 + 0.3 * a.cos(), ..Pose::still(ink) }));
    };
    let group = now / 3;
    for slot in 0..3 {
        let y = f.center.y + (slot as f32 - 1.0) * height;
        let i = group * 3 + slot;
        let here = i < song.words.len() && roll(i) > 0.0;
        let x = if here { roll(i) - 0.0 } else { -1.0 };
        let s = turn_in(x);
        if here {
            reel(c, i, s - 1.0, y, fade);
        }
        if let Some(prev) = i.checked_sub(3).filter(|p| *p < song.words.len()) {
            // The old words clear out together as the new group starts.
            let go = if here { s } else { turn_in(roll(group * 3) - 0.05 * slot as f32) };
            reel(c, prev, go, y, fade * (1.0 - smooth(go * 1.2 - 0.1)));
        }
    }
    if f.icons {
        let mut have = (0..=now).rev().filter(|&i| song.words[i].icon.is_some());
        let at = vec2(left - icon_size * 0.62, f.center.y);
        let put = |c: &mut Canvas, i: usize, d: f32, alpha: f32| {
            let a = d * 1.3;
            let pose = Pose {
                scale: 0.6 + 0.4 * a.cos(),
                ..Pose::still(Ink::new(f.theme.secondary).alpha(a.cos().max(0.0) * alpha * fade))
            };
            c.scope(500_000 + i);
            c.icon(song.words[i].icon.unwrap(), at + vec2(0.0, a.sin() * icon_size * 0.6), icon_size, &pose);
        };
        if let Some(i) = have.next() {
            let s = turn_in(roll(i));
            put(c, i, s - 1.0, 1.0);
            if let Some(p) = have.next().filter(|_| s < 0.98) {
                put(c, p, s, 1.0 - s);
            }
        }
    }
}

/// Words come into focus where they stand.
pub fn silk(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.45 <= f.t);
    for p in &song.phrases[next.saturating_sub(2)..next] {
        let out = smooth(f.since(p.leave - 0.25) / 0.45);
        if out >= 1.0 {
            continue;
        }
        let come = smooth(f.since(p.start - 0.45) / 0.5);
        let mut em = f.em * 1.05;
        for r in &p.rows {
            em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.84);
        }
        let height = em * 1.22;
        let mut y = f.center.y - (p.rows.len() as f32 - 1.0) * 0.5 * height;
        for r in &p.rows {
            let (words, full) = row(f, c.text, r.clone(), em, f.icons);
            let left = f.center.x - full * 0.5;
            for w in &words {
                let sw = &song.words[w.word];
                let x = f.since(sw.start - 0.12);
                // A lens hunting: past focus, back, still.
                let focus = if x <= 0.0 { 1.0 } else { (1.0 - spring(x, 90.0, 11.0)).abs() };
                let lit = smooth(x / 0.32);
                let soft = (focus * 0.3 + out * 0.34) * em;
                let alpha = lerp(0.2, 1.0, lit) * come * (1.0 - out);
                let drift = 0.03 * (f.wall as f32 * 0.8 + w.word as f32 * 1.7).sin();
                c.scope(w.word);
                if let Some((icon, ix)) = w.icon {
                    let mut pose = Pose::still(Ink::new(f.theme.secondary).alpha(alpha).blur(soft));
                    pose.shift.y = drift;
                    pose.scale = 1.0 + focus * 0.12;
                    c.icon(icon, vec2(left + ix, y), ICON * em, &pose);
                }
                let color = f.theme.secondary.mix(f.theme.lyric, lit);
                let shaped = w.shaped.clone();
                c.word(&shaped, vec2(left + w.text_x, y + shaped.cap * 0.5 * em), em, |_, _| {
                    let mut p = Pose::still(Ink::new(color).alpha(alpha).blur(soft));
                    p.shift.y = drift;
                    p.scale = 1.0 + focus * 0.05;
                    Some(p)
                });
            }
            y += height;
        }
    }
}
