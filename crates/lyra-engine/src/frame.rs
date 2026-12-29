//! One frame: which style draws, at what moment, with what look.

use crate::canvas::{Canvas, Drawn, Quad, RectLook};
use crate::ease::*;
use crate::soul::{handheld, Mood};
use crate::styles::{self, Quiet, STYLES};
use crate::text::{FontId, Text};
use glam::{vec2, Vec2};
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
    pub icons: bool,
    pub motion_blur: bool,
    pub shadow: f32,
    pub glow: f32,
    /// How unsteady the camera is, in the styles that have one.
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
            icons: s.icons,
            motion_blur: s.motion_blur,
            shadow: s.shadow,
            glow: s.glow,
            shake: s.shake,
            fidget: s.fidget,
        }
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
    /// "1:32", for the styles that show the time.
    pub clock: String,
    /// Pixels at the bottom that something else covers.
    pub floor: f32,
}

pub struct Frame<'a> {
    pub t: f64,
    pub wall: f64,
    pub size: Vec2,
    pub center: Vec2,
    /// Type size in pixels.
    pub em: f32,
    pub song: &'a Song,
    pub theme: Theme,
    pub font: FontId,
    pub icons: bool,
    pub beat: f32,
    pub pointer: Option<Vec2>,
    pub clock: &'a str,
    pub floor: f32,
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

pub struct Director;

impl Director {
    /// The quads for one frame of lyrics.
    pub fn draw(text: &mut Text, song: &Song, look: &Look, m: &Moment, alpha: f32) -> Vec<Quad> {
        if song.words.is_empty() || alpha < 0.004 || m.size.0 < 8.0 || m.size.1 < 8.0 {
            return Vec::new();
        }
        let from = text.generation;
        let mut now = Self::shoot(Canvas::new(text, m.size.into()), song, look, m, alpha, 0.0);
        if text.generation != from {
            // The atlas was emptied half way through, so some letters point at nothing.
            now = Self::shoot(Canvas::new(text, m.size.into()), song, look, m, alpha, 0.0);
        }
        if !look.motion_blur {
            return now.quads;
        }
        let before = Self::shoot(Canvas::ghost(text, m.size.into()), song, look, m, alpha, SHUTTER);
        now.blurred(&before)
    }

    /// Everything as it stood `back` seconds ago.
    pub(crate) fn shoot(mut c: Canvas, song: &Song, look: &Look, m: &Moment, alpha: f32, back: f64) -> Drawn {
        let info = &STYLES[look.style];
        let size = c.size;
        c.alpha = alpha;
        c.shadow = look.shadow;
        c.glow = look.glow;
        // Half way it is hardly there; at the end nobody could miss it.
        c.fidget = look.fidget * (1.0 + 2.0 * look.fidget) * info.fidget;
        c.wall = m.wall - back;
        let frame = Frame {
            t: m.t - back,
            wall: m.wall - back,
            size,
            center: vec2(size.x, size.y - m.floor) * vec2(look.position.0, look.position.1),
            em: (size.x * 0.066).min(size.y * 0.115) * look.size,
            song,
            theme: look.theme,
            font: c.text.font(&look.font),
            icons: look.icons,
            beat: m.beat,
            pointer: m.pointer.map(|p| vec2(p.0, p.1)),
            clock: &m.clock,
            floor: m.floor,
        };
        if info.shake * look.shake > 0.0 {
            c.xf = handheld(&frame, info.shake * look.shake * 2.0);
        }
        (info.draw)(&frame, &mut c);
        if info.quiet != Quiet::Own {
            between(&frame, &mut c, info.quiet == Quiet::Plain);
        }
        c.finish()
    }
}

/// The quiet parts: the title before the first line, and three dots in long breaks.
fn between(f: &Frame, c: &mut Canvas, breaks: bool) {
    let Some(first) = f.song.lines.first() else { return };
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
}

impl Scenery {
    pub fn colours(level: f32, wall: f64) -> Scenery {
        Scenery { behind: Behind::Colours, blur: 1.0, level, darkness: 0.0, words: (0.5, 0.5), wall }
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
                color2: [0.0; 4],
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
