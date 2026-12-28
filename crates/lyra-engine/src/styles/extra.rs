//! Styles of Lyra's own.

use super::*;
use crate::canvas::RectLook;

/// The lines around the one being sung, each word filling as it is held.
pub fn karaoke(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let now = song.line_at(f.t + 0.3).unwrap_or(0);
    let em = f.em * 0.86;
    let max = f.size.x * 0.66;
    let left = f.center.x - max * 0.5;
    let height = em * 1.18;
    let gap = em * 0.55;
    let (lo, hi) = (now.saturating_sub(3), (now + 5).min(song.lines.len()));
    let mut blocks = Vec::new();
    for l in lo..hi {
        let mut rows = Vec::new();
        let words = song.lines[l].words.clone();
        let (mut from, mut x) = (words.start, 0.0);
        for i in words.clone() {
            let w = c.text.shape(f.font, &song.words[i].text).width * em;
            if x > 0.0 && x + w > max {
                rows.push(from..i);
                from = i;
                x = 0.0;
            }
            x += w + SPACE * em;
        }
        rows.push(from..words.end);
        blocks.push(rows);
    }
    let tall = |l: usize| blocks[l - lo].len() as f32 * height + gap;
    let mut top = f.center.y - height * 0.5;
    for l in lo..now {
        top -= tall(l);
    }
    for l in lo..hi {
        // Lines below follow a beat behind the ones above: the stack stretches.
        let lag = (l as f64 - now as f64 + 1.0).max(0.0) * 0.045;
        let moved = if now > 0 { spring(f.since(song.lines[now].start - 0.3 - 0.02 + 0.0) - lag as f32, 95.0, 17.5) } else { 1.0 };
        let shift = if now > lo { (1.0 - moved) * tall(now - 1) } else { 0.0 };
        let d = (l as f32 - now as f32).abs();
        let live = if l == now { smooth(f.since(song.lines[l].start - 0.3) / 0.35) } else if l + 1 == now { 1.0 - smooth(f.since(song.lines[now].start - 0.3) / 0.35) } else { 0.0 };
        let mut y = top + shift;
        let fade = (1.0 - smooth((d - 1.0) / 3.2)) * lerp(0.5, 1.0, live);
        let soft = (d - 0.6).max(0.0).min(3.0) * 0.022 * em * (1.0 - live);
        for r in &blocks[l - lo] {
            let (words, _) = row(f, c.text, r.clone(), em, false);
            for w in &words {
                let sw = &song.words[w.word];
                let through = ((f.t - sw.start) / (sw.end - sw.start).max(0.08)).clamp(0.0, 1.0) as f32;
                let held = (sw.end - sw.start) as f32;
                let shaped = w.shaped.clone();
                let split = through * (shaped.width + 0.3) * em - 0.12 * em;
                let up = if l == now { smooth(through * 1.6) } else { 0.0 };
                // Long notes swell and glow.
                let swell = if held > 0.8 && through > 0.0 && through < 1.0 { (through * std::f32::consts::PI).sin() } else { 0.0 };
                c.scope(w.word);
                let bright = f.theme.lyric.mix(Rgb::WHITE, 0.25);
                let dim = f.theme.secondary;
                c.word(&shaped, vec2(left + w.text_x, y + height * 0.5 + shaped.cap * 0.5 * em), em, |_, _| {
                    let mut ink = Ink::new(if l == now || through >= 1.0 && l > now { bright } else { dim }).alpha(fade).blur(soft);
                    if l == now {
                        ink.right = dim;
                        ink.split = Some(split);
                        ink.alpha *= 1.0;
                    }
                    Some(Pose { shift: vec2(0.0, -0.045 * up), scale: 1.0 + 0.045 * swell, ..Pose::still(ink.glow(swell * 0.8)) })
                });
            }
            y += height;
        }
        top += tall(l);
    }
}

/// A sign being switched on, tube by tube.
pub fn neon(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    for (n, p) in song.phrases[next.saturating_sub(2)..next].iter().enumerate() {
        let id = next.saturating_sub(2) + n;
        let out = smooth(f.since(p.leave - 0.12) / 0.2);
        if out >= 1.0 {
            continue;
        }
        let mut em = f.em * 1.1;
        for r in &p.rows {
            em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.84);
        }
        let height = em * 1.3;
        let mut y = f.center.y - (p.rows.len() as f32 - 1.0) * 0.5 * height;
        for r in &p.rows {
            let (words, full) = row(f, c.text, r.clone(), em, f.icons);
            let left = f.center.x - full * 0.5;
            for w in &words {
                let sw = &song.words[w.word];
                let x = f.since(sw.start - 0.03);
                // Off, a stutter, then steady with a faint mains hum.
                let strike = |k: usize| -> f32 {
                    let x = x - k as f32 * 0.018;
                    if x < 0.0 {
                        return 0.0;
                    }
                    let tick = (x / 0.035) as usize;
                    if x < 0.26 && hash(w.word * 31 + k, tick) < 0.42 { 0.15 } else { smooth(x / 0.05) }
                };
                let hum = 0.94 + 0.06 * (f.wall as f32 * 31.0 + id as f32).sin() + 0.12 * f.beat;
                let tube = f.theme.secondary.mix(Rgb(0.12, 0.12, 0.13), 0.72);
                c.scope(w.word * 2);
                if let Some((icon, ix)) = w.icon {
                    let on = strike(0) * (1.0 - out);
                    let col = tube.mix(f.theme.light_a.mix(Rgb::WHITE, 0.35), on);
                    let ink = Ink::new(col).alpha((1.0 - out) * lerp(0.5, 1.0, on) * smooth(f.since(p.start - 0.3) / 0.2)).glow(0.85 * on * hum);
                    c.icon(icon, vec2(left + ix, y), ICON * em, &Pose::still(ink));
                }
                c.scope(w.word * 2 + 1);
                let shaped = w.shaped.clone();
                // Light on the wall behind the tubes.
                let wash = strike(2) * (1.0 - out) * hum;
                let mid = vec2(left + w.text_x + shaped.width * em * 0.5, y);
                let core = vec2(shaped.width * em * 0.36, em * 0.1);
                c.rect(mid, core, RectLook::fill(f.theme.light_b.a(0.6 * wash)).radius(em).feather(em * 0.95));
                c.word(&shaped, vec2(left + w.text_x, y + shaped.cap * 0.5 * em), em, |k, _| {
                    let on = strike(k + 1) * (1.0 - out);
                    let hot = f.theme.lyric.mix(Rgb::WHITE, 0.5);
                    let ink = Ink::new(tube.mix(hot, on))
                        .alpha((1.0 - out) * lerp(0.5, 1.0, on) * smooth(f.since(p.start - 0.3) / 0.2))
                        .glow(0.85 * on * hum);
                    Some(Pose::still(ink))
                });
            }
            y += height;
        }
    }
}

/// One word at a time, as large as it will go.
pub fn solo(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.05 <= f.t).checked_sub(1) else { return };
    let quiet = (f.t - song.words[now].end) as f32;
    let fade = 1.0 - smooth((quiet - 1.1) / 0.3);
    for i in now.saturating_sub(1)..=now {
        let sw = &song.words[i];
        let x = f.since(sw.start - 0.05);
        let text: String = sw.text.trim_matches(|c: char| ",.;:\"()".contains(c)).to_string();
        let shaped = c.text.shape(f.font, if text.is_empty() { &sw.text } else { &text });
        let em = (f.size.x * 0.7 / shaped.width.max(0.3)).min(f.em * 3.6);
        let gone = if i < now { smooth(f.since(song.words[now].start - 0.05) / 0.12) } else { 1.0 - fade };
        if gone >= 1.0 {
            continue;
        }
        let kind = (hash(i, 77) * 4.0) as usize;
        let hit = spring(x, 420.0, 26.0);
        let slow = (x * 0.05).min(0.12);
        let from = [vec2(0.0, 0.35), vec2(0.45, 0.0), vec2(-0.45, 0.0), vec2(0.0, -0.35)][kind];
        let size = if kind == 3 { 1.5 - 0.5 * hit } else { 0.72 + 0.28 * hit } + slow + f.beat * 0.03;
        let boxed = sw.emphasis;
        c.scope(i * 2);
        let mid = f.center + from * em * (1.0 - hit) * 0.5;
        if boxed {
            let half = vec2(shaped.width * em * 0.5 + em * 0.14, em * 0.56) * size;
            let w = sweep(x / 0.22);
            let at = vec2(mid.x - half.x * (1.0 - w), mid.y);
            c.rect(at, vec2(half.x * w, half.y), RectLook::fill(f.theme.highlight.a(1.0 - gone)).radius(em * 0.03));
        }
        c.scope(i * 2 + 1);
        let color = if boxed { f.theme.ink } else if i % 3 == 2 { f.theme.secondary.mix(f.theme.lyric, 0.35) } else { f.theme.lyric };
        let turn = (hash(i, 78) - 0.5) * 0.1 * (1.0 - hit);
        let old = c.xf;
        c.xf = old * glam::Affine2::from_scale_angle_translation(Vec2::splat(size * (1.0 + gone * 0.25)), turn, mid);
        let mut ink = Ink::new(color).alpha(smooth(x / 0.05) * (1.0 - gone)).blur((1.0 - hit).abs() * em * 0.05 + gone * em * 0.1);
        ink.shadow = if boxed { 0.0 } else { 1.0 };
        c.word(&shaped, vec2(-shaped.width * 0.5, shaped.cap * 0.5) * em, em, |_, _| Some(Pose::still(ink)));
        c.xf = old;
    }
}

/// One small line near the bottom, for when there is work to do.
pub fn caption(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.lines.partition_point(|l| l.start - 0.25 <= f.t).checked_sub(1) else { return };
    let em = f.em * 0.42;
    let y = (f.center.y + f.size.y * 0.4).min(f.size.y - em * 2.2);
    for l in now.saturating_sub(1)..=now {
        let line = &song.lines[l];
        let come = smooth(f.since(line.start - 0.25) / 0.28);
        let go = if l < now { smooth(f.since(song.lines[now].start - 0.25) / 0.2) } else { smooth(f.since(line.end + 2.4) / 0.4) };
        let alpha = come * (1.0 - go);
        if alpha <= 0.0 {
            continue;
        }
        let e = fit(f, c.text, line.words.clone(), em, f.icons, f.size.x * 0.8);
        let (words, full) = row(f, c.text, line.words.clone(), e, f.icons);
        let mid = vec2(f.center.x, y + (1.0 - come) * e * 0.7 - go * e * 0.5);
        let half = vec2(full * 0.5 + e * 0.9, e * 0.95);
        c.scope(l * 2 + 900_000);
        c.rect(mid + vec2(0.0, e * 0.2), half, RectLook::fill(Rgb(0.0, 0.0, 0.0).a(0.3 * alpha)).radius(half.y).feather(e * 0.7));
        c.rect(mid, half, RectLook::fill(Rgb(0.07, 0.07, 0.08).a(0.86 * alpha)).radius(half.y));
        for w in &words {
            let sw = &song.words[w.word];
            let on = smooth(f.since(sw.start - 0.05) / 0.14);
            let color = Rgb(0.62, 0.62, 0.65).mix(f.theme.lyric, on);
            c.scope(w.word);
            if let Some((icon, ix)) = w.icon {
                let pose = Pose { scale: 0.86 + 0.14 * on, ..Pose::still(Ink::new(Rgb(0.4, 0.4, 0.43).mix(f.theme.secondary, on)).alpha(alpha)) };
                c.icon(icon, vec2(mid.x - full * 0.5 + ix, mid.y), ICON * e, &pose);
            }
            let shaped = w.shaped.clone();
            c.word(&shaped, vec2(mid.x - full * 0.5 + w.text_x, mid.y + shaped.cap * 0.5 * e), e, |_, _| {
                Some(Pose::still(Ink::new(color).alpha(alpha)))
            });
        }
    }
}
