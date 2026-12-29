//! The parts of a song: where a verse or a chorus begins, and where somebody else takes over.
//!
//! Many sources mark them, by blank lines, headings or names. Where none does, they show in
//! the lines that come back and in the silences between them (see `breaks`).

use crate::breaks::{alike, words};
use crate::matcher::normalize;
use crate::model::{Line, Section};
use crate::prepare::{Song, SongLine};
use std::ops::Range;

/// "[Chorus: Somebody]" or "Verse 2": what a part is called, and who sings it if it says so.
pub fn heading(text: &str) -> Option<(Section, String)> {
    const NAMES: [(Section, &str); 7] = [
        (Section::Intro, "|intro|introduction|opening|prelude|entrada|前奏|"),
        (Section::Verse, "|verse|vers|verso|couplet|strophe|strofa|estrofa|rap|主歌|"),
        (Section::Lead, "|pre chorus|prechorus|pre refrain|pre hook|pre coro|pre estribillo|build|build up|buildup|导歌|導歌|"),
        (Section::Chorus, "|chorus|hook|refrain|coro|estribillo|refrao|ritornello|drop|post chorus|final chorus|last chorus|double chorus|repeat chorus|副歌|"),
        (Section::Bridge, "|bridge|puente|ponte|pont|middle|middle eight|breakdown|桥段|橋段|"),
        (Section::Outro, "|outro|ending|coda|final|尾奏|"),
        (Section::Any, "|interlude|instrumental|instrumental break|instrumental interlude|break|solo|guitar solo|music|musical interlude|spoken|间奏|間奏|"),
    ];
    let text = text.trim();
    let inside = [('[', ']'), ('(', ')'), ('（', '）'), ('【', '】')].iter().find_map(|(a, b)| text.strip_prefix(*a)?.strip_suffix(*b));
    if text.chars().count() > 90 || inside.is_some_and(|t| t.contains([']', ')'])) {
        return None;
    }
    let (name, who) = inside.unwrap_or(text).split_once([':', '：']).unwrap_or((inside.unwrap_or(text), ""));
    // "Pre-Chorus 2", "chorus x2", "VERSE II".
    let counts = |w: &str| {
        let bare = w.trim_matches('x');
        !bare.is_empty() && bare.chars().all(|c| c.is_ascii_digit()) || matches!(w, "i" | "ii" | "iii" | "iv" | "v")
    };
    let words = normalize(name);
    let plain: Vec<&str> = words.split(' ').filter(|w| !counts(w)).collect();
    let name = plain.join(" ");
    if name.is_empty() {
        return None;
    }
    let section = NAMES.iter().find(|n| n.1.contains(&format!("|{name}|")))?.0;
    // Without brackets it could also be sung, so it has to look the part.
    let alone = || plain.len() < words.split(' ').count() || text.ends_with([':', '：']) || matches!(name.as_str(), "chorus" | "verse" | "pre chorus" | "主歌" | "副歌");
    (inside.is_some() || who.trim().is_empty() && alone()).then(|| (section, who.trim().to_string()))
}

/// "女：" or "Both:" in front of a line: who sings from there on, and what is left of it.
fn voice(text: &str) -> Option<(&str, &str)> {
    const VOICES: &str = "|男|女|合|男女|女男|合唱|齐|齊|众|眾|both|all|male|female|man|woman|boy|girl|duet|together|m|f|d|v1|v2|v3|v4|";
    let (who, rest) = text.split_once([':', '：'])?;
    let who = who.trim_matches(|c: char| c.is_whitespace() || "([（【)]）】".contains(c));
    (!who.is_empty() && VOICES.contains(&format!("|{}|", who.to_lowercase()))).then_some((who, rest.trim_start()))
}

/// Takes headings and voices out of the lines, and notes on the lines after them what they said.
pub fn mark(lines: &mut Vec<Line>) {
    let mut names: Vec<String> = Vec::new();
    let mut known = false;
    let mut opens = None;
    let mut singer = 0;
    let mut sung = false;
    lines.retain_mut(|line| {
        let text = line.text();
        let mut from = |who: &str| {
            known = true;
            // Whoever sang before the first name was somebody else.
            if names.is_empty() && sung {
                names.push(String::new());
            }
            let who = normalize(who);
            let at = names.iter().position(|n| *n == who).unwrap_or_else(|| {
                names.push(who);
                names.len() - 1
            });
            singer = at.min(u8::MAX as usize) as u8;
        };
        if let Some((section, who)) = heading(&text) {
            opens = Some(section);
            if !who.is_empty() {
                from(&who);
            }
            return false;
        }
        // "[Hook] It goes" says what it is and goes right on.
        let glued = text.find(']').filter(|_| text.starts_with('[')).and_then(|i| Some((heading(&text[..=i])?, text[i + 1..].trim_start())));
        let spoken = voice(&text).map(|(who, rest)| (who.to_string(), rest));
        if let Some((who, rest)) = glued.map(|((section, who), rest)| {
            opens = Some(section);
            (who, rest)
        }).or(spoken) {
            if !who.is_empty() {
                from(&who);
            }
            let mut drop = text.chars().count() - rest.chars().count();
            while let Some(w) = line.words.first_mut().filter(|_| drop > 0) {
                let n = w.text.chars().count();
                if n > drop {
                    w.text = w.text.chars().skip(drop).collect();
                    break;
                }
                drop = drop.saturating_sub(n + w.space_after as usize);
                line.words.remove(0);
            }
            if line.words.is_empty() {
                return false;
            }
        }
        if known {
            line.singer = singer;
            line.other_voice = singer % 2 == 1;
        }
        line.opens = opens.take().or(line.opens);
        sung = true;
        true
    });
}

/// What is known of a song that helps to find its parts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hints {
    pub bpm: Option<f32>,
    /// When a chorus begins and ends, in seconds.
    pub chorus: Option<(f64, f64)>,
}

impl Hints {
    /// How long a bar is. A tempo may be counted at half or twice of what it is, but then so
    /// are the bars.
    pub fn bar(&self) -> Option<f32> {
        let mut bpm = self.bpm.filter(|b| (30.0..=300.0).contains(b))?;
        while bpm < 75.0 {
            bpm *= 2.0;
        }
        while bpm >= 150.0 {
            bpm /= 2.0;
        }
        Some(240.0 / bpm)
    }
}

/// What another part of a song begins with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct By {
    pub verses: bool,
    pub singers: bool,
}

/// Part of a song that belongs together.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub lines: Range<usize>,
    pub kind: Section,
    /// The same number for parts that are the same but for a word or two.
    pub tune: usize,
    pub singer: u8,
    /// Somebody else than in the part before.
    pub handed: bool,
}

/// How sure one has to be that a stanza begins with a line.
const SURE: f32 = 0.45;
/// After this long a stretch in which none does, one looks more closely: sooner where nobody has
/// marked them than where everybody has. Then less will do, but never nothing at all.
const LONG: [f64; 2] = [48.0, 80.0];
const LESS: f32 = 0.4;

impl Song {
    /// The parts of the song, one after another: at least one if it has any lines.
    ///
    /// They begin where a stanza does, never in the middle of one. Stanzas that go on with the
    /// same thing stay together, unless that gets too long.
    pub fn parts(&self, by: By, hints: &Hints) -> Vec<Part> {
        let n = self.lines.len();
        if n == 0 {
            return Vec::new();
        }
        let texts: Vec<Vec<String>> = (0..n).map(|l| words(&self.line_text(l))).collect();
        let guess = crate::breaks::likely(self, hints);
        let known = known(&self.lines);
        let sure = if by.verses { sure(&self.lines, &guess, known) } else { vec![0.0; n] };
        let hands = |i: usize| by.singers && hands_over(&self.lines, i);
        // Whoever comes in a line or two before a verse begins, or after, does so with the verse.
        let around = |i: usize| i.saturating_sub(2)..(i + 3).min(n);
        let alone = |i: usize| hands(i) && !around(i).any(|k| sure[k] >= SURE);
        let mut starts: Vec<usize> = std::iter::once(0).chain((1..n).filter(|i| sure[*i] >= SURE || alone(*i))).collect();
        if by.verses {
            part_long_ones(&self.lines, &guess, LONG[known as usize], &mut starts);
        }
        let ends = starts.iter().skip(1).copied().chain([n]);
        let mut stanzas: Vec<Part> = starts
            .iter()
            .zip(ends)
            .map(|(a, b)| Part { lines: *a..b, kind: Section::Any, tune: 0, singer: most(&self.lines[*a..b]), handed: around(*a).any(hands) })
            .collect();
        name(self, &texts, hints, &mut stanzas);
        let mut parts = join(self, &sure, &stanzas);
        for i in 0..parts.len() {
            parts[i].handed = i > 0 && parts[i].singer != parts[i - 1].singer;
        }
        parts
    }
}

/// Who sings most of them.
fn most(lines: &[SongLine]) -> u8 {
    let count = |s: u8| lines.iter().filter(|l| l.singer == s).count();
    lines.iter().map(|l| l.singer).rev().max_by_key(|s| count(*s)).unwrap_or(0)
}

/// Whether somebody else takes over with a line, and not just for a word in between.
fn hands_over(lines: &[SongLine], i: usize) -> bool {
    if i == 0 || lines[i].singer == lines[i - 1].singer {
        return false;
    }
    let own = |l: &&SongLine, who: u8| l.singer == who;
    let last = lines[i..].iter().take_while(|l| own(l, lines[i].singer)).last().map_or(0.0, |l| l.end);
    let first = lines[..i].iter().rev().take_while(|l| own(l, lines[i - 1].singer)).last().map_or(0.0, |l| l.start);
    last - lines[i].start > 7.5 && lines[i].start - first > 5.0
}

/// The silence before a line, over what is usual between two lines of the song.
fn breaths(lines: &[SongLine]) -> Vec<f64> {
    let gap = |i: usize| (lines[i].start - lines[i - 1].end).max(0.0);
    let mut all: Vec<f64> = (1..lines.len()).map(gap).collect();
    all.sort_by(f64::total_cmp);
    let usual = all.get(all.len() / 2).copied().unwrap_or(0.0).min(1.5);
    (0..lines.len()).map(|i| if i > 0 { gap(i) - usual } else { 0.0 }).collect()
}

/// Whether those who wrote a song down have marked where its stanzas begin.
fn known(lines: &[SongLine]) -> bool {
    let marks: Vec<usize> = (1..lines.len()).filter(|i| lines[*i].opens.is_some()).collect();
    let named = lines.iter().filter(|l| l.opens.is_some_and(|o| o != Section::Any)).count() > 1;
    named || crate::versions::sound(&marks, lines.len())
}

/// How sure it is that a stanza begins with each line: what those who wrote the song down say,
/// and what the song itself gives away where they are silent or do not agree.
fn sure(lines: &[SongLine], guess: &[f32], known: bool) -> Vec<f32> {
    let breath = breaths(lines);
    let sure = |(i, guess): (usize, &f32)| {
        let l = &lines[i];
        let said = match l.opens {
            _ if l.agreed > 0.0 => l.agreed,
            Some(_) if known => 1.0,
            _ => 0.0,
        };
        // Nobody is in the middle of a verse when nobody has sung for a while.
        let silence = ((breath[i] - 3.5) / 3.0).clamp(0.0, 0.9) as f32;
        let sure = if known { said + 0.3 * (guess - 0.5) } else { guess - 0.1 };
        sure.max(silence).clamp(0.0, 1.0)
    };
    guess.iter().enumerate().map(sure).collect()
}

/// Parts what goes on for very long without a mark, but only where something speaks for it.
fn part_long_ones(lines: &[SongLine], guess: &[f32], most: f64, starts: &mut Vec<usize>) {
    let mut k = 0;
    while k < starts.len() {
        let (a, b) = (starts[k], starts.get(k + 1).copied().unwrap_or(lines.len()));
        let (from, to) = (lines[a].start, lines[b - 1].end);
        let fits = |i: &usize| lines[*i].start - from > 14.0 && to - lines[*i].start > 14.0;
        // The nearer to the middle the better.
        let good = |i: usize| guess[i] as f64 - 0.4 * ((lines[i].start - from) / (to - from) - 0.5).abs();
        let at = (a + 1..b).filter(fits).filter(|i| guess[*i] >= LESS).max_by(|x, y| good(*x).total_cmp(&good(*y)));
        match at.filter(|_| to - from > most) {
            Some(i) => starts.insert(k + 1, i),
            None => k += 1,
        }
    }
}

/// Finds out which stanzas are the same, and what they are.
fn name(song: &Song, texts: &[Vec<String>], hints: &Hints, parts: &mut [Part]) {
    let lines = &song.lines;
    // A line may begin otherwise and end the same: "or you'll be left in the dust".
    let ends = |a: &[String], b: &[String]| {
        let run = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
        run > 2 && run * 2 >= a.len().max(b.len())
    };
    let close = |i: usize, j: usize| alike(&texts[i], &texts[j]) || ends(&texts[i], &texts[j]);
    let same = |a: &Part, b: &Part| {
        let shared = |a: &Part, b: &Part| a.lines.clone().filter(|&i| b.lines.clone().any(|j| close(i, j))).count();
        let (a_len, b_len) = (a.lines.len(), b.lines.len());
        let begins = a_len.min(b_len) > 2 && (0..2).all(|k| close(a.lines.start + k, b.lines.start + k));
        begins || shared(a, b).min(shared(b, a)) * 5 >= a_len.max(b_len) * 3
    };
    for i in 0..parts.len() {
        parts[i].tune = (0..i).find(|&j| same(&parts[i], &parts[j])).map_or(i, |j| parts[j].tune);
        parts[i].kind = lines[parts[i].lines.start].opens.unwrap_or(Section::Any);
    }
    let times = |tune: usize| parts.iter().filter(|p| p.tune == tune).count();
    let told = |p: &Part| parts.iter().filter(|q| q.tune == p.tune).map(|q| q.kind).find(|k| *k != Section::Any);
    let hook = hook(lines, texts, &song.title, hints, parts);
    let is_hook = |i: usize| parts.get(i).is_some_and(|p| Some(p.tune) == hook);
    let hooks: Vec<usize> = (0..parts.len()).filter(|i| is_hook(*i) && !is_hook(i.wrapping_sub(1))).collect();
    // Whether it goes with the chorus: nearly always has it on that side, and is there most times
    // that it comes.
    let with = |tune: usize, side: fn(usize) -> usize| {
        let all = || (0..parts.len()).filter(|i| parts[*i].tune == tune);
        let there = all().filter(|i| is_hook(side(*i))).count();
        let first = is_hook(0) as usize;
        there > 0 && there * 3 >= all().count() * 2 && there * 2 >= hooks.len() - first.min(hooks.len())
    };
    let long = |p: &Part| lines[p.lines.end - 1].end - lines[p.lines.start].start;
    let chorus = parts.iter().filter(|p| Some(p.tune) == hook).map(long).fold(0.0, f64::max);
    let before = |tune: usize, i: usize| parts[..i].iter().any(|p| p.tune == tune);
    let breath = breaths(lines);
    let words: std::collections::HashSet<&String> = texts.iter().flatten().filter(|w| !hums(w)).collect();
    let kinds: Vec<Section> = (0..parts.len())
        .map(|i| {
            let p = &parts[i];
            let long = long(p);
            let hums = p.lines.clone().flat_map(|l| &texts[l]).filter(|w| !words.contains(w)).count();
            let sung: usize = p.lines.clone().map(|l| texts[l].len()).sum();
            match told(p) {
                Some(said) => said,
                _ if is_hook(i) => Section::Chorus,
                _ if times(p.tune) > 1 && with(p.tune, |i| i + 1) => Section::Lead,
                // What is sung right on, and not for much longer than the chorus itself, is its end.
                // Or the most of it, if what comes back first is but a line.
                _ if times(p.tune) > 1 && with(p.tune, |i| i.wrapping_sub(1)) && breath[p.lines.start] < 2.5 && long < (1.5 * chorus).max(if chorus < 10.0 { 32.0 } else { 0.0 }) => Section::Chorus,
                _ if i == 0 && parts.len() > 2 && (long < 8.0 || hums * 2 > sung) => Section::Intro,
                _ if hooks.len() > 1 && i > hooks[hooks.len() - 1] => Section::Outro,
                _ if hooks.len() > 2 && i > hooks[1] && i < hooks[hooks.len() - 1] && !before(p.tune, hooks[1]) => Section::Bridge,
                _ => Section::Verse,
            }
        })
        .collect();
    parts.iter_mut().zip(kinds).for_each(|(p, kind)| p.kind = kind);
}

/// Whether it is only a sound.
pub(crate) fn hums(word: &str) -> bool {
    const SOUNDS: &str = " oh ooh oooh ah aah ay ayy hey yeah yea ya yah woah whoa wo uh huh mm mmm hmm la na da do doo ba eh eeh ey o a ha ho yo ";
    SOUNDS.contains(&format!(" {word} "))
}

/// The tune that is the chorus.
fn hook(lines: &[SongLine], texts: &[Vec<String>], title: &str, hints: &Hints, parts: &[Part]) -> Option<usize> {
    // The title is what everybody waits for.
    let title: Vec<String> = words(&crate::matcher::clean_title(title));
    let small = |w: &String| title.len() > 2 && w.chars().count() < 3 && w.is_ascii();
    let title: Vec<&String> = title.iter().filter(|w| !small(w)).collect();
    let titled = |p: &Part| !title.is_empty() && p.lines.clone().any(|l| title.iter().all(|w| texts[l].contains(w)));
    let worth = |tune: usize| {
        let own = || parts.iter().filter(move |p| p.tune == tune);
        let times = own().count();
        let most = own().map(|p| p.lines.len()).max().unwrap_or(0);
        // Where somebody has marked a chorus, it begins with this one, or is somewhere in it.
        let there = |(from, _): (f64, f64)| {
            let near = |p: &Part| (1.0 - ((lines[p.lines.start].start - from).abs() - 0.8).max(0.0) / 2.0).max(0.0);
            let within = |p: &Part| (lines[p.lines.start].start < from && from < lines[p.lines.end - 1].start) as u8 as f64 * 0.35;
            own().map(|p| near(p).max(within(p))).fold(0.0, f64::max)
        };
        let told = own().any(|p| p.kind == Section::Chorus);
        // Longer than any chorus, it is only the part of the song that somebody likes best.
        let there = hints.chorus.map_or(0.0, |c| there(c) * if c.1 - c.0 < 42.0 { 1.0 } else { 0.4 });
        let said = own().filter(|p| titled(p)).count() as f64 / times as f64;
        let again = (times.min(5) as f64 - 1.0) * 0.8;
        10.0 * told as u8 as f64 + 2.4 * there + 1.6 * said + again + 0.15 * most.min(6) as f64
    };
    let may = |p: &&Part| p.kind == Section::Chorus || p.kind == Section::Any;
    let best = parts.iter().filter(may).map(|p| p.tune).max_by(|a, b| worth(*a).total_cmp(&worth(*b)).then(b.cmp(a)))?;
    // What comes once and has nothing to say for itself is no chorus.
    let again = parts.iter().filter(|p| p.tune == best).count() > 1;
    (worth(best) > if again { 1.2 } else { 2.2 }).then_some(best)
}

/// Which stanzas belong together. A cut has to be worth it, and what it leaves has to last.
fn join(song: &Song, sure: &[f32], parts: &[Part]) -> Vec<Part> {
    use Section::*;
    let lines = &song.lines;
    let breath = breaths(lines);
    let worth = |k: usize| {
        let (a, b, at) = (&parts[k - 1], &parts[k], parts[k].lines.start);
        let turn = match (a.kind, b.kind) {
            (Chorus, Chorus) => -0.9,
            (_, Chorus) => 2.0,
            (Chorus, _) => 1.8,
            (Bridge, Bridge) => -0.7,
            (Bridge, _) | (_, Bridge) => 1.4,
            (_, Lead) => 0.8,
            (_, Outro) | (Intro, _) => 0.6,
            (Lead, _) => 1.0,
            _ => -0.7,
        };
        let pause = (breath[at] / 4.0).clamp(0.0, 1.0);
        turn + 0.6 * sure[at] as f64 + 1.1 * pause + if b.handed { 1.6 } else { 0.0 }
    };
    // A silence after the last word does not make it any longer.
    let long = |from: usize, to: usize| {
        let over = lines[parts[to - 1].lines.end - 1].end + 2.5;
        parts.get(to).map_or(over, |p| over.min(lines[p.lines.start].start)) - lines[parts[from].lines.start].start
    };
    let price = |long: f64| match long {
        _ if long < 5.0 => 9.0,
        _ if long < 10.0 => (10.0 - long) * 0.7,
        _ if long < 36.0 => 0.0,
        _ => (long - 36.0) * 0.045,
    };
    // The best way to join all up to each.
    let n = parts.len();
    let mut best = vec![(0.0, 0); n + 1];
    for to in 1..=n {
        let ways = (0..to).map(|from| (best[from].0 + if from > 0 { worth(from) } else { 0.0 } - price(long(from, to)), from));
        best[to] = ways.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default();
    }
    let mut out = Vec::new();
    let mut to = n;
    while to > 0 {
        let from = best[to].1;
        let own = &parts[from..to];
        // It is called what most of it is.
        let much = |p: &Part| {
            let of = |q: &&Part| q.kind == p.kind;
            own.iter().filter(of).map(|q| lines[q.lines.end - 1].end - lines[q.lines.start].start).sum::<f64>()
        };
        let main = own.iter().rev().max_by(|a, b| much(a).total_cmp(&much(b))).unwrap_or(&own[0]);
        let all = own[0].lines.start..own[own.len() - 1].lines.end;
        out.push(Part { singer: most(&lines[all.clone()]), lines: all, ..main.clone() });
        to = from;
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{parse_any, parse_lrc};
    use crate::{Lyrics, Track};

    const ALL: By = By { verses: true, singers: true };

    #[test]
    fn headings_are_told_from_lyrics() {
        for (text, section, who) in [
            ("[Chorus: Somebody & Mo]", Section::Chorus, "Somebody & Mo"),
            ("[Verse 2]", Section::Verse, ""),
            ("(Pre-Chorus)", Section::Lead, ""),
            ("【副歌】", Section::Chorus, ""),
            ("Verse 1:", Section::Verse, ""),
            ("VERSE II", Section::Verse, ""),
            ("[Refrão x2]", Section::Chorus, ""),
            ("[Post-Chorus]", Section::Chorus, ""),
            ("[Guitar Solo]", Section::Any, ""),
            ("Chorus", Section::Chorus, ""),
        ] {
            assert_eq!(heading(text), Some((section, who.to_string())), "{text}");
        }
        for text in ["Bridge", "Hook me up", "Break", "(ooh)", "[ar:Mo]", "Chorus: we sing it", "2", "", "the final chorus is a lie", "(rap) (drop)"] {
            assert_eq!(heading(text), None, "{text}");
        }
    }

    fn said(l: &Lyrics) -> Vec<(String, u8, bool, Option<Section>)> {
        l.lines.iter().map(|l| (l.text(), l.singer, l.other_voice, l.opens)).collect()
    }

    #[test]
    fn marks_are_taken_out_and_kept() {
        let l = parse_lrc(
            "[00:01.00][Verse 1: Ann]\n[00:01.00]we sing\n[00:03.00]of boats\n[00:05.00]\n[00:09.00]and rivers\n[Chorus: Bo]\n[00:12.00]float on\n[00:15.00]女：[hey] you\n[00:18.00]男：\n[00:20.00]me",
            "t",
        );
        let t = |s: &str, singer: u8, o| (s.to_string(), singer, singer % 2 == 1, o);
        assert_eq!(
            said(&l.unwrap()),
            [
                t("we sing", 0, Some(Section::Verse)),
                t("of boats", 0, None),
                t("and rivers", 0, Some(Section::Any)),
                t("float on", 1, Some(Section::Chorus)),
                t("[hey] you", 2, None),
                t("me", 3, None),
            ]
        );
        // By the word, and with somebody singing before the first name.
        let y = "[1000,900](1000,400,0)one (1400,500,0)two\n[3000,900](3000,100,0)女(3100,100,0)：(3200,300,0)three (3500,400,0)four\n[5000,900](5000,300,0)Both: (5300,300,0)five\n[7000,900](7000,900,0)[Outro]\n[8000,900](8000,900,0)six";
        let l = parse_any(y, "t").unwrap();
        assert_eq!(said(&l), [t("one two", 0, None), t("three four", 1, None), t("five", 2, None), t("six", 2, Some(Section::Outro))]);
        assert_eq!(l.lines[1].start, 3.1);
    }

    fn song(lrc: &str) -> Song {
        Song::new(&Track { title: "Paper Boats".into(), ..Default::default() }, &parse_lrc(lrc, "t").unwrap())
    }

    /// Verse, chorus, verse, chorus, something else, chorus; every line three seconds.
    fn whole(blank: bool) -> String {
        let chorus = ["paper boats on a silver river", "I let them go where the water goes", "paper boats, paper boats", "float on until the morning"];
        let verse = |part: usize, k: usize| ["ba", "lo", "mi", "ru", "ne"].map(|w| format!("{}{}{w}", ["s", "t", "v"][part], ["a", "e", "i", "o"][k])).join(" ");
        let mut at = 10.0;
        let mut out = String::new();
        let mut put = |text: String, step: f64| {
            out += &format!("[{:02}:{:05.2}]{text}\n", (at / 60.0) as u32, at % 60.0);
            at += step;
        };
        for part in 0..6 {
            for (k, line) in chorus.iter().enumerate() {
                put(if part % 2 == 1 { line.to_string() } else { verse(part / 2, k) }, 3.0);
            }
            if blank {
                put(String::new(), 0.5);
            }
        }
        out
    }

    #[test]
    fn verses_and_choruses_are_found_marked_or_not() {
        for blank in [true, false] {
            let s = song(&whole(blank));
            let parts = s.parts(ALL, &Hints::default());
            let lines: Vec<_> = parts.iter().map(|p| p.lines.clone()).collect();
            assert_eq!(lines, [0..4, 4..8, 8..12, 12..16, 16..20, 20..24], "blank lines: {blank}");
            use Section::*;
            assert_eq!(parts.iter().map(|p| p.kind).collect::<Vec<_>>(), [Verse, Chorus, Verse, Chorus, Bridge, Chorus]);
            assert_eq!(parts.iter().map(|p| p.tune).collect::<Vec<_>>(), [0, 1, 2, 1, 4, 1]);
            assert_eq!(s.parts(By { verses: false, singers: true }, &Hints::default()).len(), 1);
        }
    }

    /// Verses and choruses of four lines, with nothing to mark them. What comes back begins with
    /// the song, or ends with it.
    #[test]
    fn a_chorus_may_begin_the_song_or_end_it() {
        use Section::*;
        let chorus = ["carry me over, carry me home", "two little rivers running as one", "carry me over, never alone", "all the way down to the sun"];
        let verse = |part: usize, k: usize| ["ba", "lo", "mi", "ru", "ne"].map(|w| format!("{}{}{w}", ["s", "t", "v"][part], ["a", "e", "i", "o"][k])).join(" ");
        for (first, many) in [(1, 4), (0, 4), (1, 5), (0, 5)] {
            let line = |i: usize| {
                let text = if (i / 4 + first).is_multiple_of(2) { chorus[i % 4].to_string() } else { verse(i / 8, i % 4) };
                format!("[00:{:05.2}]{text}\n", 0.5 + i as f64 * 2.6 + (i / 4) as f64 * 0.6)
            };
            let parts = song(&(0..many * 4).map(line).collect::<String>()).parts(ALL, &Hints::default());
            let is: Vec<_> = parts.iter().map(|p| (p.lines.clone(), p.kind == Chorus)).collect();
            let want: Vec<_> = (0..many).map(|p| (p * 4..p * 4 + 4, (p + first).is_multiple_of(2))).collect();
            assert_eq!(is, want);
        }
    }

    #[test]
    fn a_singer_may_come_in_before_the_verse() {
        let mut s = Song::new(&Track::default(), &crate::demo::lyrics());
        // The last line of the chorus is Juno's already.
        assert_eq!([6, 7, 8].map(|i| s.lines[i].singer), [0, 1, 1]);
        let at = |s: &Song| s.parts(ALL, &Hints::default()).iter().map(|p| (p.lines.start, p.singer, p.handed)).collect::<Vec<_>>();
        assert_eq!(at(&s), [(0, 0, false), (4, 0, false), (8, 1, true), (12, 0, true)]);
        // Nor does one who takes over after its first line.
        s.lines.iter_mut().enumerate().for_each(|(i, l)| l.singer = (9..12).contains(&i) as u8);
        assert_eq!(at(&s), [(0, 0, false), (4, 0, false), (8, 1, true), (12, 0, true)]);
    }

    #[test]
    fn another_singer_takes_over_unless_it_is_every_other_line() {
        let mut s = song(&whole(true));
        s.lines[10..].iter_mut().for_each(|l| l.singer = 1);
        let at = |s: &Song, by: By| s.parts(by, &Hints::default()).iter().map(|p| (p.lines.start, p.handed)).collect::<Vec<_>>();
        assert_eq!(at(&s, By { verses: false, singers: true }), [(0, false), (10, true)]);
        // Six seconds of the second verse are too little for each of them, so it is sung to its end.
        assert_eq!(at(&s, ALL)[2..4], [(8, false), (12, true)]);
        s.lines.iter_mut().enumerate().for_each(|(i, l)| l.singer = (i % 2) as u8);
        assert!(at(&s, ALL).len() <= 7);
        assert!(s.parts(ALL, &Hints::default()).iter().all(|p| p.lines.len() > 1));
    }

    #[test]
    fn a_part_is_only_parted_where_something_speaks_for_it() {
        // Forty lines and nothing to go by.
        let numbers = ["red", "blue", "green", "white", "black"];
        let text = |pause: usize| -> String {
            let at = |i: usize| i * 3 + if i >= 20 { pause } else { 0 };
            (0..40).map(|i| format!("[{:02}:{:02}.00]{} {} house {}\n[{:02}:{:02}.00]\n", at(i) / 60, at(i) % 60, numbers[i % 5], numbers[i / 8], "a".repeat(i + 1), (at(i) + 2) / 60, (at(i) + 2) % 60)).collect()
        };
        let starts = |s: &Song| s.parts(ALL, &Hints::default()).iter().map(|p| p.lines.start).collect::<Vec<_>>();
        // Where all of them breathe, that is where it is.
        assert!(starts(&song(&text(6))).contains(&20));
        // Blank lines everywhere say nothing.
        let s = song(&(0..12).map(|i| format!("[00:{:02}.00]line {}\n[00:{:02}.00]\n", i * 2 + 1, "x".repeat(i + 1), i * 2 + 2)).collect::<String>());
        assert!(s.parts(ALL, &Hints::default()).len() <= 3);
        assert!(Song::default().parts(ALL, &Hints::default()).is_empty());
        assert_eq!(song("[00:01.00]oh").parts(ALL, &Hints::default()).len(), 1);
    }
}
