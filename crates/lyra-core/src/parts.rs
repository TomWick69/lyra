//! The parts of a song: where a verse or a chorus begins, and where somebody else takes over.
//!
//! Many sources mark them, by blank lines, headings or names. Where none does, they show in
//! the lines that come back and in the silences between them.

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
        if let Some((who, rest)) = voice(&text) {
            from(who);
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

/// Shorter than this and one would hardly have seen it.
const SHORT: f64 = 7.0;
/// Longer than this and it gets tedious.
const LONG: f64 = 30.0;

impl Song {
    /// The parts of the song, one after another: at least one if it has any lines.
    pub fn parts(&self, by: By) -> Vec<Part> {
        let n = self.lines.len();
        if n == 0 {
            return Vec::new();
        }
        let texts: Vec<Vec<String>> = (0..n).map(|l| normalize(&self.line_text(l)).split(' ').map(String::from).collect()).collect();
        // How much speaks for a new part before each line.
        let mut cuts = vec![0.0f32; n];
        if by.verses {
            verses(&self.lines, &texts, &mut cuts);
        }
        let hands = |i: usize| i > 0 && self.lines[i].singer != self.lines[i - 1].singer;
        for i in (1..n).filter(|i| by.singers && hands(*i)) {
            cuts[i] += 2.5;
        }
        let mut starts: Vec<usize> = std::iter::once(0).chain((1..n).filter(|i| cuts[*i] >= 1.0)).collect();
        join(&self.lines, &cuts, &mut starts);
        if by.verses {
            part_long_ones(&self.lines, &mut starts);
        }
        let ends = starts.iter().skip(1).copied().chain([n]);
        let mut parts: Vec<Part> = starts
            .iter()
            .zip(ends)
            .map(|(a, b)| Part { lines: *a..b, kind: Section::Any, tune: 0, singer: most(&self.lines[*a..b]), handed: false })
            .collect();
        name(self, &texts, &mut parts);
        for i in 1..parts.len() {
            parts[i].handed = parts[i].singer != parts[i - 1].singer;
        }
        parts
    }
}

/// Who sings most of them.
fn most(lines: &[SongLine]) -> u8 {
    let count = |s: u8| lines.iter().filter(|l| l.singer == s).count();
    lines.iter().map(|l| l.singer).rev().max_by_key(|s| count(*s)).unwrap_or(0)
}

fn verses(lines: &[SongLine], texts: &[Vec<String>], cuts: &mut [f32]) {
    let n = lines.len();
    let gap = |i: usize| (lines[i].start - lines[i - 1].end) as f32;
    let marked = |any: bool| (1..n).filter(|i| lines[*i].opens.is_some_and(|o| any || o != Section::Any)).count();
    // A blank after every line or two says nothing.
    let blanks = marked(true) * 2 <= n;
    for i in 1..n {
        cuts[i] = match lines[i].opens {
            Some(Section::Any) if blanks => 2.0,
            Some(Section::Any) | None => 0.0,
            Some(_) => 3.0,
        };
    }
    let known = cuts.iter().filter(|c| **c > 0.0).count();
    // Now and then a stanza is missing, and a silence always is an end.
    let silence = if known > 1 { 7.0 } else { 4.5 };
    for i in 1..n {
        cuts[i] += 1.6 * ((gap(i) - silence * 0.6) / (silence * 0.4)).clamp(0.0, 2.0);
    }
    if known > 1 && n / (known + 1) <= 14 {
        return;
    }
    // Nobody has marked them. The line each is a repetition of, or itself.
    let first: Vec<usize> = (0..n).map(|i| (0..i).find(|&j| alike(&texts[i], &texts[j])).unwrap_or(i)).collect();
    let back = |i: usize| (0..n).any(|j| j != i && first[j] == first[i]);
    // Runs of lines that come back in the same order. One alone may be chance, or a refrain.
    let mut run = vec![false; n];
    for i in 1..n {
        let follows = first[i] == first[i - 1] + 1 || first[i] == first[i - 1];
        if back(i) && back(i - 1) && follows && first[i - 1] != i - 1 {
            for k in [i - 1, i] {
                run[k] = true;
                (0..n).filter(|&j| first[j] == first[k]).for_each(|j| run[j] = true);
            }
        }
    }
    for i in 1..n {
        let again = run[i] && run[i - 1] && first[i] < first[i - 1];
        if run[i] != run[i - 1] || again {
            cuts[i] += 1.3;
        }
        // A breath that is longer than the others.
        cuts[i] += 0.5 * ((gap(i) - 1.2) / 2.0).clamp(0.0, 1.0);
    }
}

/// Whether two lines are the same but for a word or so.
fn alike(a: &[String], b: &[String]) -> bool {
    if a == b {
        return true;
    }
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let same = short.iter().filter(|w| long.contains(w)).count();
    long.len() > 3 && same * 4 >= long.len() * 3
}

/// Takes out the starts of parts that are over too soon, the least certain first.
fn join(lines: &[SongLine], cuts: &[f32], starts: &mut Vec<usize>) {
    loop {
        // It stays for a moment, but a silence after it does not make it any longer.
        let long = |k: usize| {
            let next = starts.get(k + 1).copied().unwrap_or(lines.len());
            let end = lines[next - 1].end + 2.5;
            lines.get(next).map_or(end, |l| end.min(l.start)) - lines[starts[k]].start
        };
        // Of its two ends, the one there is less to say for.
        let least = (0..starts.len()).filter(|&k| long(k) < SHORT && starts.len() > 1).flat_map(|k| [k, k + 1]).filter(|&k| k > 0 && k < starts.len());
        let Some(k) = least.min_by(|a, b| cuts[starts[*a]].total_cmp(&cuts[starts[*b]])) else { return };
        starts.remove(k);
    }
}

/// Parts what goes on for too long, where it takes a breath, best after four lines or eight.
fn part_long_ones(lines: &[SongLine], starts: &mut Vec<usize>) {
    let mut k = 0;
    while k < starts.len() {
        let (a, b) = (starts[k], starts.get(k + 1).copied().unwrap_or(lines.len()));
        let (from, to) = (lines[a].start, lines[b - 1].end);
        if to - from <= LONG {
            k += 1;
            continue;
        }
        let good = |i: usize| {
            let breath = ((lines[i].start - lines[i - 1].end) * 0.8).clamp(0.0, 2.0);
            let even = if (i - a) % 4 == 0 { 0.9 } else if (i - a) % 2 == 0 { 0.4 } else { 0.0 };
            // Two halves, or a third and what may be parted again.
            let off = ((lines[i].start - from) / (to - from) - 0.5).abs() * 2.0;
            breath + even - off * 1.6
        };
        let fits = |i: &usize| lines[*i].start - from > SHORT * 1.4 && to - lines[*i].start > SHORT * 1.4;
        match (a + 1..b).filter(fits).max_by(|x, y| good(*x).total_cmp(&good(*y))) {
            Some(i) => starts.insert(k + 1, i),
            None => k += 1,
        }
    }
}

/// Finds out which parts are the same, and what they are.
fn name(song: &Song, texts: &[Vec<String>], parts: &mut [Part]) {
    let lines = &song.lines;
    let same = |a: &Part, b: &Part| {
        let shared = |a: &Part, b: &Part| a.lines.clone().filter(|&i| b.lines.clone().any(|j| alike(&texts[i], &texts[j]))).count();
        let (a_len, b_len) = (a.lines.len(), b.lines.len());
        let begins = a_len.min(b_len) > 2 && (0..2).all(|k| alike(&texts[a.lines.start + k], &texts[b.lines.start + k]));
        begins || shared(a, b).min(shared(b, a)) * 5 >= a_len.max(b_len) * 3
    };
    for i in 0..parts.len() {
        let said = lines[parts[i].lines.start].opens.unwrap_or(Section::Any);
        let old = (0..i).find(|&j| same(&parts[i], &parts[j]));
        parts[i].tune = old.map_or(i, |j| parts[j].tune);
        parts[i].kind = said;
    }
    let times = |parts: &[Part], tune: usize| parts.iter().filter(|p| p.tune == tune).count();
    // The title is what everybody waits for.
    let title: Vec<String> = normalize(&crate::matcher::clean_title(&song.title)).split(' ').filter(|w| w.len() > 2).map(String::from).collect();
    let named = |p: &Part| !title.is_empty() && p.lines.clone().any(|l| title.iter().all(|w| texts[l].contains(w)));
    let hook = (0..parts.len())
        .filter(|&i| times(parts, parts[i].tune) > 1)
        .max_by_key(|&i| (named(&parts[i]), times(parts, parts[i].tune), parts[i].lines.len(), std::cmp::Reverse(i)))
        .map(|i| parts[i].tune);
    let mut hooks = 0;
    for i in 0..parts.len() {
        let p = &parts[i];
        let next = parts.get(i + 1);
        if p.kind == Section::Any {
            let after = i > 0 && parts[i - 1].kind == Section::Chorus;
            parts[i].kind = match () {
                _ if Some(p.tune) == hook => Section::Chorus,
                _ if times(parts, p.tune) > 1 && next.is_some_and(|n| Some(n.tune) == hook) => Section::Lead,
                _ if times(parts, p.tune) > 1 => Section::Chorus,
                _ if hooks > 1 && after && next.is_some() => Section::Bridge,
                _ => Section::Verse,
            };
        }
        let again = i > 0 && parts[i - 1].kind == Section::Chorus;
        hooks += (parts[i].kind == Section::Chorus && !again) as usize;
    }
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
            for k in 0..4 {
                put(if part % 2 == 1 { chorus[k].to_string() } else { verse(part / 2, k) }, 3.0);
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
            let parts = s.parts(ALL);
            let lines: Vec<_> = parts.iter().map(|p| p.lines.clone()).collect();
            assert_eq!(lines, [0..4, 4..8, 8..12, 12..16, 16..20, 20..24], "blank lines: {blank}");
            use Section::*;
            assert_eq!(parts.iter().map(|p| p.kind).collect::<Vec<_>>(), [Verse, Chorus, Verse, Chorus, Bridge, Chorus]);
            assert_eq!(parts.iter().map(|p| p.tune).collect::<Vec<_>>(), [0, 1, 2, 1, 4, 1]);
            assert_eq!(s.parts(By { verses: false, singers: true }).len(), 1);
        }
    }

    #[test]
    fn another_singer_takes_over_unless_it_is_every_other_line() {
        let mut s = song(&whole(true));
        s.lines[10..].iter_mut().for_each(|l| l.singer = 1);
        let at = |s: &Song, by: By| s.parts(by).iter().map(|p| (p.lines.start, p.handed)).collect::<Vec<_>>();
        // Six seconds of the second verse are too little for each of them.
        assert_eq!(at(&s, By { verses: false, singers: true }), [(0, false), (10, true)]);
        assert!(at(&s, ALL).contains(&(10, true)) || at(&s, ALL).contains(&(8, true)), "{:?}", at(&s, ALL));
        s.lines.iter_mut().enumerate().for_each(|(i, l)| l.singer = (i % 2) as u8);
        assert!(at(&s, ALL).len() <= 7);
        assert!(s.parts(ALL).iter().all(|p| p.lines.len() > 1));
    }

    #[test]
    fn long_parts_are_parted_and_short_ones_joined() {
        // Forty lines and nothing to go by.
        let numbers = ["red", "blue", "green", "white", "black"];
        let text: String = (0..40).map(|i| format!("[{:02}:{:02}.00]{} {} house {}\n", i * 3 / 60, i * 3 % 60, numbers[i % 5], numbers[i / 8], "a".repeat(i + 1))).collect();
        let s = song(&text);
        let parts = s.parts(ALL);
        let long = |p: &Part| s.lines[p.lines.end - 1].end - s.lines[p.lines.start].start;
        assert!(parts.len() >= 4 && parts.iter().all(|p| (SHORT - 2.5..=LONG).contains(&long(p))), "{:?}", parts.iter().map(long).collect::<Vec<_>>());
        assert_eq!(parts[0].lines.start, 0);
        assert!(parts.windows(2).all(|p| p[0].lines.end == p[1].lines.start) && parts.last().unwrap().lines.end == 40);
        // Blank lines everywhere say nothing.
        let s = song(&(0..12).map(|i| format!("[00:{:02}.00]line {}\n[00:{:02}.00]\n", i * 2 + 1, "x".repeat(i + 1), i * 2 + 2)).collect::<String>());
        assert!(s.parts(ALL).len() <= 3);
        assert!(Song::default().parts(ALL).is_empty());
        assert_eq!(song("[00:01.00]oh").parts(ALL).len(), 1);
    }
}
