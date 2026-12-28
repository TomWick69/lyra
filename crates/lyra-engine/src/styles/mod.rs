//! The styles. Each is a function of the time in the song: seeking, pausing and
//! playing a song twice always show the same thing.

mod butter;
mod extra;
mod kinetic;
mod magnetic;
mod phone;
mod scenes;

use crate::canvas::{Canvas, Ink, Pose};
use crate::ease::*;
use crate::frame::Frame;
use crate::text::{Shaped, Text};
use glam::{vec2, Vec2};
use lyra_core::icons::Icon;
use lyra_core::Rgb;
use std::ops::Range;
use std::sync::Arc;

pub struct StyleInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub draw: fn(&Frame, &mut Canvas),
    /// Has its own picture for the quiet parts of a song.
    pub scene: bool,
}

impl StyleInfo {
    /// Moves with the beat, so it is worth listening for one.
    pub fn hears(&self) -> bool {
        matches!(self.id, "record" | "rose" | "neon" | "solo")
    }
}

pub static STYLES: &[StyleInfo] = &[
    StyleInfo { id: "butter", name: "Butter", group: "Kinetic", about: "Short phrases glide in letter by letter, with icons and a passing light.", draw: butter::draw, scene: false },
    StyleInfo { id: "ship", name: "Ship", group: "Kinetic", about: "Words land one by one on a wall of type that drifts in 3D.", draw: kinetic::ship, scene: false },
    StyleInfo { id: "fisheye", name: "Fisheye", group: "Kinetic", about: "A tight stack of three words, bulging through a lens.", draw: kinetic::fisheye, scene: false },
    StyleInfo { id: "visual", name: "Visual", group: "Kinetic", about: "A centred stack, with an icon for every word that has one.", draw: kinetic::visual, scene: false },
    StyleInfo { id: "fisheye-visual", name: "Fisheye Visual", group: "Kinetic", about: "Fisheye, with icons beside the words.", draw: kinetic::fisheye_visual, scene: false },
    StyleInfo { id: "wall", name: "Wall", group: "Kinetic", about: "The whole song on one rising wall, each word turning bold letter by letter.", draw: kinetic::wall, scene: true },
    StyleInfo { id: "slot-machine", name: "Slot Machine", group: "Kinetic", about: "Three words at a time, dropped in like reels beside a changing icon.", draw: kinetic::slot_machine, scene: false },
    StyleInfo { id: "silk", name: "Silk", group: "Kinetic", about: "Words come into focus where they stand, like a lens finding them.", draw: kinetic::silk, scene: false },
    StyleInfo { id: "codestyle", name: "Codestyle", group: "Scenes", about: "The lyric typed out as code, under a blinking red cursor.", draw: scenes::codestyle, scene: false },
    StyleInfo { id: "codestyle-visual", name: "Codestyle Visual", group: "Scenes", about: "Codestyle, with icons beside the words.", draw: scenes::codestyle_visual, scene: false },
    StyleInfo { id: "branches", name: "Branches", group: "Scenes", about: "A line draws itself, and each word lights a node on it.", draw: scenes::branches, scene: false },
    StyleInfo { id: "web", name: "Web", group: "Scenes", about: "Each line spun into a spider's web, a strand for every word.", draw: scenes::web, scene: false },
    StyleInfo { id: "constellation", name: "Constellation", group: "Scenes", about: "Each line traced across the sky, star by star.", draw: scenes::constellation, scene: true },
    StyleInfo { id: "record", name: "Record", group: "Magnetic", about: "Words form from the dots of a spinning record, and part around your pointer.", draw: magnetic::record, scene: true },
    StyleInfo { id: "rose", name: "Magnetic Rose", group: "Magnetic", about: "A rose of tiny dots whose petals snap into the words.", draw: magnetic::rose, scene: true },
    StyleInfo { id: "messages", name: "Messages", group: "Phone", about: "The song as a message thread, each word lighting as it is sung.", draw: phone::messages, scene: false },
    StyleInfo { id: "money", name: "Money", group: "Phone", about: "Every line sent as a payment.", draw: phone::money, scene: true },
    StyleInfo { id: "map", name: "Map", group: "Phone", about: "A walk across the city, one corner per word.", draw: phone::map, scene: true },
    StyleInfo { id: "notifications", name: "Notifications", group: "Phone", about: "Lines stacking up like alerts under the clock.", draw: phone::notifications, scene: true },
    StyleInfo { id: "karaoke", name: "Karaoke", group: "Lyra", about: "Big lines that fill as they are sung, and glow on the long notes.", draw: extra::karaoke, scene: false },
    StyleInfo { id: "neon", name: "Neon", group: "Lyra", about: "A sign flickering on, tube by tube.", draw: extra::neon, scene: false },
    StyleInfo { id: "solo", name: "Solo", group: "Lyra", about: "One word at a time, as large as it will go.", draw: extra::solo, scene: false },
    StyleInfo { id: "caption", name: "Caption", group: "Lyra", about: "One small line near the bottom, for when there is work to do.", draw: extra::caption, scene: true },
];

pub fn index(id: &str) -> usize {
    STYLES.iter().position(|s| s.id == id).unwrap_or(0)
}

/// Space between words, in ems.
pub const SPACE: f32 = 0.25;

/// A word with its place on a row, in pixels from the row's left end.
pub struct Placed {
    pub word: usize,
    pub x: f32,
    pub width: f32,
    pub icon: Option<(Icon, f32)>,
    pub text_x: f32,
    pub shaped: Arc<Shaped>,
}

pub const ICON: f32 = 0.98;

/// Lays words out in a row. Returns them with the row's width.
pub fn row(f: &Frame, text: &mut Text, words: Range<usize>, em: f32, icons: bool) -> (Vec<Placed>, f32) {
    let mut out = Vec::new();
    let mut x = 0.0;
    let mut rtl = false;
    let end = words.end;
    for i in words {
        let w = &f.song.words[i];
        let shaped = text.shape(f.font, &w.text);
        rtl |= shaped.rtl;
        let icon = w.icon.filter(|_| icons);
        let lead = if icon.is_some() { ICON + 0.13 } else { 0.0 };
        let width = (lead + shaped.width) * em;
        out.push(Placed {
            word: i,
            x,
            width,
            icon: icon.map(|ic| (ic, x + ICON * 0.5 * em)),
            text_x: x + lead * em,
            shaped,
        });
        x += width + if w.space_after && i + 1 < end { SPACE * em } else { 0.0 };
    }
    if rtl {
        for p in &mut out {
            let nx = x - p.x - p.width;
            let shift = nx - p.x;
            // The icon leads the word, so it sits on its right.
            if let Some(ic) = &mut p.icon {
                ic.1 = nx + p.width - ICON * 0.5 * em;
                p.text_x = nx;
            } else {
                p.text_x += shift;
            }
            p.x = nx;
        }
    }
    (out, x)
}

/// The largest type size, up to `em`, at which `words` fit in `width` pixels.
pub fn fit(f: &Frame, text: &mut Text, words: Range<usize>, em: f32, icons: bool, width: f32) -> f32 {
    let w = row(f, text, words, em, icons).1;
    em * (width / w.max(1.0)).min(1.0)
}

/// How a letter arrives: from below, turning upright, coming into focus.
/// `x` is seconds since its turn came.
pub fn pop(x: f32) -> Pose {
    let mut p = Pose::still(Ink::new(Rgb::WHITE));
    if x <= 0.0 {
        p.ink.alpha = 0.0;
        return p;
    }
    // Critically damped, so it arrives without a wobble.
    let k = 13.5 * x;
    let left = (1.0 + k) * (-k).exp();
    p.shift = vec2(-0.02, 0.5) * left;
    p.turn = 0.3 * left;
    p.scale = 1.0 - 0.14 * left;
    p.ink.alpha = smooth(x / 0.2);
    p.ink.blur = left * left;
    p
}

/// Seconds between one letter's arrival and the next's.
pub fn stagger(word: &lyra_core::prepare::SongWord, letters: usize) -> f64 {
    let room = (word.end - word.start).clamp(0.14, 0.6);
    (room * 0.9 / letters.max(1) as f64).min(0.036)
}

pub fn cap_middle(baseline: Vec2, cap: f32, em: f32) -> Vec2 {
    baseline - vec2(0.0, cap * 0.5 * em)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Director, Look, Moment};
    use lyra_core::{demo, parse, Settings, Song, Theme, Track};

    fn draw_all(song: &Song, size: (f32, f32), times: impl Iterator<Item = f64> + Clone) {
        let mut text = Text::new();
        for (i, s) in STYLES.iter().enumerate() {
            let mut look = Look::new(&Settings::default(), Theme::default());
            look.style = i;
            for t in times.clone() {
                let m = Moment { t, wall: t, size, beat: 0.5, pointer: Some((size.0 * 0.5, size.1 * 0.5)), clock: "1:32".into() };
                for q in Director::draw(&mut text, song, &look, &m, 1.0) {
                    let ok = q.p.iter().flatten().chain(&q.uv).chain(&q.color).chain(&q.a).chain(&q.motion).all(|v| v.is_finite());
                    assert!(ok, "{} at {t}: {q:?}", s.id);
                }
            }
        }
    }

    #[test]
    fn ids_are_unique_and_found() {
        for (i, s) in STYLES.iter().enumerate() {
            assert_eq!(index(s.id), i);
        }
        assert_eq!(index("no such style"), 0);
    }

    #[test]
    fn every_style_draws_the_demo_without_nonsense() {
        let song = Song::new(&demo::track(), &demo::lyrics());
        draw_all(&song, (1920.0, 1080.0), (0..100).map(|i| i as f64 * 0.487 - 0.5));
    }

    #[test]
    fn every_style_survives_odd_songs_and_screens() {
        let odd = [
            "[00:01.00]oh",
            "[00:01.00]Supercalifragilisticexpialidociousandthensomemoreletters\n[00:01.10]a\n[00:01.20]b\n[00:01.21]c d e f g h i j k l m n o p q r s t u v w x y z",
            "[00:01.00]月が綺麗ですね\n[00:03.00]तेरी याद आती है\n[00:05.00]أحبك يا حبيبي\n[00:07.00]... !!! 🎵 ?",
        ];
        for lrc in odd {
            let song = Song::new(&Track::default(), &parse::parse_lrc(lrc, "t").unwrap());
            draw_all(&song, (400.0, 900.0), (0..18).map(|i| i as f64 * 0.6));
        }
        draw_all(&Song::default(), (800.0, 600.0), [0.0, 5.0].into_iter());
    }

    #[test]
    fn something_is_on_screen_while_a_line_is_sung() {
        let song = Song::new(&demo::track(), &demo::lyrics());
        let mut text = Text::new();
        for (i, s) in STYLES.iter().enumerate() {
            let mut look = Look::new(&Settings::default(), Theme::default());
            look.style = i;
            let m = Moment { t: 14.6, wall: 14.6, size: (1920.0, 1080.0), ..Default::default() };
            let bright = Director::draw(&mut text, &song, &look, &m, 1.0).iter().filter(|q| q.color[3] > 0.5).count();
            assert!(bright > 5, "{}: {bright}", s.id);
        }
    }
}
