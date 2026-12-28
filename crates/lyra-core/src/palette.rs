//! Colours for the lyrics and the light, taken from the album cover.

use serde::{Deserialize, Serialize};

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
    /// The two ends of the edge light.
    pub light_a: Rgb,
    pub light_b: Rgb,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::from_colors(Rgb::hex(0xff8a84), Rgb::hex(0xff8a84), Rgb::hex(0xc24b49))
    }
}

impl Theme {
    pub fn from_colors(lyric: Rgb, highlight: Rgb, secondary: Rgb) -> Theme {
        let h = Lch::from(highlight);
        let ink = if h.0 > 0.55 { Lch(0.2, h.1.min(0.05), h.2).rgb() } else { Rgb::WHITE };
        let vivid = |c: Rgb| {
            let l = Lch::from(c);
            Lch(l.0.clamp(0.55, 0.68), if l.1 < 0.03 { l.1 } else { l.1.max(0.2) }, l.2).rgb()
        };
        // The light wants two colours; lean the first one a little around the wheel.
        let turned = {
            let l = Lch::from(lyric);
            Lch(l.0, l.1, l.2 - 0.42).rgb()
        };
        Theme { lyric, highlight, secondary, ink, light_a: vivid(turned), light_b: vivid(secondary) }
    }

    /// `pixels` is tightly packed RGBA; any size, though small is plenty.
    pub fn from_cover(pixels: &[u8]) -> Theme {
        let samples: Vec<[f32; 3]> = {
            let n = pixels.len() / 4;
            let step = (n / 4096).max(1);
            pixels
                .chunks_exact(4)
                .step_by(step)
                .filter(|p| p[3] > 128)
                .map(|p| to_lab(Rgb::from_bytes([p[0], p[1], p[2]])))
                .collect()
        };
        if samples.is_empty() {
            return Theme::default();
        }
        // Vivid things matter more than how much of the cover they fill, but a
        // handful of stray pixels should not decide.
        let mut found: Vec<(f32, Lch)> = clusters(&samples, 8)
            .into_iter()
            .filter(|(share, _)| *share > 0.012)
            .map(|(share, [l, a, b])| {
                let c = Lch(l, a.hypot(b), b.atan2(a));
                let visible = (1.0 - ((l - 0.62).abs() * 1.3).powi(2)).max(0.1);
                (share.powf(0.45) * (c.1 + 0.004) * visible, c)
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let Some(&(_, main)) = found.first() else { return Theme::default() };

        if main.1 < 0.028 {
            // Black and white cover: stay black and white.
            let grey = |l: f32| Lch(l, main.1.min(0.01), main.2).rgb();
            return Theme {
                lyric: grey(0.97),
                highlight: grey(0.97),
                secondary: grey(0.66),
                ink: grey(0.16),
                light_a: grey(0.95),
                light_b: grey(0.62),
            };
        }
        let apart = |a: f32, b: f32| {
            let d = (a - b).abs() % std::f32::consts::TAU;
            d.min(std::f32::consts::TAU - d)
        };
        let top = found[0].0;
        let other = found
            .iter()
            .skip(1)
            .find(|(s, c)| *s > top * 0.18 && c.1 > 0.05 && apart(c.2, main.2) > 0.35)
            .map(|(_, c)| *c)
            // A cover of one hue still gets a light with two: nudge around the wheel.
            .unwrap_or(Lch(main.0, main.1, main.2 - 0.42));
        let strong = |c: Lch, lo: f32, hi: f32| c.1.mul_add(1.15, 0.0).clamp(lo, hi);
        Theme {
            lyric: Lch(0.79, strong(main, 0.05, 0.145), main.2).rgb(),
            highlight: Lch(0.79, strong(main, 0.05, 0.145), main.2).rgb(),
            secondary: Lch(0.585, strong(main, 0.06, 0.16), main.2).rgb(),
            ink: Lch(0.2, main.1.min(0.06), main.2).rgb(),
            light_a: Lch(0.64, strong(other, 0.17, 0.23), other.2).rgb(),
            light_b: Lch(0.57, strong(main, 0.18, 0.25), main.2).rgb(),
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

/// k-means with fixed, spread-out seeds, so a cover always gives the same colours.
fn clusters(samples: &[[f32; 3]], k: usize) -> Vec<(f32, [f32; 3])> {
    let dist = |a: &[f32; 3], b: &[f32; 3]| {
        let (l, x, y) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        // Hue separates colours better than lightness does.
        l * l * 0.35 + (x * x + y * y) * 3.0
    };
    let mut centers = vec![samples[samples.len() / 2]];
    while centers.len() < k {
        let far = samples
            .iter()
            .map(|s| (centers.iter().map(|c| dist(s, c)).fold(f32::MAX, f32::min), s))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match far {
            Some((d, s)) if d > 1e-5 => centers.push(*s),
            _ => break,
        }
    }
    let mut counts = vec![0usize; centers.len()];
    for _ in 0..10 {
        let mut sums = vec![[0.0f32; 3]; centers.len()];
        counts.iter_mut().for_each(|c| *c = 0);
        for s in samples {
            let i = (0..centers.len())
                .min_by(|&a, &b| dist(s, &centers[a]).total_cmp(&dist(s, &centers[b])))
                .unwrap();
            counts[i] += 1;
            (0..3).for_each(|j| sums[i][j] += s[j]);
        }
        for (i, c) in centers.iter_mut().enumerate() {
            if counts[i] > 0 {
                *c = sums[i].map(|v| v / counts[i] as f32);
            }
        }
    }
    let n = samples.len() as f32;
    centers.into_iter().zip(counts).map(|(c, k)| (k as f32 / n, c)).collect()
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
    fn grey_cover_stays_grey_and_two_hues_make_two_lights() {
        let g = Theme::from_cover(&cover(&[(0x101010, 900), (0xd8d8d8, 900)]));
        assert!((g.light_a.0 - g.light_a.2).abs() < 0.05);
        let t = Theme::from_cover(&cover(&[(0x2050e0, 1500), (0xf0a020, 1200)]));
        assert!((Lch::from(t.light_a).2 - Lch::from(t.light_b).2).abs() > 0.5);
    }

    #[test]
    fn words_stay_readable_whatever_the_cover() {
        for c in [0x000000, 0xffffff, 0x000040, 0x400000, 0xffff00, 0x003010, 0x808080] {
            let t = Theme::from_cover(&cover(&[(c, 4000)]));
            assert!(t.lyric.luma() > 0.4, "{c:06x} -> {:?}", t.lyric);
        }
    }
}
