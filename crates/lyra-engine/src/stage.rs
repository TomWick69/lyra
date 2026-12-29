//! The stage: a full screen for the lyrics, with the time and the song around them.

use crate::canvas::{Canvas, Glass, Ink, Pose, RectLook};
use crate::ease::*;
use crate::frame::{Behind, Scenery};
use crate::soul::Lean;
use crate::styles::STYLES;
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

/// How the lyrics share the stage with the clock and the song, which depends on their style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// 1 when the song stays in its corner, and 0 when it is only introduced there.
    song: f32,
    /// 1 when the words stand free and can make way, and 0 when they are written on something.
    free: f32,
}

/// Seconds that a change takes at least.
const CHANGE: f32 = 0.7;

impl Layout {
    pub fn of(style: usize) -> Layout {
        let s = &STYLES[style];
        Layout { song: s.room.leaves_the_corners() as u8 as f32, free: !s.on_something() as u8 as f32 }
    }

    fn on_the_way(&self, to: &Layout, go: impl Fn(f32, f32) -> f32) -> Layout {
        Layout { song: go(self.song, to.song), free: go(self.free, to.free) }
    }

    /// While one style gives way to another: [`Edit::change`](crate::Edit::change).
    pub fn between((old, new, come): (usize, usize, f32)) -> Layout {
        Layout::of(old).on_the_way(&Layout::of(new), |a, b| lerp(a, b, come))
    }

    /// What there is `dt` seconds later on the way to another one. It keeps up with every change
    /// that was planned, and makes a move out of what would be a jump: lyrics that come late,
    /// another song, or a style picked by hand.
    pub fn follow(&self, to: &Layout, dt: f32) -> Layout {
        let most = dt / CHANGE;
        self.on_the_way(to, |a, b| a + (b - a).clamp(-most, most))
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
    /// What the lyrics leave to the song.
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

impl Scene<'_> {
    /// How much of a picture there is, with the background that was chosen.
    fn picture(&self) -> f32 {
        if self.settings.stage.backdrop == Backdrop::Black { 0.0 } else { self.art }
    }

    fn face(&self) -> Option<ClockFace> {
        let g = &self.settings.stage;
        g.clock.then_some(g.face)
    }

    /// How much there is of the song's name just now. Where the lyrics need that room it only
    /// introduces each song, and comes back when the music is paused.
    fn named(&self) -> f32 {
        let Some(p) = self.song.as_ref().filter(|_| self.settings.stage.now_playing) else { return 0.0 };
        let intro = 1.0 - smooth((p.age.min(self.age) - 9.0) / 1.2);
        smooth((self.age - 0.25) / 0.6) * smooth(p.here) * intro.max(p.paused).max(smooth(self.layout.song))
    }

    /// How much there is of the line that says how to leave. It shows itself out.
    fn hinted(&self) -> f32 {
        if self.hint.is_empty() { 0.0 } else { smooth(self.age / 0.8) * (1.0 - smooth((self.age - 6.0) / 1.5)) }
    }

    /// Words that stand free melt away on their way past the clock. Those that wait for their
    /// turn also do around the song's name, or as low as it is, in a style that fills the screen:
    /// a line is there or it is not. What is sung just now is never cut.
    fn make_way(&self, lyrics: &mut [Quad]) {
        let (size, u) = (Vec2::from(self.size), self.size.0.min(self.size.1) / 100.0);
        let (free, all) = (self.layout.free, 1.0 - smooth(self.layout.song));
        let (named, hinted) = (self.named(), self.hinted());
        let (song, soft) = (corner(size), 6.0 * u);
        let clock = self.face().map(|f| {
            let [from, to] = spot(f, size);
            let edge = Vec2::splat(4.0 * u).min((to - from) * 0.5);
            ([from + edge, to - edge], edge.min_element())
        });
        for q in lyrics.iter_mut().filter(|q| q.kind < crate::canvas::RECT) {
            let mid = q.p.iter().map(|p| vec2(p[0], p[1])).sum::<Vec2>() / 4.0;
            // From 1 in a place to 0 as far away from it as its edge is soft.
            let within = |[from, to]: [Vec2; 2], soft: f32| 1.0 - smooth(mid.distance(mid.clamp(from, to)) / soft);
            // In all styles what is sung is bright, and what waits is dim.
            let waits = free * (1.0 - smooth((q.color[3].max(q.color2[3]) - 0.6) / 0.2));
            let mut gone = clock.map_or(0.0, |(at, edge)| free * within(at, edge)).max(waits * (1.0 - all) * named * within(song, soft));
            // Where the last line that waits ends, which without a song or a hint is off the screen.
            let end = |top: f32, there: f32| lerp(size.y + soft, top, waits * all * there);
            let end = end(song[0].y, named).min(end(size.y - (hint_up(size) + 2.0) * u, hinted));
            if end < size.y + soft {
                if q.p[0][3] == 0.0 && q.p[1][3] == 0.0 {
                    // A band with a soft edge, so that it runs through all letters alike.
                    q.p.iter_mut().zip([0.0, 1.0 / soft, -1e6, end / soft - 0.5]).for_each(|(p, cut)| p[3] = cut);
                } else {
                    gone = gone.max(smooth((mid.y - end) / soft + 1.0));
                }
            }
            q.color[3] *= 1.0 - gone;
            q.color2[3] *= 1.0 - gone;
        }
    }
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
        let glass = s.glass.then(|| glass(s.glass_thickness, wall));
        Made { ink: ink(theme), tint: theme.lyric.mix(Rgb::WHITE, 0.12), glass }
    }
}

fn ink(theme: &Theme) -> Rgb {
    Rgb::WHITE.mix(theme.lyric, 0.1)
}

/// The glass the clock is made of, as on the lock screen of a Mac.
fn glass(thick: f32, wall: f64) -> Glass {
    // The light comes from the upper left, and wanders a little, so that the edges live.
    let lamp = -0.75 * PI + 0.2 * ((wall / 19.0).fract() as f32 * TAU).sin();
    Glass { tint: Rgb::WHITE, alpha: 1.0, milk: MILK, frost: 0.0, thick, lamp, shade: 0.0, shadow: 0.1 }
}

/// How much white there is in it. It lets 0.76 of what is behind it through.
const MILK: f32 = 0.372;

/// The same as a slab with something written on it: clearer, or nobody could read that.
fn slab(g: &Glass) -> Glass {
    Glass { milk: 0.15, frost: 0.34, ..*g }
}

/// Hours and minutes for a style with a clock of its own, their middle at `at` on the baseline.
pub(crate) fn figures(c: &mut Canvas, t: &Time, at: Vec2, em: f32, ink: Rgb) {
    let font = c.text.font("sans");
    let (was, is) = (t.before().short(), t.short());
    let row = Row { font, em, close: 0.0, space: 0.0, align: 0.5, from_end: true };
    row.turn(c, &signs(&was), &signs(&is), t.second, at, ink);
}

/// Where the clock leaves room for a style: how much of the top of the screen is not for it, in
/// hundredths of the shorter side, and where its middle goes in the rest, as a share of it.
/// A style that reaches up to the top has what is beneath the clock, whichever was chosen. The
/// others keep to the middle, a little lower if the clock is in the way.
pub fn place(clock: Option<ClockFace>, style: usize) -> (f32, (f32, f32)) {
    match clock {
        Some(face) if STYLES[style].room.up_to_the_top() => (MARGIN + extent(face, true).0.y + 2.6, (0.5, 0.5)),
        None | Some(ClockFace::Small) => (0.0, (0.5, 0.5)),
        Some(_) => (0.0, (0.5, LOWER)),
    }
}

/// Where the middle of the lyrics is beneath a large clock, as a share of the screen.
const LOWER: f32 = 0.58;

/// The stage with its lyrics. On the way from one style to the next they fly all over the
/// screen, but never over the clock or the song.
pub fn draw(text: &mut Text, s: &Scene, lyrics: impl FnOnce(&mut Text) -> Vec<Quad>) -> Vec<Quad> {
    let mut quads = behind(text, s);
    let from = quads.len();
    quads.extend(lyrics(text));
    s.make_way(&mut quads[from..]);
    quads.extend(front(text, s));
    quads
}

/// The picture behind everything.
fn behind(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let size = Vec2::from(s.size);
    let mut c = Canvas::new(text, size);
    c.alpha = s.alpha;
    let g = &s.settings.stage;
    let art = s.picture();
    if art > 0.0 {
        let behind = match g.backdrop {
            Backdrop::Cover => Behind::Colours,
            Backdrop::Picture => Behind::Picture,
            _ => Behind::Cover,
        };
        let level = g.opacity * smooth(art) * (1.0 + 0.4 * s.hit);
        let words = (0.5, if s.face().is_none_or(|f| f == ClockFace::Small) { 0.5 } else { LOWER });
        Scenery { behind, blur: g.blur, level, darkness: g.darkness, words, wall: s.wall, lean: s.lean }.draw(&mut c);
    } else {
        c.rect(size * 0.5, size, RectLook::fill(BLACK.a(1.0)));
    }
    c.finish().quads
}

/// The clock and the song.
fn front(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let size = Vec2::from(s.size);
    let mut c = Canvas::new(text, size);
    let g = &s.settings.stage;
    c.shadow = 0.2 * s.picture();
    let u = size.min_element() / 100.0;
    // Never quite still, so that nothing is burnt into the screen overnight.
    let turn = |period: f64| (s.wall / period).fract() as f32 * TAU;
    let drift = vec2(turn(311.0).sin() * 0.5, turn(433.0).cos() * 0.4) * u;
    c.xf = Affine2::from_translation(drift);
    let mut made = Made::new(g, &s.theme, s.wall);
    if let Some(g) = &mut made.glass {
        g.lamp += 1.3 * s.hit;
    }
    if let Some(face) = s.face() {
        c.alpha = s.alpha * smooth((s.age - 0.1) / 0.6);
        let rise = Affine2::from_translation(vec2(0.0, -1.5 * u * (1.0 - out_quart((s.age - 0.1) / 0.9))));
        let (_, corner) = extent(face, g.glass);
        let at = vec2(if corner { MARGIN * u } else { size.x * 0.5 }, MARGIN * u);
        c.with(rise, |c| clock(c, face, &s.time, at, u, &made));
    }
    if let Some(p) = &s.song {
        c.alpha = s.alpha;
        playing(&mut c, p, s.named(), u, &made);
    }
    c.finish().quads
}

/// How far up the hint is, in hundredths of the shorter side. On an upright screen the song is
/// at the bottom.
fn hint_up(size: Vec2) -> f32 {
    if size.x > size.y { MARGIN } else { 18.0 }
}

/// The line at the bottom that says how to leave.
pub fn hint(text: &mut Text, s: &Scene) -> Vec<Quad> {
    let a = s.alpha * s.hinted();
    if a <= 0.0 {
        return Vec::new();
    }
    let size = Vec2::from(s.size);
    let u = size.min_element() / 100.0;
    let mut c = Canvas::new(text, size);
    c.shadow = 0.6;
    let font = c.text.font("sans-medium");
    c.label(font, s.hint, vec2(size.x * 0.5, size.y - hint_up(size) * u), u * 1.6, 0.5, Ink::new(Rgb::WHITE).alpha(a * 0.62));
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
        [("sans-medium", LETTERS), ("sans", LETTERS), ("sans-light", "0123456789 :"), ("condensed", "0123456789"), ("serif", spoken), ("rounded", spoken)]
    {
        let font = text.font(font);
        text.warm_text(font, letters);
    }
}

/// Where a clock is on a screen of this size.
pub(crate) fn spot(face: ClockFace, screen: Vec2) -> [Vec2; 2] {
    let u = screen.min_element() / 100.0;
    let (size, corner) = extent(face, true);
    let left = if corner { MARGIN * u } else { (screen.x - size.x * u) * 0.5 };
    [vec2(left, MARGIN * u), vec2(left, MARGIN * u) + size * u]
}

/// Where the song is: its cover, its names and its line.
fn corner(screen: Vec2) -> [Vec2; 2] {
    let u = screen.min_element() / 100.0;
    let low = vec2(MARGIN * u, screen.y - MARGIN * u);
    [low - vec2(0.0, 8.8 * u), low + vec2(36.0 * u, 0.0)]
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
            date(c, &t.date(), at + vec2(0.0, 1.8) * u, 2.4 * u, 0.5, made);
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
            date(c, &t.date(), at + vec2(0.0, 12.9) * u, 2.1 * u, 0.5, made);
        }
        ClockFace::Small => {
            let font = c.text.font("sans-medium");
            let (was, is) = (t.before().short(), t.short());
            let row = Row { font, em: 4.8 * u, close: -0.02, space: 0.0, align: 0.0, from_end: true };
            row.turn(c, &signs(&was), &signs(&is), t.second, at + vec2(0.0, 3.5) * u, ink);
            date(c, &t.date(), at + vec2(0.1, 6.6) * u, 1.75 * u, 0.0, made);
        }
    }
}

/// The same clocks in glass. Their figures are heavier, or there would be little to look through.
fn glass_clock(c: &mut Canvas, face: ClockFace, t: &Time, at: Vec2, u: f32, made: &Made, g: &Glass) {
    match face {
        ClockFace::Classic | ClockFace::Small => glass_figures(c, face, t, at, u, made, g),
        ClockFace::Stacked => stacked(c, t, at, u, made),
        ClockFace::Flip => flip(c, t, at, u, made),
        ClockFace::Dial => dial(c, t, at, u, made),
        ClockFace::Words => {
            let font = c.text.font("rounded");
            let row = Row { font, em: 8.6 * u, close: 0.0, space: 0.3, align: 0.5, from_end: false };
            row.flow(c, &t.before().spoken(), &t.spoken(), t.second, at + vec2(0.0, 7.6) * u, boldness(g) * 0.5, g);
            date(c, &t.date(), at + vec2(0.0, 12.9) * u, 2.1 * u, 0.5, made);
        }
    }
}

/// Hours and minutes in glass figures, large in the middle or small in the corner, and the date.
fn glass_figures(c: &mut Canvas, face: ClockFace, t: &Time, at: Vec2, u: f32, made: &Made, g: &Glass) {
    let (font, bold) = (c.text.font("sans"), boldness(g));
    let (was, is) = (t.before().short(), t.short());
    let row = |em: f32, close: f32, align: f32| Row { font, em: em * u, close: close * bold, space: 0.0, align, from_end: true };
    if face == ClockFace::Small {
        row(5.4, 1.3, 0.0).flow(c, &signs(&was), &signs(&is), t.second, at + vec2(0.2, 4.0) * u, bold, g);
        date(c, &t.date(), at + vec2(0.1, 7.0) * u, 1.75 * u, 0.0, made);
    } else {
        date(c, &t.date(), at + vec2(0.0, 2.3) * u, 3.1 * u, 0.5, made);
        row(17.6, 1.3, 0.5).flow(c, &signs(&was), &signs(&is), t.second, at + vec2(0.0, 17.6) * u, bold, g);
    }
}

/// How much is added to the strokes of glass figures, in ems, or taken away: the thicker the
/// glass, the bolder they are.
fn boldness(g: &Glass) -> f32 {
    // Any thinner, and an eight would come apart.
    0.009 + (g.thick - 0.6) * if g.thick > 0.6 { 0.075 } else { 0.05 }
}

/// The one letter of a sign, with its middle at `mid` on the baseline, for [`Canvas::glass`].
fn single(c: &mut Canvas, font: FontId, sign: &str, mid: Vec2, em: f32) -> Option<(Shape, Vec2)> {
    let shaped = c.text.shape(font, sign);
    let (shape, d) = *shaped.letters.first()?.glyphs.first()?;
    Some((shape, mid + (d - vec2(shaped.width * 0.5, 0.0)) * em))
}

fn date(c: &mut Canvas, words: &str, at: Vec2, em: f32, align: f32, made: &Made) {
    small(c, words, at, em, align, 0.8, made);
}

/// Small words beside a clock. Next to glass they are only light: what is behind them, brighter.
fn small(c: &mut Canvas, words: &str, at: Vec2, em: f32, align: f32, bright: f32, made: &Made) {
    let Some(g) = &made.glass else {
        let font = c.text.font("sans-medium");
        c.label(font, words, at, em, align, Ink::new(made.ink).alpha(bright));
        return;
    };
    let font = c.text.font("sans");
    let line = c.text.line(font, words);
    let left = at - vec2(line.width * align * em, 0.0);
    let light = Glass { thick: -1.0, ..*g }.alpha(sat(bright * 1.25));
    for l in &line.letters {
        for (shape, d) in &l.glyphs {
            c.glass(None, Some((*shape, left + (*d + vec2(l.x, 0.0)) * em)), 1.0, em, 0.006, &light);
        }
    }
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
    if s == ":" { cap * 0.5 - 0.247 } else { 0.0 }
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
            let g = if row == 0 { g } else { g.tint(tint.mix(Rgb::WHITE, 0.15), g.milk * 1.2) };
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
    let em = 2.05 * u;
    small(c, t.weekday(), vec2(x, at.y + 0.73 * em), em, 0.0, 0.95, made);
    small(c, &t.day(), vec2(x, at.y + 0.73 * em + 1.32 * em), em, 0.0, 0.6, made);
}

/// Two cards of split flaps.
fn flip(c: &mut Canvas, t: &Time, at: Vec2, u: f32, made: &Made) {
    date(c, &t.date(), at + vec2(0.0, 1.5) * u, 2.0 * u, 0.5, made);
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
                    Some(g) => c.pane(mid, half, radius, 1.5 * u, &Glass { shade, shadow: 0.0, ..slab(&g) }),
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
        c.pane(o, Vec2::splat(r), r, 1.9 * u, &slab(g));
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

/// What is playing, in the lower left corner, and `a` of it.
fn playing(c: &mut Canvas, p: &Playing, a: f32, u: f32, made: &Made) {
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
    let round = 1.15 * u;
    c.rect(mid + vec2(0.0, 0.9 * u), half, RectLook::fill(BLACK.a(0.5 * a)).radius(1.2 * u).feather(2.2 * u));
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
                    let made = Made::new(&Stage { glass, glass_thickness: 1.0, ..Default::default() }, &Theme::default(), 0.0);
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

    fn without_lyrics(text: &mut Text, s: &Scene) -> Vec<Quad> {
        draw(text, s, |_| Vec::new())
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
            let made = Stage { glass: glass >= 0.0, glass_thickness: glass, ..Default::default() };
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
                    let quads = without_lyrics(&mut text, &scene(&s, at(13, 32, 10.0), age));
                    assert!(quads[0].kind == if backdrop == Backdrop::Black { crate::canvas::RECT } else { crate::canvas::BACKDROP });
                    assert!(quads.iter().all(|q| q.color.iter().chain(q.p.iter().flatten()).all(|v| v.is_finite())));
                }
            }
        }
        // Without any picture there is still a floor to stand on.
        let s = Settings::default();
        let bare = Scene { art: 0.0, song: None, ..scene(&s, at(13, 32, 10.0), 9.0) };
        assert_eq!(without_lyrics(&mut text, &bare)[0].kind, crate::canvas::RECT);
        assert!(hint(&mut text, &bare).is_empty() && !hint(&mut text, &scene(&s, at(1, 1, 1.0), 2.0)).is_empty());
    }

    #[test]
    fn no_word_is_ever_drawn_over_the_clock_or_the_song() {
        let mut text = Text::new();
        for (face, glass) in FACES.into_iter().flat_map(|f| [(f, true), (f, false)]) {
            let mut s = Settings::default();
            s.stage = Stage { face, glass, ..s.stage };
            let scene = scene(&s, at(12, 38, 30.0), 9.0);
            let alone = without_lyrics(&mut text, &scene).len();
            let mut c = Canvas::new(&mut text, scene.size.into());
            c.rect(c.size * 0.5, c.size, RectLook::fill(Rgb(0.9, 0.1, 0.7).a(1.0)));
            let word = c.finish().quads;
            let quads = draw(&mut text, &scene, |_| word.clone());
            let at = quads.iter().position(|q| q.color == word[0].color).unwrap();
            assert!(quads[..at].iter().all(|q| q.kind == crate::canvas::BACKDROP) && quads.len() == alone + 1, "{face:?}, glass {glass}");
        }
    }

    #[test]
    fn words_make_way_for_the_song_and_the_clock_but_never_what_is_sung() {
        let mut text = Text::new();
        let s = Settings::default();
        // How much is left of a letter at a place, in hundredths of the height of the screen.
        let mut left = |style: &str, age: f32, bright: f32, (x, y): (f32, f32)| {
            let layout = Layout::of(crate::styles::index(style));
            let quads = draw(&mut text, &Scene { layout, ..scene(&s, at(13, 32, 10.0), age) }, |text| {
                let mut c = Canvas::new(text, vec2(1920.0, 1080.0));
                let font = c.text.font("sans");
                c.label(font, "o", vec2(x, y) * 10.8, 10.8, 0.5, Ink::new(Rgb(0.9, 0.1, 0.7)).alpha(bright));
                c.finish().quads
            });
            let q = quads.iter().find(|q| q.color[0] == 0.9).unwrap();
            let [n, m, from, to] = q.p.map(|p| p[3]);
            let d = q.p.iter().map(|p| vec2(p[0], p[1]).dot(vec2(n, m))).sum::<f32>() / 4.0;
            let cut = if (n, m) == (0.0, 0.0) { 1.0 } else { sat(d - from + 0.5) * sat(to - d + 0.5) };
            q.color[3] / bright * cut
        };
        let (name, above, beside, clock, beneath) = ((25.0, 91.0), (25.0, 78.0), (120.0, 91.0), (89.0, 14.0), (89.0, 25.0));
        for style in ["wall", "karaoke", "ship"] {
            assert_eq!([name, above, beside, clock, beneath].map(|p| left(style, 5.0, 0.5, p)), [0.0, 1.0, 0.0, 0.0, 1.0], "{style}");
            assert_eq!([name, above, beside, clock, beneath].map(|p| left(style, 5.0, 1.0, p)), [1.0, 1.0, 1.0, 0.0, 1.0], "{style}");
            // Little by little.
            assert!((0.2..0.8).contains(&left(style, 5.0, 0.5, (25.0, 83.5))), "{style}");
            // The name has only introduced the song.
            assert_eq!([name, beside, clock].map(|p| left(style, 12.0, 0.5, p)), [1.0, 1.0, 0.0], "{style}");
        }
        // Here it stays, and the words keep to the middle anyway.
        assert_eq!([name, beside].map(|p| left("butter", 60.0, 0.5, p)), [0.0, 1.0]);
        // Half a word on a sign would only look broken.
        assert_eq!([name, clock].map(|p| left("map", 5.0, 0.5, p)), [1.0, 1.0]);
    }

    #[test]
    fn the_clock_stays_as_it_was_chosen_in_every_style() {
        let mut text = Text::new();
        for (face, glass) in FACES.into_iter().flat_map(|f| [(f, true), (f, false)]) {
            let mut s = Settings::default();
            s.stage = Stage { face, glass, now_playing: false, ..s.stage };
            let mut draw = |old: usize, new: usize, come: f32| {
                let layout = Layout::between((old, new, come));
                bytemuck::cast_slice::<Quad, u8>(&without_lyrics(&mut text, &Scene { layout, ..scene(&s, at(12, 38, 30.0), 9.0) })).to_vec()
            };
            let chosen = draw(0, 0, 1.0);
            for style in 1..STYLES.len() {
                for come in [0.0, 0.4, 1.0] {
                    assert!(draw(style - 1, style, come) == chosen, "{face:?}, glass {glass}, from {} to {}", STYLES[style - 1].id, STYLES[style].id);
                }
            }
        }
    }

    #[test]
    fn the_song_keeps_up_with_every_change_that_was_planned() {
        for (from, to) in (0..STYLES.len()).flat_map(|a| (0..STYLES.len()).map(move |b| (a, b))) {
            for pace in [0.9, 1.28] {
                let cut = crate::Cut { pace, ..crate::Cut::new(crate::cut::Move::Focus) };
                let mut now = Layout::of(from);
                for k in 0..120 {
                    let want = Layout::between((from, to, cut.come(k as f64 / 60.0 - cut.before())));
                    now = now.follow(&want, 1.0 / 60.0);
                    let apart = (now.song - want.song).abs().max((now.free - want.free).abs());
                    assert!(apart < 1e-4, "{} to {}, picture {k}: {now:?}, not {want:?}", STYLES[from].id, STYLES[to].id);
                }
                assert_eq!(now, Layout::of(to));
            }
        }
        // And one that nobody planned is a move, not a jump.
        let (here, gone) = (Layout { song: 1.0, free: 1.0 }, Layout { song: 0.0, free: 1.0 });
        assert!(here.follow(&gone, 1.0 / 60.0).song > 0.97 && here.follow(&gone, 1.0) == gone);
    }

    #[test]
    fn a_song_without_a_cover_gets_a_note() {
        let mut text = Text::new();
        let s = Settings::default();
        let mut letters = |cover: f32, paused: f32| {
            let mut sc = scene(&s, at(1, 1, 1.0), 9.0);
            sc.song = Some(Playing { cover, paused, ..sc.song.unwrap() });
            without_lyrics(&mut text, &sc).iter().filter(|q| q.kind == crate::canvas::GLYPH).count()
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
            let quads = without_lyrics(&mut text, &sc);
            let far = quads.iter().filter(|q| q.kind == crate::canvas::GLYPH && q.p[0][1] > 900.0 && q.color[3] > 0.02);
            let right = far.map(|q| q.p[1][0]).fold(0.0, f32::max);
            assert!(right > 400.0 && right < 540.0, "{right}");
        }
    }
}
