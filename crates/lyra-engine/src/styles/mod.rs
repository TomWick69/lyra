//! The styles. Each is a function of the time in the song: seeking, pausing and
//! playing a song twice always show the same thing.

mod butter;
mod extra;
mod folio;
mod kinetic;
mod magnetic;
mod map;
mod phone;
mod record;
mod rose;
mod scenes;
mod sheet;
mod web;

use crate::canvas::{Canvas, Ink, Pose, RectLook};
use crate::ease::*;
use crate::frame::Frame;
use crate::soul::{Mood, GONE};
use crate::text::{settle, Shaped, Text};
use glam::{vec2, Vec2};
use lyra_core::icons::Icon;
use lyra_core::{Genre, Rgb, Song, Topic};
use std::ops::{Add, Mul, Range, Sub};
use std::sync::{Arc, Once};

/// What a style leaves to others in the parts where nobody sings.
#[derive(Clone, Copy, PartialEq)]
pub enum Quiet {
    /// The title before the first line, and three dots in long breaks.
    Plain,
    /// Only the title: it has something of its own for the breaks.
    Title,
    /// Nothing.
    Own,
}

/// How much of the screen a style takes, so the stage knows where it leaves room for a clock and
/// for the song's name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// It keeps to the middle.
    Middle,
    /// It leaves the top free, but reaches into the lower corners.
    Low,
    /// It leaves the lower corners free, but reaches up to the top.
    High,
    /// All of it.
    Whole,
}

impl Room {
    /// Whether it goes where the clock is, and has to be moved out of its way.
    pub fn up_to_the_top(self) -> bool {
        matches!(self, Room::High | Room::Whole)
    }

    /// Whether the song's name can stay in its corner.
    pub fn leaves_the_corners(self) -> bool {
        matches!(self, Room::Middle | Room::High)
    }
}

pub struct StyleInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub draw: fn(&Frame, &mut Canvas),
    pub quiet: Quiet,
    /// How much a hand-held camera shows, where there is a camera.
    pub shake: f32,
    /// How restless words get that stay up long. None of it where they are set in stone,
    /// typed, or in a bubble.
    pub fidget: f32,
    pub room: Room,
    /// How much of the camera's own moves suits it, on top of those the style makes itself.
    pub camera: f32,
    /// How much is going on in it, and how glad it looks, both from 0 to 1.
    pub feel: (f32, f32),
    /// The music it goes with best.
    pub suits: &'static [Genre],
    /// What it is a picture of, and how plainly.
    pub shows: &'static [(Topic, f32)],
    /// How odd it looks in a song that says nothing of the kind, from 0 to 1.
    pub odd: f32,
    /// A typeface it needs besides the one that is set.
    pub face: &'static str,
}

impl StyleInfo {
    /// Moves with the beat, so it is worth listening for one.
    pub fn hears(&self) -> bool {
        matches!(self.id, "record" | "rose" | "neon" | "solo")
    }
    /// Its dots make way for the pointer.
    pub fn dodges(&self) -> bool {
        matches!(self.id, "record" | "rose")
    }
    /// Its words are written on something, a bubble, a card or a sign, and belong to it.
    pub fn on_something(&self) -> bool {
        matches!(self.id, "messages" | "money" | "map" | "notifications" | "caption")
    }
}

use Genre as G;
use Topic as T;

pub static STYLES: &[StyleInfo] = &[
    StyleInfo { id: "butter", name: "Butter", group: "Kinetic", about: "Short phrases glide in letter by letter, with icons and a passing light.", draw: butter::draw, quiet: Quiet::Plain, shake: 0.0, fidget: 1.0, room: Room::Middle, camera: 1.0, feel: (0.5, 0.62), suits: &[G::Pop, G::RnB, G::Soul, G::Indie, G::KPop, G::Indian], shows: &[], odd: 0.0, face: "" },
    StyleInfo { id: "ship", name: "Ship", group: "Kinetic", about: "Words land one by one on a wall of type that drifts in 3D.", draw: kinetic::ship, quiet: Quiet::Plain, shake: 1.5, fidget: 0.8, room: Room::Whole, camera: 0.6, feel: (0.66, 0.5), suits: &[G::HipHop, G::Rock, G::Electronic, G::Metal], shows: &[(T::Sea, 0.6)], odd: 0.0, face: "" },
    StyleInfo { id: "fisheye", name: "Fisheye", group: "Kinetic", about: "A tight stack of three words, bulging through a lens.", draw: kinetic::fisheye, quiet: Quiet::Plain, shake: 0.5, fidget: 0.8, room: Room::High, camera: 0.45, feel: (0.74, 0.62), suits: &[G::HipHop, G::Electronic, G::KPop, G::Punk], shows: &[(T::Eyes, 0.7)], odd: 0.0, face: "" },
    StyleInfo { id: "visual", name: "Visual", group: "Kinetic", about: "A centred stack, with an icon for every word that has one.", draw: kinetic::visual, quiet: Quiet::Plain, shake: 0.0, fidget: 1.0, room: Room::Middle, camera: 1.0, feel: (0.56, 0.78), suits: &[G::Pop, G::KPop, G::Anime, G::Latin, G::Funk, G::Indian], shows: &[], odd: 0.0, face: "" },
    StyleInfo { id: "fisheye-visual", name: "Fisheye Visual", group: "Kinetic", about: "Fisheye, with icons beside the words.", draw: kinetic::fisheye_visual, quiet: Quiet::Plain, shake: 0.5, fidget: 0.8, room: Room::High, camera: 0.35, feel: (0.7, 0.76), suits: &[G::KPop, G::Pop, G::Anime, G::HipHop], shows: &[(T::Eyes, 0.5)], odd: 0.0, face: "" },
    StyleInfo { id: "wall", name: "Wall", group: "Kinetic", about: "The whole song on one rising wall, each word turning bold letter by letter.", draw: kinetic::wall, quiet: Quiet::Own, shake: 0.6, fidget: 0.8, room: Room::Whole, camera: 0.7, feel: (0.72, 0.44), suits: &[G::HipHop, G::Rock, G::Metal, G::Punk], shows: &[(T::Wall, 0.9)], odd: 0.0, face: "sans-light" },
    StyleInfo { id: "slot-machine", name: "Slot Machine", group: "Kinetic", about: "Three words at a time, dropped in like reels beside a changing icon.", draw: kinetic::slot_machine, quiet: Quiet::Plain, shake: 0.0, fidget: 0.8, room: Room::Low, camera: 0.8, feel: (0.72, 0.78), suits: &[G::Funk, G::Pop, G::KPop, G::Latin, G::Electronic], shows: &[(T::Luck, 1.0)], odd: 0.15, face: "" },
    StyleInfo { id: "silk", name: "Silk", group: "Kinetic", about: "Words come into focus where they stand, like a lens finding them.", draw: kinetic::silk, quiet: Quiet::Plain, shake: 0.0, fidget: 0.9, room: Room::Middle, camera: 1.0, feel: (0.26, 0.46), suits: &[G::RnB, G::Soul, G::Folk, G::Ambient, G::Classical, G::Jazz, G::Soundtrack, G::Indian], shows: &[(T::Soft, 0.9)], odd: 0.0, face: "" },
    StyleInfo { id: "marquee", name: "Marquee", group: "Portfolio", about: "One endless line rushing past, each word filling in as it reaches the middle.", draw: folio::marquee, quiet: Quiet::Title, shake: 0.5, fidget: 0.6, room: Room::Low, camera: 0.7, feel: (0.82, 0.58), suits: &[G::Electronic, G::HipHop, G::Punk, G::Rock, G::Funk], shows: &[(T::Race, 0.9)], odd: 0.0, face: "" },
    StyleInfo { id: "stretch", name: "Stretch", group: "Portfolio", about: "Elastic type: each new word shoves the others narrow and flat.", draw: folio::stretch, quiet: Quiet::Plain, shake: 0.4, fidget: 0.7, room: Room::Middle, camera: 0.8, feel: (0.76, 0.74), suits: &[G::KPop, G::Pop, G::Electronic, G::Funk, G::Latin], shows: &[(T::Bounce, 0.9)], odd: 0.0, face: "condensed" },
    StyleInfo { id: "echo", name: "Echo", group: "Portfolio", about: "Outlined copies repeat every move a moment later, and fan out with each word.", draw: folio::echo, quiet: Quiet::Plain, shake: 0.3, fidget: 0.9, room: Room::Whole, camera: 0.9, feel: (0.66, 0.44), suits: &[G::Electronic, G::RnB, G::Indie, G::HipHop, G::Soundtrack], shows: &[(T::Echo, 1.0)], odd: 0.0, face: "" },
    StyleInfo { id: "cylinder", name: "Cylinder", group: "Portfolio", about: "Lines wound round a drum that turns to bring each word to the front.", draw: folio::cylinder, quiet: Quiet::Title, shake: 0.6, fidget: 0.0, room: Room::Middle, camera: 0.7, feel: (0.6, 0.56), suits: &[G::Electronic, G::Indie, G::Rock, G::Anime], shows: &[(T::Round, 0.95)], odd: 0.0, face: "" },
    StyleInfo { id: "reveal", name: "Reveal", group: "Portfolio", about: "Large lines that rise from behind an edge, laid out like a magazine.", draw: folio::reveal, quiet: Quiet::Plain, shake: 0.0, fidget: 1.0, room: Room::Whole, camera: 0.9, feel: (0.42, 0.54), suits: &[G::RnB, G::Soul, G::Pop, G::Jazz, G::Country, G::World], shows: &[(T::Story, 0.75)], odd: 0.0, face: "serif" },
    StyleInfo { id: "codestyle", name: "Codestyle", group: "Scenes", about: "The lyric typed out as code, under a blinking red cursor.", draw: scenes::codestyle, quiet: Quiet::Own, shake: 0.0, fidget: 0.0, room: Room::High, camera: 0.7, feel: (0.54, 0.42), suits: &[G::Electronic, G::HipHop, G::Indie], shows: &[(T::Machine, 1.0)], odd: 0.7, face: "mono" },
    StyleInfo { id: "codestyle-visual", name: "Codestyle Visual", group: "Scenes", about: "Codestyle, with icons beside the words.", draw: scenes::codestyle_visual, quiet: Quiet::Own, shake: 0.0, fidget: 0.0, room: Room::High, camera: 0.7, feel: (0.56, 0.56), suits: &[G::Electronic, G::KPop, G::Anime], shows: &[(T::Machine, 0.8)], odd: 0.7, face: "mono" },
    StyleInfo { id: "branches", name: "Branches", group: "Scenes", about: "A line draws itself, and each word lights a node on it.", draw: scenes::branches, quiet: Quiet::Title, shake: 1.2, fidget: 1.0, room: Room::Low, camera: 0.8, feel: (0.36, 0.5), suits: &[G::Folk, G::Country, G::Indie, G::World, G::Ambient], shows: &[(T::Trees, 1.0)], odd: 0.1, face: "" },
    StyleInfo { id: "web", name: "Web", group: "Scenes", about: "Words strung up across a great web by the spider that runs ahead of them.", draw: web::web, quiet: Quiet::Plain, shake: 1.0, fidget: 0.9, room: Room::Whole, camera: 0.5, feel: (0.56, 0.28), suits: &[G::Metal, G::Rock, G::Punk, G::HipHop, G::Soundtrack], shows: &[(T::Spider, 1.0)], odd: 0.8, face: "" },
    StyleInfo { id: "constellation", name: "Constellation", group: "Scenes", about: "Each line traced across the sky, star by star.", draw: scenes::constellation, quiet: Quiet::Title, shake: 0.8, fidget: 1.0, room: Room::Whole, camera: 0.8, feel: (0.24, 0.5), suits: &[G::Folk, G::Ambient, G::Soundtrack, G::Indian, G::Classical, G::Indie, G::Soul], shows: &[(T::Stars, 1.0)], odd: 0.1, face: "" },
    StyleInfo { id: "record", name: "Record", group: "Magnetic", about: "A record in space that plays the words: they fly off its needle, and part around your pointer.", draw: record::record, quiet: Quiet::Own, shake: 0.0, fidget: 0.8, room: Room::High, camera: 0.8, feel: (0.5, 0.62), suits: &[G::Soul, G::Funk, G::Jazz, G::RnB, G::Blues, G::Reggae, G::HipHop], shows: &[(T::Music, 1.0)], odd: 0.1, face: "" },
    StyleInfo { id: "rose", name: "Magnetic Rose", group: "Magnetic", about: "A rose of light that opens and turns, and whose petals fly off to become the words.", draw: rose::rose, quiet: Quiet::Own, shake: 0.0, fidget: 0.8, room: Room::Whole, camera: 0.8, feel: (0.3, 0.46), suits: &[G::RnB, G::Latin, G::Indian, G::Classical, G::Soul, G::Folk], shows: &[(T::Flowers, 1.0)], odd: 0.2, face: "" },
    StyleInfo { id: "messages", name: "Messages", group: "Phone", about: "The song as a message thread, each word lighting as it is sung.", draw: phone::messages, quiet: Quiet::Title, shake: 0.0, fidget: 0.0, room: Room::Whole, camera: 0.6, feel: (0.46, 0.56), suits: &[G::Pop, G::RnB, G::HipHop, G::KPop], shows: &[(T::Message, 1.0), (T::Phone, 0.8)], odd: 0.7, face: "" },
    StyleInfo { id: "money", name: "Money", group: "Phone", about: "Every line sent as a payment.", draw: phone::money, quiet: Quiet::Own, shake: 0.0, fidget: 0.0, room: Room::Whole, camera: 0.6, feel: (0.7, 0.56), suits: &[G::HipHop, G::Latin], shows: &[(T::Money, 1.0)], odd: 1.0, face: "" },
    StyleInfo { id: "map", name: "Map", group: "Phone", about: "A walk across the city, one corner per word.", draw: map::map, quiet: Quiet::Own, shake: 1.0, fidget: 0.0, room: Room::Whole, camera: 0.4, feel: (0.5, 0.6), suits: &[G::HipHop, G::Country, G::World, G::Reggae, G::Latin], shows: &[(T::Road, 1.0)], odd: 0.7, face: "" },
    StyleInfo { id: "notifications", name: "Notifications", group: "Phone", about: "Lines stacking up like alerts under the clock.", draw: phone::notifications, quiet: Quiet::Own, shake: 0.0, fidget: 0.0, room: Room::Whole, camera: 0.6, feel: (0.54, 0.52), suits: &[G::Pop, G::HipHop, G::Electronic], shows: &[(T::Phone, 1.0), (T::Message, 0.8)], odd: 0.8, face: "sans-medium" },
    StyleInfo { id: "karaoke", name: "Karaoke", group: "Lyra", about: "Big lines that fill as they are sung, and glow on the long notes.", draw: extra::karaoke, quiet: Quiet::Plain, shake: 0.0, fidget: 0.8, room: Room::Whole, camera: 0.9, feel: (0.52, 0.68), suits: &[G::Pop, G::KPop, G::Anime, G::Rock, G::Indian, G::Country, G::Latin], shows: &[(T::Sing, 0.75)], odd: 0.0, face: "" },
    StyleInfo { id: "neon", name: "Neon", group: "Lyra", about: "A sign flickering on, tube by tube.", draw: extra::neon, quiet: Quiet::Plain, shake: 0.0, fidget: 0.0, room: Room::Middle, camera: 0.8, feel: (0.64, 0.5), suits: &[G::Electronic, G::Latin, G::Funk, G::RnB, G::Jazz, G::Punk], shows: &[(T::Lights, 1.0)], odd: 0.0, face: "" },
    StyleInfo { id: "solo", name: "Solo", group: "Lyra", about: "One word at a time, as large as it will go.", draw: extra::solo, quiet: Quiet::Plain, shake: 1.3, fidget: 0.8, room: Room::Low, camera: 1.0, feel: (0.88, 0.48), suits: &[G::Metal, G::Rock, G::HipHop, G::Electronic, G::Punk], shows: &[(T::Loud, 0.95)], odd: 0.0, face: "" },
    StyleInfo { id: "caption", name: "Caption", group: "Lyra", about: "One small line near the bottom, for when there is work to do.", draw: extra::caption, quiet: Quiet::Own, shake: 0.0, fidget: 0.0, room: Room::Low, camera: 0.0, feel: (0.3, 0.5), suits: &[], shows: &[], odd: 0.0, face: "" },
];

pub fn index(id: &str) -> usize {
    STYLES.iter().position(|s| s.id == id).unwrap_or(0)
}

/// Works out what a style is made of before it is needed, on a thread of its own: for some that
/// takes much longer than a picture may.
pub fn warm(style: usize) {
    static ROSE: Once = Once::new();
    static RECORD: Once = Once::new();
    match STYLES[style].id {
        "rose" => ROSE.call_once(|| drop(std::thread::spawn(rose::warm))),
        "record" => RECORD.call_once(|| drop(std::thread::spawn(record::warm))),
        _ => {}
    }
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

impl Placed {
    /// How far along the word a place is, or where that is, as a part of its width: from the
    /// end where it is read first.
    pub fn along(&self, part: f32) -> f32 {
        if self.shaped.rtl { 1.0 - part } else { part }
    }
}

pub const ICON: f32 = 0.98;

/// Lays words out in a row. Returns them with the row's width.
pub fn row(f: &Frame, text: &mut Text, words: Range<usize>, em: f32, icons: bool) -> (Vec<Placed>, f32) {
    let mut out = Vec::new();
    let mut x = 0.0;
    let mut turned = false;
    let end = words.end;
    for i in words {
        let w = &f.song.words[i];
        let shaped = text.shape(f.font, &w.text);
        turned |= shaped.rtl;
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
    if turned || f.song.rtl {
        let mut places: Vec<_> = out.iter().map(|p| (p.x, p.width, p.shaped.rtl)).collect();
        settle(&mut places, f.song.rtl);
        for (p, (x, ..)) in out.iter_mut().zip(places) {
            let shift = x - p.x;
            p.x = x;
            p.text_x += shift;
            if let Some(icon) = &mut p.icon {
                icon.1 += shift;
                // It leads the word, so it sits on the right of one that is read from there.
                if p.shaped.rtl {
                    icon.1 = x + p.width - ICON * 0.5 * em;
                    p.text_x = x;
                }
            }
        }
    }
    (out, x)
}

/// How far words reach above and below their baseline, in ems. In some scripts that is much
/// further than in Latin.
pub fn reach<'a>(words: impl IntoIterator<Item = &'a Arc<Shaped>>) -> (f32, f32) {
    words.into_iter().fold((0.0, 0.0), |(top, low), s| (s.top.max(top), s.low.max(low)))
}

/// A word without the commas and quotes around it, for words as large as on a poster.
pub fn bare(text: &str) -> &str {
    let inner = text.trim_matches(|c: char| ",.;:\"()“”„«»،؛，。、；：…「」『』（）《》".contains(c));
    if inner.is_empty() { text } else { inner }
}

/// A line's words, wrapped to `max` pixels.
pub fn wrap_rows(f: &Frame, text: &mut Text, line: usize, em: f32, max: f32) -> Vec<Range<usize>> {
    let words = f.song.lines[line].words.clone();
    let mut rows = Vec::new();
    let (mut from, mut x) = (words.start, 0.0);
    for i in words.clone() {
        let w = text.shape(f.font, &f.song.words[i].text).width * em;
        if x > 0.0 && x + w > max {
            rows.push(from..i);
            from = i;
            x = 0.0;
        }
        x += w + SPACE * em;
    }
    rows.push(from..words.end);
    rows
}

/// Where something is that sets off for one place after another, and may still be on its way
/// to one when it leaves for the next. `done` says how far along the way to each it is.
pub fn chase<T>(last: usize, at: impl Fn(usize) -> T, done: impl Fn(usize) -> f32) -> T
where
    T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f32, Output = T>,
{
    let mut i = last;
    while i > 0 && done(i) < 1.0 {
        i -= 1;
    }
    let mut here = at(i);
    while i < last {
        i += 1;
        here = here + (at(i) - here) * done(i);
    }
    here
}

/// Lets the camera go along with the voice, for styles with more words than one looks at at once.
/// `spots` are where the words around the one that is sung stand on the screen. It sets off
/// `lead` seconds before a word is sung, and goes back to the middle when nobody sings.
pub fn follow(f: &Frame, c: &mut Canvas, lead: f64, close: f32, pull: f32, spots: &[(usize, Vec2)]) {
    let words = &f.song.words;
    if c.keen <= 0.0 || words.is_empty() {
        return;
    }
    let begins = |i: usize| words[i].start - lead;
    // The first one after a silence, in which the camera has gone back.
    let alone = |i: usize| i == 0 || begins(i) - words[i - 1].end > 2.6;
    let opens = |i: usize| f.song.lines.binary_search_by_key(&i, |l| l.words.start).is_ok();
    let done = |i: usize| smooth(f.since(begins(i)) / if opens(i) { 0.9 } else { 0.6 });
    // Where it looks, and how much of it.
    let rest = f.center.extend(0.0);
    let spot = |i: usize| spots.iter().find(|s| s.0 == i).map_or(rest, |s| s.1.extend(1.0));
    let Some(last) = words.partition_point(|w| w.start - lead <= f.t).checked_sub(1) else { return };
    let mut first = last;
    while done(first) < 1.0 && !alone(first) {
        first -= 1;
    }
    let from = if done(first) < 1.0 { rest } else { spot(first) };
    let here = (first..=last).fold(from, |here, i| here.lerp(spot(i), done(i)));
    let leaves = 1.0 - smooth((f.since(words[last].end) - 1.4) / 1.2);
    let back = words.get(last + 1).filter(|_| !alone(last + 1)).map_or(0.0, |w| smooth(f.since(w.start - 1.0) / 0.7));
    // Not the larger of the two, or it would turn round from one picture to the next.
    let much = here.z * (1.0 - (1.0 - leaves) * (1.0 - back));
    c.look(f.center, here.truncate(), close * much, pull * much);
}

/// Whether [`follow`] may ask where word `i` is: it is about to be sung, or the one after it
/// has not been for long.
pub fn close_by(f: &Frame, i: usize) -> bool {
    f.since(f.song.words[i].start) > -1.0 && f.song.words.get(i + 1).is_none_or(|w| f.since(w.start) < 2.0)
}

/// How visible word `i` is in a style that keeps the last few words on screen, and maybe the
/// next. In a long silence they doze off after `stay` seconds, and those already sung do not
/// come back. Words move in `lead` seconds early.
pub fn awake(f: &Frame, i: usize, lead: f64, stay: f64) -> f32 {
    let w = &f.song.words;
    let asleep = |quiet: f64| smooth((quiet - stay) as f32 / 0.5);
    let silence = |before: usize| before.checked_sub(1).map_or(1.0, |p| asleep(w[before].start - lead - w[p].end));
    let sung = w.partition_point(|w| w.start - lead <= f.t);
    if i < sung {
        1.0 - (i + 1..sung).map(silence).fold(asleep(f.t - w[sung - 1].end), f32::max)
    } else {
        let soon = 1.0 - smooth(((w[i].start - f.t) as f32 - 1.4) / 0.6);
        // After a silence nothing shows before the dots have gone.
        (sung..=i).map(|k| lerp(1.0, smooth(f.since(w[k].start - 0.5) / 0.3), silence(k))).fold(soon, f32::min)
    }
}

/// The long break after `line`, if there is one: when the dots come, and when they go.
pub fn pause(song: &Song, line: usize) -> Option<(f64, f64)> {
    let next = song.lines.get(line + 1).map(|l| l.start).or(song.after)?;
    long_break(song.lines.get(line)?.end, next)
}

/// The same between any two times.
pub fn long_break(over: f64, next: f64) -> Option<(f64, f64)> {
    let (from, to) = (over + 2.6, next - 0.5);
    (to - from > 3.0).then_some((from, to))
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
    use crate::canvas::Quad;
    use crate::frame::{Director, Look, Moment};
    use crate::stage::Time;
    use lyra_core::{demo, parse, Settings, Theme, Track};

    fn draw_all(song: &Song, size: (f32, f32), times: impl Iterator<Item = f64> + Clone) {
        let mut text = Text::new();
        for (i, s) in STYLES.iter().enumerate() {
            let mut look = Look::new(&Settings::default(), Theme::default());
            look.style = i;
            for t in times.clone() {
                let m = Moment { t, wall: t, size, beat: 0.5, pointer: Some((size.0 * 0.5, size.1 * 0.5)), time: Some(Time { hour: 1, minute: 32, second: 20.0, ..Default::default() }), floor: 0.0 };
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

    /// A long intro, a long silence, quick lines, lines that overlap, and words all at once.
    fn hard_song() -> Song {
        let lrc = "[00:08.00]First line after a long intro\n[00:11.00]Second line comes along\n\
            [00:24.00]After a long silence we sing\n[00:26.50]quick\n[00:26.90]quick words\n\
            [00:27.30]very quick words here now\n[00:28.00]and a slow one, my love\n\
            [00:31.00]<00:31.00>all <00:31.00>at <00:31.02>once <00:31.90>then <00:33.40>slooow\n\
            [00:32.60]while another line is sung over it\n[00:36.00]Goodbye\n[00:38.00]";
        let track = Track { title: "A Hard Song".into(), artist: "The Testers".into(), ..Default::default() };
        Song::new(&track, &parse::parse_lrc(lrc, "t").unwrap())
    }

    /// Everything on screen moves; nothing jumps. Steps through part of a song and compares
    /// each shape with itself a moment earlier. Returns what went wrong, worst first.
    fn jumps(style: usize, song: &Song, from: f64, to: f64) -> Vec<(f32, String)> {
        use lyra_core::quick::QuickMap;
        const STEP: f64 = 1.0 / 240.0;
        #[derive(Clone, Copy)]
        struct Seen {
            at: Vec2,
            before: Option<Vec2>,
            color: [f32; 4],
        }
        let mut text = Text::new();
        let mut look = Look::new(&Settings::default(), Theme::default());
        look.style = style;
        let size = (1920.0, 1080.0);
        let em = 1080.0 * 0.115;
        let mut found = Vec::new();
        let mut last: QuickMap<u64, Seen> = QuickMap::default();
        for n in 0..((to - from) / STEP) as usize {
            let t = from + n as f64 * STEP;
            let m = Moment { t, wall: t, size, time: Some(Time { hour: 1, minute: 32, second: 20.0, ..Default::default() }), ..Default::default() };
            let d = Director::still(&mut text, song, &look, &m);
            let mut now: QuickMap<u64, Seen> = QuickMap::default();
            for s in &d.drew {
                let all = &d.quads[s.first as usize..(s.first + s.n) as usize];
                let mut q = all[0];
                if s.apart {
                    // Of many small things, what matters is what they look like together.
                    let mean = |i: usize| all.iter().map(|q| q.color[i]).sum::<f32>() / all.len() as f32;
                    q.color = [mean(0), mean(1), mean(2), mean(3)];
                }
                // Wheels behind a window are meant to spin.
                if q.p[0][3] != 0.0 || q.p[1][3] != 0.0 {
                    continue;
                }
                // Something this big is scenery, and something this small is dust.
                let across = vec2(q.p[2][0] - q.p[0][0], q.p[2][1] - q.p[0][1]).length();
                let color = q.color;
                let old = last.get(&s.key).copied();
                let inside = s.at.x > 0.0 && s.at.x < size.0 && s.at.y > 0.0 && s.at.y < size.1;
                let mut say = |how: f32, what: &str| {
                    if across > em * 0.1 && inside {
                        found.push((how, format!("{what} by {how:.2} at {t:.3}, ({:.0}, {:.0}), {across:.0} px wide, kind {}", s.at.x, s.at.y, q.kind)));
                    }
                };
                match old {
                    // A thread may start short and grow, however bright it is.
                    None if n > 0 && color[3] > 0.22 && (q.kind != crate::canvas::THREAD || across > em * 0.3) => say(color[3], "appears"),
                    None => {}
                    Some(o) => {
                        let fade = (color[3] - o.color[3]).abs();
                        if fade > 0.22 {
                            say(fade, "fades");
                        }
                        let tint = (0..3).map(|i| (color[i] - o.color[i]).abs()).fold(0.0, f32::max) * color[3];
                        // A light passing over a letter has an edge.
                        let split = q.kind == crate::canvas::GLYPH && q.a[3] > -9000.0;
                        if tint > 0.22 && !split {
                            say(tint, "changes colour");
                        }
                        if let Some(b) = o.before {
                            let jolt = (s.at - o.at * 2.0 + b).length() / em;
                            // A thread may be thrown across, and its middle goes with the end.
                            let most = if q.kind == crate::canvas::THREAD { 0.8 } else { 0.34 };
                            if jolt > most && color[3] > 0.1 {
                                say(jolt, "jumps");
                            }
                        }
                    }
                }
                now.insert(s.key, Seen { at: s.at, before: old.map(|o| o.at), color });
            }
            let mut gone = 0.0f32;
            for (k, s) in &last {
                let inside = s.at.x > 0.0 && s.at.x < size.0 && s.at.y > 0.0 && s.at.y < size.1;
                if s.color[3] > 0.22 && inside && !now.contains_key(k) {
                    gone = gone.max(s.color[3]);
                    if gone == s.color[3] {
                        found.push((gone, format!("vanishes from {gone:.2} at {t:.3}, ({:.0}, {:.0})", s.at.x, s.at.y)));
                    }
                }
            }
            last = now;
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found
    }

    /// Everything here is let off by a hair, because the eye would let it off too.
    #[test]
    fn nothing_jumps_or_pops() {
        let easy = Song::new(&demo::track(), &demo::lyrics());
        let hard = hard_song();
        // A tired tube is meant to flicker.
        let jobs: Vec<(usize, &Song, f64)> = (0..STYLES.len())
            .filter(|&i| STYLES[i].id != "neon")
            .flat_map(|i| [(i, &easy, 14.0), (i, &hard, 39.0)])
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some((i, song, to)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let found = jumps(*i, song, 0.0, *to);
                        let worst = found.first().map_or(0.0, |f| f.0);
                        assert!(worst < 0.7, "{}, {}: {}", STYLES[*i].id, song.title, found[0].1);
                    }
                });
            }
        });
    }

    /// The camera goes where the voice is, and back to the middle when nobody sings.
    #[test]
    fn the_camera_follows_the_voice() {
        // The words of six on a row below the middle.
        let at = |i: usize| vec2(260.0 + 280.0 * (i % 6) as f32, 700.0);
        let middle = vec2(960.0, 540.0);
        let mut text = Text::new();
        let font = text.font("sans");
        let mut eye = |song: &Song, t: f64| {
            let f = Frame {
                t, wall: t, size: vec2(1920.0, 1080.0), center: middle, em: 124.0, song, theme: Theme::default(), font,
                icons: true, beat: 0.0, pointer: None, time: None, above: 0.0, floor: 0.0, level: 0.5,
            };
            let mut c = Canvas::new(&mut text, f.size);
            c.keen = 1.0;
            let spots: Vec<(usize, Vec2)> = (0..song.words.len()).map(|i| (i, at(i))).collect();
            follow(&f, &mut c, 0.2, 0.2, 0.4, &spots);
            c.eye
        };
        // One without a pause, and one that has them just as long as the camera takes to go back.
        let mut t = 1.0;
        let words = [0.3, 0.4, 1.7, 2.0, 2.2, 2.4, 2.6, 2.7, 2.8, 3.0, 4.0, 0.3].map(|pause| {
            t += pause + 0.3;
            lyra_core::Word { start: t - 0.3, end: t, text: "word".into(), space_after: true }
        });
        let line = lyra_core::Line { start: 1.3, end: t, words: words.into(), ..Default::default() };
        let halting = lyra_core::Lyrics { lines: vec![line], sync: lyra_core::Sync::Word, source: String::new() };
        let song = Song::new(&demo::track(), &demo::lyrics());
        for song in [&song, &Song::new(&Default::default(), &halting)] {
            let [mut older, mut before] = [middle; 2];
            for k in 0..(song.words.last().unwrap().end * 100.0) as usize + 400 {
                let now = eye(song, k as f64 * 0.01).point(middle);
                let jolt = (now - before * 2.0 + older).length();
                assert!(jolt < 2.0, "{jolt} at {:.2}", k as f64 * 0.01);
                (older, before) = (before, now);
            }
            assert!(before.distance(middle) < 0.5, "back after the last word: {before}");
        }
        let mut held = 0;
        for (i, w) in song.words.iter().enumerate() {
            let t = w.start + 0.75;
            if song.words.get(i + 1).is_some_and(|n| n.start > t) && w.end + 1.0 > t {
                let seen = eye(&song, t).point(at(i));
                assert!((seen - middle).length() < (at(i) - middle).length() * 0.7, "{i}: from {} to {seen}", at(i));
                held += 1;
            }
        }
        assert!(held > 5, "{held}");
    }

    /// Only a hint, only where it should be, and only once words have been there a while.
    #[test]
    fn letters_shake_when_they_stay() {
        let word = |start: f64, text: &str| lyra_core::Word { start, end: start + 0.5, text: text.into(), space_after: true };
        let words = vec![word(1.0, "Hold"), word(1.3, "the"), word(1.6, "summer")];
        let line = lyra_core::Line { start: 1.0, end: 9.0, words, ..Default::default() };
        let track = lyra_core::Track { title: "Held".into(), duration: 20.0, ..Default::default() };
        let song = Song::new(&track, &lyra_core::Lyrics { lines: vec![line], sync: lyra_core::Sync::Word, source: String::new() });
        let mut text = Text::new();
        for s in STYLES {
            let mut most = |fidget: f32, t: f64| {
                let mut drawn = |fidget: f32| {
                    let look = Look::new(&Settings { fidget, style: s.id.into(), ..Default::default() }, Theme::default());
                    let m = Moment { t, wall: t, size: (1920.0, 1080.0), ..Default::default() };
                    Director::still(&mut text, &song, &look, &m).drew
                };
                let (still, moved) = (drawn(0.0), drawn(fidget));
                assert_eq!(still.len(), moved.len());
                still.iter().zip(&moved).map(|(a, b)| a.at.distance(b.at)).fold(0.0, f32::max)
            };
            let em = 1080.0 * 0.115;
            assert!(most(1.0, 1.2) < 0.01, "{} shakes at once", s.id);
            let later = (0..12).map(|k| most(0.5, 3.2 + k as f64 * 0.17)).fold(0.0, f32::max);
            if s.fidget == 0.0 {
                assert_eq!(later, 0.0, "{} should not shake", s.id);
            } else {
                assert!((0.6..em * 0.07).contains(&later), "{} shakes by {later} pixels", s.id);
            }
        }
    }

    #[test]
    fn quiet_parts_show_what_they_should() {
        let song = hard_song();
        let mut text = Text::new();
        for (i, s) in STYLES.iter().enumerate() {
            let mut look = Look::new(&Settings::default(), Theme::default());
            look.style = i;
            // Letters around the middle of the screen, where the title and the dots go.
            let mut letters = |t: f64| {
                let m = Moment { t, wall: t, size: (1920.0, 1080.0), ..Default::default() };
                let quads = Director::draw(&mut text, &song, &look, &m, 1.0);
                let near = |q: &Quad| (q.p[0][1].min(q.p[1][1]) < 560.0) && (q.p[2][1].max(q.p[3][1]) > 520.0);
                quads.iter().filter(|q| q.kind == crate::canvas::GLYPH && q.blur >= 0.0 && q.color[3] > 0.1 && near(q)).count()
            };
            if s.quiet != Quiet::Own {
                assert!(letters(2.5) >= "AHardSong".len(), "{} has no title", s.id);
            }
            if s.quiet == Quiet::Plain {
                assert_eq!(letters(18.0), 0, "{} has words on the dots", s.id);
            }
        }
    }

    /// `LYRA_JUMPS=style,from,to,hard` looks at one style closely.
    #[test]
    #[ignore = "a tool"]
    fn list_jumps() {
        let want = std::env::var("LYRA_JUMPS").unwrap_or_default();
        let want: Vec<&str> = want.split(',').collect();
        let song = if want.get(3) == Some(&"hard") { hard_song() } else { Song::new(&demo::track(), &demo::lyrics()) };
        let time = |i: usize, or: f64| want.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
        let chosen: Vec<usize> = (0..STYLES.len()).filter(|&i| ["", "all", STYLES[i].id].contains(&want[0])).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some(&i) = chosen.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let found = jumps(i, &song, time(1, 0.0), time(2, 47.0));
                        let list: String = found.iter().take(if chosen.len() == 1 { 40 } else { 4 }).map(|f| format!("\n    {}", f.1)).collect();
                        println!("{}: {}{list}", STYLES[i].id, found.len());
                    }
                });
            }
        });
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

    /// The stage puts its clock, whichever was chosen, and the song's name where nobody else is.
    #[test]
    fn styles_leave_room_for_the_clock_and_the_song() {
        use lyra_core::settings::ClockFace::*;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let song = Song::new(&demo::track(), &demo::lyrics());
        const SCREEN: Vec2 = vec2(1920.0, 1080.0);
        const TIMES: usize = 100;
        let next = AtomicUsize::new(0);
        let look_at = |text: &mut Text, s: &StyleInfo, face| {
            let mut settings = Settings { style: s.id.into(), motion_blur: false, ..Default::default() };
            settings.stage.face = face;
            let look = Look::new(&settings, Theme::default()).on_stage(&settings.stage);
            let [lo, hi] = crate::stage::spot(face, SCREEN);
            let (mut high, mut low) = (0, 0);
            for k in 0..TIMES {
                let t = 3.0 + k as f64 * 0.435;
                let m = Moment { t, wall: t, size: SCREEN.into(), ..Default::default() };
                let quads = Director::draw(text, &song, &look, &m, 1.0);
                let mut seen = quads.iter().filter(|q| q.color[3] > 0.25 && q.blur >= 0.0).map(|q| {
                    // What runs behind an edge is not seen beyond it.
                    let [x, y, from, to] = q.p.map(|p| p[3]);
                    let far = |p: Vec2| vec2(x, y).dot(p);
                    let p = q.ink().map(|p| if x == 0.0 && y == 0.0 { p } else { p + vec2(x, y) * (far(p).clamp(from, to) - far(p)) });
                    p.iter().fold((p[0], p[0]), |(a, b), p| (a.min(*p), b.max(*p)))
                });
                // A hair's breadth is not in anybody's way.
                let hair = Vec2::splat(6.0);
                high += seen.clone().any(|(a, b)| (b - hair).cmpgt(lo).all() && (a + hair).cmplt(hi).all()) as usize;
                low += seen.any(|(a, b)| b.y > 940.0 && a.x < 470.0) as usize;
            }
            assert!(high < TIMES / 12, "{} is over the clock, {face:?}, {high} times", s.id);
            assert!(!s.room.leaves_the_corners() || low < TIMES / 12, "{} is over the song {low} times", s.id);
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let mut text = Text::new();
                    while let Some(s) = STYLES.get(next.fetch_add(1, Ordering::Relaxed)) {
                        [Classic, Stacked, Flip, Dial, Words, Small].into_iter().for_each(|face| look_at(&mut text, s, face));
                    }
                });
            }
        });
    }
}
