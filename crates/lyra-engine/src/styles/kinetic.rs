//! Styles where the words themselves are the picture.

use super::*;
use crate::canvas::Lens;
use glam::{EulerRot, Quat};

/// Words land one by one on a wall of type that drifts in space.
pub fn ship(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    // Every phrase row is stretched to the width of the wall, newest first.
    let begun = song.phrases.partition_point(|p| p.start - 0.2 <= f.t);
    let mut rows = song.phrases[..begun]
        .iter()
        .rev()
        .flat_map(|p| p.rows.iter().rev())
        .skip_while(|r| song.words[r.start].start - 0.2 > f.t)
        .peekable();
    let Some(first) = rows.peek() else { return };
    let width = f.em * 6.6;
    // Each landing knocks the wall back a little, and turns it from where it was hit.
    let mut knock = 0.0;
    let mut twist = vec2(0.0, 0.0);
    if let Some(i) = song.word_at(f.t) {
        for k in i.saturating_sub(2)..=i {
            let x = f.since(song.words[k].start + 0.05);
            if x > 0.0 {
                let hit = (-x * 9.0).exp() * (x * 30.0).sin() * lerp(0.3, 0.65, hash(k, 811));
                knock += hit;
                twist += vec2(hash(k, 812) - 0.5, hash(k, 813) - 0.5) * hit;
            }
        }
    }
    let turn = Quat::from_euler(
        EulerRot::YXZ,
        0.34 * f.wave(0.31, 0.0) + 0.05 * f.wave(0.83, 1.0) + twist.x * 0.07,
        -0.12 + 0.11 * f.wave(0.23, 1.57) + 0.03 * f.wave(0.61, 0.6) + knock * 0.02 + twist.y * 0.05,
        0.05 * f.wave(0.19, 0.0) + twist.x * 0.03,
    );
    // The wall rises as each new row begins, never twice at quite the same speed.
    let rise = in_out(f.since(song.words[first.start].start - 0.2) / lerp(0.32, 0.46, hash(first.start, 814)));
    // Its size, and how far it reaches above and below its baseline.
    let measure = |c: &mut Canvas, r: &Range<usize>| {
        let (words, natural) = row(f, c.text, r.clone(), f.em, false);
        let em = (f.em * width / natural.max(1.0)).clamp(f.em * 0.62, f.em * 2.1);
        let (top, low) = reach(words.iter().map(|w| &w.shaped));
        (em, em * top, em * low)
    };
    let mut next = measure(c, first);
    let mut y = f.center.y + f.em * 2.1;
    let mut hush = 1.0;
    let mut until = f.t;
    let mut spots = Vec::new();
    c.in_space(f.center, turn, f.em * (1.4 + 0.5 * f.wave(0.17, 0.0)) + knock * f.em * 0.7, |c| {
        let mut age = 0;
        while let Some(r) = rows.next() {
            // A long silence clears the wall for good.
            hush *= 1.0 - smooth((until.min(f.t) - song.words[r.end - 1].end - 1.9) as f32 / 0.7);
            until = song.words[r.start].start;
            // As tight as it goes without running into the row above.
            let (em, top, _) = next;
            next = rows.peek().map_or(next, |r| measure(c, r));
            let height = (em * 0.93).max(top + next.2 + f.em * 0.03);
            if age == 0 {
                y += height * (1.0 - rise);
            }
            let above = (f.center.y + f.em * 2.6 - y) / (f.em * 6.8);
            let fade = hush * (1.0 - smooth((above - 0.35) / 0.6));
            if fade <= 0.0 {
                break;
            }
            let old = if age == 0 { 0.0 } else { (age as f32 - 1.0 + rise) * 0.45 };
            let (words, full) = row(f, c.text, r.clone(), em, false);
            let left = f.center.x - full * 0.5;
            for p in &words {
                let sw = &song.words[p.word];
                if close_by(f, p.word) {
                    let [x, y, ..] = c.project(vec2(left + p.x + p.width * 0.5, y - em * 0.6));
                    spots.push((p.word, vec2(x, y)));
                }
                let own = |k: usize| hash(p.word, 820 + k);
                let x = f.since(sw.start - 0.13);
                if x <= 0.0 {
                    continue;
                }
                // Thrown from a different spot each time; some spin in, some come flat.
                let far = 1.0 - in_cubic(x / lerp(0.15, 0.2, own(0)));
                let after = f.since(sw.start + 0.04);
                let hot = (-after.max(0.0) * 2.4).exp();
                let base = f.theme.lyric.mix(f.theme.secondary, old.min(1.0));
                let color = base.mix(Rgb::WHITE, hot * 0.45);
                c.depth = -far * f.size.y * lerp(0.7, 1.0, own(1));
                c.scope(p.word * 2);
                c.stay(p.word, after);
                let ink = Ink::new(color).alpha(smooth(x / 0.1) * fade).blur(far * em * 0.1).weight(0.012);
                // The impact: squashed for a moment, and a shiver.
                let ring = if after > 0.0 { (-after * 13.0).exp() * (after * 42.0).cos() } else { 0.0 };
                let pose = Pose {
                    shift: vec2((own(2) - 0.5) * 0.5, (own(3) - 0.5) * 0.4) * far,
                    turn: (own(4) - 0.5) * 0.55 * far + (own(5) - 0.5) * 0.03 * ring,
                    skew: (own(6) - 0.5) * 0.5 * far,
                    stretch: -0.05 * ring,
                    ..Pose::still(ink)
                };
                let shaped = p.shaped.clone();
                // It flies as one piece, so it turns about the middle of the word.
                let pivot = vec2(left + p.text_x + shaped.width * em * 0.5, y - shaped.cap * 0.5 * em);
                c.posed(&pose, pivot, em, |c| c.word(&shaped, vec2(left + p.text_x, y), em, |_, _| Some(Pose::still(ink))));
            }
            c.depth = 0.0;
            y -= height;
            age += 1;
        }
    });
    follow(f, c, 0.2, 0.3, 0.5, &spots);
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
    let sung = song.words.partition_point(|w| w.start - 0.12 <= f.t);
    let em = f.em * 1.95;
    let height = em * 0.98;
    // The drum turns a little quicker or slower each time, and settles by a hair.
    let at = (0..sung).rev().take(4).fold(sung as f32 - 1.0, |s, i| {
        let x = f.since(song.words[i].start - 0.12);
        s - (1.0 - out_back(in_out(x / lerp(0.27, 0.36, hash(i, 830))), lerp(0.0, 0.5, hash(i, 831))))
    });
    c.lens = Some(Lens { center: f.center, radius: vec2(em * 3.4, em * 1.55), power: 0.62 });
    let seen = sung.saturating_sub(5)..(sung + 2).min(song.words.len());
    // How far down each of them is. Tails below and tall letters above get the room they need.
    let mut down = vec![0.0f32];
    for i in seen.clone() {
        let [a, b] = [i, (i + 1).min(song.words.len() - 1)].map(|i| c.text.shape(f.font, &song.words[i].text));
        let need = a.low + a.cap * 0.5 + b.top - b.cap * 0.5 + 0.06;
        down.push(down[down.len() - 1] + (need * em).max(height));
    }
    let gone_by = |k: f32| {
        let k = k - seen.start as f32;
        let n = (k.max(0.0) as usize).min(down.len().saturating_sub(2));
        if down.len() < 2 { 0.0 } else { lerp(down[n], down[n + 1], k - n as f32) }
    };
    let turned = gone_by(at);
    for i in seen.clone() {
        let d = i as f32 - at;
        if d.abs() > 2.6 {
            continue;
        }
        let near = 1.0 - smooth((d.abs() - 0.15) / 0.85);
        let edge = 1.0 - smooth((d.abs() - 0.9) / 0.9);
        let show = icons && f.icons;
        let e = fit(f, c.text, i..i + 1, em, show, em * 5.4);
        let (words, full) = row(f, c.text, i..i + 1, e, show);
        let p = &words[0];
        let own = |k: usize| hash(i, 832 + k) - 0.5;
        // Words lean and sidle a little while they roll, and stand straight in the middle.
        let away = d.clamp(-1.6, 1.6);
        let left = f.center.x - full * 0.5 + own(0) * em * 0.5 * away;
        let y = f.center.y + gone_by(i as f32) - turned;
        let color = f.theme.secondary.mix(f.theme.lyric, near);
        let alpha = edge * awake(f, i, 0.12, 1.6) * lerp(0.75, 1.0, near);
        let ink = Ink::new(color).alpha(alpha).weight(near * 0.018);
        let pose = Pose { turn: own(1) * 0.09 * away, skew: own(2) * 0.3 * away, ..Pose::still(ink) };
        c.scope(i);
        c.stay(i, f.since(song.words[i].start));
        c.posed(&pose, vec2(f.center.x, y), e, |c| {
            if let Some((icon, x)) = p.icon {
                let since = f.since(song.words[i].start);
                let mut pose = Pose::still(Ink::new(f.theme.secondary.mix(f.theme.highlight, near * 0.35)).alpha(alpha));
                let bob = (since * 14.0).sin() * (-since.max(0.0) * 6.0).exp() * near;
                pose.scale = lerp(0.7, 1.0, near) * (1.0 + 0.12 * bob);
                pose.turn = own(3) * 0.5 * bob;
                c.icon(icon, vec2(left + x, y), ICON * e, &pose);
            }
            let shaped = p.shaped.clone();
            c.word(&shaped, vec2(left + p.text_x, y + shaped.cap * 0.5 * e), e, |_, _| Some(Pose::still(ink)));
        });
    }
    c.lens = None;
}

/// A centred stack, small words sharing a row with the word they lead to.
pub fn visual(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.2 <= f.t);
    for id in next.saturating_sub(2)..next {
        let p = &song.phrases[id];
        let going = f.since(p.leave - 0.23);
        if going > GONE {
            continue;
        }
        let mood = Mood::of(id);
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
        let arrived = |r: &Range<usize>| {
            in_out_sine(f.since(song.words[r.start].start - 0.14) / lerp(0.3, 0.4, hash(r.start, 840)))
        };
        let open: f32 = rows.iter().map(arrived).sum();
        let mut y = f.center.y - (open - 1.0) * 0.5 * height;
        let half = f.em * 3.2;
        let old = c.xf;
        c.xf = old * mood.body(f.center, half * 0.6, f.since(p.start), going);
        for r in &rows {
            let e = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.8);
            let (words, full) = row(f, c.text, r.clone(), e, f.icons);
            let left = f.center.x - full * 0.5;
            for w in &words {
                let sw = &song.words[w.word];
                let x = f.since(sw.start - 0.05);
                let sung = 1.0 - smooth(f.since(sw.end + 0.1) / 0.5);
                let own = |k: usize| hash(w.word, 841 + k);
                c.scope(w.word * 2);
                c.stay(w.word, x);
                if let Some((icon, ix)) = w.icon {
                    // The icon is the event: it springs in and stays lively.
                    let s = spring(x, lerp(210.0, 300.0, own(0)), lerp(12.0, 17.0, own(1)));
                    let mut pose = Pose::still(Ink::new(f.theme.secondary.mix(f.theme.highlight, 0.35 * sung)));
                    pose.scale = s.max(0.0);
                    pose.turn = (1.0 - s) * lerp(-1.2, 1.2, own(2)) + 0.05 * f.wave(2.0, w.word as f32);
                    pose.stretch = (1.0 - s) * 0.12;
                    pose.ink.alpha = smooth(x / 0.1);
                    mood.leave(&mut pose, w.word, (left + ix - f.center.x) / half, going);
                    c.icon(icon, vec2(left + ix, y), ICON * e, &pose);
                }
                c.scope(w.word * 2 + 1);
                c.stay(w.word, x);
                let step = stagger(sw, w.shaped.letters.len());
                let shaped = w.shaped.clone();
                let origin = left + w.text_x;
                c.word(&shaped, vec2(origin, y + shaped.cap * 0.5 * e), e, |i, lx| {
                    let mut p = mood.enter(w.word, i, x - (i as f64 * step) as f32 - 0.04);
                    p.shift *= 0.6;
                    let g = mood.leave(&mut p, w.word * 41 + i, (origin + lx * e - f.center.x) / half, going);
                    p.ink = p.ink.paint(f.theme.lyric).blur((p.ink.blur * 0.06 + g * 0.05) * e);
                    Some(p)
                });
            }
            y += height * arrived(r).max(0.02);
        }
        c.xf = old;
    }
}

/// The whole song on one rising wall; each word turns bold as it is sung.
pub fn wall(f: &Frame, c: &mut Canvas) {
    let light = c.text.font("sans-light");
    let font = if f.font == c.text.font("sans") { light } else { f.font };
    let f = &Frame { font, song: f.song, ..*f };
    let em = f.em * 0.72;
    let width = f.size.x * 0.62;
    let height = em * 1.24;
    let song = f.song;
    let now = song.line_at(f.t + 0.25).unwrap_or(0);
    let (lo, hi) = (now.saturating_sub(6), (now + 8).min(song.lines.len()));
    let rows: Vec<Vec<Range<usize>>> = (lo..hi).map(|l| wrap_rows(f, c.text, l, em, width)).collect();
    let gap = height * 0.34;
    let tall = |l: usize| rows[l - lo].len() as f32 * height + gap;
    // Glide so the line being sung sits in the middle. Some lines are pulled up briskly,
    // some drift, and in quick songs the wall is still settling from the ones before.
    let mut y = f.center.y - tall(now) * 0.5;
    for l in lo.max(now.saturating_sub(3)) + 1..=now {
        let go = in_out(f.since(song.lines[l].start - 0.25) / lerp(0.6, 0.85, hash(l, 850)));
        y += (1.0 - go) * (tall(l) + tall(l - 1)) * 0.5;
    }
    for l in lo..now {
        y -= tall(l);
    }
    let left = f.center.x - width * 0.5;
    let reach = f.size.y * 0.5;
    let mut spots = Vec::new();
    for l in lo..hi {
        // Only the words that are looked at, not everything there was.
        let quiet = 1.0 - smooth((f.since(song.lines[l].end) - 1.0) / 1.5);
        for r in &rows[l - lo] {
            let mid = y + height * 0.5;
            let edge = 1.0 - smooth(((mid - f.center.y).abs() / reach - 0.45) / 0.5);
            if edge > 0.0 {
                let (words, full) = row(f, c.text, r.clone(), em, false);
                let left = left + if song.rtl { width - full } else { 0.0 };
                for w in &words {
                    let sw = &song.words[w.word];
                    if close_by(f, w.word) {
                        spots.push((w.word, vec2(left + w.x + w.width * 0.5, mid)));
                    }
                    c.scope(w.word);
                    c.stay(w.word, f.since(sw.start) * quiet);
                    let n = w.shaped.letters.len().max(1) as f64;
                    let step = ((sw.end - sw.start) / n).min(0.09);
                    let shaped = w.shaped.clone();
                    c.word(&shaped, vec2(left + w.text_x, mid + shaped.cap * 0.5 * em), em, |i, _| {
                        let x = f.since(sw.start + i as f64 * step);
                        let on = smooth(x / 0.12);
                        let kick = if x > 0.0 { (-x * 7.0).exp() * smooth(x / 0.05) } else { 0.0 };
                        let color = f.theme.secondary.mix(f.theme.lyric, on);
                        let mut p = Pose::still(Ink::new(color).alpha(lerp(0.5, 1.0, on) * edge).weight(on * 0.022 + kick * 0.02));
                        let own = |k: usize| hash(w.word * 41 + i, 851 + k);
                        p.shift.y = -lerp(0.03, 0.1, own(0)) * kick;
                        p.scale = 1.0 + 0.1 * kick;
                        p.turn = (own(1) - 0.5) * 0.16 * kick;
                        Some(p)
                    });
                }
            }
            y += height;
        }
        y += gap;
    }
    follow(f, c, 0.2, 0.18, 0.36, &spots);
}

/// Three reels of words, and a picture that changes with them.
pub fn slot_machine(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let Some(now) = song.words.partition_point(|w| w.start - 0.18 <= f.t).checked_sub(1) else { return };
    let awake = |i: usize| awake(f, i, 0.18, 1.8);
    let em = f.em * 1.3;
    let height = em * 1.12;
    let icon_size = em * 2.3;
    let left = f.center.x - em * 2.6 + if f.icons { icon_size * 0.6 } else { 0.0 };
    let roll = |i: usize| f.since(song.words[i].start - 0.18);
    // One turn of a reel: fast, then a clunk into place. No two are oiled alike.
    let turn_in = |i: usize, x: f32| spring(x, lerp(165.0, 250.0, hash(i, 860)), lerp(17.0, 23.0, hash(i, 861)));
    // How much of a row on the side of a drum faces us: all of it in front, none one row away.
    let facing = |a: f32, edge: f32| ((a.cos() - edge.cos()) / (1.0 - edge.cos())).max(0.0);
    const ROW: f32 = 1.15;
    let reel = |c: &mut Canvas, i: usize, d: f32, y: f32, alpha: f32| {
        let a = d * ROW;
        if a.abs() > ROW || alpha <= 0.0 {
            return;
        }
        let e = fit(f, c.text, i..i + 1, em, false, em * 5.6);
        let shaped = c.text.shape(f.font, &song.words[i].text);
        let fresh = (-(f.t - song.words[i].start).max(0.0) as f32 * 1.6).exp();
        let color = f.theme.secondary.mix(f.theme.lyric, 0.45 + 0.55 * fresh.max(if i == now { 1.0 } else { 0.0 }));
        let ink = Ink::new(color).alpha(facing(a, ROW) * alpha).weight(0.008);
        let own = |k: usize| hash(i, 862 + k) - 0.5;
        // The reel wobbles on its axle while it turns.
        let pose = Pose { turn: own(0) * 0.12 * d, skew: own(1) * 0.55 * d, ..Pose::still(ink) };
        let at = y + a.sin() * height * 0.72;
        c.scope(i);
        c.stay(i, roll(i));
        // Each reel is seen through its own window.
        c.cut(y - em * 0.61, y + em * 0.61, |c| {
            c.posed(&pose, vec2(left + shaped.width * e * 0.5, at), e, |c| {
                c.word(&shaped, vec2(left, at + shaped.cap * 0.5 * e), e, |_, _| Some(Pose { scale: 0.7 + 0.3 * a.cos(), ..Pose::still(ink) }))
            })
        });
    };
    let group = now / 3;
    for slot in 0..3 {
        let y = f.center.y + (slot as f32 - 1.0) * height;
        let i = group * 3 + slot;
        if i < song.words.len() && roll(i) > 0.0 {
            reel(c, i, turn_in(i, roll(i)) - 1.0, y, awake(i));
        }
        if let Some(prev) = i.checked_sub(3).filter(|p| *p < song.words.len()) {
            // The old words clear out together as the new group starts, one reel after another.
            let go = turn_in(prev, roll(group * 3) - 0.05 * slot as f32);
            reel(c, prev, go, y, awake(prev) * (1.0 - smooth(go * 1.2 - 0.1)));
        }
    }
    if f.icons {
        let mut have = (0..=now).rev().filter(|&i| song.words[i].icon.is_some());
        let at = vec2(left - icon_size * 0.7, f.center.y);
        // Every clunk makes the picture nod.
        let nod: f32 = (now.saturating_sub(2)..=now)
            .map(|k| {
                let x = f.since(song.words[k].start - 0.02).max(0.0);
                (-x * 8.0).exp() * (x * 27.0).sin() * (hash(k, 865) - 0.5)
            })
            .sum();
        const FACE: f32 = 1.3;
        let put = |c: &mut Canvas, i: usize, d: f32, alpha: f32| {
            let a = d * FACE;
            if a.abs() > FACE {
                return;
            }
            let pose = Pose {
                scale: 0.6 + 0.4 * a.cos(),
                turn: nod * 0.2 + (hash(i, 866) - 0.5) * 0.7 * d,
                ..Pose::still(Ink::new(f.theme.secondary).alpha(facing(a, FACE) * alpha * awake(i)))
            };
            c.scope(500_000 + i);
            c.stay(i, roll(i));
            c.cut(at.y - icon_size * 0.6, at.y + icon_size * 0.6, |c| {
                c.icon(song.words[i].icon.unwrap(), at + vec2(0.0, a.sin() * icon_size * 0.6), icon_size, &pose)
            });
        };
        if let Some(i) = have.next() {
            let s = turn_in(i, roll(i));
            put(c, i, s - 1.0, 1.0);
            if let Some(p) = have.next() {
                put(c, p, s, (1.0 - s).max(0.0));
            }
        }
    }
}

/// Words come into focus where they stand.
pub fn silk(f: &Frame, c: &mut Canvas) {
    let song = f.song;
    let next = song.phrases.partition_point(|p| p.start - 0.45 <= f.t);
    for id in next.saturating_sub(2)..next {
        let p = &song.phrases[id];
        // Slower than the others go.
        let going = f.since(p.leave - 0.38) * 0.7;
        if going > GONE {
            continue;
        }
        let mood = Mood::of(id);
        // The words wait out of focus, but not on top of the ones before them.
        let free = id.checked_sub(1).map_or(f64::MIN, |k| song.phrases[k].leave - 0.08);
        let come = smooth(f.since(free.max(p.start - 0.45)) / 0.26);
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
                let own = |k: usize| hash(w.word, 870 + k);
                let x = f.since(sw.start - 0.12);
                // A lens hunting: past focus, back, still. Some words are found sooner than others.
                let hunt = spring(x, lerp(72.0, 112.0, own(0)), lerp(9.0, 13.0, own(1)));
                let focus = if x <= 0.0 { 1.0 } else { (1.0 - hunt).abs() };
                let lit = smooth(x / 0.32);
                let mid = vec2(left + w.x + w.width * 0.5, y);
                let mut pose = Pose::still(Ink::new(f.theme.secondary.mix(f.theme.lyric, lit)));
                pose.shift = vec2(0.02 * f.wave(0.53, own(2) * 6.0), 0.03 * f.wave(0.8, w.word as f32 * 1.7));
                pose.turn = (own(3) - 0.5) * 0.08 * focus;
                pose.skew = (own(4) - 0.5) * 0.34 * focus;
                pose.scale = 1.0 + focus * lerp(-0.05, 0.09, own(5));
                let g = mood.leave(&mut pose, w.word, (mid.x - f.center.x) / (full * 0.5).max(1.0), going);
                let ink = pose.ink.alpha(lerp(0.2, 1.0, lit) * come).blur((focus * 0.3 + g * 0.34) * em);
                c.scope(w.word);
                c.stay(w.word, x);
                c.posed(&pose, mid, em, |c| {
                    if let Some((icon, ix)) = w.icon {
                        c.icon(icon, vec2(left + ix, y), ICON * em, &Pose::still(ink.paint(f.theme.secondary)));
                    }
                    let at = vec2(left + w.text_x, y + w.shaped.cap * 0.5 * em);
                    c.word(&w.shaped, at, em, |_, _| Some(Pose::still(ink)));
                });
            }
            y += height;
        }
    }
}
