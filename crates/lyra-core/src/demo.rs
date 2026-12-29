//! A short song written for Lyra, so every style can be watched with no player open.

use crate::model::{Lyrics, Track};
use crate::parse::parse_lrc;
use crate::vibe::Facts;

const LRC: &str = "\
[Verse: Lyra]
[00:00.60]Put your phone down, look at the sky
[00:03.60]Every star is a light left on
[00:06.60]You lost your keys, you lost the time
[00:09.60]But the night keeps playing our song
[Chorus]
[00:12.80]Paper boats on a silver river
[00:15.80]Your heart beats slow, then all at once
[00:18.80]Hold my hand and count to never
[00:21.60]We could dance into the sun
[Verse: Juno]
[00:24.80]Tell me a secret, whisper it low
[00:27.80]I will fold it and let it float
[00:30.60]Paper boats, paper boats
[00:33.60]Baby don't wake up, stay in this dream
[Outro: Lyra]
[00:36.80]The rain is falling on an empty street
[00:40.00]Take the long road home with me
[00:43.40]Paper boats
[00:46.00]
";

pub const LENGTH: f64 = 47.0;

pub fn track() -> Track {
    Track { title: "Paper Boats".into(), artist: "Lyra".into(), album: "Demo".into(), duration: LENGTH }
}

pub fn lyrics() -> Lyrics {
    let mut l = parse_lrc(LRC, "Built-in demo").expect("demo lyrics parse");
    for (i, line) in l.lines.iter_mut().enumerate() {
        line.other_voice = i % 4 == 3;
    }
    l
}

pub fn facts() -> Facts {
    Facts { genres: vec!["Indie pop".into()], bpm: Some(96.0), ..Default::default() }
}

/// A cover to go with it: `size` square, RGBA.
pub fn cover(size: usize) -> Vec<u8> {
    // Drawn at twice the size, then averaged, so the edges are smooth.
    let big = paint(size * 2);
    let mut px = Vec::with_capacity(size * size * 4);
    for i in 0..size * size {
        let at = (i / size * 2 * size * 2 + i % size * 2) * 4;
        let below = at + size * 8;
        px.extend((0..4).map(|c| {
            let sum: u32 = [at, at + 4, below, below + 4].iter().map(|p| big[p + c] as u32).sum();
            (sum / 4) as u8
        }));
    }
    px
}

fn paint(size: usize) -> Vec<u8> {
    let mut px = Vec::with_capacity(size * size * 4);
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
            let sky = [0.98 - 0.62 * (1.0 - v), 0.36 + 0.2 * v, 0.42 + 0.16 * (1.0 - v)];
            let mut c = sky;
            let blend = |c: &mut [f32; 3], o: [f32; 3], a: f32| (0..3).for_each(|i| c[i] += (o[i] - c[i]) * a);
            let sun = ((u - 0.66).powi(2) + (v - 0.4).powi(2)).sqrt();
            blend(&mut c, [1.0, 0.86, 0.6], 1.0 - smooth(0.13, 0.136, sun));
            blend(&mut c, [1.0, 0.6, 0.45], 0.5 * (1.0 - smooth(0.13, 0.4, sun)));
            for (i, base) in [0.62f32, 0.72, 0.83].into_iter().enumerate() {
                let f = i as f32;
                let crest = base + 0.018 * (u * (9.0 + 4.0 * f) + f * 2.0).sin();
                let water = [[0.62, 0.16, 0.3], [0.4, 0.08, 0.24], [0.2, 0.04, 0.15]][i];
                blend(&mut c, water, smooth(crest - 0.003, crest + 0.003, v));
            }
            // The boat: a sail and a hull.
            let (bx, by) = (u - 0.36, v - 0.62);
            let sail = by < 0.0 && by > -0.2 && bx.abs() < (by + 0.2) * 0.62;
            let hull = (0.0..0.07).contains(&by) && bx.abs() < 0.17 - by * 1.1;
            if sail || hull {
                let shade = if bx > 0.0 { 0.84 } else { 1.0 };
                c = [0.99 * shade, 0.95 * shade, 0.92 * shade];
            }
            px.extend(c.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
            px.push(255);
        }
    }
    px
}

#[cfg(test)]
mod tests {
    #[test]
    fn demo_is_well_formed() {
        let l = super::lyrics();
        assert_eq!(l.lines.len(), 15);
        assert_eq!(l.lines.iter().filter(|l| l.opens.is_some()).count(), 4);
        assert_eq!([0, 4, 8, 12].map(|i| l.lines[i].singer), [0, 0, 1, 0]);
        assert!(l.lines.last().unwrap().end < super::LENGTH);
        assert_eq!(super::cover(16).len(), 16 * 16 * 4);
    }
}
