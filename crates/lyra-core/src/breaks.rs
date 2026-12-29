//! Where the verses of a song begin, when nobody has written it down.
//!
//! What gives them away are lines that come back, the breath before a new one, and the bars:
//! nearly every part of a song is a multiple of four of them long. How much each of these says was
//! learned from a few hundred songs whose verses are known.

use crate::parts::Hints;
use crate::prepare::Song;
use crate::timing::is_unspaced;

/// The words of a line, in a form that can be compared. Scripts without spaces go by the character.
pub fn words(line: &str) -> Vec<String> {
    let line = crate::matcher::normalize(line);
    let mut out: Vec<String> = Vec::new();
    for w in line.split(' ').filter(|w| !w.is_empty()) {
        if w.chars().any(is_unspaced) {
            out.extend(w.chars().map(String::from));
        } else {
            out.push(w.into());
        }
    }
    out
}

/// Whether two lines are the same but for a word or so.
pub(crate) fn alike(a: &[String], b: &[String]) -> bool {
    if a == b {
        return true;
    }
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let most = (long.len() * 3).div_ceil(4);
    long.len() > 3 && short.len() >= most && short.iter().filter(|w| long.contains(w)).count() >= most
}

/// Which lines are alike, and how long that goes on from there, and has been going on.
pub(crate) struct Again {
    n: usize,
    on: Vec<u8>,
    back: Vec<u8>,
}

impl Again {
    pub(crate) fn new(texts: &[Vec<String>]) -> Again {
        let n = texts.len();
        let mut same = vec![false; n * n];
        for i in 0..n {
            for j in 0..i {
                let s = alike(&texts[i], &texts[j]);
                (same[i * n + j], same[j * n + i]) = (s, s);
            }
        }
        let (mut on, mut back) = (vec![0u8; n * n], vec![0u8; n * n]);
        for i in 0..n {
            for j in (0..n).filter(|j| same[i * n + j]) {
                back[i * n + j] = if i > 0 && j > 0 { back[(i - 1) * n + j - 1] } else { 0 }.saturating_add(1);
            }
        }
        for i in (0..n).rev() {
            for j in (0..n).filter(|j| same[i * n + j]) {
                on[i * n + j] = if i + 1 < n && j + 1 < n { on[(i + 1) * n + j + 1] } else { 0 }.saturating_add(1);
            }
        }
        Again { n, on, back }
    }

    /// How many lines from `i` on are like those from `j` on.
    pub(crate) fn on(&self, i: usize, j: usize) -> usize {
        self.on[i * self.n + j] as usize
    }
    /// The same for the lines up to and with them.
    pub(crate) fn back(&self, i: usize, j: usize) -> usize {
        self.back[i * self.n + j] as usize
    }
    /// The other lines like `i`.
    pub(crate) fn others(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.n).filter(move |j| self.on(i, *j) > 0)
    }
}

/// What may speak for a part to begin with a line, and for so many lines to be one.
pub const SIGNS: usize = 16;
pub const SHAPES: usize = 20;
/// No verse has more lines than this without a break.
pub const MOST: usize = 28;

/// What each line has to say for being the first of a part.
pub fn signs(song: &Song, hints: &Hints) -> Vec<[f32; SIGNS]> {
    let lines = &song.lines;
    let n = lines.len();
    let texts: Vec<Vec<String>> = (0..n).map(|l| words(&song.line_text(l))).collect();
    let again = Again::new(&texts);
    let gap = |i: usize| if i > 0 { (lines[i].start - lines[i - 1].end) as f32 } else { 0.0 };
    let mut all: Vec<f32> = (1..n).map(gap).collect();
    all.sort_by(f32::total_cmp);
    let usual = all.get(all.len() / 2).copied().unwrap_or(0.0);
    let over = |i: usize, from: f32, to: f32| ((gap(i) - usual - from) / (to - from)).clamp(0.0, 1.0);
    let near = |i: usize, t: f64| (1.0 - ((lines[i].start - t).abs() / 2.2) as f32).max(0.0);
    let [begins, ends] = [0, 1].map(|k| -> Vec<f32> {
        let at = |i: usize| hints.chorus.map_or(0.0, |c| near(i, if k == 0 { c.0 } else { c.1 }));
        (0..n).map(at).collect()
    });
    // What holds for a line holds a little less for one that is like it.
    let shared = |v: &[f32], i: usize| again.others(i).map(|j| v[j]).fold(v[i], f32::max);
    let last = |i: usize| texts[i].last().map(|w| w.chars().rev().take(3).collect::<String>()).unwrap_or_default();
    const JOINS: &str = " and or but cause because so that to with for of in then y e pero porque que et mais und aur ki ke ";
    (0..n)
        .map(|i| {
            if i == 0 {
                return [0.0; SIGNS];
            }
            // Runs of lines that come back: one that begins here, one that has just ended, and one
            // that goes on. Those close by are a refrain within a verse, as likely as not. What
            // comes back may begin with the song, or end with it.
            let (mut opens, mut closes, mut goes) = ([0.0f32; 2], [0.0f32; 2], [0.0f32; 2]);
            for j in (0..=n).filter(|j| *j != i) {
                let far = (i.abs_diff(j) > 5) as usize;
                let on = if j < n { again.on(i, j) } else { 0 };
                let back = if j > 0 { again.back(i - 1, j - 1) } else { 0 };
                let much = |k: usize| k.min(6) as f32 / 6.0;
                match (back, on) {
                    (0, 0) => {}
                    (0, on) => opens[far] = opens[far].max(much(on)),
                    (back, 0) => closes[far] = closes[far].max(much(back)),
                    (back, on) => goes[far] = goes[far].max(much(back.min(on) * 2)),
                }
            }
            let hands = lines[i].singer != lines[i - 1].singer;
            let first = texts[i].first().is_some_and(|w| JOINS.contains(&format!(" {w} ")));
            let breath: Vec<f32> = again.others(i).filter(|j| *j > 0).map(|j| over(j, 0.2, 2.0)).collect();
            [
                1.0,
                over(i, 0.0, 0.6),
                over(i, 0.6, 2.4),
                over(i, 2.4, 8.0),
                breath.iter().sum::<f32>() / breath.len().max(1) as f32,
                opens[0],
                opens[1],
                closes[0],
                closes[1],
                goes[0],
                goes[1],
                shared(&begins, i),
                shared(&ends, i),
                hands as u8 as f32,
                first as u8 as f32,
                (last(i) == last(i - 1)) as u8 as f32,
            ]
        })
        .collect()
}

/// What lines `a..b` have to say for being a part, by how many they are, how long they take and how
/// many bars that is.
pub fn shape(song: &Song, hints: &Hints, a: usize, b: usize) -> [f32; SHAPES] {
    let mut out = [0.0; SHAPES];
    let many = b - a;
    out[match many {
        0..=8 => many.max(1) - 1,
        9..=11 => 8,
        12 => 9,
        13..=16 => 10,
        _ => 11,
    }] = 1.0;
    // The last part has no end that would say anything.
    let Some(next) = song.lines.get(b) else { return out };
    let long = (next.start - song.lines[a].start) as f32;
    out[12] = ((8.0 - long) / 4.0).clamp(0.0, 1.0);
    out[13] = ((13.0 - long) / 5.0).clamp(0.0, 1.0);
    out[14] = ((long - 24.0) / 12.0).clamp(0.0, 1.0);
    out[15] = ((long - 40.0) / 25.0).clamp(0.0, 1.0);
    if let Some(bar) = hints.bar() {
        let turn = long / bar * std::f32::consts::TAU;
        out[16] = 1.0;
        out[17] = (turn / 4.0).cos();
        out[18] = (turn / 2.0).cos();
        out[19] = turn.cos();
    }
    out
}

/// How likely a part begins with each line, from 0 to 1.
pub fn likely(song: &Song, hints: &Hints) -> Vec<f32> {
    let n = song.lines.len();
    if n == 0 {
        return Vec::new();
    }
    let signs = signs(song, hints);
    let says: Vec<f32> = signs.iter().map(|s| s.iter().zip(&SIGN).map(|(a, b)| a * b).sum()).collect();
    let fits = |a: usize, b: usize| -> f64 {
        let shape: f32 = shape(song, hints, a, b).iter().zip(&SHAPE).map(|(a, b)| a * b).sum();
        (shape + if a > 0 { says[a] } else { 0.0 }) as f64
    };
    // All the ways there are to part the lines before each, and those after it, weighed.
    let add = |v: &[f64]| {
        let most = v.iter().copied().fold(f64::MIN, f64::max);
        most + v.iter().map(|x| (x - most).exp()).sum::<f64>().ln()
    };
    let mut before = vec![0.0f64; n + 1];
    for b in 1..=n {
        let ways: Vec<f64> = (b.saturating_sub(MOST)..b).map(|a| before[a] + fits(a, b)).collect();
        before[b] = add(&ways);
    }
    let mut after = vec![0.0f64; n + 1];
    for a in (0..n).rev() {
        let ways: Vec<f64> = (a + 1..=(a + MOST).min(n)).map(|b| after[b] + fits(a, b)).collect();
        after[a] = add(&ways);
    }
    (0..n).map(|i| (before[i] + after[i] - before[n]).exp().min(1.0) as f32).collect()
}

/// What was learned: how much each sign says, in the order they are given above, and each shape.
const SIGN: [f32; SIGNS] = [-0.65, 0.3, 1.02, 1.85, 0.39, 0.5, 2.2, 0.19, 2.19, -1.87, -1.22, 1.05, 0.55, 0.85, -0.26, -0.86];
#[rustfmt::skip]
const SHAPE: [f32; SHAPES] = [
    -1.22, -0.72, -0.23, 0.83, 0.2, 0.28, 0.47, 0.69, -0.08, -0.4, -0.74, 0.24,
    -0.55, -1.13, -0.52, -0.44, -0.61, 0.65, 0.29, -0.05,
];
