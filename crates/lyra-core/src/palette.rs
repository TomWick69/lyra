//! Colours for the lyrics and the light, taken from the album cover.

use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rgb(pub f32, pub f32, pub f32);

impl Rgb {
    pub const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);

    pub fn hex(v: u32) -> Self {
        let c = |s: u32| ((v >> s) & 0xff) as f32 / 255.0;
        Rgb(c(16), c(8), c(0))
    }

    pub fn a(self, alpha: f32) -> [f32; 4] {
        [self.0, self.1, self.2, alpha]
    }

    pub fn mix(self, o: Rgb, t: f32) -> Rgb {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Rgb(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }

    pub fn luma(self) -> f32 {
        0.2126 * self.0 + 0.7152 * self.1 + 0.0722 * self.2
    }

    pub fn to_bytes(self) -> [u8; 3] {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [b(self.0), b(self.1), b(self.2)]
    }

    pub fn from_bytes(b: [u8; 3]) -> Self {
        Rgb(b[0] as f32 / 255.0, b[1] as f32 / 255.0, b[2] as f32 / 255.0)
    }
}

/// OKLab in polar form: lightness, chroma, hue in radians.
#[derive(Clone, Copy, Debug)]
pub struct Lch(pub f32, pub f32, pub f32);

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn to_gamma(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn to_lab(c: Rgb) -> [f32; 3] {
    let (r, g, b) = (to_linear(c.0), to_linear(c.1), to_linear(c.2));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

impl From<Rgb> for Lch {
    fn from(c: Rgb) -> Lch {
        let [l, a, b] = to_lab(c);
        Lch(l, a.hypot(b), b.atan2(a))
    }
}

impl Lch {
    /// The nearest colour a screen can show, keeping hue and lightness.
    pub fn rgb(self) -> Rgb {
        let mut chroma = self.1;
        for _ in 0..24 {
            let c = Lch(self.0, chroma, self.2).raw();
            let ok = |v: f32| (-0.002..=1.002).contains(&v);
            if ok(c.0) && ok(c.1) && ok(c.2) {
                return Rgb(c.0.clamp(0.0, 1.0), c.1.clamp(0.0, 1.0), c.2.clamp(0.0, 1.0));
            }
            chroma *= 0.92;
        }
        let g = to_gamma(self.0.powi(3)).clamp(0.0, 1.0);
        Rgb(g, g, g)
    }

    fn raw(self) -> Rgb {
        let (a, b) = (self.1 * self.2.cos(), self.1 * self.2.sin());
        let l = (self.0 + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.0 - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.0 - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        Rgb(
            to_gamma((4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s).max(0.0)),
            to_gamma((-1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s).max(0.0)),
            to_gamma((-0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s).max(0.0)),
        )
    }
}

/// Every colour a style may use.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    /// The words.
    pub lyric: Rgb,
    /// The box and other marks of attention.
    pub highlight: Rgb,
    /// Icons and words not sung yet.
    pub secondary: Rgb,
    /// Text on top of `highlight`.
    pub ink: Rgb,
    /// Most of the edge light: the colour of the words, glowing.
    pub light_a: Rgb,
    /// Its far end.
    pub light_b: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::from_colors(Rgb::hex(0xff8a84), Rgb::hex(0xff8a84), Rgb::hex(0xc24b49))
    }
}

/// How far a colour is from grey, 0 to 1. Everything taken from it is as pale or as strong.
fn strength(chroma: f32) -> f32 {
    let x = ((chroma - 0.012) / 0.07).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Lightness of words from a cover, for its darkest colours and its palest.
const READS: (f32, f32) = (0.69, 0.88);

/// A colour that words can have, as light: the same hue, bright enough to glow. `deep` is
/// for the far end of it.
fn glowing(c: Lch, deep: bool) -> Rgb {
    let s = strength(c.1);
    // Yellow is only yellow while it is light; red is reddest further down.
    let pale = ((c.0 - READS.0) / (READS.1 - READS.0)).clamp(0.0, 1.0);
    let full = 0.63 + 0.25 * pale;
    let (grey, full) = if deep { (0.62, full - 0.12) } else { (0.92, full) };
    Lch(grey + (full - grey) * s, (c.1 * 1.3).min(0.25), c.2).rgb()
}

/// The shorter way round between two hues.
fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % TAU;
    d.min(TAU - d)
}

impl Theme {
    pub fn from_colors(lyric: Rgb, highlight: Rgb, secondary: Rgb) -> Theme {
        let h = Lch::from(highlight);
        let ink = if h.0 > 0.55 { Lch(0.2, h.1.min(0.05), h.2).rgb() } else { Rgb::WHITE };
        Theme { lyric, highlight, secondary, ink, light_a: glowing(lyric.into(), false), light_b: glowing(secondary.into(), true) }
    }

    /// `pixels` is tightly packed RGBA; any size, though small is plenty.
    ///
    /// The words, the marks and the light all come from one colour, the one the cover is
    /// remembered by. Only the far end of the light may have another, if the cover has two.
    pub fn from_cover(pixels: &[u8]) -> Theme {
        let samples: Vec<Lch> = {
            let n = pixels.len() / 4;
            let step = (n / 8192).max(1);
            pixels
                .chunks_exact(4)
                .step_by(step)
                .filter(|p| p[3] > 128)
                .map(|p| Lch::from(Rgb::from_bytes([p[0], p[1], p[2]])))
                .collect()
        };
        if samples.is_empty() {
            return Theme::default();
        }
        let hues = Hues::of(&samples);
        let Some((top, main)) = hues.best(|_| true) else {
            // Black and white cover: stay black and white.
            let grey = |l: f32| Lch(l, 0.0, 0.0).rgb();
            return Theme {
                lyric: grey(0.97),
                highlight: grey(0.97),
                secondary: grey(0.66),
                ink: grey(0.16),
                light_a: grey(0.95),
                light_b: grey(0.62),
            };
        };
        let main = strongest(&samples, main);
        let other = hues.best(|h| apart(h, main.2) > 0.7).filter(|(score, _)| *score > top * 0.36);
        let other = other.map(|(_, h)| strongest(&samples, h)).filter(|c| c.1 > 0.05).map(lifted);

        let main = lifted(main);
        let s = strength(main.1);
        // What is dark on the cover has to be read, but what is pale may stay pale.
        let light = 0.97 + (main.0 - 0.97) * s;
        let lyric = Lch(light, main.1.min(0.2), main.2).rgb();
        Theme {
            lyric,
            highlight: lyric,
            secondary: Lch(light - 0.21 - 0.08 * (1.0 - s), main.1.min(0.18), main.2).rgb(),
            ink: Lch(0.2, main.1.min(0.06), main.2).rgb(),
            light_a: glowing(main, false),
            light_b: glowing(other.unwrap_or(main), true),
        }
    }

    pub fn mix(self, o: Theme, t: f32) -> Theme {
        Theme {
            lyric: self.lyric.mix(o.lyric, t),
            highlight: self.highlight.mix(o.highlight, t),
            secondary: self.secondary.mix(o.secondary, t),
            ink: self.ink.mix(o.ink, t),
            light_a: self.light_a.mix(o.light_a, t),
            light_b: self.light_b.mix(o.light_b, t),
        }
    }
}

const BINS: usize = 72;

/// How much of the cover each hue has, and how vivid it is there.
struct Hues([f32; BINS]);

impl Hues {
    fn of(samples: &[Lch]) -> Hues {
        // How many there are, their chroma, and that weighed by itself.
        let mut bins = [[0.0f32; 4]; BINS];
        for c in samples.iter().filter(|c| c.1 > 0.01) {
            let b = &mut bins[(c.2.rem_euclid(TAU) / TAU * BINS as f32) as usize % BINS];
            // The eye passes over what is nearly black or nearly white.
            let seen = (1.0 - ((c.0 - 0.62).abs() * 1.3).powi(2)).max(0.1);
            for (sum, v) in b.iter_mut().zip([1.0, c.1, c.1 * c.1, c.1 * seen]) {
                *sum += v;
            }
        }
        // One colour in light and in shade is still one, so its neighbours count with it.
        const REACH: usize = 5;
        Hues(std::array::from_fn(|i| {
            let mut sum = [0.0f32; 4];
            for d in 0..=2 * REACH {
                let near = 1.0 - d.abs_diff(REACH) as f32 / (REACH + 1) as f32;
                let b = bins[(i + BINS + d - REACH) % BINS];
                (0..4).for_each(|k| sum[k] += b[k] * near);
            }
            let share = sum[0] / samples.len() as f32;
            // A mark in a corner should not decide.
            if share < 0.015 {
                return 0.0;
            }
            let (vivid, seen) = (sum[2] / sum[1], sum[3] / sum[1]);
            // Vivid things matter more than how much of the cover they fill.
            share.powf(0.6) * (vivid - 0.012).max(0.0) * seen
        }))
    }

    /// The hue that stands out most among those that will do, and by how much.
    fn best(&self, will_do: impl Fn(f32) -> bool) -> Option<(f32, f32)> {
        let hue = |i: usize| (i as f32 + 0.5) / BINS as f32 * TAU;
        (0..BINS).map(|i| (self.0[i], hue(i))).filter(|(s, h)| *s > 0.001 && will_do(*h)).max_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// What the cover's colours near this hue come to, the vivid ones first.
fn strongest(samples: &[Lch], hue: f32) -> Lch {
    let (mut l, mut c, mut x, mut y, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for s in samples.iter().filter(|s| s.1 > 0.01 && apart(s.2, hue) < 0.45) {
        let w = s.1 * s.1;
        l += s.0 * w;
        c += s.1 * w;
        x += s.2.cos() * w;
        y += s.2.sin() * w;
        n += w;
    }
    if n == 0.0 { Lch(0.7, 0.0, hue) } else { Lch(l / n, c / n, y.atan2(x)) }
}

/// The same colour with more light on it, so that it can be read: a dark one looks as
/// strong as it does on the cover only if it gets more colour as well.
fn lifted(c: Lch) -> Lch {
    let l = READS.0 + (READS.1 - READS.0) * ((c.0 - 0.55) / 0.4).clamp(0.0, 1.0);
    Lch(l, c.1 * (l / c.0.max(0.25)).powf(0.7).max(1.0) * 1.05, c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(parts: &[(u32, usize)]) -> Vec<u8> {
        parts
            .iter()
            .flat_map(|&(c, n)| {
                let [r, g, b] = Rgb::hex(c).to_bytes();
                std::iter::repeat_n([r, g, b, 255], n).flatten()
            })
            .collect()
    }

    #[test]
    fn oklab_round_trip() {
        for c in [0xff8a84, 0x1db954, 0x102030, 0xffffff] {
            let c = Rgb::hex(c);
            let back = Lch::from(c).rgb();
            assert!((c.0 - back.0).abs() < 0.01 && (c.1 - back.1).abs() < 0.01 && (c.2 - back.2).abs() < 0.01);
        }
    }

    #[test]
    fn red_on_black_gives_red_words() {
        let t = Theme::from_cover(&cover(&[(0x050505, 3000), (0xc82030, 700)]));
        assert!(t.lyric.0 > t.lyric.1 + 0.2 && t.lyric.0 > t.lyric.2 + 0.2, "{:?}", t.lyric);
        assert!(t.lyric.luma() > t.secondary.luma() + 0.1);
        assert!(t.ink.luma() < 0.1);
    }

    #[test]
    fn grey_cover_stays_grey_and_two_hues_reach_the_far_end() {
        for tint in [0x101010, 0x0e1012] {
            let g = Theme::from_cover(&cover(&[(tint, 900), (0xd8d8d8, 900), (0xe01020, 8)]));
            for c in [g.lyric, g.secondary, g.light_a, g.light_b] {
                assert!(Lch::from(c).1 < 0.01, "{c:?}");
            }
        }
        let t = Theme::from_cover(&cover(&[(0x2050e0, 1500), (0xf0a020, 1200)]));
        assert!(apart(Lch::from(t.light_a).2, Lch::from(t.light_b).2) > 0.7);
    }

    #[test]
    fn words_and_light_have_the_colour_of_the_cover() {
        // The colour each is remembered by, and what else is on it.
        for (main, rest) in [
            (0xd0142c, vec![(0x0a0a0a, 3000)]),
            (0xf5c518, vec![(0x111111, 300)]),
            (0x1c4fd6, vec![(0xfafafa, 3000)]),
            (0x1b5a37, vec![(0x0c2a1a, 2000)]),
            (0xf08030, vec![(0x303060, 500), (0xc0c0d0, 900)]),
            (0x7b2fc9, vec![(0x2a0f45, 1500), (0xf05ab0, 60)]),
            // Mostly sky, in several shades, and one small red kite.
            (0x4a86cf, vec![(0x2f73c8, 900), (0x76a6da, 900), (0xb8d8f2, 900), (0xd72820, 200)]),
        ] {
            let mut all = vec![(main, 1200)];
            all.extend(rest);
            let (t, main) = (Theme::from_cover(&cover(&all)), Lch::from(Rgb::hex(main)));
            for (name, c) in [("lyric", t.lyric), ("secondary", t.secondary), ("light", t.light_a)] {
                let c = Lch::from(c);
                assert!(apart(c.2, main.2) < 0.2 && c.1 > main.1 * 0.6, "{name} is {c:?} on {main:?}");
            }
        }
    }

    #[test]
    fn light_takes_after_colours_of_the_listeners_own() {
        for c in [0xff8a84, 0x40c0ff, 0xffe060] {
            let t = Theme::from_colors(Rgb::hex(c), Rgb::hex(c), Rgb::hex(0x808080));
            assert!(apart(Lch::from(t.light_a).2, Lch::from(t.lyric).2) < 0.1);
        }
        let white = Theme::from_colors(Rgb::WHITE, Rgb::WHITE, Rgb::hex(0x808080)).light_a;
        assert!(white.luma() > 0.7 && Lch::from(white).1 < 0.01);
    }

    #[test]
    fn words_stay_readable_whatever_the_cover() {
        for c in [0x000000, 0xffffff, 0x000040, 0x400000, 0xffff00, 0x003010, 0x808080] {
            let t = Theme::from_cover(&cover(&[(c, 4000)]));
            assert!(t.lyric.luma() > 0.4, "{c:06x} -> {:?}", t.lyric);
        }
    }
}
