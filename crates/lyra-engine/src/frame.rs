//! One frame: which style draws, at what moment, with what look.

use crate::canvas::{Canvas, Drawn, Quad, RectLook};
use crate::cut::{Carry, Cut};
use crate::ease::*;
use crate::edit::Edit;
use crate::soul::{handheld, rig, Lean, Mood};
use crate::stage::{self, Time};
use crate::styles::{self, Quiet, STYLES};
use crate::text::{FontId, Text};
use glam::{vec2, Mat3, Vec2};
use lyra_core::settings::{self, ClockFace};
use lyra_core::{Settings, Song, Theme};

/// How long the pretend shutter is open. A film camera's: about a 24th of a
/// second, half open.
const SHUTTER: f64 = 1.0 / 48.0;

/// How things look; changes only when the listener changes it, or the cover does.
#[derive(Clone, Debug)]
pub struct Look {
    pub style: usize,
    pub theme: Theme,
    pub font: String,
    pub size: f32,
    pub position: (f32, f32),
    /// On the stage, where the words make room for a clock, if there is one.
    pub stage: Option<Option<ClockFace>>,
    pub icons: bool,
    pub motion_blur: bool,
    pub shadow: f32,
    pub glow: f32,
    /// How much the camera moves around the words.
    pub camera: f32,
    /// How unsteady it is, in the styles that have one.
    pub shake: f32,
    /// How restless words get that stay up long, in the styles where it suits them.
    pub fidget: f32,
}

impl Look {
    pub fn new(s: &Settings, cover: Theme) -> Look {
        Look {
            style: styles::index(&s.style),
            theme: if s.match_cover { cover } else { Theme::from_colors(s.lyric, s.highlight, s.secondary) },
            font: s.font.clone(),
            size: s.size,
            position: s.position,
            stage: None,
            icons: s.icons,
            motion_blur: s.motion_blur,
            shadow: s.shadow,
            glow: s.glow,
            camera: s.camera,
            shake: s.shake,
            fidget: s.fidget,
        }
    }

    pub fn on_stage(mut self, s: &settings::Stage) -> Look {
        self.stage = Some(s.clock.then_some(s.face));
        self
    }

    /// How much of the top of the screen a style leaves to the clock, in hundredths of its
    /// shorter side, and where the middle of its words goes in the rest, as a share of it.
    fn place(&self, style: usize) -> (f32, (f32, f32)) {
        self.stage.map_or((0.0, self.position), |clock| stage::place(clock, style))
    }
}

/// What is different from one frame to the next.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    /// Seconds into the song.
    pub t: f64,
    /// Seconds since Lyra started; keeps going when the music is paused.
    pub wall: f64,
    /// Pixels.
    pub size: (f32, f32),
    pub beat: f32,
    pub pointer: Option<(f32, f32)>,
    /// The time of day, for the styles that show it.
    pub time: Option<Time>,
    /// Pixels at the bottom that something else covers.
    pub floor: f32,
}

pub struct Frame<'a> {
    pub t: f64,
    pub wall: f64,
    /// Of the screen, or of what is beneath the clock, and how much there is above that.
    pub size: Vec2,
    pub above: f32,
    pub center: Vec2,
    /// Type size in pixels.
    pub em: f32,
    pub song: &'a Song,
    pub theme: Theme,
    pub font: FontId,
    pub icons: bool,
    pub beat: f32,
    pub pointer: Option<Vec2>,
    /// The time of day, unless there is a clock already.
    pub time: Option<Time>,
    pub floor: f32,
    /// How much is going on in this part of the song, from 0 to 1.
    pub level: f32,
}

impl Frame<'_> {
    /// Seconds since `at`, as a small number.
    pub fn since(&self, at: f64) -> f32 {
        (self.t - at) as f32
    }
    /// A slow wave that keeps time with the music. Wrapped before it becomes a small
    /// number, so it is as smooth after a week as in the first minute.
    pub fn wave(&self, speed: f64, at: f32) -> f32 {
        (((self.wall * speed) % std::f64::consts::TAU) as f32 + at).sin()
    }
    /// `p` as a share of the screen's shorter side, in pixels.
    pub fn unit(&self, p: f32) -> f32 {
        self.size.min_element() * p
    }
}

/// An edit as it runs, by itself or while another takes its place.
#[derive(Clone, Copy)]
pub struct Reel<'a> {
    pub edit: &'a Edit,
    /// Seconds into its song.
    pub t: f64,
    /// A cut that is not in the edit, because the listener asked for it, or the song is another:
    /// whether this is the side that leaves, and the seconds since the middle.
    pub cut: Option<(Cut, bool, f64)>,
}

/// One style, and what the cuts it takes part in do to it.
struct Layer<'a> {
    song: &'a Song,
    style: usize,
    level: f32,
    t: f64,
    cuts: [Option<(Cut, bool, f64)>; 2],
}

pub struct Director;

impl Director {
    /// The quads for one frame of lyrics, all of the song in the same style.
    pub fn draw(text: &mut Text, song: &Song, look: &Look, m: &Moment, alpha: f32) -> Vec<Quad> {
        let l = Layer { song, style: look.style, level: 0.5, t: m.t, cuts: [None; 2] };
        Self::layer(text, &l, look, m, alpha)
    }

    /// The same for songs that change their style on the way. The style in `look` is not used,
    /// nor the time in `m`: every reel has its own.
    pub fn film(text: &mut Text, reels: &[Reel], look: &Look, m: &Moment, alpha: f32) -> Vec<Quad> {
        let mut quads = Vec::new();
        for r in reels {
            if r.cut.is_some_and(|(cut, leaves, x)| !cut.shows(leaves, x)) {
                continue;
            }
            for leg in r.edit.legs(r.t).into_iter().flatten() {
                let own = leg.cut.map(|(cut, leaves, x)| (*cut, leaves, x));
                let l = Layer { song: &leg.shot.song, style: leg.shot.style, level: leg.shot.level, t: r.t, cuts: [own, r.cut] };
                let drawn = Self::layer(text, &l, look, m, alpha);
                if quads.is_empty() { quads = drawn } else { quads.extend(drawn) }
            }
        }
        quads
    }

    /// How the camera moves what is far behind the words, which is less than it moves them.
    pub fn lean(reels: &[Reel], look: &Look, m: &Moment) -> Lean {
        let mut all: Option<Lean> = None;
        for r in reels {
            let Some((from, to, x)) = r.edit.around(r.t) else { continue };
            let [a, b] = [from, to].map(|shot| {
                let l = Layer { song: &shot.song, style: shot.style, level: shot.level, t: r.t, cuts: [None; 2] };
                let amount = STYLES[l.style].camera * look.camera * 2.0;
                if amount > 0.0 { Lean::of(&Self::frame(&l, look, m, 0, 0.0), amount) } else { Lean::default() }
            });
            let now = a.mix(b, smooth(to.cut.come(x))).plus(to.cut.push(x, 1.6));
            // In the order they are drawn, which is not always the one they are played in.
            all = Some(match (all, r.cut) {
                (Some(other), Some((cut, leaves, y))) => {
                    let (was, is) = if leaves { (now, other) } else { (other, now) };
                    was.mix(is, smooth(cut.come(y))).plus(cut.push(y, cut.after()))
                }
                _ => now,
            });
        }
        all.unwrap_or_default()
    }

    /// Everything a style and its camera have to know, as it stood `back` seconds ago.
    fn frame<'a>(l: &Layer<'a>, look: &Look, m: &'a Moment, font: FontId, back: f64) -> Frame<'a> {
        let screen = Vec2::from(m.size);
        let (above, place) = look.place(l.style);
        let above = above * screen.min_element() / 100.0;
        let size = screen - vec2(0.0, above);
        Frame {
            t: l.t - back,
            wall: m.wall - back,
            size,
            above,
            center: vec2(size.x, size.y - m.floor) * vec2(place.0, place.1),
            // With less room the words are smaller, but not by as much.
            em: (screen.x * 0.066).min(screen.y * 0.115) * look.size * (size.y / screen.y).sqrt(),
            song: l.song,
            theme: look.theme,
            font,
            icons: look.icons,
            beat: m.beat,
            pointer: m.pointer.map(|p| vec2(p.0, p.1)),
            time: m.time.filter(|_| look.stage.is_none()),
            floor: m.floor,
            level: l.level,
        }
    }

    fn layer(text: &mut Text, l: &Layer, look: &Look, m: &Moment, alpha: f32) -> Vec<Quad> {
        if l.song.words.is_empty() || alpha < 0.004 || m.size.0 < 8.0 || m.size.1 < 8.0 {
            return Vec::new();
        }
        let from = text.generation;
        let mut now = Self::shoot(Canvas::new(text, m.size.into()), l, look, m, alpha, 0.0);
        if text.generation != from {
            // The atlas was emptied half way through, so some letters point at nothing.
            now = Self::shoot(Canvas::new(text, m.size.into()), l, look, m, alpha, 0.0);
        }
        if !look.motion_blur {
            return now.quads;
        }
        let before = Self::shoot(Canvas::ghost(text, m.size.into()), l, look, m, alpha, SHUTTER);
        now.blurred(&before)
    }

    /// Everything as it stood `back` seconds ago.
    fn shoot(mut c: Canvas, l: &Layer, look: &Look, m: &Moment, alpha: f32, back: f64) -> Drawn {
        let info = &STYLES[l.style];
        c.alpha = alpha;
        c.shadow = look.shadow;
        c.glow = look.glow;
        // Half way it is hardly there; at the end nobody could miss it.
        c.fidget = look.fidget * (1.0 + 2.0 * look.fidget) * info.fidget;
        c.wall = m.wall - back;
        let font = c.text.font(&look.font);
        let mut frame = Self::frame(l, look, m, font, back);
        c.size = frame.size;
        let luck = Luck::new(l.song.luck);
        let much = info.camera * look.camera * 2.0;
        let own = if much > 0.0 { rig(&frame, much) } else { Carry::NONE };
        c.keen = much * lerp(0.72, 1.3, l.level);
        let own = if frame.above > 0.0 { own.then(&Carry::new(Mat3::from_translation(vec2(0.0, frame.above)))) } else { own };
        // The words make way where the pointer is seen, not where it would be without a camera.
        frame.pointer = frame.pointer.map(|p| own.back(p));
        if info.shake * look.shake > 0.0 {
            c.xf = handheld(&frame, info.shake * look.shake * 2.0);
        }
        let [a, b] = l.cuts.map(|cut| cut.map(|(cut, leaves, x)| (cut, leaves, x - back)));
        // The cuts move all of the screen.
        let (screen, at) = (Vec2::from(m.size), frame.center + vec2(0.0, frame.above));
        c.margin = [a, b].iter().flatten().map(|(cut, leaves, x)| cut.margin(&own, *leaves, *x, screen, at, c.size)).fold(own.beyond(screen, c.size), f32::max);
        (info.draw)(&frame, &mut c);
        if info.quiet != Quiet::Own {
            between(&frame, &mut c, info.quiet == Quiet::Plain);
        }
        drop(luck);
        let own = c.eye.then(&own);
        let mut drawn = c.finish();
        if frame.above > 0.0 {
            // Nothing runs into the clock on its way up, which ends a little above that.
            drawn.stay_below(&own, frame.above * 0.92, frame.em * 0.5);
        }
        match (a, b) {
            (None, None) => drawn.carry(&own),
            (Some((cut, leaves, x)), None) | (None, Some((cut, leaves, x))) => cut.apply(&mut drawn, &own, leaves, x, screen, at),
            (Some((cut, leaves, x)), Some((over, away, y))) => {
                cut.apply(&mut drawn, &own, leaves, x, screen, at);
                over.apply(&mut drawn, &Carry::NONE, away, y, screen, at);
            }
        }
        drawn
    }

    /// What one style draws, before any blur.
    #[cfg(test)]
    pub(crate) fn still(text: &mut Text, song: &Song, look: &Look, m: &Moment) -> Drawn {
        let l = Layer { song, style: look.style, level: 0.5, t: m.t, cuts: [None; 2] };
        Self::shoot(Canvas::new(text, m.size.into()), &l, look, m, 1.0, 0.0)
    }
}

/// The quiet parts: the title before the first line, and three dots in long breaks.
fn between(f: &Frame, c: &mut Canvas, breaks: bool) {
    let Some(first) = f.song.lines.first() else { return };
    if let Some(over) = f.song.before.filter(|_| f.t < first.start) {
        // It began while nobody sings.
        if let Some((from, to)) = styles::long_break(over, first.start).filter(|_| breaks) {
            c.scope(900_003);
            dots(f, c, from, to);
        }
        return;
    }
    if first.start > 4.5 && f.t < first.start {
        let end = (first.start - 1.0).min(4.6);
        c.scope(900_001);
        card(f, c, 0.4, end);
        if breaks {
            dots(f, c, end + 0.6, first.start - 0.5);
        }
        return;
    }
    if let Some((from, to)) = f.song.line_at(f.t).filter(|_| breaks).and_then(|i| styles::pause(f.song, i)) {
        c.scope(900_002);
        dots(f, c, from, to);
    }
}

fn card(f: &Frame, c: &mut Canvas, from: f64, to: f64) {
    if f.t < from || f.t > to + 0.5 || f.song.title.is_empty() {
        return;
    }
    let mood = Mood::of(f.song.title.len() + f.song.words.len());
    for (text, em, y, delay) in
        [(f.song.title.as_str(), f.em, 0.0, 0.0), (f.song.artist.as_str(), f.em * 0.42, f.em * 0.75, 0.25)]
    {
        let width = c.measure(f.font, text);
        let em = em.min(f.size.x * 0.8 / width.max(0.1));
        let half = (width * em * 0.5).max(1.0);
        let color = if delay > 0.0 { f.theme.secondary } else { f.theme.lyric };
        let line = c.text.line(f.font, text);
        c.stay(900_001 + (delay > 0.0) as usize, f.since(from + delay + 0.5));
        c.word(&line, vec2(f.center.x - half, f.center.y + y), em, |i, x| {
            let mut p = mood.enter(0, i, f.since(from + delay + i as f64 * 0.028));
            let g = mood.leave(&mut p, i, x * em / half - 1.0, f.since(to));
            p.ink = p.ink.paint(color).blur((p.ink.blur * 0.07 + g * 0.05) * em);
            Some(p)
        });
    }
}

fn dots(f: &Frame, c: &mut Canvas, from: f64, to: f64) {
    if f.t < from || f.t > to {
        return;
    }
    let edge = smooth(f.since(from) / 0.5) * (1.0 - smooth(1.0 - (to - f.t) as f32 / 0.4));
    let through = ((f.t - from) / (to - from)) as f32;
    let r = f.em * 0.085;
    for i in 0..3 {
        let lit = smooth(through * 3.0 - i as f32);
        let breathe = 1.0 + 0.1 * f.wave(2.2, i as f32 * -0.6);
        let col = f.theme.secondary.mix(f.theme.lyric, lit).a((0.45 + 0.55 * lit) * edge);
        let at = f.center + vec2((i as f32 - 1.0) * f.em * 0.42, 0.0);
        c.rect(at, Vec2::splat(r * breathe * (0.6 + 0.4 * edge)), RectLook::fill(col).radius(r * 2.0));
    }
}

/// Which picture is behind everything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Behind {
    /// Only the cover's colours.
    Colours = 0,
    Cover = 1,
    /// The one given to [`Gpu::set_picture`](crate::Gpu::set_picture).
    Picture = 2,
}

/// A picture that fills the screen.
#[derive(Clone, Copy, Debug)]
pub struct Scenery {
    pub behind: Behind,
    pub blur: f32,
    /// How bright it is, 1 for as it comes.
    pub level: f32,
    /// How much it makes way for the words.
    pub darkness: f32,
    /// Where the words are, as a share of the screen.
    pub words: (f32, f32),
    pub wall: f64,
    /// How the camera moves it.
    pub lean: Lean,
}

impl Scenery {
    pub fn colours(level: f32, wall: f64) -> Scenery {
        Scenery { behind: Behind::Colours, blur: 1.0, level, darkness: 0.0, words: (0.5, 0.5), wall, lean: Lean::default() }
    }

    pub fn draw(&self, c: &mut Canvas) {
        let size = c.size;
        // Every wave in it comes round after this many seconds.
        let time = ((self.wall * 0.05) % (std::f64::consts::TAU * 10.0)) as f32;
        c.scope(900_100);
        c.raw(
            Quad {
                p: [[0.0; 4]; 4],
                uv: [0.0, 0.0, 1.0, 1.0],
                color: [self.level, self.level, self.level, c.alpha],
                color2: [self.lean.shift.x, self.lean.shift.y, self.lean.close, 0.0],
                a: [time, self.blur, self.behind as u8 as f32, 0.0],
                b: [self.darkness, self.words.0, self.words.1, 0.0],
                motion: size.to_array(),
                blur: 0.0,
                kind: crate::canvas::BACKDROP,
            },
            Vec2::ZERO,
            size,
        );
    }
}
