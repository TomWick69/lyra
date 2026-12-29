//! Words arrive one by one and the row makes room for them. A band of light runs
//! back through the phrase, and now and then a word is selected, as if by a cursor.

use super::*;
use crate::canvas::RectLook;
use lyra_core::prepare::Phrase;

/// The row starts making room for a letter this long before it is due, and takes this long.
const LEAD: f64 = 0.13;
const GLIDE: f32 = 0.25;
/// A phrase starts leaving this long before the next one needs the space.
const LEAVE: f64 = 0.23;
const ROW_HEIGHT: f32 = 1.16;

pub fn draw(f: &Frame, c: &mut Canvas) {
    let next = f.song.phrases.partition_point(|p| p.start - 0.3 <= f.t);
    for i in next.saturating_sub(2)..next {
        phrase(f, c, i, &f.song.phrases[i]);
    }
}

fn phrase(f: &Frame, c: &mut Canvas, id: usize, p: &Phrase) {
    let going = f.since(p.leave - LEAVE);
    if going > GONE {
        return;
    }
    let words = &f.song.words;
    let mood = Mood::of(id);
    let own = |k: usize| hash(id, 800 + k);
    let mut em = f.em;
    for r in &p.rows {
        em = fit(f, c.text, r.clone(), em, f.icons, f.size.x * 0.86);
    }
    // How much of each word's width the row has made room for: letter by letter,
    // so long words push for longer.
    let glide = GLIDE * lerp(0.9, 1.15, own(0));
    let arrived = |i: usize| {
        let n = words[i].text.chars().count().max(1) + words[i].icon.is_some() as usize;
        let step = stagger(&words[i], n);
        (0..n).map(|k| in_out_sine(f.since(words[i].start - LEAD + k as f64 * step) / glide)).sum::<f32>() / n as f32
    };
    let mut height = 0.0;
    let mut widest = 1.0f32;
    for (n, r) in p.rows.iter().enumerate() {
        height += if n == 0 { 1.0 } else { arrived(r.start) };
        widest = widest.max(row(f, c.text, r.clone(), em, f.icons).1);
    }
    let mut y = f.center.y - (height - 1.0) * ROW_HEIGHT * em * 0.5;
    let half = widest * 0.5;
    let across = |x: f32| (x - f.center.x) / half;

    let body = mood.body(f.center, half, f.since(p.start), going);
    let old = c.xf;
    c.xf = old * body;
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
        // Turns a little darker as it goes.
        let dusk = smooth(going / 0.12);
        // The passing light: a dimmer band with a bright front, right to left.
        let cycle = lerp(2.1, 2.8, own(1));
        let since = f.since(p.start + lerp(0.45, 0.8, own(2)) as f64).max(0.0);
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
            c.scope(w.word * 4);
            let steps = w.shaped.letters.len() + w.icon.is_some() as usize;
            let step = stagger(sw, steps);
            let turn_of = |k: usize| f.since(sw.start - 0.055 + k as f64 * step);
            let skip = w.icon.is_some() as usize;

            // The selection box, usually dragged from the word's end to its start.
            let mut split = None;
            let mut bare = 1.0;
            let forward = own(3) < 0.28;
            let mid = left + w.text_x + w.shaped.width * em * 0.5;
            if sw.emphasis {
                let from = sw.start + steps as f64 * step + 0.26;
                let x = f.since(from);
                if x > 0.0 {
                    let reach = w.shaped.width * em * 0.5 + 0.09 * em;
                    let (l, r) = (mid - reach, mid + reach);
                    let drawn = sweep((x - 0.05) / 0.4);
                    let nib = 0.03 * em;
                    let (l, r) = if forward { (l, lerp(l + nib, r, drawn)) } else { (lerp(r - nib, l, drawn), r) };
                    bare = 1.0 - drawn;
                    // It leaves in one piece, with its word.
                    let mut pose = Pose::still(Ink::new(f.theme.highlight));
                    let g = mood.leave(&mut pose, w.word, across(mid), going);
                    let col = f.theme.highlight.mix(f.theme.secondary, dusk * 0.35).a((1.0 - g) * smooth(x / 0.04));
                    let at = vec2((l + r) * 0.5, y + 0.03 * em);
                    let look = RectLook::fill(col).radius(0.035 * em).turn((own(4) - 0.5) * 0.022);
                    c.posed(&pose, vec2(mid, y), em, |c| c.rect(at, vec2((r - l) * 0.5, 0.62 * em), look));
                    split = Some(if forward { r } else { l } - (left + w.text_x));
                }
            }

            c.scope(w.word * 4 + 2);
            c.stay(w.word, f.since(sw.start));
            if let Some((icon, x)) = w.icon {
                let mut pose = mood.enter(w.word, 0, turn_of(0));
                pose.turn *= -1.5;
                pose.scale = 1.0 - 0.4 * (1.0 - pose.scale) / 0.14;
                pose.ink.blur *= 0.07 * em;
                let x = left + x;
                mood.leave(&mut pose, w.word, across(x), going);
                let base = f.theme.secondary;
                let k = shine(x, base, base.mix(Rgb(0.0, 0.0, 0.0), 0.35)).mix(Rgb(0.0, 0.0, 0.0), dusk * 0.25);
                pose.ink = pose.ink.paint(k);
                c.icon(icon, vec2(x, y - 0.02 * em), ICON * em, &pose);
            }

            c.scope(w.word * 4 + 3);
            c.stay(w.word, f.since(sw.start));
            let shaped = w.shaped.clone();
            let origin = vec2(left + w.text_x, baseline);
            c.word(&shaped, origin, em, |i, lx| {
                let x0 = origin.x + lx * em;
                let x1 = x0 + shaped.letters[shaped.read(i)].w * em;
                let mut pose = mood.enter(w.word, i + skip, turn_of(i + skip));
                if shaped.joined {
                    pose.turn *= 0.3;
                }
                pose.ink.blur *= 0.07 * em;
                let g = match split {
                    Some(_) => mood.leave(&mut pose, w.word, across(mid), going),
                    None => mood.leave(&mut pose, w.word * 41 + i, across((x0 + x1) * 0.5), going),
                };
                pose.ink.blur += g * 0.05 * em;
                let tint = |x: f32| shine(x, f.theme.lyric, f.theme.secondary).mix(f.theme.secondary, dusk * 0.45);
                (pose.ink.color, pose.ink.right) = (tint(x0), tint(x1));
                if let Some(s) = split {
                    pose.ink.split = Some(s);
                    if forward {
                        (pose.ink.color, pose.ink.right) = (f.theme.ink, pose.ink.color);
                    } else {
                        pose.ink.right = f.theme.ink;
                    }
                    // On the box a dark halo would be a smudge.
                    pose.ink.shadow = bare;
                }
                Some(pose)
            });
        }
        y += ROW_HEIGHT * em * p.rows.get(n + 1).map_or(1.0, |r| arrived(r.start));
    }
    c.xf = old;
}
