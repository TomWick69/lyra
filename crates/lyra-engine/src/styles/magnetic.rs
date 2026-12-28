//! Pictures made of small dots. The dots leave the picture to spell the words,
//! go back afterwards, and part around the pointer.

use super::*;
use crate::canvas::RectLook;
use std::f32::consts::TAU;

/// Pushes a dot away from the pointer.
fn part(f: &Frame, p: Vec2) -> Vec2 {
    let Some(m) = f.pointer else { return p };
    let d = p - m;
    let r = f.em * 1.7;
    let near = (-d.length_squared() / (r * r)).exp();
    p + d.normalize_or(vec2(0.0, -1.0)) * near * r * 0.85
}

/// Spells the current phrase with dots borrowed from the picture. `home` says where
/// a borrowed dot lives; the numbers of borrowed dots go to `taken`.
fn spell(f: &Frame, c: &mut Canvas, middle: Vec2, em: f32, total: usize, taken: &mut [f32], home: impl Fn(usize, f64) -> Vec2) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.5 <= f.t);
    let r = em * 0.027;
    for (n, p) in song.phrases[next.saturating_sub(2)..next].iter().enumerate() {
        let id = next.saturating_sub(2) + n;
        if f.t > p.leave + 0.7 {
            continue;
        }
        let mut em = em;
        for r in &p.rows {
            em = fit(f, c.text, r.clone(), em, false, f.size.x * 0.86);
        }
        let height = em * 1.12;
        let mut y = middle.y - (p.rows.len() as f32 - 1.0) * height * 0.5;
        for rng in &p.rows {
            let (words, full) = row(f, c.text, rng.clone(), em, false);
            for w in &words {
                let sw = &song.words[w.word];
                if f.t < sw.start - 0.5 {
                    continue;
                }
                let dots = c.text.dots(f.font, &sw.text, 0.056);
                let origin = vec2(middle.x - full * 0.5 + w.text_x, y + w.shaped.cap * 0.5 * em);
                let width = w.shaped.width.max(0.1);
                let glint = (-f.since(sw.start).max(0.0) * 2.2).exp() * smooth(f.since(sw.start - 0.1) / 0.1);
                let color = f.theme.lyric.mix(Rgb::WHITE, 0.45 * glint);
                c.scope(id * 100_000 + w.word);
                for (k, d) in dots.iter().enumerate() {
                    let which = (hash(w.word * 977 + k, 21) * total as f32) as usize % total;
                    let late = d.x / width * 0.12 + hash(k, 22) * 0.09;
                    // Snaps into place as the word is sung.
                    let come = in_out(f.since(sw.start - 0.34) / 0.42 - late * 0.8);
                    let go = in_out((f.since(p.leave - 0.05) - hash(k, 23) * 0.18) / 0.45);
                    let there = come * (1.0 - go);
                    if there <= 0.001 {
                        // Still at home, where the picture draws it.
                        continue;
                    }
                    taken[which] = taken[which].max(there);
                    let live = 0.012 * vec2((f.wall as f32 * 2.0 + k as f32).sin(), (f.wall as f32 * 1.7 + k as f32 * 1.3).cos());
                    let target = origin + (*d + live) * em;
                    let from = home(which, f.t);
                    let bend = (target - from).perp() * 0.22 * (hash(k, 24) - 0.5) * (there * (1.0 - there) * 4.0);
                    let at = part(f, from.lerp(target, there) + bend);
                    let col = f.theme.secondary.mix(color, there);
                    c.rect(at, Vec2::splat(r * (1.0 + 0.35 * glint)), RectLook::fill(col.a(smooth(there * 3.0))).radius(r * 2.0));
                }
            }
            y += height;
        }
    }
}

/// A spinning record, drawn in dots along its grooves.
pub fn record(f: &Frame, c: &mut Canvas) {
    let radius = f.unit(0.36);
    // Rings from the label outwards, dots evenly spaced along each.
    const RINGS: usize = 13;
    let mut spots: Vec<(f32, f32, f32)> = Vec::with_capacity(1100);
    for ring in 0..RINGS {
        let rr = 0.36 + 0.64 * ring as f32 / (RINGS - 1) as f32;
        let n = (rr * 118.0) as usize;
        for k in 0..n {
            spots.push((rr, k as f32 / n as f32 * TAU + ring as f32 * 0.7, ring as f32));
        }
    }
    // 33 and a third turns a minute.
    let speed = TAU as f64 * (100.0 / 3.0) / 60.0;
    let center = f.center;
    let tilt = 0.9;
    let home = move |i: usize, t: f64| {
        let (rr, a, _) = spots[i];
        let a = a + ((t * speed) % TAU as f64) as f32;
        center + vec2(a.cos(), a.sin() * tilt) * rr * radius
    };
    let total = (0..RINGS).map(|r| ((0.36 + 0.64 * r as f32 / (RINGS - 1) as f32) * 118.0) as usize).sum::<usize>();
    let mut taken = vec![0.0f32; total];
    let em = f.em * 1.12;
    spell(f, c, center, em, total, &mut taken, &home);
    let dim = {
        // The record steps back while there are words in front of it.
        let song = f.song;
        let next = song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
        next.checked_sub(1).map_or(0.0, |i| {
            let p = &song.phrases[i];
            smooth(f.since(p.start - 0.3) / 0.4) * (1.0 - smooth(f.since(p.leave) / 0.5))
        })
    };
    for (i, t) in taken.iter().enumerate() {
        if *t > 0.95 {
            continue;
        }
        let p = home(i, f.t);
        let d = p - center;
        // Light catches the grooves in two opposite wedges.
        let a = (d.y / tilt).atan2(d.x);
        let shine = ((a * 2.0 + 0.9).cos() * 0.5 + 0.5).powi(3);
        let behind = 1.0 - smooth((d.y.abs() - em * 0.45) / (em * 0.5));
        let alpha = (0.5 + 0.5 * shine) * (1.0 - t) * (1.0 - 0.8 * dim * behind);
        let bounce = 1.0 + f.beat * 0.6 * shine;
        c.scope(800_000 + i);
        c.dot(part(f, p), f.em * 0.027 * bounce, f.theme.secondary.mix(f.theme.lyric, shine * 0.8).a(alpha));
    }
    c.scope(799_000);
    let label = radius * 0.27;
    let hide = 1.0 - 0.72 * dim;
    c.cover(center, vec2(label, label * tilt), label, hide, false);
    c.dot(center, label * 0.09, Rgb(0.0, 0.0, 0.0).a(hide));
}

/// A rose of dots, swaying on its stem.
pub fn rose(f: &Frame, c: &mut Canvas) {
    let u = f.unit(0.0112);
    let w = f.wall as f32;
    let root = f.center + vec2(0.0, 43.0 * u);
    let sway = |h: f32, t: f32| ((t * 0.9).sin() * 2.6 + (t * 0.47 + 1.0).sin() * 1.8) * h * h * u;
    // The bloom: petals wound in a golden spiral, wider and flatter outwards.
    let mut petals: Vec<(Vec2, f32)> = Vec::with_capacity(1200);
    const PETALS: usize = 21;
    for p in 0..PETALS {
        let k = p as f32 / (PETALS - 1) as f32;
        let a = p as f32 * 2.399_963;
        let reach = 2.2 + 14.0 * k.powf(0.72);
        let wide = 2.4 + 8.2 * k;
        let n = 16 + (46.0 * k) as usize;
        for i in 0..n {
            let s = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
            // The curled rim of the petal, and a fainter fold inside it.
            for fold in 0..2 {
                let lift = (1.0 - s * s).max(0.0).sqrt();
                let out = reach - wide * 0.55 * (1.0 - lift) - fold as f32 * wide * 0.17;
                let side = s * wide * 0.92;
                let q = Vec2::from_angle(a).rotate(vec2(out, side));
                let q = vec2(q.x, q.y * 0.86 - 1.6 * (1.0 - k));
                if fold == 0 || i % 2 == 0 {
                    petals.push((q, k * 0.8 + 0.2 * lift - fold as f32 * 0.16));
                }
            }
        }
    }
    let head = 64.0;
    let open = 1.0 + 0.025 * (w * 0.8).sin() + 0.05 * f.beat;
    let bloom = |t: f32| root + vec2(sway(1.0, t), -head * u);
    let nod = |t: f32| 0.05 * (t * 0.9 + 0.5).sin();
    let total = petals.len();
    let shift = f.wall - f.t;
    let home = |i: usize, t: f64| {
        let t = (t + shift) as f32;
        bloom(t) + Vec2::from_angle(nod(t)).rotate(petals[i].0) * u * open
    };
    let mut taken = vec![0.0f32; total];
    let words_at = f.center + vec2(0.0, 11.0 * u);
    spell(f, c, words_at, f.em * 1.08, total, &mut taken, home);

    let busy = |p: Vec2| 1.0 - 0.8 * (-((p.y - words_at.y) / (f.em * 0.9)).powi(2)).exp();
    let size = f.em * 0.024;
    // Stem and leaves.
    let stem = f.theme.secondary.mix(Rgb::hex(0x3f8f5a), 0.62);
    for i in 0..58 {
        let h = i as f32 / 57.0;
        for side in 0..2 {
            let x = (side as f32 - 0.5) * 0.9 + 1.6 * (h * 3.0).sin();
            let p = root + vec2(sway(h, w) + x * u * (1.0 - 0.3 * h), -h * (head - 8.0) * u);
            c.scope(810_000 + i * 2 + side);
            c.dot(part(f, p), size * 0.92, stem.a(0.85 * busy(p)));
        }
    }
    for (leaf, (h, dir)) in [(0.3f32, 1.0f32), (0.46, -1.0)].into_iter().enumerate() {
        let base = root + vec2(sway(h, w) + 1.6 * (h * 3.0).sin() * u, -h * (head - 8.0) * u);
        let flutter = 0.1 * (w * 1.4 + leaf as f32 * 2.0).sin();
        let mut n = 0;
        for i in 0..22 {
            let t = i as f32 / 21.0;
            let half = (t * std::f32::consts::PI).sin().powf(0.8) * 3.1;
            let across = (half * 1.15) as i32;
            for j in -across..=across {
                let y = if across == 0 { 0.0 } else { j as f32 / across as f32 * half };
                let q = Vec2::from_angle(-0.62 + flutter).rotate(vec2(t * 13.0, y));
                let p = base + vec2(q.x * dir, q.y) * u;
                c.scope(820_000 + leaf * 1000 + n);
                n += 1;
                let vein = if j == 0 { 1.0 } else { 0.62 };
                c.dot(part(f, p), size * 0.85, stem.a(vein * busy(p)));
            }
        }
    }
    let t = f.t;
    for i in 0..total {
        if taken[i] > 0.95 {
            continue;
        }
        let p = home(i, t);
        let shade = petals[i].1.clamp(0.0, 1.0);
        let gust = 0.5 + 0.5 * (w * 1.6 - petals[i].0.x * 0.25 + petals[i].0.y * 0.1).sin();
        let col = f.theme.secondary.mix(f.theme.lyric, (shade * 0.85 + gust * 0.2).min(1.0));
        c.scope(830_000 + i);
        c.dot(part(f, p), size * (0.85 + 0.35 * shade), col.a((0.5 + 0.5 * shade) * (1.0 - taken[i]) * busy(p)));
    }
}
