//! The stage: a full screen for the lyrics, with the time and the song around them.

use crate::canvas::{Canvas, Glass, Ink, Pose, RectLook};
use crate::ease::*;
use crate::frame::{Behind, Scenery};
use crate::soul::Lean;
use crate::styles::{Room, STYLES};
use crate::text::{FontId, Shape, Text};
use crate::Quad;
use glam::{vec2, Affine2, Vec2};
use lyra_core::icons::Icon;
use lyra_core::settings::{Backdrop, ClockFace, Stage};
use lyra_core::{Rgb, Settings, Theme};
use std::f32::consts::{PI, TAU};

const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);
/// Free space around the edges of the screen. All sizes here are in hundredths of its shorter side.
const MARGIN: f32 = 5.0;

/// The time of day, and how the listener writes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Time {
    pub hour: u32,
    pub minute: u32,
    /// Seconds into the minute.
    pub second: f32,
    pub day: u32,
    /// From 1, January.
    pub month: u32,
    /// From 0, Sunday.
    pub weekday: u32,
    /// Counts to twelve, twice a day.
    pub twelve: bool,
    /// "December 22", not "22 December".
    pub month_first: bool,
}

impl Time {
    /// "1:32".
    pub fn short(&self) -> String {
        format!("{}:{:02}", self.shown_hour(), self.minute)
    }

    fn shown_hour(&self) -> u32 {
        if self.twelve { (self.hour + 11) % 12 + 1 } else { self.hour }
    }

    /// What the clock showed until this minute began.
    fn before(&self) -> Time {
        let m = (self.hour * 60 + self.minute + 24 * 60 - 1) % (24 * 60);
        Time { hour: m / 60, minute: m % 60, ..*self }
    }

    fn weekday(&self) -> &'static str {
        const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        DAYS[self.weekday as usize % 7]
    }

    /// "22 December".
    fn day(&self) -> String {
        const MONTHS: [&str; 12] = [
            "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
            "November", "December",
        ];
        let month = MONTHS[(self.month as usize + 11) % 12];
        if self.month_first { format!("{month} {}", self.day) } else { format!("{} {month}", self.day) }
    }

    /// "Tuesday 22 December".
    pub fn date(&self) -> String {
        format!("{}{} {}", self.weekday(), if self.month_first { "," } else { "" }, self.day())
    }

    /// "one thirty-two", in the pieces that change.
    fn spoken(&self) -> Vec<&'static str> {
        const ONES: [&str; 20] = [
            "o’clock", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
            "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
        ];
        const TENS: [[&str; 2]; 4] = [["twenty", "twenty-"], ["thirty", "thirty-"], ["forty", "forty-"], ["fifty", "fifty-"]];
        let mut all = vec![ONES[(self.hour as usize + 11) % 12 + 1]];
        match self.minute as usize {
            m @ 1..=9 => all.extend(["oh", ONES[m]]),
            m if m < 20 => all.push(ONES[m]),
            m if m % 10 == 0 => all.push(TENS[(m / 10 - 2) % 4][0]),
            m => all.extend([TENS[(m / 10 - 2) % 4][1], ONES[m % 10]]),
        }
        all
    }
}

/// The song in the corner.
#[derive(Clone, Copy, Debug)]
pub struct Playing<'a> {
    /// How much of it there is, from 0 to 1: it comes and goes with the music.
    pub here: f32,
    pub title: &'a str,
    pub artist: &'a str,
    /// The song before this one, which may still be on its way out.
    pub before: (&'a str, &'a str),
    /// Seconds since one gave way to the other.
    pub age: f32,
    /// How much there is of its cover, from 0, none, to 1.
    pub cover: f32,
    /// From 0 to 1, or nothing when nobody says how long it is.
    pub progress: Option<f32>,
    /// From 0, playing, to 1, paused.
    pub paused: f32,
}

/// How the stage makes room for the lyrics, which depends on their style. Every part of it goes
/// from 0 to 1, so that it can be on the way from one style to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The clock is a small one in the corner.
    small: f32,
    /// There is a clock at all.
    clock: f32,
    /// The song stays in its corner, and is not only introduced.
    song: f32,
}

/// Seconds that a change takes at least.
const CHANGE: f32 = 0.7;

impl Layout {
    pub fn of(style: usize) -> Layout {
        let style = &STYLES[style];
        let part = |all: bool| all as u8 as f32;
        // Notifications come with a clock of their own.
        Layout { small: part(style.room == Room::Whole), clock: part(style.id != "notifications"), song: part(style.room == Room::Middle) }
    }

    /// While one style gives way to another: [`Edit::change`](crate::Edit::change).
    pub fn between((old, new, come): (usize, usize, f32)) -> Layout {
        Layout::of(old).mix(&Layout::of(new), |a, b| lerp(a, b, come))
    }

    /// What there is `dt` seconds later on the way to another one. It keeps up with every change
    /// that was planned, and makes a move out of what would be a jump: lyrics that come late,
    /// another song, or a style picked by hand.
    pub fn follow(&self, to: &Layout, dt: f32) -> Layout {
        let most = dt / CHANGE;
        self.mix(to, |a, b| a + (b - a).clamp(-most, most))
    }

    fn mix(&self, to: &Layout, f: impl Fn(f32, f32) -> f32) -> Layout {
        // A clock that cannot be seen may as well be where the other one is.
        let small = if self.clock > 0.0 { self.small } else { to.small };
        let there = if to.clock > 0.0 { to.small } else { small };
        Layout { small: f(small, there), clock: f(self.clock, to.clock), song: f(self.song, to.song) }
    }
}

pub struct Scene<'a> {
    pub size: (f32, f32),
    pub alpha: f32,
    pub settings: &'a Settings,
    pub theme: Theme,
    pub time: Time,
    /// Seconds that never stop, for what drifts.
    pub wall: f64,
    /// Seconds since the stage opened.
    pub age: f32,
    /// How much there is of the picture behind, from 0, none, to 1.
    pub art: f32,
    /// How it makes room for the lyrics.
    pub layout: Layout,
    /// How the camera moves the picture behind: [`Director::lean`](crate::Director::lean).
    pub lean: Lean,
    /// How hard a cut to another style hits just now, from 0 to 1: the picture flashes, and a
    /// glint runs over the glass.
    pub hit: f32,
    pub song: Option<Playing<'a>>,
    /// How to leave.
    pub hint: &'a str,
}

/// What the clock is made of.
#[derive(Clone, Copy)]
struct Made {
    ink: Rgb,
    tint: Rgb,
    /// Nothing if it is only painted.
    glass: Option<Glass>,
}

impl Made {
    fn new(s: &Stage, theme: &Theme, wall: f64) -> Made {
        let glass = s.glass.then(|| glass(theme, s.thickness, wall));
        Made { ink: ink(theme), tint: theme.lyric.mix(Rgb::WHITE, 0.12), glass }
    }
}

fn ink(theme: &Theme) -> Rgb {
    Rgb::WHITE.mix(theme.lyric, 0.1)
}

/// The glass everything on the stage is made of.
pub(crate) fn glass(theme: &Theme, thick: f32, wall: f64) -> Glass {
    // The light comes from the upper left, and wanders a little, so that the edges live.
    let lamp = -2.15 + 0.45 * ((wall / 19.0).fract() as f32 * TAU).sin();
    Glass { tint: ink(theme), alpha: 1.0, milk: 0.22, frost: 0.0, thick, lamp, shade: 0.0, shadow: 0.35 }
}

/// Hours and minutes for a style with a clock of its own, their middle at `at` on the baseline.
pub(crate) fn figures(c: &mut Canvas, t: &Time, at: Vec2, em: f32, ink: Rgb, glass: Option<&Glass>) {
    let font = c.text.font("sans");
    let (was, is) = (t.before().short(), t.short());
    let (was, is) = (signs(&was), signs(&is));
    let bold = glass.map_or(0.0, boldness);
    let row = Row { font, em, close: 1.3 * bold, space: 0.0, align: 0.5, from_end: true };
    match glass {
        Some(g) => row.flow(c, &was, &is, t.second, at, bold, g),
        None => row.turn(c, &was, &is, t.second, at, ink),
    }
}

/// Where the middle of the lyrics goes on the stage, as a share of the screen.
pub fn place(clock: Option<ClockFace>, style: usize) -> (f32, f32) {
    beneath(clock, &Layout::of(style))
}

/// The same for any layout: beneath a large clock they are a little lower.
fn beneath(clock: Option<ClockFace>, l: &Layout) -> (f32, f32) {
    let large = if clock.is_some_and(|face| face != ClockFace::Small) { smooth(1.0 - l.small) * smooth(l.clock) } else { 0.0 };
    (0.5, 0.5 + 0.08 * large)
}

/// Everything that goes behind the lyrics.
pub fn behind(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let size = Vec2::from(s.size);
    let mut c = Canvas::new(text, size);
    c.alpha = s.alpha;
    let g = &s.settings.stage;
    let face = g.clock.then_some(g.face);
    let art = if g.backdrop == Backdrop::Black { 0.0 } else { s.art };
    if art > 0.0 {
        let behind = match g.backdrop {
            Backdrop::Cover => Behind::Colours,
            Backdrop::Picture => Behind::Picture,
            _ => Behind::Cover,
        };
        let level = g.opacity * smooth(art) * (1.0 + 0.4 * s.hit);
        let words = beneath(face, &s.layout);
        Scenery { behind, blur: g.blur, level, darkness: g.darkness, words, wall: s.wall, lean: s.lean }.draw(&mut c);
    } else {
        c.rect(size * 0.5, size, RectLook::fill(BLACK.a(1.0)));
    }
    c.shadow = 0.2 * art;
    let u = size.min_element() / 100.0;
    // Never quite still, so that nothing is burnt into the screen overnight.
    let turn = |period: f64| (s.wall / period).fract() as f32 * TAU;
    let drift = vec2(turn(311.0).sin() * 0.5, turn(433.0).cos() * 0.4) * u;
    c.xf = Affine2::from_translation(drift);
    let mut made = Made::new(g, &s.theme, s.wall);
    if let Some(g) = &mut made.glass {
        g.lamp += 1.3 * s.hit;
    }
    if let Some(face) = face {
        c.alpha = s.alpha * smooth((s.age - 0.1) / 0.6);
        let rise = Affine2::from_translation(vec2(0.0, -1.5 * u * (1.0 - out_quart((s.age - 0.1) / 0.9))));
        c.with(rise, |c| moving_clock(c, face, &s.layout, &s.time, u, &made));
    }
    if let Some(p) = s.song.as_ref().filter(|_| g.now_playing) {
        c.alpha = s.alpha * smooth((s.age - 0.25) / 0.6);
        playing(&mut c, p, smooth(s.layout.song), s.age, u, &made);
    }
    c.finish().quads
}

/// The line at the bottom that says how to leave; it shows itself out.
pub fn hint(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let a = s.alpha * smooth(s.age / 0.8) * (1.0 - smooth((s.age - 6.0) / 1.5));
    if a <= 0.0 || s.hint.is_empty() {
        return Vec::new();
    }
    let size = Vec2::from(s.size);
    let u = size.min_element() / 100.0;
    let mut c = Canvas::new(text, size);
    c.shadow = 0.6;
    let font = c.text.font("sans-medium");
    // On an upright screen the song is where this would be.
    let up = if size.x > size.y { MARGIN } else { 18.0 };
    c.label(font, s.hint, vec2(size.x * 0.5, size.y - up * u), u * 1.6, 0.5, Ink::new(Rgb::WHITE).alpha(a * 0.62));
    c.finish().quads
}

/// A short note over the desktop, after a hotkey.
pub fn toast(text: &mut Text, size: (f32, f32), words: &str, age: f32, theme: &Theme) -> Vec<Quad> {
    let a = smooth(age / 0.12) * (1.0 - smooth((age - 1.3) / 0.35));
    if a <= 0.0 {
        return Vec::new();
    }
    let size = Vec2::from(size);
    let mut c = Canvas::new(text, size);
    let em = size.min_element() * 0.021;
    let font = c.text.font("sans");
    let w = c.measure(font, words) * em;
    let mid = vec2(size.x * 0.5, size.y * 0.9 + (1.0 - smooth(age / 0.18)) * em);
    let half = vec2(w * 0.5 + em * 1.1, em * 1.15);
    c.rect(mid + vec2(0.0, em * 0.3), half, RectLook::fill(BLACK.a(0.35 * a)).radius(half.y).feather(em));
    c.rect(mid, half, RectLook::fill(Rgb(0.08, 0.08, 0.09).a(0.94 * a)).radius(half.y));
    c.label(font, words, vec2(mid.x, mid.y + em * 0.36), em, 0.5, Ink::new(theme.lyric.mix(Rgb::WHITE, 0.4)).alpha(a));
    c.finish().quads
}

/// The clock where the lyrics leave room for it: in the middle, in the corner as a small one, or
/// on the way from one to the other.
fn moving_clock(c: &mut Canvas, face: ClockFace, l: &Layout, t: &Time, u: f32, made: &Made) {
    let way = if face == ClockFace::Small { 1.0 } else { in_out(l.small) };
    // Where it stands, its middle, and how high it is.
    let screen = c.size.x;
    let spot = |face: ClockFace| {
        let (room, corner) = extent(face, made.glass.is_some());
        let x = if corner { MARGIN * u } else { screen * 0.5 };
        let middle = if corner { x + room.x * 0.5 * u } else { x };
        (vec2(x, MARGIN * u), vec2(middle, (MARGIN + room.y * 0.5) * u), room.y)
    };
    let faces = [face, ClockFace::Small];
    let ends = faces.map(spot);
    let middle = ends[0].1.lerp(ends[1].1, way);
    // To go away it turns like a coin, until only its edge could be seen.
    let there = -(in_out(l.clock) * PI).cos();
    let mut turned = |turn: f32, high: f32, own: Vec2, draw: &mut dyn FnMut(&mut Canvas)| {
        if turn > 0.03 {
            let size = vec2(turn, 1.0) * high;
            c.with(Affine2::from_translation(middle) * Affine2::from_scale(size) * Affine2::from_translation(-own), draw);
        }
    };
    match &made.glass {
        _ if way <= 0.0 || way >= 1.0 => {
            let k = (way >= 1.0) as usize;
            turned(there, 1.0, middle, &mut |c| clock(c, faces[k], t, ends[k].0, u, made));
        }
        // Two clocks with the same figures: one grows into the other.
        Some(g) if face == ClockFace::Classic => turned(there, 1.0, middle, &mut |c| {
            let [from, to] = [0, 1].map(|k| Figures::of(c, faces[k], ends[k].0, u, g));
            from.toward(&to, way).draw(c, t);
            let all = c.alpha;
            for (k, much) in [1.0 - smooth(l.small / 0.4), smooth((l.small - 0.6) / 0.4)].into_iter().enumerate() {
                c.alpha = all * much;
                dated(c, faces[k], t, ends[k].0, u, made.ink);
            }
            c.alpha = all;
        }),
        // The clock turns over on its way, and the other one is on its back.
        _ => {
            let turn = (way * PI).cos();
            let k = (turn < 0.0) as usize;
            let (at, own, tall) = ends[k];
            turned(turn.abs() * there, lerp(ends[0].2, ends[1].2, way) / tall, own, &mut |c| clock(c, faces[k], t, at, u, made));
        }
    }
}

/// One clock alone, as large as `size` allows: for choosing between them. `wall` is as in
/// [`Scene`].
pub fn sample(text: &mut Text, size: Vec2, face: ClockFace, time: &Time, theme: &Theme, stage: &Stage, wall: f64) -> Vec<Quad> {
    let mut c = Canvas::new(text, size);
    if stage.glass {
        // Glass is nothing without something behind it.
        Scenery::colours(0.62, wall).draw(&mut c);
    }
    let (room, corner) = extent(face, stage.glass);
    let u = (size.x / (room.x + 4.0)).min(size.y / (room.y + 6.0));
    let x = if corner { (size.x - room.x * u) * 0.5 } else { size.x * 0.5 };
    clock(&mut c, face, time, vec2(x, (size.y - room.y * u) * 0.5), u, &Made::new(stage, theme, wall));
    c.finish().quads
}

/// Draws the letters of the clocks in the background, before the stage opens.
pub fn warm(text: &mut Text) {
    const LETTERS: &str = "Monday Tuesday Wednesday Thursday Friday Saturday Sunday January February March April May June \
        July August September October November December , 0123456789 :";
    let spoken = "o’clock twenty- thirty- forty- fifty- three four five six seven eight nine eleven";
    for (font, letters) in
        [("sans-medium", LETTERS), ("sans", "0123456789 :"), ("sans-light", "0123456789 :"), ("condensed", "0123456789"), ("serif", spoken), ("rounded", spoken)]
    {
        let font = text.font(font);
        text.warm_text(font, letters);
    }
}

/// The size of a clock, and whether it is measured from its left corner or from its middle.
fn extent(face: ClockFace, glass: bool) -> (Vec2, bool) {
    match face {
        ClockFace::Classic => (if glass { vec2(52.0, 18.3) } else { vec2(44.0, 15.8) }, false),
        ClockFace::Stacked => (if glass { vec2(27.0, 19.5) } else { vec2(25.0, 17.4) }, true),
        ClockFace::Flip => (vec2(28.4, 16.0), false),
        ClockFace::Dial => (vec2(17.0, 17.0), false),
        ClockFace::Words => (vec2(if glass { 86.0 } else { 71.0 }, 12.9), false),
        ClockFace::Small => (if glass { vec2(19.0, 7.2) } else { vec2(17.5, 6.8) }, true),
    }
}

/// `at` is the middle of its upper edge, or its upper left corner.
fn clock(c: &mut Canvas, face: ClockFace, t: &Time, at: Vec2, u: f32, made: &Made) {
    if let Some(g) = &made.glass {
        return glass_clock(c, face, t, at, u, made, g);
    }
    let ink = made.ink;
    match face {
        ClockFace::Classic => {
            date(c, &t.date(), at + vec2(0.0, 1.8) * u, 2.4 * u, 0.5, ink);
            let font = c.text.font("sans-light");
            let (was, is) = (t.before().short(), t.short());
            let row = Row { font, em: 15.8 * u, close: -0.022, space: 0.0, align: 0.5, from_end: true };
            row.turn(c, &signs(&was), &signs(&is), t.second, at + vec2(0.0, 15.8) * u, ink);
        }
        ClockFace::Stacked => stacked(c, t, at, u, made),
        ClockFace::Flip => flip(c, t, at, u, made),
        ClockFace::Dial => dial(c, t, at, u, made),
        ClockFace::Words => {
            let font = c.text.font("serif");
            let row = Row { font, em: 10.6 * u, close: 0.0, space: 0.24, align: 0.5, from_end: false };
            row.turn(c, &t.before().spoken(), &t.spoken(), t.second, at + vec2(0.0, 8.0) * u, ink);
            date(c, &t.date(), at + vec2(0.0, 12.9) * u, 2.1 * u, 0.5, ink);
        }
        ClockFace::Small => {
            let font = c.text.font("sans-medium");
            let (was, is) = (t.before().short(), t.short());
            let row = Row { font, em: 4.8 * u, close: -0.02, space: 0.0, align: 0.0, from_end: true };
            row.turn(c, &signs(&was), &signs(&is), t.second, at + vec2(0.0, 3.5) * u, ink);
            date(c, &t.date(), at + vec2(0.1, 6.6) * u, 1.75 * u, 0.0, ink);
        }
    }
}

/// The same clocks in glass. Their figures are heavier, or there would be little to look through.
fn glass_clock(c: &mut Canvas, face: ClockFace, t: &Time, at: Vec2, u: f32, made: &Made, g: &Glass) {
    match face {
        ClockFace::Classic | ClockFace::Small => {
            Figures::of(c, face, at, u, g).draw(c, t);
            dated(c, face, t, at, u, made.ink);
        }
        ClockFace::Stacked => stacked(c, t, at, u, made),
        ClockFace::Flip => flip(c, t, at, u, made),
        ClockFace::Dial => dial(c, t, at, u, made),
        ClockFace::Words => {
            let font = c.text.font("rounded");
            let row = Row { font, em: 8.6 * u, close: 0.0, space: 0.3, align: 0.5, from_end: false };
            row.flow(c, &t.before().spoken(), &t.spoken(), t.second, at + vec2(0.0, 7.6) * u, boldness(g) * 0.5, g);
            date(c, &t.date(), at + vec2(0.0, 12.9) * u, 2.1 * u, 0.5, made.ink);
        }
    }
}

/// Hours and minutes in glass figures: large in the middle, small in the corner, or on the way
/// from one to the other.
struct Figures {
    row: Row,
    at: Vec2,
    bold: f32,
    glass: Glass,
}

impl Figures {
    fn of(c: &mut Canvas, face: ClockFace, at: Vec2, u: f32, g: &Glass) -> Figures {
        let (font, bold) = (c.text.font("sans"), boldness(g));
        let row = |em: f32, close: f32, align: f32| Row { font, em: em * u, close: close * bold, space: 0.0, align, from_end: true };
        if face == ClockFace::Small {
            // The smaller, the less can be seen of what is behind it.
            let glass = g.tint(g.tint, g.milk * 1.5);
            return Figures { row: row(5.4, 0.9, 0.0), at: at + vec2(0.2, 4.0) * u, bold: bold * 0.7, glass };
        }
        Figures { row: row(17.6, 1.3, 0.5), at: at + vec2(0.0, 17.0) * u, bold, glass: *g }
    }

    fn toward(&self, o: &Figures, way: f32) -> Figures {
        let mix = |a: f32, b: f32| lerp(a, b, way);
        let (a, b) = (&self.row, &o.row);
        Figures {
            row: Row { em: mix(a.em, b.em), close: mix(a.close, b.close), align: mix(a.align, b.align), ..*a },
            at: self.at.lerp(o.at, way),
            bold: mix(self.bold, o.bold),
            glass: self.glass.tint(self.glass.tint, mix(self.glass.milk, o.glass.milk)),
        }
    }

    fn draw(&self, c: &mut Canvas, t: &Time) {
        let (was, is) = (t.before().short(), t.short());
        self.row.flow(c, &signs(&was), &signs(&is), t.second, self.at, self.bold, &self.glass);
    }
}

/// The date that goes with them.
fn dated(c: &mut Canvas, face: ClockFace, t: &Time, at: Vec2, u: f32, ink: Rgb) {
    match face {
        ClockFace::Small => date(c, &t.date(), at + vec2(0.1, 7.0) * u, 1.75 * u, 0.0, ink),
        _ => date(c, &t.date(), at + vec2(0.0, 1.8) * u, 2.4 * u, 0.5, ink),
    }
}

/// How much is added to the strokes of glass figures, in ems: the thicker the glass, the more.
fn boldness(g: &Glass) -> f32 {
    0.015 + 0.03 * g.thick
}

/// The one letter of a sign, with its middle at `mid` on the baseline, for [`Canvas::glass`].
fn single(c: &mut Canvas, font: FontId, sign: &str, mid: Vec2, em: f32) -> Option<(Shape, Vec2)> {
    let shaped = c.text.shape(font, sign);
    let (shape, d) = *shaped.letters.first()?.glyphs.first()?;
    Some((shape, mid + (d - vec2(shaped.width * 0.5, 0.0)) * em))
}

fn date(c: &mut Canvas, words: &str, at: Vec2, em: f32, align: f32, ink: Rgb) {
    let font = c.text.font("sans-medium");
    c.label(font, words, at, em, align, Ink::new(ink).alpha(0.8));
}

fn signs(s: &str) -> Vec<&str> {
    s.split_inclusive(|_| true).collect()
}

/// A row of signs or words that becomes another: what stays slides over, the rest gives way.
struct Row {
    font: FontId,
    em: f32,
    /// Between all parts, and between words, in ems.
    close: f32,
    space: f32,
    align: f32,
    /// The parts are counted from the end, as digits are.
    from_end: bool,
}

impl Row {
    /// The left ends of all parts, from where the row is aligned.
    fn places(&self, c: &mut Canvas, parts: &[&str]) -> Vec<f32> {
        let mut x = 0.0;
        let mut out = Vec::with_capacity(parts.len());
        for (i, p) in parts.iter().enumerate() {
            if i > 0 {
                x += self.close + if parts[i - 1].ends_with('-') { 0.0 } else { self.space };
            }
            out.push(x);
            x += c.text.shape(self.font, p).width;
        }
        out.iter().map(|p| p - x * self.align).collect()
    }

    fn turn(&self, c: &mut Canvas, was: &[&str], is: &[&str], age: f32, at: Vec2, ink: Rgb) {
        let (old, new) = (self.places(c, was), self.places(c, is));
        let from = |all: &[&str], k: usize| if self.from_end { all.len().checked_sub(k + 1) } else { (k < all.len()).then_some(k) };
        for k in 0..was.len().max(is.len()) {
            let (a, b) = (from(was, k), from(is, k));
            // The last sign leads, and the others follow it.
            let age = age - if self.from_end { k as f32 * 0.05 } else { 0.0 };
            let go = out_quart(age / 0.75);
            let x = match (a, b) {
                (Some(a), Some(b)) => lerp(old[a], new[b], go),
                (Some(i), None) => old[i],
                (None, Some(i)) => new[i],
                (None, None) => continue,
            };
            let same = matches!((a, b), (Some(a), Some(b)) if was[a] == is[b]);
            if !same {
                if let Some(a) = a {
                    let gone = smooth(age / 0.3);
                    // Digits hand over their place; words are too long for that.
                    let x = if self.from_end { x } else { old[a] };
                    self.part(c, was[a], at, x, -0.24 * in_cubic(age / 0.45), ink, 1.0 - gone, 0.05 * gone);
                }
            }
            if let Some(b) = b {
                let here = if same { 1.0 } else { smooth((age - 0.08) / 0.4) };
                let late = if same { 0.0 } else { 1.0 - go };
                self.part(c, is[b], at, x, 0.3 * late, ink, here, 0.06 * (1.0 - here));
            }
        }
    }

    /// The same in glass, where every letter flows into the one that takes its place.
    #[allow(clippy::too_many_arguments)]
    fn flow(&self, c: &mut Canvas, was: &[&str], is: &[&str], age: f32, at: Vec2, weight: f32, g: &Glass) {
        let (old, new) = (self.places(c, was), self.places(c, is));
        let from = |all: &[&str], k: usize| if self.from_end { all.len().checked_sub(k + 1) } else { (k < all.len()).then_some(k) };
        for k in 0..was.len().max(is.len()) {
            // Of each letter the shape, where its middle is, and how far from there it begins.
            let mut letters = |all: &[&str], left: &[f32]| -> Vec<(Shape, f32, Vec2)> {
                let Some(i) = from(all, k) else { return Vec::new() };
                let shaped = c.text.shape(self.font, all[i]);
                let up = raised(all[i], shaped.cap);
                let one = |l: &crate::text::Letter| l.glyphs.first().map(|(s, d)| (*s, left[i] + l.x + l.w * 0.5, *d - vec2(l.w * 0.5, up)));
                shaped.letters.iter().filter_map(one).collect()
            };
            let (a, b) = (letters(was, &old), letters(is, &new));
            for i in 0..a.len().max(b.len()) {
                let go = in_out((age - k as f32 * 0.08 - i as f32 * 0.03) / 0.85);
                let (a, b) = (a.get(i), b.get(i));
                let Some(x) = a.or(b).zip(b.or(a)).map(|(a, b)| lerp(a.1, b.1, go)) else { continue };
                let place = |l: Option<&(Shape, f32, Vec2)>| l.map(|l| (l.0, at + (vec2(x, 0.0) + l.2) * self.em));
                let same = matches!((a, b), (Some(a), Some(b)) if a.0 == b.0);
                let (from, to) = (place(a).filter(|_| !same && go < 1.0), place(b));
                c.glass(from, to, if same { 1.0 } else { go }, self.em, weight, g);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn part(&self, c: &mut Canvas, s: &str, at: Vec2, x: f32, y: f32, ink: Rgb, alpha: f32, blur: f32) {
        let shaped = c.text.shape(self.font, s);
        let up = raised(s, shaped.cap);
        let ink = Ink::new(ink).alpha(alpha).blur(blur * self.em);
        c.word(&shaped, at + vec2(x, y - up) * self.em, self.em, |_, _| Some(Pose::still(ink)));
    }
}

/// How much higher than usual a sign stands: between digits a colon is higher than in a sentence.
fn raised(s: &str, cap: f32) -> f32 {
    if s == ":" { cap * 0.5 - 0.27 } else { 0.0 }
}

/// Hours over minutes, like the corner of a poster.
fn stacked(c: &mut Canvas, t: &Time, at: Vec2, u: f32, made: &Made) {
    let Made { ink, tint, glass } = *made;
    let font = c.text.font("condensed");
    let bold = glass.as_ref().map_or(0.0, boldness);
    let em = 11.5 * u;
    let shaped = c.text.shape(font, "0");
    let (cap, cell) = (shaped.cap * em, (shaped.width * 1.02 + bold * 1.7) * em);
    // Glass figures are bolder all round.
    let at = at + Vec2::splat(bold * em);
    let was = t.before();
    for (row, old, new, color) in [(0, was.shown_hour(), t.shown_hour(), ink), (1, was.minute, t.minute, tint)] {
        let top = at.y + row as f32 * (cap + (1.3 + 14.0 * bold) * u);
        if let Some(g) = glass {
            let g = if row == 0 { g } else { g.tint(tint, 0.55) };
            for place in 0..2 {
                let digit = |n: u32| (if place == 0 { n / 10 } else { n % 10 }).to_string();
                let (old, new) = (digit(old), digit(new));
                let go = if old == new { 1.0 } else { in_out((t.second - (1 - place) as f32 * 0.08) / 0.85) };
                let mid = vec2(at.x + (place as f32 + 0.5) * cell, top + cap);
                let from = single(c, font, &old, mid, em).filter(|_| go < 1.0);
                let to = single(c, font, &new, mid, em);
                c.glass(from, to, go, em, bold, &g);
            }
            continue;
        }
        // Each digit runs behind an edge, as on a counter.
        c.cut(top - 0.1 * u, top + cap + 0.1 * u, |c| {
            for place in 0..2 {
                let digit = |n: u32| (if place == 0 { n / 10 } else { n % 10 }).to_string();
                let (old, new) = (digit(old), digit(new));
                let go = if old == new { 1.0 } else { in_out(t.second / 0.7 - (1 - place) as f32 * 0.08) };
                let mid = at.x + (place as f32 + 0.5) * cell;
                if go < 1.0 {
                    c.label(font, &old, vec2(mid, top + cap - go * cap * 1.12), em, 0.5, Ink::new(color));
                }
                c.label(font, &new, vec2(mid, top + cap + (1.0 - go) * cap * 1.12), em, 0.5, Ink::new(color));
            }
        });
    }
    let x = at.x + cell * 2.0 + 1.5 * u;
    let font = c.text.font("sans-medium");
    let em = 2.05 * u;
    c.label(font, t.weekday(), vec2(x, at.y + 0.73 * em), em, 0.0, Ink::new(ink).alpha(0.95));
    c.label(font, &t.day(), vec2(x, at.y + 0.73 * em + 1.32 * em), em, 0.0, Ink::new(ink).alpha(0.6));
}

/// Two cards of split flaps.
fn flip(c: &mut Canvas, t: &Time, at: Vec2, u: f32, made: &Made) {
    date(c, &t.date(), at + vec2(0.0, 1.5) * u, 2.0 * u, 0.5, made.ink);
    let half = vec2(6.8, 6.15) * u;
    let was = t.before();
    let hours = |t: &Time| if t.twelve { t.shown_hour().to_string() } else { format!("{:02}", t.hour) };
    let minutes = |t: &Time| format!("{:02}", t.minute);
    for (side, old, new) in [(-1.0, hours(&was), hours(t)), (1.0, minutes(&was), minutes(t))] {
        let mid = vec2(at.x + side * (half.x + 0.55 * u), at.y + 3.7 * u + half.y);
        flap(c, mid, half, &old, &new, t.second, u, made);
    }
}

#[allow(clippy::too_many_arguments)]
fn flap(c: &mut Canvas, mid: Vec2, half: Vec2, old: &str, new: &str, age: f32, u: f32, made: &Made) {
    let Made { ink, tint, glass } = *made;
    let font = c.text.font("condensed");
    let em = 13.8 * u;
    let cap = c.text.shape(font, "0").cap * em;
    let top = Rgb(0.115, 0.108, 0.114).mix(tint, 0.05);
    let bottom = top.mix(BLACK, 0.28);
    let radius = if glass.is_some() { 2.6 } else { 1.5 } * u;
    c.rect(mid + vec2(0.0, 0.7 * u), half, RectLook::fill(BLACK.a(0.4)).radius(radius).feather(1.8 * u));
    // Half a card, folded about its middle until `tall` is left of it, and in shadow by `shade`.
    let mut leaf = |upper: bool, words: &str, tall: f32, shade: f32| {
        let fold = Affine2::from_translation(mid) * Affine2::from_scale(vec2(1.0 + 0.05 * (1.0 - tall), tall)) * Affine2::from_translation(-mid);
        let (from, to) = if upper { (mid.y - half.y - 1.0, mid.y) } else { (mid.y, mid.y + half.y + 1.0) };
        c.with(fold, |c| {
            c.cut(from, to, |c| {
                let dim = |r: Rgb| r.mix(BLACK, shade).a(1.0);
                match glass {
                    Some(g) => c.pane(mid, half, radius, 1.5 * u, &Glass { shade, shadow: 0.0, ..g }),
                    None => c.rect(mid, half, RectLook::fill(dim(top)).to(dim(bottom)).radius(radius)),
                }
                let plain = Ink { shadow: 0.0, ..Ink::new(ink.mix(BLACK, shade)) };
                c.label(font, words, vec2(mid.x, mid.y + cap * 0.5), em, 0.5, plain);
            })
        });
    };
    // It drops like a card would: slow to start, then all at once, with a little bounce.
    let fall = if old == new { 1.0 } else { sat(age / 0.42).powi(2) };
    let bounce = if old == new || age < 0.42 { 0.0 } else { (0.1 * (-(age - 0.42) * 14.0).exp() * ((age - 0.42) * 30.0).sin()).max(0.0) };
    leaf(true, new, 1.0, 0.35 * (1.0 - smooth(fall * 2.0)));
    let landed = fall >= 1.0;
    leaf(false, if landed && bounce < 0.002 { new } else { old }, 1.0, if landed { 0.0 } else { 0.4 * smooth(fall * 2.0 - 1.0) });
    if fall < 0.5 {
        leaf(true, old, (fall * PI).cos().max(0.001), 0.5 * (fall * PI).sin());
    } else if !landed || bounce >= 0.002 {
        let angle = (fall - bounce) * PI;
        leaf(false, new, (-angle.cos()).max(0.001), 0.3 * angle.sin());
    }
    if glass.is_some() {
        // Only a cut, with light on its lower edge.
        c.rect(mid, vec2(half.x, 0.08 * u), RectLook::fill(BLACK.a(0.55)));
        c.rect(mid + vec2(0.0, 0.13 * u), vec2(half.x - 0.1 * u, 0.045 * u), RectLook::fill(Rgb::WHITE.a(0.3)));
        return;
    }
    // The gap between the halves, and the pins they turn on.
    c.rect(mid, vec2(half.x, 0.11 * u), RectLook::fill(BLACK.a(0.75)));
    for side in [-1.0, 1.0] {
        c.rect(mid + vec2(side * (half.x - 0.35 * u), 0.0), vec2(0.35, 0.75) * u, RectLook::fill(BLACK.a(0.55)).radius(0.2 * u));
    }
}

/// Hands on a dial, the second hand gliding.
fn dial(c: &mut Canvas, t: &Time, at: Vec2, u: f32, made: &Made) {
    let Made { ink, tint, glass } = *made;
    let r = 8.5 * u;
    let o = at + vec2(0.0, r);
    let toward = |turns: f32| Vec2::from_angle((turns - 0.25) * TAU);
    if let Some(g) = &glass {
        c.pane(o, Vec2::splat(r), r, 1.9 * u, g);
    } else {
        c.dot(o, r, BLACK.a(0.3));
        c.rect(o, Vec2::splat(r), RectLook::fill(ink.a(0.28)).radius(r).border(0.13 * u));
    }
    // On glass there is the rim, and everything else is within.
    let (u, r) = if glass.is_some() { (u * 0.83, r * 0.83) } else { (u, r) };
    for i in 0..60 {
        let (len, width, alpha) = match i {
            i if i % 15 == 0 => (1.35, 0.32, 0.95),
            i if i % 5 == 0 => (0.95, 0.24, 0.7),
            _ => (0.42, 0.12, 0.34),
        };
        let d = toward(i as f32 / 60.0);
        let edge = r - 0.75 * u;
        c.line(o + d * (edge - len * u), o + d * edge, width * u, ink.a(alpha));
    }
    let font = c.text.font("sans-medium");
    let day = format!("{} {}", &t.weekday()[..3], t.day);
    c.label(font, &day, o + vec2(0.0, 4.3 * u), 1.3 * u, 0.5, Ink::new(ink).alpha(0.75));
    let minute = (t.minute as f32 + t.second / 60.0) / 60.0;
    let hour = (t.hour % 12) as f32 / 12.0 + minute / 12.0;
    let mut hand = |turns: f32, tail: f32, len: f32, width: f32, color: Rgb| {
        let d = toward(turns);
        let look = |fill: [f32; 4]| RectLook::fill(fill).radius(width * 0.5 * u).turn(turns * TAU);
        let (mid, half) = (o + d * (len - tail) * 0.5 * u, vec2(width, len + tail) * 0.5 * u);
        c.rect(mid + vec2(0.0, 0.25 * u), half, look(BLACK.a(0.35)).feather(0.4 * u));
        c.rect(mid, half, look(color.a(1.0)));
    };
    hand(hour, 0.0, 4.5, 0.62, ink);
    hand(minute, 0.0, 6.7, 0.42, ink);
    hand(t.second / 60.0, 1.5, 7.1, 0.15, tint);
    c.dot(o, 0.55 * u, tint.a(1.0));
    c.dot(o, 0.2 * u, BLACK.a(0.8));
}

/// What is playing, in the lower left corner. Where the lyrics need that room it only
/// introduces each song, and comes back when the music is paused.
fn playing(c: &mut Canvas, p: &Playing, stays: f32, open: f32, u: f32, made: &Made) {
    let intro = 1.0 - smooth((p.age.min(open) - 9.0) / 1.2);
    let a = smooth(p.here) * intro.max(p.paused).max(stays);
    if a < 0.004 {
        return;
    }
    let ink = made.ink;
    let half = Vec2::splat(4.4 * u);
    let mid = vec2(MARGIN * u + half.x, c.size.y - MARGIN * u - half.y);
    let left = mid.x + half.x + 2.0 * u;
    let room = (30.0 * u).min(c.size.x - MARGIN * u - left);
    let bar = if p.progress.is_some() { room.min(25.0 * u) } else { 0.0 };
    let come = out_quart((p.age - 0.12) / 0.7);
    if let Some(g) = &made.glass {
        // A card of the same glass, as wide as the names need it. It scatters what is behind it,
        // so that they can be read over anything.
        let mut wide = |(title, artist): (&str, &str)| {
            let [title, artist] = [("sans", title, 2.3 * u), ("sans-medium", artist, 1.75 * u)].map(|(font, words, em)| {
                let font = c.text.font(font);
                c.text.line(font, words).width * em
            });
            title.max(artist).max(bar).min(room)
        };
        let wide = lerp(wide(p.before), wide((p.title, p.artist)), come);
        let pad = 1.6 * u;
        let (lo, hi) = (mid - half - Vec2::splat(pad), vec2(left + wide + pad, mid.y + half.y + pad));
        c.pane((lo + hi) * 0.5, (hi - lo) * 0.5, 3.0 * u, 1.3 * u, &Glass { frost: 0.8, milk: 0.1, ..*g }.alpha(a));
    }
    let round = if made.glass.is_some() { 1.6 } else { 1.15 } * u;
    c.rect(mid + vec2(0.0, 0.9 * u), half, RectLook::fill(BLACK.a(if made.glass.is_some() { 0.3 } else { 0.5 } * a)).radius(1.2 * u).feather(2.2 * u));
    c.cover(mid, half, round, a);
    let bare = (1.0 - smooth(p.cover)) * (1.0 - p.paused);
    if bare > 0.0 {
        let note = Ink { shadow: 0.0, ..Ink::new(ink).alpha(0.4 * bare * a) };
        c.icon(Icon { name: "music-notes", struck: false }, mid, 4.2 * u, &Pose::still(note));
    }
    if p.paused > 0.0 {
        c.rect(mid, half, RectLook::fill(BLACK.a(0.55 * p.paused * a)).radius(round));
        for side in [-0.75, 0.75] {
            let bar = mid + vec2(side * u, 0.0);
            c.rect(bar, vec2(0.36, 1.4) * u, RectLook::fill(Rgb::WHITE.a(p.paused * a)).radius(0.2 * u));
        }
    }
    // Without a line for the progress, the names sit in the middle.
    let top = mid.y - half.y + if p.progress.is_some() { 0.0 } else { 1.1 * u };
    let mut names = |(title, artist): (&str, &str), x: f32, a: f32| {
        one_line(c, "sans", title, vec2(left + x, top + 2.55 * u), 2.3 * u, room, ink, a);
        one_line(c, "sans-medium", artist, vec2(left + x, top + 5.3 * u), 1.75 * u, room, ink, a * 0.68);
    };
    if p.age < 0.4 {
        names(p.before, -1.6 * u * in_cubic(p.age / 0.4), a * (1.0 - smooth(p.age / 0.32)));
    }
    names((p.title, p.artist), 1.8 * u * (1.0 - come), a * smooth((p.age - 0.12) / 0.45));
    if let Some(done) = p.progress {
        let (h, y) = (0.15 * u, mid.y + half.y - 0.5 * u);
        let long = |to: f32| (vec2(left + to * 0.5, y), vec2(to * 0.5, h));
        let (at, size) = long(bar);
        c.rect(at, size, RectLook::fill(ink.a(0.24 * a)).radius(h));
        let (at, size) = long((bar * sat(done)).max(h * 2.0));
        c.rect(at, size, RectLook::fill(made.tint.a(a)).radius(h));
    }
}

/// Text that melts away where it would be too long.
#[allow(clippy::too_many_arguments)]
fn one_line(c: &mut Canvas, font: &str, words: &str, at: Vec2, em: f32, room: f32, ink: Rgb, alpha: f32) {
    if words.is_empty() || alpha < 0.004 {
        return;
    }
    let font = c.text.font(font);
    let line = c.text.line(font, words);
    let (width, room) = (line.width, room / em);
    let long = width > room;
    // Text that runs right to left starts at its right end.
    let start = if long && line.rtl { room - width } else { 0.0 };
    c.word(&line, at + vec2(start * em, 0.0), em, |i, x| {
        let (x, w) = (x + start, line.letters[line.read(i)].w);
        let left = if line.rtl { x } else { room - x - w };
        let a = if long { sat(left / 3.0) } else { 1.0 };
        (a > 0.0).then(|| Pose::still(Ink::new(ink).alpha(alpha * a)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACES: [ClockFace; 6] =
        [ClockFace::Classic, ClockFace::Stacked, ClockFace::Flip, ClockFace::Dial, ClockFace::Words, ClockFace::Small];

    fn at(hour: u32, minute: u32, second: f32) -> Time {
        Time { hour, minute, second, day: 22, month: 12, weekday: 2, twelve: true, month_first: false }
    }

    fn scene<'a>(settings: &'a Settings, time: Time, age: f32) -> Scene<'a> {
        let song = Playing { here: 1.0, title: "Paper Boats", artist: "Lyra", before: ("Old", "Song"), age, cover: 1.0, progress: Some(0.3), paused: 0.0 };
        Scene {
            size: (1920.0, 1080.0),
            alpha: 1.0,
            settings,
            theme: Theme::default(),
            time,
            wall: age as f64,
            age,
            art: 1.0,
            layout: Layout::of(crate::styles::index(&settings.style)),
            lean: Lean::default(),
            hit: 0.0,
            song: Some(song),
            hint: "Press Esc",
        }
    }

    #[test]
    #[ignore = "prints how wide the clocks get"]
    fn widths() {
        let mut text = Text::new();
        let size = vec2(1000.0, 1000.0);
        for glass in [true, false] {
            for face in FACES {
                let mut most = (Vec2::MAX, Vec2::MIN);
                for m in 0..24 * 60 {
                    let mut c = Canvas::new(&mut text, size);
                    let made = Made::new(&Stage { glass, thickness: 1.0, ..Default::default() }, &Theme::default(), 0.0);
                    clock(&mut c, face, &at(m / 60, m % 60, 30.0), Vec2::ZERO, 10.0, &made);
                    for p in c.finish().quads.iter().flat_map(|q| q.ink()) {
                        most = (most.0.min(p), most.1.max(p));
                    }
                }
                println!("{face:?} glass {glass}: {:?} to {:?}", most.0 / 10.0, most.1 / 10.0);
            }
        }
    }

    #[test]
    fn the_time_in_words_and_figures() {
        let spoken = |h, m| at(h, m, 0.0).spoken().join(" ").replace("- ", "-");
        assert_eq!(spoken(13, 32), "one thirty-two");
        assert_eq!(spoken(0, 0), "twelve o’clock");
        assert_eq!(spoken(12, 5), "twelve oh five");
        assert_eq!(spoken(23, 40), "eleven forty");
        assert_eq!(spoken(7, 14), "seven fourteen");
        assert_eq!((at(0, 5, 0.0).short(), at(13, 32, 0.0).short()), ("12:05".into(), "1:32".into()));
        assert_eq!(Time { twelve: false, ..at(13, 32, 0.0) }.short(), "13:32");
        assert_eq!(at(1, 0, 0.0).date(), "Tuesday 22 December");
        assert_eq!(Time { month_first: true, ..at(1, 0, 0.0) }.date(), "Tuesday, December 22");
        assert_eq!((at(0, 0, 0.0).before().hour, at(0, 0, 0.0).before().minute), (23, 59));
        // Nothing asked for is out of reach.
        for m in 0..24 * 60 {
            at(m / 60, m % 60, 0.0).spoken();
        }
    }

    /// How much ink there is, and where its middle is.
    fn weigh(quads: &[Quad], size: Vec2) -> (f32, Vec2) {
        let mut all = (0.0, Vec2::ZERO);
        for q in quads.iter().filter(|q| q.kind == crate::canvas::GLYPH && q.blur >= 0.0) {
            let letter = q.ink();
            let mid = letter.into_iter().sum::<Vec2>() / 4.0;
            // Letters behind the edge of their row, or of their card, are not seen.
            let band = q.p.map(|p| p[3]);
            let d = vec2(band[0], band[1]).dot(mid);
            let high = (letter[3].y - letter[0].y).abs() * 0.5;
            let seen = if band[0] == 0.0 && band[1] == 0.0 { 1.0 } else { ((d + high).min(band[3]) - (d - high).max(band[2])).max(0.0) / high / 2.0 };
            let ink = q.color[3] * seen * high / size.y;
            all.0 += ink;
            all.1 += mid * ink;
        }
        (all.0, all.1 / f32::max(all.0, 0.001))
    }

    #[test]
    fn the_clocks_turn_without_a_jump() {
        let mut text = Text::new();
        let size = vec2(1600.0, 900.0);
        // Flaps cover one another, which weighing cannot see.
        for face in FACES.into_iter().filter(|f| *f != ClockFace::Flip) {
            for (hour, minute) in [(12, 59), (9, 59), (13, 32), (23, 59)] {
                let mut last = None;
                for k in 0..480 {
                    let s = 59.5 + k as f32 / 240.0;
                    let next = s >= 60.0;
                    let (m, second) = (hour * 60 + minute + next as u32, if next { s - 60.0 } else { s });
                    let t = at(m / 60 % 24, m % 60, second);
                    let quads = sample(&mut text, size, face, &t, &Theme::default(), &Stage { glass: false, ..Default::default() }, 0.0);
                    assert!(quads.iter().flat_map(|q| q.p).flatten().all(f32::is_finite));
                    let now = weigh(&quads, size);
                    if let Some((ink, mid)) = last.replace(now) {
                        let (change, moved) = ((now.0 - ink) / now.0, (now.1 - mid).length());
                        assert!(change.abs() < 0.11 && moved < 14.0, "{face:?} {hour}:{minute} at {s}: {change} {moved}");
                    }
                }
            }
        }
    }

    /// The letters as the graphics card has them.
    struct Atlas(usize, Vec<f32>);

    impl Atlas {
        fn of(text: &Text) -> Atlas {
            let side = text.side as usize;
            let mut all = vec![0.0; side * side];
            for u in &text.uploads {
                for (y, row) in u.data.chunks(u.w as usize).enumerate() {
                    let at = (u.y as usize + y) * side + u.x as usize;
                    all[at..at + row.len()].iter_mut().zip(row).for_each(|(to, d)| *to = half::f16::from_bits(*d).to_f32());
                }
            }
            Atlas(side, all)
        }

        /// How much there is of a letter of glass, and where its middle is: `liquid` in the shader.
        fn weigh(&self, q: &Quad) -> (f32, Vec2) {
            const N: usize = 24;
            let read = |uv: Vec2, r: [f32; 4]| {
                let c = uv.clamp(vec2(r[0] + 0.5, r[1] + 0.5), vec2(r[2] - 0.5, r[3] - 0.5));
                self.1[c.y as usize * self.0 + c.x as usize] - (uv - c).length()
            };
            let [bold, turn, dx, dy] = q.a;
            let (o, all) = (vec2(q.uv[0], q.uv[1]), vec2(q.uv[2] - q.uv[0], q.uv[3] - q.uv[1]));
            let corner = |k: usize| vec2(q.p[k][0], q.p[k][1]);
            let (cell, area) = (all.max_element() / N as f32, (corner(2) - corner(0)).perp_dot(corner(3) - corner(0)).abs() / (N * N) as f32);
            let mut sum = (0.0, Vec2::ZERO);
            for k in 0..N * N {
                let part = vec2((k % N) as f32 + 0.5, (k / N) as f32 + 0.5) / N as f32;
                let uv = o + all * part;
                let d = (1.0 - turn) * read(uv, q.b) + turn * read(uv + vec2(dx, dy), q.color2) + bold + 5.0 * turn * (1.0 - turn);
                let ink = q.color[3] * sat(d / cell + 0.5) * area;
                sum.0 += ink;
                sum.1 += (corner(0) + (corner(2) - corner(0)) * part) * ink;
            }
            sum
        }
    }

    #[test]
    fn glass_flows_from_one_minute_to_the_next() {
        let mut text = Text::new();
        let size = vec2(1600.0, 900.0);
        let mut films = Vec::new();
        for face in [ClockFace::Classic, ClockFace::Stacked, ClockFace::Words] {
            for (hour, minute) in [(12, 59), (9, 59), (13, 32), (21, 19)] {
                let film = (0..180).map(|k| {
                    let s = 59.9 + k as f32 / 120.0;
                    let next = s >= 60.0;
                    let m = hour * 60 + minute + next as u32;
                    let time = at(m / 60 % 24, m % 60, if next { s - 60.0 } else { s });
                    sample(&mut text, size, face, &time, &Theme::default(), &Stage::default(), 0.0)
                });
                films.push((format!("{face:?} after {hour}:{minute}"), film.collect::<Vec<_>>()));
            }
        }
        let atlas = Atlas::of(&text);
        for (name, film) in films {
            let mut last: Option<(f32, Vec2)> = None;
            for (k, quads) in film.iter().enumerate() {
                let letters = quads.iter().filter(|q| q.kind == crate::canvas::GLASS).map(|q| atlas.weigh(q));
                let (ink, sum) = letters.fold((0.0, Vec2::ZERO), |a, b| (a.0 + b.0, a.1 + b.1));
                let mid = sum / ink;
                if let Some((was, before)) = last.replace((ink, mid)) {
                    let (change, moved) = ((ink - was) / ink, (mid - before).length());
                    assert!(change.abs() < 0.05 && moved < 9.0, "{name}, picture {k}: {change} {moved}");
                }
            }
        }
    }

    #[test]
    fn a_clock_fits_the_picture_of_itself() {
        let mut text = Text::new();
        let size = vec2(320.0, 180.0);
        for (face, glass) in FACES.into_iter().flat_map(|f| [(f, 0.0), (f, 1.0), (f, -1.0)]) {
            let made = Stage { glass: glass >= 0.0, thickness: glass, ..Default::default() };
            for (hour, minute) in [(12, 38), (0, 0), (23, 57), (19, 27)] {
                let quads = sample(&mut text, size, face, &at(hour, minute, 30.0), &Theme::default(), &made, 0.0);
                for q in quads.iter().filter(|q| q.kind != crate::canvas::BACKDROP) {
                    let ok = q.ink().iter().all(|p| p.x > 0.0 && p.y > 0.0 && p.x < size.x && p.y < size.y);
                    assert!(ok, "{face:?}, thickness {glass}, at {hour}:{minute}: {:?}", q.ink());
                }
            }
        }
    }

    #[test]
    fn the_stage_draws_whatever_is_set() {
        let mut text = Text::new();
        for backdrop in [Backdrop::Black, Backdrop::Art, Backdrop::Cover, Backdrop::Picture] {
            for style in STYLES {
                let mut s = Settings { style: style.id.into(), ..Default::default() };
                s.stage.backdrop = backdrop;
                for age in [0.0, 0.3, 5.0, 60.0] {
                    let quads = behind(&mut text, &scene(&s, at(13, 32, 10.0), age));
                    assert!(quads[0].kind == if backdrop == Backdrop::Black { crate::canvas::RECT } else { crate::canvas::BACKDROP });
                    assert!(quads.iter().all(|q| q.color.iter().chain(q.p.iter().flatten()).all(|v| v.is_finite())));
                }
            }
        }
        // Without any picture there is still a floor to stand on.
        let s = Settings::default();
        let bare = Scene { art: 0.0, song: None, ..scene(&s, at(13, 32, 10.0), 9.0) };
        assert_eq!(behind(&mut text, &bare)[0].kind, crate::canvas::RECT);
        assert!(hint(&mut text, &bare).is_empty() && !hint(&mut text, &scene(&s, at(1, 1, 1.0), 2.0)).is_empty());
    }

    /// The styles that ask the stage for something different: room in the middle, all of it, all
    /// of it with a clock of their own, and the lower part.
    fn kinds() -> [Layout; 4] {
        ["butter", "karaoke", "notifications", "solo"].map(|id| Layout::of(crate::styles::index(id)))
    }

    #[test]
    fn the_stage_keeps_up_with_every_change_that_was_planned() {
        let cut = |pace: f32| crate::Cut { pace, ..crate::Cut::new(crate::cut::Move::Focus) };
        for (from, to, pace) in (0..STYLES.len()).flat_map(|a| (0..STYLES.len()).map(move |b| (a, b))).flat_map(|(a, b)| [0.9, 1.28].map(|p| (a, b, p))) {
            let cut = cut(pace);
            let mut now = Layout::of(from);
            for k in 0..120 {
                let want = Layout::between((from, to, cut.come(k as f64 / 60.0 - cut.before())));
                now = now.follow(&want, 1.0 / 60.0);
                for (a, b) in [(now.small, want.small), (now.clock, want.clock), (now.song, want.song)] {
                    assert!((a - b).abs() < 1e-4, "{} to {}, picture {k}: {now:?}, not {want:?}", STYLES[from].id, STYLES[to].id);
                }
            }
            assert_eq!((now.clock, now.song), (Layout::of(to).clock, Layout::of(to).song));
        }
    }

    #[test]
    fn the_clock_never_jumps() {
        let mut text = Text::new();
        for (face, glass) in FACES.into_iter().flat_map(|f| [(f, true), (f, false)]) {
            let mut s = Settings::default();
            s.stage = Stage { face, glass, now_playing: false, backdrop: Backdrop::Black, ..s.stage };
            let mut now = kinds()[0];
            let mut last: Option<Vec2> = None;
            // Another style every now and then, whether the stage has got there or not.
            for k in 0..900_usize {
                let turn = k / 23 + k / 61;
                now = now.follow(&kinds()[[0, 1, 0, 2, 1, 3, 2, 0, 1, 2, 3][turn % 11]], 1.0 / 60.0);
                let quads = behind(&mut text, &Scene { layout: now, ..scene(&s, at(12, 38, 30.0), 9.0) });
                assert!(quads.iter().flat_map(|q| q.p).flatten().all(f32::is_finite));
                // The middle of all that is drawn of it, less the black behind it.
                let mut ink = (Vec2::ZERO, 0.0);
                for q in &quads[1..] {
                    let p = q.p.map(|p| vec2(p[0], p[1]));
                    let much = (p[1] - p[0]).perp_dot(p[3] - p[0]).abs() * q.color[3];
                    ink = (ink.0 + p.iter().sum::<Vec2>() * 0.25 * much, ink.1 + much);
                }
                let middle = (ink.1 > 0.0).then(|| ink.0 / ink.1);
                if let (Some(is), Some(was)) = (middle, last) {
                    let moved = (is - was).length();
                    assert!(moved < 70.0, "{face:?}, glass {glass}: {moved} at once, picture {k}, {now:?}");
                }
                last = middle;
            }
        }
    }

    #[test]
    fn a_song_without_a_cover_gets_a_note() {
        let mut text = Text::new();
        let s = Settings::default();
        let mut letters = |cover: f32, paused: f32| {
            let mut sc = scene(&s, at(1, 1, 1.0), 9.0);
            sc.song = Some(Playing { cover, paused, ..sc.song.unwrap() });
            behind(&mut text, &sc).iter().filter(|q| q.kind == crate::canvas::GLYPH).count()
        };
        assert_eq!(letters(0.0, 0.0), letters(1.0, 0.0) + 1);
        // The pause sign takes its place.
        assert_eq!(letters(0.0, 1.0), letters(1.0, 1.0));
    }

    #[test]
    fn long_names_melt_away_at_the_edge() {
        let mut text = Text::new();
        let s = Settings::default();
        for title in ["A Very Long Title That Goes On (feat. Somebody, Somebody Else and the Rest) [Live 2011]", "אבגדהוזחטיכלמנסעפצקרשת אבגדהוזחטיכלמנסעפצקרשת אבגדה"] {
            let mut sc = scene(&s, at(1, 1, 1.0), 9.0);
            sc.settings = &s;
            sc.song = Some(Playing { title, ..sc.song.unwrap() });
            let quads = behind(&mut text, &sc);
            let far = quads.iter().filter(|q| q.kind == crate::canvas::GLYPH && q.p[0][1] > 900.0 && q.color[3] > 0.02);
            let right = far.map(|q| q.p[1][0]).fold(0.0, f32::max);
            assert!(right > 400.0 && right < 540.0, "{right}");
        }
    }
}
