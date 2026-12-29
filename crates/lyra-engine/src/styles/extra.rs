//! Styles of Lyra's own.

use super::*;
use crate::canvas::{lean, RectLook};
use glam::Affine2;

/// The lines around the one being sung, each word filling as it is held.
pub fn karaoke(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(last) = song.lines.len().checked_sub(1) else { return };
    let now = song.line_at(f.t + 0.3).unwrap_or(0);
    let em = f.em * 0.86;
    let max = f.size.x * 0.66;
    let left = f.center.x - max * 0.5;
    let height = em * 1.18;
    let gap = em * 0.55;
    let (lo, hi) = (now.saturating_sub(5), (now + 5).min(last + 1));
    let blocks: Vec<Vec<Range<usize>>> = (lo..hi).map(|l| wrap_rows(f, c.text, l, em, max)).collect();
    let tall = |l: usize| blocks[l - lo].len() as f32 * height + gap;

    let begun = |l: usize| f.since(song.lines[l].start - 0.3);
    // Where the stack has got to, counted in lines: a whole number when it rests.
    let pos = now as f32 - 1.0 + smooth(begun(now) / 0.35);
    // It is pulled along by springs, the lower lines a beat behind the upper ones, and in
    // quick songs it may still be moving from the line before.
    let pull = |l: usize| -> f32 {
        (lo.max(now.saturating_sub(3)) + 1..=now)
            .map(|k| {
                let lag = (l as f32 - k as f32 + 1.0).max(0.0) * 0.045;
                let stiff = lerp(82.0, 108.0, hash(k, 880));
                (1.0 - spring(begun(k) - 0.02 - lag, stiff, stiff.sqrt() * lerp(1.7, 1.95, hash(k, 881)))) * tall(k - 1)
            })
            .sum()
    };
    let mut top = f.center.y - height * 0.5;
    // In a long break the stack opens up, and the dots pass through the middle.
    let mut open = 0.0;
    if let Some((from, to)) = pause(song, now) {
        open = smooth(f.since(from - 0.5) / 0.6) * (1.0 - smooth(f.since(to - 0.45) / 0.45));
        top += open * (gap * 0.5 - tall(now) + height * 0.5);
    }
    for l in lo..now {
        top -= tall(l);
    }
    let mut spots = Vec::new();
    for l in lo..hi {
        let d = (l as f32 - pos).abs();
        let live = (1.0 - d).max(0.0) * (1.0 - 0.75 * open);
        let part = if l > now { 0.5 } else { -0.5 } * open * height;
        let mut y = top + pull(l) + part;
        let fade = (1.0 - smooth((d - 1.0) / 3.0)) * lerp(0.5, 1.0, live);
        let soft = (d - 0.6).clamp(0.0, 3.0) * 0.022 * em * (1.0 - live);
        // Lines away from the middle hang a little crooked, and straighten as they come.
        let crooked = (hash(l, 882) - 0.5) * 0.028 * (d - 0.2).clamp(0.0, 1.6);
        let old = c.xf;
        for r in &blocks[l - lo] {
            let (words, full) = row(f, c.text, r.clone(), em, false);
            // The other voice sings from the other side.
            let left = if song.lines[l].other_voice != song.rtl { left + max - full } else { left };
            let hinge = vec2(left, y + height * 0.5);
            c.xf = old * Affine2::from_translation(hinge) * Affine2::from_angle(crooked) * Affine2::from_translation(-hinge);
            for w in &words {
                let sw = &song.words[w.word];
                let held = (sw.end - sw.start) as f32;
                let through = (f.since(sw.start) / held.max(0.08)).clamp(0.0, 1.0);
                let shaped = w.shaped.clone();
                if close_by(f, w.word) {
                    spots.push((w.word, vec2(left + w.x + w.width * 0.5, y + height * 0.5)));
                }
                let sung = f.theme.secondary.mix(f.theme.lyric.mix(Rgb::WHITE, 0.25), if l < now { live } else { 1.0 });
                let mut ink = Ink::new(sung).alpha(fade).blur(soft);
                ink.right = f.theme.secondary;
                let mut split = through * (shaped.width + 0.3) * em - 0.12 * em;
                if shaped.rtl {
                    split = shaped.width * em - split;
                    std::mem::swap(&mut ink.color, &mut ink.right);
                }
                ink.split = Some(split);
                let up = smooth(through * 1.6) * live * lerp(0.03, 0.06, hash(w.word, 883));
                // On a long note a swell runs through the letters, and they glow.
                let long = smooth((held - 0.6) / 0.5) * live;
                let n = shaped.letters.len() as f32;
                c.scope(w.word);
                c.stay(w.word, f.since(sw.start) * live);
                c.word(&shaped, vec2(left + w.text_x, y + height * 0.5 + shaped.cap * 0.5 * em), em, |i, _| {
                    let crest = through * (n + 3.0) - 1.5 - i as f32;
                    let swell = long * (-(crest / 1.5).powi(2)).exp();
                    let ink = ink.glow(swell * 0.8);
                    Some(Pose { shift: vec2(0.0, -up - 0.05 * swell), scale: 1.0 + 0.07 * swell, ..Pose::still(ink) })
                });
            }
            y += height;
        }
        c.xf = old;
        top += tall(l);
    }
    follow(f, c, 0.2, 0.08, 0.2, &spots);
}

/// A sign being switched on, tube by tube.
pub fn neon(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    for id in next.saturating_sub(2)..next {
        let p = &song.phrases[id];
        let going = f.since(p.leave - 0.26);
        let dark = smooth((going - 0.12) / 0.18);
        if dark >= 1.0 {
            continue;
        }
        let mood = Mood::of(id);
        let own = |k: usize| hash(id, 890 + k);
        // The next sign is hung once the last one is dark.
        let free = id.checked_sub(1).map_or(f64::MIN, |k| song.phrases[k].leave - 0.06);
        let hung = smooth(f.since(free.max(p.start - 0.3)) / 0.18) * (1.0 - dark);
        let mut em = f.em * 1.1;
        for r in &p.rows {
            em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.84);
        }
        let height = em * 1.3;
        let mut y = f.center.y - (p.rows.len() as f32 - 1.0) * 0.5 * height;
        // In most signs one tube is worn out, and buzzes.
        let tired = (own(0) < 0.65).then(|| {
            let w = p.words();
            (w.start + (own(1) * w.len() as f32) as usize, 1 + (own(2) * 4.0) as usize)
        });
        let old = c.xf;
        c.xf = old * mood.body(f.center, f.em * 2.4, f.since(p.start - 0.2), going);
        for r in &p.rows {
            let (words, full) = row(f, c.text, r.clone(), em, f.icons);
            let left = f.center.x - full * 0.5;
            for w in &words {
                let sw = &song.words[w.word];
                let x = f.since(sw.start - 0.03);
                // Off, a stutter, then steady. Going off, it stutters again.
                let strike = |k: usize| -> f32 {
                    let x = x - k as f32 * 0.018 - hash(w.word * 31 + k, 891) * 0.05;
                    if x < 0.0 {
                        return 0.0;
                    }
                    let tick = (x / 0.035) as usize;
                    let mut on = if x < 0.24 && hash(w.word * 31 + k, tick) < 0.42 { 0.15 } else { smooth(x / 0.05) };
                    let off = going - hash(w.word * 31 + k, 892) * 0.1;
                    if off > 0.0 {
                        on *= if off < 0.08 && hash(w.word * 31 + k, 900 + (off / 0.03) as usize) < 0.4 { 0.7 } else { 1.0 - smooth(off / 0.08) };
                    }
                    if tired == Some((w.word, k)) && x > 0.3 {
                        let tick = (f.wall * 14.0) as usize;
                        on *= if hash(tick, 893) < 0.16 { 0.35 } else { 0.9 };
                    }
                    on
                };
                // A faint mains hum.
                let hum = 0.94 + 0.06 * f.wave(31.0, id as f32) + 0.12 * f.beat;
                let tube = f.theme.secondary.mix(Rgb(0.12, 0.12, 0.13), 0.72);
                c.scope(w.word * 2);
                if let Some((icon, ix)) = w.icon {
                    let on = strike(0);
                    let col = tube.mix(f.theme.light_b.mix(Rgb::WHITE, 0.45), on);
                    let ink = Ink::new(col).alpha(hung * lerp(0.5, 1.0, on)).glow(0.85 * on * hum);
                    c.icon(icon, vec2(left + ix, y), ICON * em, &Pose::still(ink));
                }
                c.scope(w.word * 2 + 1);
                let shaped = w.shaped.clone();
                // Light on the wall behind the tubes.
                let wash = strike(2) * hung * hum;
                let mid = vec2(left + w.text_x + shaped.width * em * 0.5, y);
                let core = vec2(shaped.width * em * 0.36, em * 0.1);
                c.rect(mid, core, RectLook::fill(f.theme.light_a.a(0.6 * wash)).radius(em).feather(em * 0.95));
                c.word(&shaped, vec2(left + w.text_x, y + shaped.cap * 0.5 * em), em, |k, _| {
                    let on = strike(k + 1);
                    let hot = f.theme.lyric.mix(Rgb::WHITE, 0.5);
                    let ink = Ink::new(tube.mix(hot, on)).alpha(hung * lerp(0.5, 1.0, on)).glow(0.85 * on * hum);
                    Some(Pose::still(ink))
                });
            }
            y += height;
        }
        c.xf = old;
    }
}

/// One word at a time, as large as it will go.
pub fn solo(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.05 <= f.t).checked_sub(1) else { return };
    // Which way a word is thrown in, and so which way it pushes out the one before.
    let throw = |i: usize| {
        let (a, side) = (hash(i, 77), if hash(i, 78) < 0.5 { -1.0 } else { 1.0 });
        if a < 0.36 { vec2(side, 0.0) } else if a < 0.72 { vec2(0.0, side) } else { Vec2::ZERO }
    };
    for i in now.saturating_sub(3)..=now {
        let sw = &song.words[i];
        let own = |k: usize| hash(i, 79 + k);
        let x = f.since(sw.start - 0.05);
        let shaped = c.text.shape(f.font, bare(&sw.text));
        let em = (f.size.x * 0.7 / shaped.width.max(0.3)).min(f.em * 3.6);
        // Pushed out by the next word, or fading when nothing follows.
        let gone = smooth(f.since(sw.end + 1.1) / 0.3);
        let shoved = if i < now { smooth(f.since(song.words[i + 1].start - 0.05) / 0.13) } else { 0.0 };
        if gone >= 1.0 || shoved >= 1.0 {
            continue;
        }
        let stiff = lerp(340.0, 480.0, own(0));
        let hit = spring(x, stiff, stiff.sqrt() * lerp(1.15, 1.5, own(1)));
        let left = 1.0 - hit;
        let from = throw(i);
        // Some come from the side, some from above or below, and the rest land on us or
        // spring up from the floor.
        let (size, stretch) = match () {
            _ if from != Vec2::ZERO => (1.0 - 0.24 * left, 0.0),
            _ if own(2) < 0.5 => (1.0 + 0.55 * left, 0.0),
            _ => (1.0 - 0.15 * left, 0.45 * left),
        };
        // It keeps growing, slower and slower.
        let slow = 0.12 * (1.0 - (-x * 0.5).exp());
        let size = size + slow + f.beat * 0.03;
        let out = if i < now { throw(i + 1) } else { Vec2::ZERO };
        let pose = Pose {
            shift: from * left * 0.36 - out * shoved * 0.2,
            turn: (own(3) - 0.5) * 0.16 * left + (own(4) - 0.5) * 0.16 * shoved,
            scale: size.max(0.0) * (1.0 + if out == Vec2::ZERO { 0.22 } else { -0.08 } * shoved.max(gone)),
            skew: from.x * 0.4 * left + (out.x * 0.35 + (own(5) - 0.5) * 0.4) * shoved,
            stretch: stretch.clamp(-0.5, 0.8),
            ..Pose::still(Ink::new(Rgb::WHITE))
        };
        let alpha = smooth(x / 0.05) * (1.0 - gone) * (1.0 - shoved);
        let soft = left.abs() * em * 0.05 + shoved.max(gone) * em * 0.08;
        c.posed(&pose, f.center, em, |c| {
            c.scope(i * 2);
            if sw.emphasis {
                let half = vec2(shaped.width * em * 0.5 + em * 0.14, em * 0.56);
                let w = sweep(x / 0.22);
                let at = f.center - vec2(half.x * (1.0 - w), 0.0);
                c.rect(at, vec2(half.x * w, half.y), RectLook::fill(f.theme.highlight.a(alpha)).radius(em * 0.03));
            }
            let color = if sw.emphasis {
                f.theme.ink
            } else if i % 3 == 2 {
                f.theme.secondary.mix(f.theme.lyric, 0.35)
            } else {
                f.theme.lyric
            };
            let mut ink = Ink::new(color).alpha(alpha).blur(soft);
            ink.shadow = if sw.emphasis { 0.0 } else { 1.0 };
            c.scope(i * 2 + 1);
            c.stay(i, x);
            c.word(&shaped, f.center + vec2(-shaped.width * 0.5, shaped.cap * 0.5) * em, em, |_, _| Some(Pose::still(ink)));
        });
    }
}

/// One small line near the bottom, for when there is work to do.
pub fn caption(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let em = f.em * 0.42;
    let y = (f.center.y + f.size.y * 0.4).min(f.size.y - f.floor - em * 2.2);
    let pill = |c: &mut Canvas, mid: Vec2, half: Vec2, alpha: f32| {
        let shade = RectLook::fill(Rgb(0.0, 0.0, 0.0).a(0.3 * alpha)).radius(half.y).feather(half.y * 0.75);
        c.rect(mid + vec2(0.0, half.y * 0.2), half, shade);
        c.rect(mid, half, RectLook::fill(Rgb(0.07, 0.07, 0.08).a(0.86 * alpha)).radius(half.y));
    };
    // What is playing, while there is nothing to read yet.
    if let Some(first) = song.intro(4.5) {
        let come = smooth(f.since(0.6) / 0.35);
        let go = smooth(f.since((first - 1.0).min(5.0)) / 0.3);
        let alpha = come * (1.0 - go);
        if alpha > 0.0 {
            let what = if song.artist.is_empty() { song.title.clone() } else { format!("{} \u{b7} {}", song.title, song.artist) };
            let wide = c.measure(f.font, &what) + 1.25;
            let e = em.min(f.size.x * 0.8 / wide);
            let mid = vec2(f.center.x, y + (1.0 - come) * e * 0.7 - go * e * 0.5);
            c.scope(899_000);
            pill(c, mid, vec2(wide * 0.5 + 0.9, 0.95) * e, alpha);
            let left = mid.x - wide * e * 0.5;
            let ink = Ink::new(f.theme.secondary).alpha(alpha);
            c.icon(Icon { name: "music-notes", struck: false }, vec2(left + e * 0.45, mid.y), e, &Pose::still(ink));
            c.label(f.font, &what, vec2(left + e * 1.25, mid.y + e * 0.36), e, 0.0, Ink::new(f.theme.lyric).alpha(alpha));
        }
    }
    let Some(now) = song.lines.partition_point(|l| l.start - 0.25 <= f.t).checked_sub(1) else { return };
    for l in now.saturating_sub(2)..=now {
        let line = &song.lines[l];
        let come = smooth(f.since(line.start - 0.25) / 0.28);
        let over = smooth(f.since(line.end + 2.4) / 0.4);
        let go = if l < now { over.max(smooth(f.since(song.lines[l + 1].start - 0.25) / 0.2)) } else { over };
        let alpha = come * (1.0 - go);
        if alpha <= 0.0 {
            continue;
        }
        let e = fit(f, c.text, line.words.clone(), em, f.icons, f.size.x * 0.8);
        let (words, full) = row(f, c.text, line.words.clone(), e, f.icons);
        let mid = vec2(f.center.x, y + (1.0 - come) * e * 0.7 - go * e * 0.5);
        let half = vec2(full * 0.5 + e * 0.9, e * 0.95);
        // It leans as it is pulled away, by no more than a hair: there is work to do.
        let slant = (hash(l, 895) - 0.5) * 0.3 * go;
        let hinge = Affine2::from_translation(mid) * lean(slant) * Affine2::from_translation(-mid);
        c.with(hinge, |c| {
            c.scope(l * 2 + 900_000);
            pill(c, mid, half, alpha);
            for w in &words {
                let sw = &song.words[w.word];
                let on = smooth(f.since(sw.start - 0.05) / 0.14);
                let color = Rgb(0.62, 0.62, 0.65).mix(f.theme.lyric, on);
                c.scope(w.word);
                if let Some((icon, ix)) = w.icon {
                    let ink = Ink::new(Rgb(0.4, 0.4, 0.43).mix(f.theme.secondary, on)).alpha(alpha);
                    let pose = Pose { scale: 0.86 + 0.14 * on, ..Pose::still(ink) };
                    c.icon(icon, vec2(mid.x - full * 0.5 + ix, mid.y), ICON * e, &pose);
                }
                let at = vec2(mid.x - full * 0.5 + w.text_x, mid.y + w.shaped.cap * 0.5 * e);
                c.word(&w.shaped, at, e, |_, _| Some(Pose::still(Ink::new(color).alpha(alpha))));
            }
        });
    }
}
