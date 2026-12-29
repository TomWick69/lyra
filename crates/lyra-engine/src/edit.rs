//! The edit of a song: which style plays which part of it, and the cuts from one to the next.
//! Planned once, before it is needed, and the same however often a part is played.

use crate::cast::{pieces, Piece, Was};
use crate::cut::{Cut, Move};
use crate::ease::hash;
use crate::styles::{index, Quiet, STYLES};
use glam::Vec2;
use lyra_core::parts::{By, Part};
use lyra_core::settings::Within;
use lyra_core::{Section, Song, Vibe};

/// One part of a song in one style.
#[derive(Clone, Debug)]
pub struct Shot {
    pub style: usize,
    /// Its lines, as if the song were nothing else.
    pub song: Song,
    pub kind: Section,
    /// Seconds into the song: the middle of the cut to it.
    pub from: f64,
    pub cut: Cut,
    /// How much is going on, from 0 to 1.
    pub level: f32,
    /// The words that called for its style, if any did.
    pub said: Option<String>,
    /// Whether it is only there for these words, for a moment, and not for the part.
    pub cue: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Edit {
    /// In the order they are played.
    pub shots: Vec<Shot>,
}

/// What an edit is planned from.
pub struct Brief<'a> {
    pub song: &'a Song,
    pub vibe: &'a Vibe,
    pub within: &'a Within,
    /// The style that is set.
    pub home: usize,
    /// The listener's own list.
    pub list: &'a [usize],
    /// Another number, another edit.
    pub seed: usize,
}

/// A shot, and the cut it takes part in just now: whether it leaves, and the seconds since
/// the middle.
#[derive(Clone, Copy)]
pub struct Leg<'a> {
    pub shot: &'a Shot,
    pub cut: Option<(&'a Cut, bool, f64)>,
}

/// A cut comes this long before the first word of the new part, and at the latest so long after it.
const LEAD: f64 = 0.12;
const LATE: f64 = 0.1;
/// Nothing that is further ahead than this is on the screen yet, or hardly.
const SOON: f64 = 4.0;
/// Dust settles for so long after a part's last word, before something else is shown.
const REST: f64 = 1.9;
/// No cut begins sooner than this after one has heard of it.
const SUDDEN: f64 = 0.6;

impl Edit {
    /// All of it in one style.
    pub fn plain(song: &Song, style: usize, level: f32) -> Edit {
        if song.lines.is_empty() {
            return Edit::default();
        }
        let cut = Cut::new(Move::Focus);
        Edit { shots: vec![Shot { style, song: song.clone(), kind: Section::Any, from: f64::MIN, cut, level, said: None, cue: false }] }
    }

    /// `old` is the edit until now, and how far into the song it was played: what has begun
    /// stays as it is, except that `picked` puts the style that is set in the part being played.
    pub fn plan(b: &Brief, old: Option<(&Edit, f64)>, picked: bool) -> Edit {
        let old = old.filter(|o| !o.0.shots.is_empty());
        // Whoever wants one small line has work to do.
        let w = b.within;
        if !w.on || !(w.verses || w.singers || w.words) || STYLES[b.home].id == "caption" {
            let now = old.map(|(old, t)| &old.shots[old.at(t)]).filter(|s| s.style == b.home);
            return Edit::plain(b.song, b.home, now.map_or(b.vibe.energy, |s| s.level));
        }
        let parts = b.song.parts(By { verses: w.verses, singers: w.singers }, &b.vibe.hints);
        if parts.is_empty() {
            return Edit::default();
        }
        let start = |line: usize| b.song.words[b.song.lines[line].words.start].start;
        let was = old.map_or(Vec::new(), |(old, t)| begun(b, &parts, start, old, t, picked));
        let pieces = pieces(b, &parts, &was);
        let mut shots: Vec<Shot> = Vec::new();
        let mut i = 0;
        while i < pieces.len() {
            // Two pieces in one style are one shot.
            let end = (i + 1..pieces.len()).find(|&k| pieces[k].style != pieces[i].style).unwrap_or(pieces.len());
            let piece = &pieces[i];
            let part = &parts[piece.part];
            let mut song = b.song.slice(piece.lines.start..pieces[end - 1].lines.end);
            song.luck += b.seed.wrapping_mul(7919);
            let said = pieces[i..end].iter().find_map(|p| p.said.clone());
            let cue = pieces[i..end].iter().all(|p| p.cue);
            let mut shot = Shot { style: piece.style, song, kind: part.kind, from: f64::MIN, cut: Cut::new(Move::Focus), level: piece.level, said, cue };
            if let Some(before) = shots.last() {
                let first = start(piece.lines.start);
                shot.from = middle(b.song, &shot, before.style, first).max(before.from);
                let same = |s: &&Shot| s.style == shot.style && (s.from - shot.from).abs() < 0.5;
                let known = old.and_then(|(old, _)| old.shots.iter().find(same));
                let t = old.map_or(f64::MIN, |o| o.1);
                // A cut that nobody knew of does not come before it is known.
                if known.is_none() && piece.lines.start >= was.len() {
                    shot.from = shot.from.max((t + SUDDEN).min(first - LEAD));
                }
                // Nor does one change that has begun.
                shot.cut = match known.filter(|s| s.from - s.cut.before() <= t) {
                    Some(s) => s.cut,
                    None => cut(b, part, piece, before, &shot, &shots),
                };
            }
            shots.push(shot);
            i = end;
        }
        Edit { shots }
    }

    /// The shot at a time, by its number. There has to be one.
    pub fn at(&self, t: f64) -> usize {
        self.shots.partition_point(|s| s.from <= t).max(1) - 1
    }

    pub fn style(&self, t: f64) -> Option<usize> {
        self.shots.get(self.at(t)).map(|s| s.style)
    }

    /// Both sides of the cut that is on, or of the last one, and the seconds since its middle.
    pub fn around(&self, t: f64) -> Option<(&Shot, &Shot, f64)> {
        let now = self.at(t);
        let shot = self.shots.get(now)?;
        let (from, to) = match self.shots.get(now + 1).filter(|n| t > n.from - n.cut.before()) {
            Some(next) => (shot, next),
            None => (&self.shots[now.max(1) - 1], shot),
        };
        Some((from, to, t - to.from))
    }

    /// The style before the one that is on, that one, and how far the change has come, from 0 to 1.
    pub fn change(&self, t: f64) -> Option<(usize, usize, f32)> {
        self.around(t).map(|(from, to, x)| (from.style, to.style, to.cut.come(x)))
    }

    /// How hard a cut hits, from 0 to 1, for whatever else goes along with it.
    pub fn hit(&self, t: f64) -> f32 {
        self.around(t).map_or(0.0, |(_, to, x)| to.cut.hit(x) * (0.55 + 0.45 * to.level))
    }

    /// What is to be seen at a time, the furthest away first.
    pub fn legs(&self, t: f64) -> [Option<Leg<'_>>; 2] {
        let now = self.at(t);
        let Some(shot) = self.shots.get(now) else { return [None; 2] };
        // Either the cut into this shot is not done, or the one out of it has begun.
        let (out, into) = match self.shots.get(now + 1).filter(|n| t > n.from - n.cut.before()) {
            Some(next) => (shot, next),
            None if now > 0 && t < shot.from + shot.cut.after() => (&self.shots[now - 1], shot),
            None => return [Some(Leg { shot, cut: None }), None],
        };
        let x = t - into.from;
        let leg = |shot, leaves| into.cut.shows(leaves, x).then_some(Leg { shot, cut: Some((&into.cut, leaves, x)) });
        if into.cut.leaves_in_front() { [leg(into, false), leg(out, true)] } else { [leg(out, true), leg(into, false)] }
    }

    /// Whether both show the same at a time, and for a while after it.
    pub fn agrees(&self, other: &Edit, t: f64) -> bool {
        match (self.shots.get(self.at(t)), other.shots.get(other.at(t))) {
            (Some(a), Some(b)) => a.style == b.style && a.song.same_until(&b.song, t + SOON),
            (None, None) => true,
            _ => false,
        }
    }

    pub fn styles(&self) -> impl Iterator<Item = usize> + '_ {
        self.shots.iter().map(|s| s.style)
    }
}

/// What was on when each line began, as far as they have. What is there for a few words stays for
/// all of them.
fn begun(b: &Brief, parts: &[Part], start: impl Fn(usize) -> f64, old: &Edit, t: f64, picked: bool) -> Vec<Was> {
    let n = b.song.lines.len();
    // The shot that every line was in. Lyrics may have come that are not quite the same.
    let lines = || old.shots.iter().enumerate().flat_map(|(i, s)| s.song.lines.iter().map(move |l| (i, l.start)));
    let same = lines().map(|l| l.1).eq(b.song.lines.iter().map(|l| l.start));
    let shot: Vec<usize> = if same { lines().map(|l| l.0).collect() } else { (0..n).map(|l| old.at(start(l) + LATE + 0.01)).collect() };
    // In a long break the next one may be on before it has any words.
    let sung = (1..n).find(|l| start(*l) - 0.5 > t).unwrap_or(n);
    let mut to = shot.iter().position(|s| *s == old.at(t)).map_or(sung, |l| sung.max(l + 1));
    let now = shot[to - 1];
    let part = parts.iter().find(|p| p.lines.contains(&(to - 1))).map_or(0..to, |p| p.lines.clone());
    if old.shots[now].cue && b.within.words && !picked {
        to = (to..part.end).find(|l| shot[*l] != now).unwrap_or(part.end);
    }
    let was = |line: usize| {
        let s = &old.shots[shot[line]];
        if picked && shot[line] == now && part.contains(&line) {
            return Was { style: b.home, level: None, said: None, cue: false };
        }
        // Before the first word there is nothing to be seen of how much is going on.
        Was { style: s.style, level: (line > 0 || start(0) - 0.5 <= t).then_some(s.level), said: s.said.clone(), cue: s.cue }
    };
    (0..to).map(was).collect()
}

/// When the cut to a shot should be.
fn middle(song: &Song, shot: &Shot, before: usize, start: f64) -> f64 {
    let Some(over) = shot.song.before else { return start - LEAD };
    // The last word is not cut off, and the first is hardly late.
    let last = song.words[..].partition_point(|w| w.start < start).checked_sub(1).map_or(0.0, |i| song.words[i].start);
    let soon = (start - LEAD).max(last + 0.22).min(start + LATE);
    // In a long break the new one comes early if it has something to show, and the old one not.
    let shows = |s: usize| STYLES[s].quiet != Quiet::Plain;
    if start - over > 5.5 && shows(shot.style) && !shows(before) { over + REST } else { soon }
}

/// How to get from one shot to the next, which begins with a piece of a part.
fn cut(b: &Brief, part: &Part, piece: &Piece, before: &Shot, shot: &Shot, done: &[Shot]) -> Cut {
    let i = piece.lines.start;
    let luck = |k: usize| hash(b.seed * 57 + i * 13 + b.song.lines.len(), 830 + k);
    let (was, energy) = (before.kind, shot.level);
    let handed = part.handed && i == part.lines.start;
    // Closer for a word, and back again.
    let back = i > part.lines.start && !piece.cue;
    let rises = part.kind == Section::Chorus && was != Section::Chorus;
    let falls = part.kind != Section::Chorus && was == Section::Chorus;
    let calm = 1.0 - ((energy - 0.3) / 0.25).clamp(0.0, 1.0);
    let wild = ((energy - 0.55) / 0.25).clamp(0.0, 1.0);
    let weight = |m: Move| {
        let base = match m {
            Move::Into => if rises || piece.cue { 5.0 } else if falls || back { 0.4 } else { 1.4 },
            Move::OutOf => if falls || back { 4.0 } else if rises || piece.cue { 0.5 } else { 1.4 },
            Move::Pan => if handed { 5.0 } else if rises { 0.8 } else { 2.4 },
            Move::Turn => if handed { 4.0 } else { 1.5 },
            Move::Roll => 0.4 + 1.3 * wild,
            Move::Burst => if rises { 2.6 * wild } else { 0.7 * wild },
            Move::Slice => 0.3 + 1.6 * wild,
            Move::Fall => if falls { 1.6 } else { 0.5 },
            Move::Flip => 1.3,
            Move::Focus => 0.3 + 5.0 * calm,
        };
        let gentle = matches!(m, Move::Focus | Move::Into | Move::OutOf | Move::Flip);
        // Not the same again so soon.
        let ago = done.iter().rev().take(3).position(|s| s.from > f64::MIN && s.cut.how == m);
        base * if gentle { 1.0 } else { 1.0 - 0.8 * calm } * ago.map_or(1.0, |k| [0.0, 0.25, 0.6][k])
    };
    let all: f32 = crate::cut::MOVES.iter().map(|m| weight(*m)).sum();
    let mut left = luck(0) * all;
    let how = crate::cut::MOVES.into_iter().find(|m| { left -= weight(*m); left < 0.0 }).unwrap_or(Move::Into);
    // Every singer has a side of the stage.
    let way = if handed {
        if part.singer % 2 == 1 { Vec2::X } else { -Vec2::X }
    } else {
        [Vec2::X, -Vec2::X, Vec2::X, Vec2::Y, -Vec2::Y][(luck(1) * 5.0) as usize % 5]
    };
    Cut {
        how,
        way,
        strength: (b.within.moves * (0.72 + 0.46 * energy)).clamp(0.0, 1.0),
        pace: 1.28 - 0.38 * energy,
        luck: i * 17 + b.seed,
    }
}

/// The ids of a list, as numbers. One from a newer version is left out.
pub fn numbers(ids: &[String]) -> Vec<usize> {
    ids.iter().filter(|id| STYLES.iter().any(|s| s.id == **id)).map(|id| index(id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cast::fitting;
    use crate::frame::{Moment, Reel};
    use crate::soul::Lean;
    use crate::{Director, Look};
    use lyra_core::settings::Pick;
    use lyra_core::{demo, parse, Settings, Theme, Track};

    /// Verses and choruses of four lines, three seconds each, and somebody else in the third verse.
    fn song() -> Song {
        let mut lrc = String::new();
        let mut at = 9.0;
        for part in 0..8 {
            for k in 0..4 {
                let line = if part % 2 == 1 {
                    ["paper boats on a silver river", "let them go where the water goes", "paper boats, paper boats", "float until the morning"][k].to_string()
                } else {
                    format!("{} {} {}", ["ba", "ce", "di", "fo"][k].repeat(part + 1), ["mu", "na", "pe", "ri"][k].repeat(2), "so")
                };
                lrc += &format!("[{:02}:{:05.2}]{line}\n", (at / 60.0) as u32, at % 60.0);
                at += 3.0;
            }
            lrc += &format!("[{:02}:{:05.2}]\n", (at / 60.0) as u32, at % 60.0);
            at += 0.6;
        }
        let mut lyrics = parse::parse_lrc(&lrc, "t").unwrap();
        lyrics.lines[16..20].iter_mut().for_each(|l| l.singer = 1);
        Song::new(&Track { title: "Paper Boats".into(), artist: "Lyra".into(), ..Default::default() }, &lyrics)
    }

    fn plan(song: &Song, within: &Within, home: &str, list: &[usize], seed: usize) -> Edit {
        Edit::plan(&Brief { song, vibe: &Vibe::default(), within, home: index(home), list, seed }, None, false)
    }

    #[test]
    fn verses_differ_and_the_chorus_comes_back() {
        let s = song();
        for seed in 0..60 {
            let e = plan(&s, &Within::default(), "butter", &[], seed);
            let on: Vec<&str> = e.styles().map(|s| STYLES[s].id).collect();
            assert_eq!(on.len(), 8, "{on:?}");
            assert_eq!(on[0], "butter");
            assert!(on[1] == on[3] && on[3] == on[5] && on[5] == on[7], "{on:?}");
            assert!(on.windows(2).all(|w| w[0] != w[1]));
            assert!(on[2] != on[4] && on[4] != on[6] && on[2] != on[0], "{on:?}");
            assert!(!on.contains(&"caption"));
            // The last word of a part has been sung, and the first of the next is hardly late.
            for w in e.shots.windows(2) {
                let (last, first) = (w[0].song.words.last().unwrap().start, w[1].song.words[0].start);
                assert!(w[1].from > last + 0.15 && w[1].from < first + 0.11 && w[1].from > first - 0.3);
            }
            // A new voice comes in from its own side.
            assert_eq!(e.shots[4].cut.way, Vec2::X);
            assert_eq!(e.shots[5].cut.way, -Vec2::X);
        }
        let all = |seed| plan(&s, &Within::default(), "butter", &[], seed).styles().collect::<Vec<_>>();
        assert_eq!(all(3), all(3));
        assert!((0..10).any(|seed| all(seed) != all(3)), "another day, another edit");
    }

    #[test]
    fn the_listener_decides_what_and_when() {
        let s = song();
        let within = Within::default();
        let ids = |e: &Edit| e.styles().map(|s| STYLES[s].id).collect::<Vec<_>>();
        assert_eq!(ids(&plan(&s, &Within { on: false, ..within.clone() }, "wall", &[], 1)), ["wall"]);
        assert_eq!(ids(&plan(&s, &within, "caption", &[], 1)), ["caption"]);
        // Only with another voice.
        let e = plan(&s, &Within { verses: false, ..within.clone() }, "wall", &[], 1);
        assert_eq!(e.shots.iter().map(|s| s.song.lines.len()).collect::<Vec<_>>(), [16, 4, 12]);
        // From a list.
        let list = numbers(&["rose".into(), "web".into(), "gone".into(), "silk".into()]);
        assert_eq!(list.len(), 3);
        let listed = Within { pick: Pick::Listed, ..within.clone() };
        for seed in 0..20 {
            let e = plan(&s, &listed, "wall", &list, seed);
            assert!(ids(&e)[1..].iter().all(|i| ["rose", "web", "silk"].contains(i)), "{:?}", ids(&e));
        }
        // With one there is nothing to change to but that.
        assert_eq!(ids(&plan(&s, &listed, "wall", &list[..1], 1))[..2], ["wall", "rose"]);
        assert_eq!(ids(&plan(&s, &listed, "rose", &list[..1], 1)), ["rose"]);
        assert!(plan(&Song::default(), &within, "wall", &[], 1).shots.is_empty());
    }

    #[test]
    fn what_has_been_played_stays() {
        let s = song();
        let within = Within::default();
        let vibe = Vibe::default();
        let brief = |home: &str, vibe| Brief { song: &s, vibe, within: &within, home: index(home), list: &[], seed: 5 };
        let first = Edit::plan(&brief("butter", &vibe), None, false);
        let on = |e: &Edit| e.styles().collect::<Vec<_>>();
        // In the third part word comes that it is a quiet song.
        let quiet = Vibe { energy: 0.12, joy: 0.3, ..Default::default() };
        let t = first.shots[2].from + 5.0;
        let later = Edit::plan(&brief("butter", &quiet), Some((&first, t)), false);
        assert_eq!(on(&later)[..4], on(&first)[..4]);
        assert!(later.agrees(&first, t) && on(&later) != on(&first));
        // Picked by hand, it is there at once, and nothing before it changes.
        let picked = Edit::plan(&brief("neon", &vibe), Some((&first, t)), true);
        assert_eq!(on(&picked)[..2], on(&first)[..2]);
        assert_eq!(STYLES[picked.shots[2].style].id, "neon");
        assert!(!picked.agrees(&first, t) && picked.agrees(&first, first.shots[1].from + 1.0));
        // Before the first word, the first part is the one that is played.
        let early = Edit::plan(&brief("neon", &vibe), Some((&first, 1.0)), true);
        assert_eq!(STYLES[early.shots[0].style].id, "neon");
    }

    #[test]
    fn there_is_always_something_to_see() {
        let s = song();
        for seed in 0..12 {
            let e = plan(&s, &Within::default(), "butter", &[], seed);
            let mut double = 0;
            for k in 0..4000 {
                let t = k as f64 * 0.03;
                let legs: Vec<Leg> = e.legs(t).into_iter().flatten().collect();
                assert!(!legs.is_empty(), "nothing at {t}");
                double += (legs.len() == 2) as usize;
                let (from, to, come) = e.change(t).unwrap();
                assert!(legs.iter().all(|l| l.shot.style == from || l.shot.style == to));
                assert!(legs.len() < 2 || come > 0.0 && come < 1.0, "{come} at {t}");
            }
            // Two styles are drawn at once only while there is a cut.
            assert!(double < 7 * 40, "{double}");
        }
        assert!(Edit::default().legs(3.0).iter().all(|l| l.is_none()) && Edit::default().style(1.0).is_none());
    }

    /// The picture behind goes along with the words, and never jumps. The light knows of every cut.
    #[test]
    fn whatever_is_behind_goes_along() {
        let s = song();
        let look = Look::new(&Settings::default(), Theme::default());
        let [a, b] = [3, 4].map(|seed| plan(&s, &Within::default(), "butter", &[], seed));
        let m = Moment { size: (1920.0, 1080.0), ..Default::default() };
        let far = |a: Lean, b: Lean| a.shift.distance(b.shift).max((a.close - b.close).abs());
        let mut most = 0.0f32;
        let mut before = Lean::default();
        for k in 0..10500 {
            let t = k as f64 * 0.01;
            let now = Director::lean(&[Reel { edit: &a, t, cut: None }], &look, &m);
            assert!(k == 0 || far(now, before) < 0.008, "{} at {t}", far(now, before));
            most = most.max(far(now, Lean::default()));
            before = now;
        }
        assert!(most > 0.04 && most < 0.25, "{most}");
        for shot in &a.shots[1..] {
            assert!(a.hit(shot.from) > 0.4 && a.hit(shot.from - 1.0) < 0.05 && a.hit(shot.from + 2.5) < 0.05);
        }
        // A cut that nobody planned begins where the old one was, and ends where the new one is.
        for n in 0..7 {
            let cut = Cut::by_hand(n, 0.6);
            let t = 40.0;
            let one = |edit| Director::lean(&[Reel { edit, t, cut: None }], &look, &m);
            let both = |x: f64| {
                let [was, is] = [(&a, true), (&b, false)].map(|(edit, leaves)| Reel { edit, t, cut: Some((cut, leaves, x)) });
                let [there, back] = [[was, is], [is, was]].map(|reels| Director::lean(&reels, &look, &m));
                assert!(far(there, back) < 1e-6);
                there
            };
            assert!(far(both(-cut.before()), one(&a)) < 1e-4 && far(both(cut.after()), one(&b)) < 1e-4);
        }
    }

    #[test]
    fn styles_go_with_the_song() {
        use lyra_core::Genre::*;
        let mean = |v: &Vibe| {
            let picks: Vec<usize> = (0..200).map(|seed| fitting(v, 0, seed)).collect();
            assert!(picks.iter().all(|p| *p != 0 && STYLES[*p].id != "caption"));
            picks.iter().map(|p| STYLES[*p].feel.0).sum::<f32>() / 200.0
        };
        let ballad = Vibe { energy: 0.2, joy: 0.5, genres: vec![Soul], ..Default::default() };
        let metal = Vibe { energy: 0.95, joy: 0.3, genres: vec![Metal], ..Default::default() };
        assert!(mean(&ballad) < 0.42 && mean(&metal) > 0.68, "{} {}", mean(&ballad), mean(&metal));
        let s = Song::new(&demo::track(), &demo::lyrics());
        let of = |vibe: &Vibe| Edit::plan(&Brief { song: &s, vibe, within: &Within::default(), home: 0, list: &[], seed: 2 }, None, false);
        assert!(of(&ballad).shots.iter().skip(1).all(|s| s.cut.pace > of(&metal).shots[1].cut.pace));
    }
}
