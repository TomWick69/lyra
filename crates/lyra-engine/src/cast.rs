//! Which style plays which part of a song: one that suits it, and for a moment another where the
//! words call for it. With a spider in them there is a web on the screen.

use crate::ease::hash;
use crate::edit::Brief;
use crate::styles::{StyleInfo, STYLES};
use lyra_core::breaks::words;
use lyra_core::parts::Part;
use lyra_core::settings::Pick;
use lyra_core::topics::{self, Mention};
use lyra_core::vibe::{self, pace};
use lyra_core::{Section, Song, Topic, Vibe};
use std::ops::Range;

/// Lines of a song that are played in one style.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub lines: Range<usize>,
    /// The part of the song that they are, or are in.
    pub part: usize,
    pub style: usize,
    /// How much is going on, from 0 to 1.
    pub level: f32,
    /// The words that called for the style, if any did.
    pub said: Option<String>,
    /// It is only there for these words, and not for the part.
    pub cue: bool,
}

/// What was on when a line began, which stays that way whatever comes to be known of the song.
pub(crate) struct Was {
    pub style: usize,
    /// How much was going on, if any of it has been seen.
    pub level: Option<f32>,
    pub said: Option<String>,
    pub cue: bool,
}

/// What a style has to suit.
struct Scene {
    /// How much is going on, and how glad it is, from 0 to 1.
    level: f32,
    joy: f32,
    /// What its own words are about, and what the title adds to that.
    about: Vec<(Topic, f32)>,
    title: Vec<(Topic, f32)>,
}

impl Scene {
    /// How much of a reason it is for a style, from 0 to 1.
    fn reason(&self, s: &StyleInfo) -> f32 {
        reason(s, &self.about).max(reason(s, &self.title))
    }
}

/// A style that somebody sees for less than this, in seconds, is only a flicker.
const GLANCE: f64 = 4.6;
/// A cue lasts no longer than this, however much there is of what it is about.
const LINGER: f64 = 9.0;
/// What is left of a part before and after a cue lasts at least this long.
const REST: f64 = 6.0;
/// Seconds from one cue to the next, and to the next in the same part.
const APART: [f64; 2] = [12.0, 32.0];
/// No more of a song than this is played in styles that its words have called for.
const SHARE: f64 = 0.28;
/// How many there may be of one style, and of one that is no picture but only fits the words.
const OFTEN: [usize; 2] = [4, 2];

/// A part of which less than this is about something is not about it, though a line may be.
const BARELY: f32 = 0.2;

/// How a part feels, and what it is about.
fn scenes(b: &Brief, parts: &[Part], mentions: &[Mention]) -> Vec<Scene> {
    let usual = pace(b.song, 0..b.song.lines.len()).max(0.1);
    let moods = vibe::apart(b.song, parts.iter().map(|p| p.lines.clone()));
    let scene = |(p, mood): (&Part, (f32, f32))| {
        let (kind, glad) = match p.kind {
            Section::Chorus => (0.15, 0.04),
            Section::Lead => (0.04, 0.0),
            Section::Bridge => (-0.1, 0.0),
            Section::Intro | Section::Outro => (-0.14, 0.0),
            _ => (-0.06, 0.0),
        };
        let quick = (pace(b.song, p.lines.clone()) / usual - 1.0).clamp(-0.6, 0.8);
        // The title belongs to the chorus. Elsewhere it is only one thing among others, and so
        // is what no more than the album says.
        let much = |w: f32| if p.kind == Section::Chorus && w > 0.75 { 0.9 } else { 0.3 };
        Scene {
            // A quiet song has a quiet chorus.
            level: (b.vibe.energy + kind * (0.55 + 0.6 * b.vibe.energy) + mood.0 + quick * 0.12).clamp(0.05, 1.0),
            joy: (b.vibe.joy + glad + mood.1).clamp(0.0, 1.0),
            about: topics::share(mentions, p.lines.clone()).into_iter().map(|(t, w)| (t, ((w - BARELY) / (1.0 - BARELY)).max(0.0))).collect(),
            title: b.vibe.about.iter().map(|(t, w)| (*t, w * much(*w))).collect(),
        }
    };
    parts.iter().zip(moods).map(scene).collect()
}

/// How plainly a style shows something, from 0 to 1.
fn shows(s: &StyleInfo, topic: Topic) -> f32 {
    s.shows.iter().find(|t| t.0 == topic).map_or(0.0, |t| t.1)
}

/// How much of a reason there is for a style in what a song is about.
fn reason(s: &StyleInfo, about: &[(Topic, f32)]) -> f32 {
    about.iter().map(|(t, w)| w * shows(s, *t)).fold(0.0, f32::max)
}

/// How far a style is from so much going on. None is quite as quiet or as loud as a song can be.
fn off(s: &StyleInfo, level: f32) -> f32 {
    (s.feel.0 - level.clamp(0.24, 0.88)).abs()
}

/// How well a style goes with a song, at so much going on in it, and so much reason for it.
fn suits(v: &Vibe, s: &StyleInfo, level: f32, joy: f32, reason: f32) -> f32 {
    let genre = v.genres.iter().take(3).position(|g| s.suits.contains(g)).map_or(0.0, |k| 0.3 - 0.08 * k as f32);
    let off = off(s, level);
    genre - 1.5 * off - 2.0 * (off - 0.22).max(0.0) - 0.6 * (s.feel.1 - joy).abs() + 1.05 * reason
}

/// How odd a style is that is a picture of something, where nothing of the kind is sung: money
/// on the screen wants a word of money.
fn odd(s: &StyleInfo, reason: f32) -> f32 {
    0.6 * s.odd * (1.0 - 1.6 * reason).max(0.0)
}

/// Anything odder than this is out of the question.
const ODD: f32 = 0.24;

fn all() -> impl Iterator<Item = usize> {
    (0..STYLES.len()).filter(|&i| STYLES[i].id != "caption")
}

/// The style for a song as a whole, other than the one that is on.
pub fn fitting(v: &Vibe, now: usize, seed: usize) -> usize {
    let worth = |i: usize| {
        let (s, reason) = (&STYLES[i], reason(&STYLES[i], &v.about));
        suits(v, s, v.energy, v.joy, reason) - odd(s, reason) + 0.16 * hash(seed, 890 + i)
    };
    let fine = |i: &usize| *i != now && odd(&STYLES[*i], reason(&STYLES[*i], &v.about)) < ODD;
    all().filter(fine).max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(now)
}

/// Which lines are played in which style, in order. For the first of them it is known what was on.
pub(crate) fn pieces(b: &Brief, parts: &[Part], was: &[Was]) -> Vec<Piece> {
    let mentions = topics::mentions(b.song);
    let scenes = scenes(b, parts, &mentions);
    let listed: Vec<usize> = b.list.iter().copied().filter(|i| *i < STYLES.len()).collect();
    let from = if b.within.pick == Pick::Listed && !listed.is_empty() { listed } else { all().collect() };
    // A part that has begun goes on in the style that it had last, but for a cue.
    let last = |p: &Part| p.lines.clone().rev().filter_map(|l| was.get(l)).find(|w| !w.cue).map(|w| w.style);
    let fixed: Vec<Option<usize>> = parts.iter().map(last).collect();
    let mut styles = cast(b, parts, &scenes, &from, &fixed);
    let mut called = Vec::new();
    if b.within.words {
        called = cues(b, parts, &scenes, &from, &styles, &mentions, was);
        if honour(b, parts, &scenes, &from, &fixed, &called, &mut styles) {
            called = cues(b, parts, &scenes, &from, &styles, &mentions, was);
        }
    }
    let mut out: Vec<Piece> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let level = scenes[i].level;
        let own = Piece { lines: 0..0, part: i, style: styles[i], level, said: why(b, &scenes[i], &STYLES[styles[i]], &mentions, p.lines.clone()), cue: false };
        for l in p.lines.clone() {
            let now = match was.get(l) {
                Some(w) => Piece { style: w.style, level: w.level.unwrap_or(level), said: w.said.clone(), cue: w.cue, ..own.clone() },
                None => called.iter().find(|c| c.lines.contains(&l)).unwrap_or(&own).clone(),
            };
            match out.last_mut().filter(|o| (o.part, o.style, o.cue) == (i, now.style, now.cue)) {
                Some(o) => o.lines.end = l + 1,
                None => out.push(Piece { lines: l..l + 1, ..now }),
            }
        }
    }
    out
}

/// What was said that a part has its style for: in it, or else in the title or the album's.
fn why(b: &Brief, scene: &Scene, s: &StyleInfo, mentions: &[Mention], lines: Range<usize>) -> Option<String> {
    let sure = |m: &&Mention| m.weight * shows(s, m.topic);
    let best = mentions.iter().filter(|m| lines.contains(&m.line) && sure(m) > 0.55).max_by(|x, y| sure(x).total_cmp(&sure(y)).then(y.line.cmp(&x.line)));
    if let Some(m) = best.filter(|_| reason(s, &scene.about) > 0.1) {
        return Some(spoken(b.song, m));
    }
    let much = |t: &&(Topic, f32)| t.1 * shows(s, t.0);
    let topic = b.vibe.about.iter().filter(|t| much(t) > 0.5).max_by(|x, y| much(x).total_cmp(&much(y)))?.0;
    let texts = [lyra_core::matcher::clean_title(&b.song.title), b.song.title.clone(), b.song.album.clone()];
    let text = texts.into_iter().find(|text| topics::of(text).iter().any(|t| t.0 == topic && t.1 > 0.5))?;
    // Albums have long names, "(Soundtrack From and Inspired by the Motion Picture)".
    Some(text.split(['(', '[']).find(|t| !t.trim().is_empty())?.trim().to_string())
}

/// The words of a mention, without what stands around them.
fn spoken(song: &Song, m: &Mention) -> String {
    let text: Vec<&str> = song.words[m.words.clone()].iter().map(|w| w.text.as_str()).collect();
    let bare = |c: char| c.is_ascii_punctuation() || "“”‘’…、。！？「」".contains(c);
    text.join(" ").trim_matches(bare).to_string()
}

/// Which style plays which part.
fn cast(b: &Brief, parts: &[Part], scenes: &[Scene], from: &[usize], fixed: &[Option<usize>]) -> Vec<usize> {
    let n = parts.len();
    // The second of two that follow each other is another one.
    let mut second = vec![false; n];
    (1..n).for_each(|i| second[i] = parts[i].tune == parts[i - 1].tune && !second[i - 1]);
    let same = |i: usize, k: usize| parts[i].tune == parts[k].tune && second[i] == second[k];
    let chorus = |i: usize| parts[i].kind == Section::Chorus;
    // What the listener has chosen is not odd to them.
    let odd = |i: usize, s: usize| if s == b.home || b.within.pick != Pick::Fit { 0.0 } else { odd(&STYLES[s], scenes[i].reason(&STYLES[s])) };
    let fit = |i: usize, s: usize| match b.within.pick {
        Pick::Any => 0.0,
        _ => suits(b.vibe, &STYLES[s], scenes[i].level, scenes[i].joy, scenes[i].reason(&STYLES[s])) - odd(i, s),
    };
    let best = |i: usize, may: &[usize]| may.iter().map(|s| fit(i, *s)).fold(f32::MIN, f32::max);
    let near = if b.within.pick == Pick::Listed { 0.6 } else { 0.3 };
    // Every song begins in the style that is set. When that beginning comes back, it does so in
    // one that suits it, and so does a chorus with which a song begins.
    let first = fixed[0].unwrap_or(b.home);
    let early = n > 1 && (1..n).any(|k| same(0, k)) && (chorus(0) || fit(0, first) < best(0, from) - near);
    let mut out = fixed.to_vec();
    out[0] = Some(first);
    // The chorus is what everybody waits for, so it has the first choice.
    let order: Vec<usize> = (0..n).filter(|i| chorus(*i)).chain((0..n).filter(|i| !chorus(*i))).collect();
    for i in order {
        if out[i].is_some() {
            continue;
        }
        let beside: Vec<usize> = [i.checked_sub(1), Some(i + 1)].into_iter().flatten().filter_map(|k| *out.get(k)?).collect();
        // Those that have a style, but for what comes back of it.
        let others = |s: usize| (0..n).filter(move |k| !(early && *k == 0) && !same(i, *k)).filter(|k| out[*k] == Some(s)).collect::<Vec<_>>();
        // What comes back comes back in the style that it had last.
        let known = (0..i).rev().chain(i + 1..n).filter(|k| !(early && *k == 0) && same(i, *k)).find_map(|k| out[k]);
        if let Some(s) = known.filter(|s| !beside.contains(s)) {
            out[i] = Some(s);
            continue;
        }
        let may: Vec<usize> = from.iter().copied().filter(|s| !beside.contains(s) && odd(i, *s) < ODD).collect();
        let best = best(i, &may);
        // Between those that suit it about as well there is a choice, first of all one that has not
        // been on yet, but never one that does not suit it.
        let worth = |s: usize| {
            let others = others(s);
            let mut tunes: Vec<usize> = others.iter().map(|k| parts[*k].tune).collect();
            tunes.dedup();
            // The chorus keeps its style for itself.
            let taken = others.iter().any(|k| chorus(*k)) as u8 as f32;
            let home = (s == b.home && !chorus(i)) as u8 as f32;
            let alike = beside.iter().any(|o| STYLES[*o].group == STYLES[s].group) as u8 as f32;
            let luck = hash(b.seed * 131 + i * 7 + b.song.words.len(), 860 + s);
            fit(i, s) + 0.16 * luck - 0.3 * tunes.len().min(2) as f32 - 0.4 * taken + 0.1 * home - 0.07 * alike
        };
        let style = may.iter().copied().filter(|s| fit(i, *s) >= best - near).max_by(|x, y| worth(*x).total_cmp(&worth(*y)));
        out[i] = style.or(known).or(Some(b.home));
    }
    out.into_iter().map(|s| s.unwrap_or(b.home)).collect()
}

/// What the title or the album is about is to be seen at least once: in a song from a film with
/// Spider-Man in it, some part is played on a web. Says whether there was one to give to it.
fn honour(b: &Brief, parts: &[Part], scenes: &[Scene], from: &[usize], fixed: &[Option<usize>], cues: &[Piece], styles: &mut [usize]) -> bool {
    let mut any = false;
    for (topic, much) in b.vibe.about.iter().filter(|t| t.1 > 0.55) {
        let plain = |s: usize| shows(&STYLES[s], *topic) > 0.94;
        if styles.iter().chain(cues.iter().map(|c| &c.style)).any(|s| plain(*s)) {
            continue;
        }
        // Where only the album says so, a screen full of messages would puzzle everybody.
        let may = from.iter().copied().filter(|s| plain(*s) && (!STYLES[*s].on_something() || *much > 0.75));
        let far = |s: usize| off(&STYLES[s], b.vibe.energy);
        let Some(style) = may.min_by(|x, y| far(*x).total_cmp(&far(*y))) else { continue };
        // Where it costs the least, and never the beginning or what comes back.
        let once = |i: usize| parts.iter().filter(|p| p.tune == parts[i].tune).count() == 1;
        let loss = |i: usize| {
            let suits = |s: usize| suits(b.vibe, &STYLES[s], scenes[i].level, scenes[i].joy, 0.0);
            suits(styles[i]) - suits(style)
        };
        let open = (1..parts.len()).filter(|&i| fixed[i].is_none() && once(i) && off(&STYLES[style], scenes[i].level) < 0.5);
        if let Some(i) = open.min_by(|x, y| loss(*x).total_cmp(&loss(*y))) {
            styles[i] = style;
            any = true;
        }
    }
    any
}

/// The moments in which words call for a style of their own, those that have begun among them.
fn cues(b: &Brief, parts: &[Part], scenes: &[Scene], from: &[usize], styles: &[usize], mentions: &[Mention], was: &[Was]) -> Vec<Piece> {
    let lines = &b.song.lines;
    let start = |l: usize| lines[l].start;
    // When a line has been over for a moment, or the next begins.
    let over = |l: usize| lines.get(l + 1).map_or(lines[l].end + 1.5, |n| n.start.min(lines[l].end + 1.5));
    let long = |at: &Range<usize>| over(at.end - 1) - start(at.start);
    // What a line calls for, and how loudly: louder if it is in the title as well.
    let calls = |part: usize, l: usize| -> Option<(usize, f32, &Mention)> {
        let level = scenes[part].level;
        let pairs = mentions.iter().filter(|m| m.line == l).flat_map(|m| from.iter().map(move |s| (*s, shows(&STYLES[*s], m.topic), m)));
        // A picture of what is sung may well be quiet in a loud song. Whispering and shouting have
        // to fit, and are nothing special where the song has that style anyway.
        let fits = |(s, plain, m): &(usize, f32, &Mention)| m.weight * plain >= 0.8 && (*plain >= 1.0 || off(&STYLES[*s], level) < 0.36 && !styles.contains(s));
        let loud = |(s, plain, m): (usize, f32, &'_ Mention)| m.weight * plain + 0.5 * reason(&STYLES[s], &b.vibe.about);
        let best = pairs.filter(fits).max_by(|x, y| loud(*x).total_cmp(&loud(*y)).then(off(&STYLES[y.0], level).total_cmp(&off(&STYLES[x.0], level))))?;
        Some((best.0, loud(best), best.2))
    };
    // Those that have begun.
    let mut out: Vec<Piece> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        for (l, w) in p.lines.clone().filter_map(|l| Some((l, was.get(l)?))).filter(|w| w.1.cue) {
            match out.last_mut().filter(|o| (o.part, o.style, o.lines.end) == (i, w.style, l)) {
                Some(o) => o.lines.end = l + 1,
                None => out.push(Piece { lines: l..l + 1, part: i, style: w.style, level: scenes[i].level, said: w.said.clone(), cue: true }),
            }
        }
    }
    let begun = |at: &Range<usize>, style: usize| was.iter().take(at.end).skip(at.start).any(|w| w.cue && w.style == style);
    // Each with how loud it is, and the line that calls for it: the same line always brings the same.
    let mut found: Vec<(Piece, f32, Vec<String>)> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        // What has its style for its words, or for the title, needs no other for one of them.
        if STYLES[styles[i]].odd > 0.0 && scenes[i].reason(&STYLES[styles[i]]) > 0.2 {
            continue;
        }
        let mut told = (0..0, 0);
        for l in p.lines.clone() {
            let Some((style, much, m)) = calls(i, l).filter(|c| c.0 != styles[i]) else { continue };
            // Said again while it is on.
            if told.0.contains(&l) && told.1 == style {
                continue;
            }
            let mut at = l..l + 1;
            let goes_on = |at: &Range<usize>| long(&(at.start..at.end + 1)) < LINGER && calls(i, at.end).is_some_and(|c| c.0 == style);
            while at.end < p.lines.end && (long(&at) < GLANCE || goes_on(&at)) {
                at.end += 1;
            }
            // At the end of a part it begins a little sooner.
            while at.start > p.lines.start && long(&at) < GLANCE {
                at.start -= 1;
            }
            told = (at.clone(), style);
            if start(at.start) - start(p.lines.start) < REST {
                at.start = p.lines.start;
            }
            if at.end < p.lines.end && over(p.lines.end - 1) - start(at.end) < REST {
                at.end = p.lines.end;
            }
            // It is there for a moment, not for all of a long part.
            let whole = at == p.lines && long(&at) > 16.0;
            // The song begins in its own style, and what is on before or after it does not come.
            let before = at.start == p.lines.start && (i == 0 || styles[i - 1] == style);
            let after = at.end == p.lines.end && styles.get(i + 1) == Some(&style);
            // What did not come when it was time does not come late.
            let missed = at.start < was.len() && !begun(&at, style);
            if !whole && !before && !after && !missed && long(&at) >= GLANCE * 0.8 {
                let piece = Piece { lines: at, part: i, style, level: scenes[i].level, said: Some(spoken(b.song, m)), cue: true };
                found.push((piece, much, words(&b.song.line_text(l))));
            }
        }
    }
    // The loudest first, then whichever comes first.
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|x, y| found[*y].1.total_cmp(&found[*x].1).then(x.cmp(y)));
    let sung: f64 = lines.iter().map(|l| l.end - l.start).sum();
    let mut done: Vec<(usize, &Vec<String>)> = Vec::new();
    // The styles of those that have had their turn.
    let mut had: Vec<usize> = Vec::new();
    for i in order {
        let key = (found[i].0.style, &found[i].2);
        // A song with money in every line has it on the screen a few times, not all the time.
        let often = OFTEN[STYLES[key.0].shows.iter().all(|s| s.1 < 1.0) as usize];
        if done.contains(&key) || had.iter().filter(|s| **s == key.0).count() * 2 >= often {
            continue;
        }
        done.push(key);
        for (piece, ..) in found.iter().filter(|f| (f.0.style, &f.2) == key) {
            let clear = |o: &Piece| {
                let (first, then) = if o.lines.start < piece.lines.start { (o, piece) } else { (piece, o) };
                start(then.lines.start) - over(first.lines.end - 1).min(start(then.lines.start)) > APART[(o.part == piece.part) as usize]
            };
            let there = out.iter().filter(|p| p.style == key.0).count();
            let much = out.iter().chain([piece]).map(|p| long(&p.lines)).sum::<f64>();
            if piece.lines.start < was.len() {
                had.push(key.0);
            } else if out.len() < 6 && there < often && out.iter().all(clear) && much < sung * SHARE {
                had.push(key.0);
                out.push(piece.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Edit;
    use crate::styles::index;
    use lyra_core::parse::parse_lrc;
    use lyra_core::settings::Within;
    use lyra_core::Genre;
    use lyra_core::Track;

    /// Verses and choruses of six lines, three seconds each. What is given takes the place of a
    /// line: the number of the part, and of the line in it.
    fn song(title: &str, instead: &[(usize, usize, &str)]) -> Song {
        let mut lrc = String::new();
        for part in 0..8 {
            for k in 0..6 {
                let own = instead.iter().find(|i| (i.0, i.1) == (part, k)).map(|i| i.2.to_string());
                let line = own.unwrap_or_else(|| match part % 2 {
                    1 => ["here it comes again", "all that I ever knew", "here it comes, here it comes", "and it was never you", "say it one more time", "all that I ever knew"][k].to_string(),
                    _ => format!("{} {} {}", ["ba", "ce", "di", "fo", "gu", "ke"][k].repeat(part + 1), ["mu", "na", "pe", "ri", "so", "tu"][k].repeat(2), "so"),
                });
                let at = 5.0 + part as f64 * 18.6 + k as f64 * 3.0;
                lrc += &format!("[{:02}:{:05.2}]{line}\n", (at / 60.0) as u32, at % 60.0);
            }
            let at = 5.0 + part as f64 * 18.6 + 18.0;
            lrc += &format!("[{:02}:{:05.2}]\n", (at / 60.0) as u32, at % 60.0);
        }
        Song::new(&Track { title: title.into(), artist: "Lyra".into(), ..Default::default() }, &parse_lrc(&lrc, "t").unwrap())
    }

    /// The style, the seconds it is on, and what it is there for.
    fn plan(song: &Song, vibe: &Vibe, within: &Within, list: &[usize], seed: usize) -> Vec<(&'static str, f64, f64, Option<String>)> {
        let e = Edit::plan(&Brief { song, vibe, within, home: 0, list, seed }, None, false);
        let lines = |s: &Song| (s.lines[0].start, s.lines[s.lines.len() - 1].end);
        e.shots.iter().map(|s| (STYLES[s.style].id, lines(&s.song).0, lines(&s.song).1, s.said.clone())).collect()
    }

    #[test]
    fn a_spider_brings_its_web_for_a_moment() {
        // Twice in a chorus, where every one of them has it, and once in the third verse.
        let web = [1, 3, 5, 7].map(|p| (p, 2, "walking into spiderwebs"));
        let s = song("Here", &[web.as_slice(), &[(4, 3, "he is the itsy bitsy spider")]].concat());
        let vibe = Vibe::of(&s, None);
        for seed in 0..40 {
            let on = plan(&s, &vibe, &Within::default(), &[], seed);
            let webs: Vec<_> = on.iter().filter(|s| s.0 == "web").collect();
            // From the start of the line that says it, for a bit, and then back.
            for w in &webs {
                assert!((4.5..10.0).contains(&(w.2 - w.1)), "{w:?}");
                let at = on.iter().position(|o| o == *w).unwrap();
                assert!(at > 0 && on[at - 1].0 == on[at + 1].0, "{on:?}");
            }
            assert_eq!(webs.len(), 4, "{on:?}");
            assert!(webs.iter().all(|w| w.3.as_deref() == Some("spiderwebs") && ((w.1 - 5.0) % 18.6 - 6.0).abs() < 0.01), "{webs:?}");
            assert!(on.iter().all(|s| s.2 - s.1 > 4.0), "{on:?}");
            // Only if that is wanted, and only with what there is to choose from.
            assert!(plan(&s, &vibe, &Within { words: false, ..Default::default() }, &[], seed).iter().all(|s| s.0 != "web"));
            let listed = Within { pick: Pick::Listed, ..Default::default() };
            assert!(plan(&s, &vibe, &listed, &[index("silk"), index("neon"), index("wall")], seed).iter().all(|s| s.0 != "web"));
            assert!(plan(&s, &vibe, &listed, &[index("silk"), index("web"), index("wall")], seed).iter().any(|s| s.0 == "web"));
        }
        // With nothing but the words to change it, too.
        let only = Within { verses: false, singers: false, ..Default::default() };
        let on = plan(&s, &vibe, &only, &[], 1);
        assert!(on.len() > 4 && on.iter().step_by(2).all(|s| s.0 == "butter") && on.iter().skip(1).step_by(2).all(|s| s.0 == "web"), "{on:?}");
    }

    #[test]
    fn nothing_that_has_been_on_changes() {
        // What is said comes with the first line of a part, in the middle of one, and with its last.
        let s = song("Here", &[(2, 0, "walking into spiderwebs"), (4, 3, "counting stars above the house"), (6, 2, "money on the floor"), (6, 5, "pick up the phone")]);
        let vibe = Vibe::of(&s, None);
        // Word of what kind of song it is may come at any time.
        let others = [Vibe { energy: 0.2, joy: 0.2, genres: vec![Genre::Folk], ..vibe.clone() }, Vibe { energy: 0.9, joy: 0.6, genres: vec![Genre::Metal], ..vibe.clone() }];
        let within = Within::default();
        let looks = |e: &Edit| e.shots.iter().map(|s| (s.style, s.from, s.said.clone(), s.level, s.cut.how, s.cut.pace)).collect::<Vec<_>>();
        for seed in 0..6 {
            let brief = |vibe| Brief { song: &s, vibe, within: &within, home: 0, list: &[], seed };
            let first = Edit::plan(&brief(&vibe), None, false);
            assert!(first.shots.iter().filter(|s| s.cue).count() > 1 && first.shots.iter().any(|w| w.cue && w.said.as_deref() == Some("spiderwebs")));
            for t in (0..312).map(|t| t as f64 * 0.5) {
                assert_eq!(looks(&Edit::plan(&brief(&vibe), Some((&first, t)), false)), looks(&first), "{t}");
                for other in &others {
                    let later = Edit::plan(&brief(other), Some((&first, t)), false);
                    for x in (0..=t as usize * 4).map(|x| x as f64 * 0.25).chain([t]) {
                        assert_eq!(later.style(x), first.style(x), "at {x} of {t}");
                    }
                    assert!(later.agrees(&first, t));
                    let ((was, now, x), (_, is, y)) = (first.around(t).unwrap(), later.around(t).unwrap());
                    // The cut that is on goes on, and so does the camera. The first words have not come at 4.4.
                    assert!(t < 4.5 || x > now.cut.after() || (now.cut.how, now.cut.pace, x) == (is.cut.how, is.cut.pace, y), "{t}: {} {}", was.style, now.style);
                    assert!(t < 4.5 || first.shots[first.at(t)].level == later.shots[later.at(t)].level, "{t}");
                    // Whoever is in the web when word comes has all of it.
                    if let Some(i) = Some(first.at(t)).filter(|i| first.shots[*i].cue) {
                        assert_eq!(later.shots[later.at(t)].song.lines.len(), first.shots[i].song.lines.len());
                        assert!(later.shots[later.at(t)].cue && later.shots[later.at(t) + 1].from == first.shots[i + 1].from);
                    }
                }
            }
            // And if it comes before the second part, it is as if everybody had known all along.
            for other in &others {
                let known = Edit::plan(&brief(other), None, false);
                assert_eq!(Edit::plan(&brief(other), Some((&first, 9.0)), false).styles().collect::<Vec<_>>(), known.styles().collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn nothing_odd_without_a_word_of_it() {
        use Genre::*;
        let s = song("Here", &[]);
        for genres in [vec![], vec![HipHop], vec![Pop], vec![Rock, Metal], vec![Electronic], vec![Latin, Pop], vec![KPop], vec![Country], vec![Folk]] {
            for (energy, joy) in [(0.2, 0.3), (0.35, 0.6), (0.5, 0.5), (0.65, 0.3), (0.8, 0.7), (0.95, 0.45)] {
                let vibe = Vibe { energy, joy, genres: genres.clone(), ..Default::default() };
                for seed in 0..25 {
                    for (style, ..) in plan(&s, &vibe, &Within::default(), &[], seed) {
                        assert!(STYLES[index(style)].odd < 0.45, "{style} in {vibe:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn no_style_clashes_with_the_song() {
        use Genre::*;
        let s = song("Here", &[]);
        let level = |vibe: &Vibe| {
            let all: Vec<usize> = (0..40).flat_map(|seed| plan(&s, vibe, &Within::default(), &[], seed).into_iter().skip(1).map(|s| index(s.0)).collect::<Vec<_>>()).collect();
            let feel = |f: fn(f32, f32) -> f32| all.iter().map(|s| STYLES[*s].feel.0).reduce(f).unwrap();
            (feel(f32::min), feel(f32::max))
        };
        let quiet = level(&Vibe { energy: 0.18, joy: 0.4, genres: vec![Soul, Folk], ..Default::default() });
        let loud = level(&Vibe { energy: 0.92, joy: 0.45, genres: vec![Metal, Rock], ..Default::default() });
        assert!(quiet.1 < 0.56 && loud.0 > 0.6, "{quiet:?} {loud:?}");
    }

    #[test]
    fn the_title_is_played_as_what_it_says() {
        // A quiet song about roses has them in its chorus.
        let s = song("Roses", &[1, 3, 5, 7].map(|p| (p, 0, "roses for you")));
        let vibe = Vibe { energy: 0.3, ..Vibe::of(&s, None) };
        let on = plan(&s, &vibe, &Within::default(), &[], 3);
        assert_eq!(on.iter().filter(|s| s.0 == "rose" && s.3.as_deref() == Some("roses")).count(), 4, "{on:?}");
        // One from a film with Spider-Man in it has a web somewhere, though nobody sings of one.
        let mut s = song("Here", &[]);
        s.album = "Spider-Man: Into the Spider-Verse (Soundtrack)".into();
        let vibe = Vibe::of(&s, None);
        for seed in 0..20 {
            let on = plan(&s, &vibe, &Within::default(), &[], seed);
            let webs: Vec<_> = on.iter().filter(|s| s.0 == "web").collect();
            assert!(webs.len() == 1 && on[0].0 != "web" && webs[0].3.as_deref() == Some("Spider-Man: Into the Spider-Verse"), "{on:?}");
        }
    }

    #[test]
    fn money_in_every_line_is_not_there_all_the_time() {
        let all: Vec<(usize, usize, &str)> = (0..8).step_by(2).flat_map(|p| (0..6).map(move |k| (p, k, ["money on the table tonight", "dollars all over the floor", "cash in my pocket"][k % 3]))).collect();
        // Quiet and sad, so that it is not picked for a whole part.
        let s = song("Here", &all);
        for seed in 0..30 {
            let vibe = Vibe { energy: 0.2, joy: 0.2, genres: vec![Genre::Folk], ..Vibe::of(&s, None) };
            let on = plan(&s, &vibe, &Within::default(), &[], seed);
            assert!(on.iter().filter(|s| s.0 == "money").count() <= 4, "{on:?}");
            assert!(on.windows(2).all(|w| w[0].0 != w[1].0) && on.iter().all(|s| s.2 - s.1 > 4.0), "{on:?}");
        }
    }
}
