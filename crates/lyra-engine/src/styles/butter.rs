//! Words arrive one by one and the row makes room for them. A band of light runs
//! back through the phrase, and now and then a word is selected, as if by a cursor.

use super::*;
use crate::canvas::RectLook;
use lyra_core::prepare::Phrase;

/// The row starts making room for a letter this long before it is due, and takes this long.
const LEAD: f64 = 0.13;
const GLIDE: f32 = 0.25;
/// A phrase starts leaving this long before the next one needs the space.
const LEAVE: f64 = 0.2;
const ROW_HEIGHT: f32 = 1.16;

pub fn draw(f: &Frame, c: &mut Canvas) {
    let next = f.song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    for i in next.saturating_sub(2)..next {
        phrase(f, c, &f.song.phrases[i]);
    }
}

fn phrase(f: &Frame, c: &mut Canvas, p: &Phrase) {
    if f.t > p.leave + 0.4 {
        return;
    }
    let words = &f.song.words;
    let mut em = f.em;
    for r in &p.rows {
        em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.86);
    }
    // How much of each word's width the row has made room for: letter by letter,
    // so long words push for longer.
    let arrived = |i: usize| {
        let n = words[i].text.chars().count().max(1) + words[i].icon.is_some() as usize;
        let step = stagger(&words[i], n);
        (0..n).map(|k| in_out_sine(f.since(words[i].start - LEAD + k as f64 * step) / GLIDE)).sum::<f32>() / n as f32
    };
    let mut height = 0.0;
    for (n, r) in p.rows.iter().enumerate() {
        height += if n == 0 { 1.0 } else { arrived(r.start) };
    }
    let mut y = f.center.y - (height - 1.0) * ROW_HEIGHT * em * 0.5;

    for (n, r) in p.rows.iter().enumerate() {
        let (placed, full) = row(f, c.text, r.clone(), em, f.icons);
        let cap = placed.first().map_or(0.7, |p| p.shaped.cap);
        let rtl = placed.first().is_some_and(|p| p.shaped.rtl);
        let mut open = 0.0;
        for w in &placed {
            let last = w.word + 1 == r.end;
            let space = if last || !words[w.word].space_after { 0.0 } else { SPACE * em };
            // The space before the next word comes with that word.
            open += w.width * arrived(w.word) + if last { 0.0 } else { space * arrived(w.word + 1) };
        }
        let left = if rtl { f.center.x + open * 0.5 - full } else { f.center.x - open * 0.5 };
        let baseline = y + cap * 0.5 * em;
        let half = (full * 0.5).max(1.0);

        // Leaves from the middle outwards.
        let gone = |x: f32| {
            let away = ((x - f.center.x).abs() / half).min(1.0);
            let start = p.leave - LEAVE;
            let tail = if x > f.center.x { 0.03 } else { 0.0 };
            (smooth((f.since(start) - away * 0.17 - tail) / 0.17), smooth(f.since(start) / 0.12))
        };
        // The passing light: a dimmer band with a bright front, right to left.
        let cycle = 2.3;
        let since = f.since(p.start + 0.55).max(0.0);
        let turn = (since / cycle).fract();
        let band = left + full + em - turn * (full + em * 3.0) * 1.15;
        let shine = |x: f32, base: Rgb, dim: Rgb| {
            if since <= 0.0 {
                return base;
            }
            let d = (x - band) / em;
            let shade = (-(d - 0.35).powi(2) / 0.16).exp() * 0.62;
            let light = (-(d + 0.35).powi(2) / 0.07).exp() * 0.42;
            base.mix(dim, shade).mix(Rgb::WHITE, light)
        };

        for w in &placed {
            let sw = &words[w.word];
            c.scope(w.word * 4 + n % 2);
            let steps = w.shaped.letters.len() + w.icon.is_some() as usize;
            let step = stagger(sw, steps);
            let turn_of = |k: usize| f.since(sw.start - 0.055 + k as f64 * step);
            let skip = w.icon.is_some() as usize;

            // The selection box, dragged from the word's end to its start.
            let mut split = None;
            let mut bare = 1.0;
            if sw.emphasis {
                let from = sw.start + steps as f64 * step + 0.26;
                let x = f.since(from);
                if x > 0.0 {
                    let (l, r) = (left + w.text_x, left + w.text_x + w.shaped.width * em);
                    let (l, r) = (l - 0.09 * em, r + 0.09 * em);
                    let drawn = sweep((x - 0.05) / 0.4);
                    let edge = lerp(r - 0.03 * em, l, drawn);
                    bare = 1.0 - drawn;
                    let (g, d) = gone((l + r) * 0.5);
                    let col = f.theme.highlight.mix(f.theme.secondary, d * 0.35).a((1.0 - g) * smooth(x / 0.04));
                    let mid = vec2((edge + r) * 0.5, y + (0.03 - 0.12 * g) * em);
                    c.rect(mid, vec2((r - edge) * 0.5, 0.62 * em), RectLook::fill(col).radius(0.035 * em));
                    split = Some(edge - (left + w.text_x));
                }
            }

            c.scope(w.word * 4 + 2);
            if let Some((icon, x)) = w.icon {
                let mut pose = pop(turn_of(0));
                pose.turn *= -1.5;
                pose.scale = 1.0 - 0.4 * (1.0 - pose.scale) / 0.14;
                pose.ink.blur *= 0.07 * em;
                let x = left + x;
                let (g, d) = gone(x);
                let base = f.theme.secondary;
                let k = shine(x, base, base.mix(Rgb(0.0, 0.0, 0.0), 0.35)).mix(Rgb(0.0, 0.0, 0.0), d * 0.25);
                pose.ink.color = k;
                pose.ink.right = k;
                pose.ink.alpha *= 1.0 - g;
                pose.shift.y -= 0.12 * g;
                c.icon(icon, vec2(x, y - 0.02 * em), ICON * em, &pose);
            }

            c.scope(w.word * 4 + 3);
            let shaped = w.shaped.clone();
            let origin = vec2(left + w.text_x, baseline);
            c.word(&shaped, origin, em, |i, lx| {
                let i = if shaped.rtl { shaped.letters.len() - 1 - i } else { i };
                let mut pose = pop(turn_of(i + skip));
                if shaped.joined {
                    pose.turn *= 0.3;
                }
                pose.ink.blur *= 0.07 * em;
                let x0 = origin.x + lx * em;
                let x1 = x0 + shaped.letters[i.min(shaped.letters.len() - 1)].w * em;
                let (g, d) = gone((x0 + x1) * 0.5);
                pose.ink.alpha *= 1.0 - g;
                pose.ink.blur += g * 0.05 * em;
                pose.shift.y -= 0.12 * g;
                let tint = |x: f32| shine(x, f.theme.lyric, f.theme.secondary).mix(f.theme.secondary, d * 0.45);
                match split {
                    Some(s) => {
                        pose.ink.color = tint(x0);
                        pose.ink.right = f.theme.ink;
                        pose.ink.split = Some(s);
                        // On the box a dark halo would be a smudge.
                        pose.ink.shadow = bare;
                    }
                    None => {
                        pose.ink.color = tint(x0);
                        pose.ink.right = tint(x1);
                    }
                }
                Some(pose)
            });
        }
        y += ROW_HEIGHT * em * p.rows.get(n + 1).map_or(1.0, |r| arrived(r.start));
    }
}
