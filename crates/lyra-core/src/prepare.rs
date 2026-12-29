//! Turns lyrics into what the styles draw from: words with icons, and short
//! phrases that each fit on screen at once.

use crate::icons::{self, Icon};
use crate::matcher::normalize;
use crate::model::{Line, Lyrics, Section, Track};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct SongWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub space_after: bool,
    pub icon: Option<Icon>,
    /// Gets the highlight box in styles that have one.
    pub emphasis: bool,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SongLine {
    pub start: f64,
    pub end: f64,
    pub words: Range<usize>,
    pub other_voice: bool,
    /// Who sings it, counted from 0 in the order they come in.
    pub singer: u8,
    /// The part of the song that begins here, where the source says so.
    pub opens: Option<Section>,
    /// How many of those who wrote it down say so, from 0 to 1, if they were asked.
    pub agreed: f32,
}

/// What one screenful of a phrase style shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    /// Word indices of each row.
    pub rows: Vec<Range<usize>>,
    pub start: f64,
    /// When the last word has been sung.
    pub end: f64,
    /// When it should be gone: the next phrase, or a while after the last word.
    pub leave: f64,
}

impl Phrase {
    pub fn words(&self) -> Range<usize> {
        self.rows[0].start..self.rows[self.rows.len() - 1].end
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub words: Vec<SongWord>,
    pub lines: Vec<SongLine>,
    pub phrases: Vec<Phrase>,
    /// Read from right to left.
    pub rtl: bool,
    /// In a part of a song: when the line before it was over, and when the one after it begins.
    pub before: Option<f64>,
    pub after: Option<f64>,
    /// And when the whole song is over.
    pub whole: f64,
    /// Makes two songs, or two parts of one, move differently.
    pub luck: usize,
}

/// Room on a row, in characters; an icon counts for `ICON`.
const ROW: f64 = 26.0;
const TWO_ROWS: f64 = 35.0;
const ICON: f64 = 2.0;
/// Seconds from one word to the next, at least.
const QUICKEST: f64 = 0.05;
/// How long a phrase lingers when nothing follows it.
const LINGER: f64 = 2.2;

const SMALL_WORDS: &str = " a an the and or but if so to of in on at by for from with as is are was were be been \
    am do does did has have had it its i'm it's that this these those there then than her his she he they them \
    my me i not just like up out all get got go oh ooh ah yeah uh la na hey \
    don't can't won't couldn't wouldn't shouldn't didn't doesn't isn't wasn't aren't ain't haven't never \
    every some any each only more much many again here still even about too very really gonna wanna gotta \
    could would should can will may might must i've i'll i'd you're you've you'll we're they're there's what's let's \
    dont cant wont couldnt wouldnt shouldnt didnt doesnt isnt wasnt arent aint havent ive ill id youre youve youll \
    were theyre theres whats lets im its when where how what who why now cause cos ";

impl Song {
    pub fn new(track: &Track, lyrics: &Lyrics) -> Song {
        let mut words: Vec<SongWord> = Vec::new();
        let mut lines = Vec::new();
        // Some files begin with "Artist - Title", or say "Artist:" where one takes over. Nobody
        // sings that.
        let named = [&track.artist, &track.title, &track.artist].map(|n| normalize(n));
        let named = [named[..2].join(" "), named[1..].join(" ")];
        let artists: Vec<String> = track.artist.split([',', '&', '/', ';']).map(normalize).filter(|a| !a.is_empty()).collect();
        let heads = |l: &Line| {
            let text = l.text();
            let plain = normalize(&text);
            !track.artist.is_empty() && named.contains(&plain) || text.trim_end().ends_with([':', '：']) && artists.contains(&plain)
        };
        let mut sung: Vec<&Line> = lyrics.lines.iter().filter(|l| !l.words.is_empty()).collect();
        sung.sort_by(|a, b| a.start.total_cmp(&b.start));
        // What such a line opens is opened by the next.
        let mut left = (None, 0.0f32);
        for l in sung {
            if heads(l) {
                left = (l.opens.or(left.0), l.agreed.max(left.1));
                continue;
            }
            let (opens, agreed) = (l.opens.or(left.0), l.agreed.max(left.1));
            left = (None, 0.0);
            let from = words.len();
            let mut start = l.start;
            for w in &l.words {
                start = w.start.max(start);
                words.push(SongWord {
                    text: w.text.clone(),
                    start,
                    end: w.end.max(start + 0.01),
                    space_after: w.space_after,
                    icon: icons::for_word(&w.text),
                    emphasis: false,
                    line: lines.len(),
                });
            }
            // Lyrics kept by an older Lyra know the second voice, but not whose it is.
            let singer = if l.other_voice { l.singer.max(1) } else { l.singer };
            lines.push(SongLine { start: l.start, end: l.end, words: from..words.len(), other_voice: l.other_voice, singer, opens, agreed });
        }
        // The styles count on every word starting after the one before. Where one line runs
        // into the next, its last words come early to make way, and words that share a time
        // follow each other as fast as anyone can sing.
        for i in (1..words.len()).rev() {
            words[i - 1].start = words[i - 1].start.min(words[i].start);
        }
        for i in 1..words.len() {
            let start = words[i].start.max(words[i - 1].start + QUICKEST);
            words[i].start = start;
            words[i].end = words[i].end.max(start + 0.01);
        }
        let phrases = phrases(&words, &lines);
        let title: Vec<String> = normalize(&crate::matcher::clean_title(&track.title))
            .split(' ')
            .filter(|w| !SMALL_WORDS.contains(&format!(" {w} ")))
            .map(String::from)
            .collect();
        for (i, p) in phrases.iter().enumerate() {
            if let Some(w) = emphasis(&words[p.words()], p, &title, i) {
                words[p.words().start + w].emphasis = true;
            }
        }
        let rtl = words.iter().filter(|w| w.text.contains(crate::timing::is_rtl)).count() * 2 > words.len();
        Song { title: track.title.clone(), artist: track.artist.clone(), album: track.album.clone(), words, lines, phrases, rtl, ..Default::default() }
    }

    /// Some of its lines, as if nothing else were sung.
    pub fn slice(&self, lines: Range<usize>) -> Song {
        let (first, last) = (&self.lines[lines.start], &self.lines[lines.end - 1]);
        let words = first.words.start..last.words.end;
        let back = |r: &Range<usize>| r.start - words.start..r.end - words.start;
        let mut phrases: Vec<Phrase> = self.phrases.iter().filter(|p| words.contains(&p.rows[0].start)).cloned().collect();
        phrases.iter_mut().for_each(|p| p.rows.iter_mut().for_each(|r| *r = back(r)));
        if let Some(p) = phrases.last_mut() {
            p.leave = p.end.max(p.start) + LINGER;
        }
        Song {
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            words: self.words[words.clone()].iter().map(|w| SongWord { line: w.line - lines.start, ..w.clone() }).collect(),
            lines: self.lines[lines.clone()].iter().map(|l| SongLine { words: back(&l.words), ..l.clone() }).collect(),
            phrases,
            rtl: self.rtl,
            before: lines.start.checked_sub(1).map(|i| self.lines[i].end),
            after: self.lines.get(lines.end).map(|l| l.start),
            whole: self.finale(),
            luck: self.luck + lines.start * 97,
        }
    }

    /// Whether it is the same as another as far as a time. What is known about its parts does
    /// not count, since nobody can see that.
    pub fn same_until(&self, other: &Song, t: f64) -> bool {
        let words = |s: &'_ Song| s.words.partition_point(|w| w.start <= t);
        let phrases = |s: &'_ Song| s.phrases.partition_point(|p| p.start <= t);
        let lines = |s: &'_ Song| s.lines.partition_point(|l| l.start <= t);
        let line = |(a, b): (&SongLine, &SongLine)| (a.start, a.end, a.singer, a.other_voice, a.words.start) == (b.start, b.end, b.singer, b.other_voice, b.words.start);
        let near = |s: &Song| s.after.filter(|a| *a <= t);
        let (n, m) = (lines(self), lines(other));
        n == m
            && (&self.title, &self.artist, self.rtl, self.before, self.luck) == (&other.title, &other.artist, other.rtl, other.before, other.luck)
            && near(self) == near(other)
            && self.words[..words(self)] == other.words[..words(other)]
            && self.phrases[..phrases(self)] == other.phrases[..phrases(other)]
            && self.lines[..n].iter().zip(&other.lines[..m]).all(line)
    }

    pub fn line_words(&self, line: usize) -> &[SongWord] {
        &self.words[self.lines[line].words.clone()]
    }

    /// The last line that has started.
    pub fn line_at(&self, t: f64) -> Option<usize> {
        self.lines.partition_point(|l| l.start <= t).checked_sub(1)
    }

    /// The last word that has started.
    pub fn word_at(&self, t: f64) -> Option<usize> {
        self.words.partition_point(|w| w.start <= t).checked_sub(1)
    }

    /// When its last line is over.
    pub fn end(&self) -> f64 {
        self.lines.last().map_or(0.0, |l| l.end)
    }

    /// The same for all of the song, if this is only a part.
    pub fn finale(&self) -> f64 {
        self.whole.max(self.end())
    }

    /// When the first line begins, if there is `room` before it for the title.
    pub fn intro(&self, room: f64) -> Option<f64> {
        let start = self.lines.first()?.start;
        (self.before.is_none() && start > room && !self.title.is_empty()).then_some(start)
    }

    pub fn line_text(&self, line: usize) -> String {
        let mut s = String::new();
        for w in self.line_words(line) {
            s.push_str(&w.text);
            if w.space_after {
                s.push(' ');
            }
        }
        s.trim_end().to_string()
    }
}

/// Rough width of a word, for choosing where to break.
fn room(w: &SongWord) -> f64 {
    let letters: f64 = w.text.chars().map(|c| if crate::timing::is_unspaced(c) { 1.9 } else { 1.0 }).sum();
    letters + if w.space_after { 1.0 } else { 0.0 } + if w.icon.is_some() { ICON } else { 0.0 }
}

fn phrases(words: &[SongWord], lines: &[SongLine]) -> Vec<Phrase> {
    let mut out: Vec<Phrase> = Vec::new();
    for line in lines {
        let total: f64 = words[line.words.clone()].iter().map(room).sum();
        let groups = if total <= TWO_ROWS || line.words.len() < 4 {
            vec![line.words.clone()]
        } else {
            split(words, line.words.clone(), (total / 21.0).ceil() as usize)
        };
        for g in groups {
            let len: f64 = words[g.clone()].iter().map(room).sum();
            let rows = if len > ROW && g.len() > 1 { split(words, g.clone(), (len / ROW).ceil() as usize) } else { vec![g.clone()] };
            out.push(Phrase { rows, start: words[g.start].start, end: words[g.end - 1].end, leave: 0.0 });
        }
    }
    for i in 0..out.len() {
        let next = out.get(i + 1).map_or(f64::MAX, |n| n.start);
        out[i].leave = next.min(out[i].end + LINGER).max(out[i].start + 0.05);
    }
    out
}

/// Splits into `n` even groups, bending towards pauses, commas and the starts of clauses.
fn split(words: &[SongWord], range: Range<usize>, n: usize) -> Vec<Range<usize>> {
    let count = range.len();
    let n = n.clamp(1, count);
    if n == 1 {
        return vec![range];
    }
    let w = &words[range.clone()];
    let total: f64 = w.iter().map(room).sum();
    let target = total / n as f64;
    let prefix: Vec<f64> = std::iter::once(0.0)
        .chain(w.iter().scan(0.0, |s, w| {
            *s += room(w);
            Some(*s)
        }))
        .collect();
    let bonus = |i: usize| -> f64 {
        // Breaking before word i.
        let before = &w[i - 1];
        let mut b = ((w[i].start - before.end) * 40.0).clamp(0.0, 30.0);
        if before.text.ends_with([',', '.', '!', '?', ';', '，', '。']) {
            b += 30.0;
        }
        if !before.space_after {
            b -= 25.0;
        }
        b
    };
    // cost[k][i]: best way to put the first i words into k groups.
    let mut cost = vec![vec![f64::MAX; count + 1]; n + 1];
    let mut from = vec![vec![0usize; count + 1]; n + 1];
    cost[0][0] = 0.0;
    for k in 1..=n {
        for i in k..=count {
            for j in (k - 1)..i {
                if cost[k - 1][j] == f64::MAX {
                    continue;
                }
                let len = prefix[i] - prefix[j];
                let c = cost[k - 1][j] + (len - target).powi(2) - if j > 0 { bonus(j) } else { 0.0 };
                if c < cost[k][i] {
                    cost[k][i] = c;
                    from[k][i] = j;
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut i = count;
    for k in (1..=n).rev() {
        let j = from[k][i];
        out.push(range.start + j..range.start + i);
        i = j;
    }
    out.reverse();
    out
}

/// The word worth boxing, if any: a title word, a held note, a picture word.
fn emphasis(words: &[SongWord], p: &Phrase, title: &[String], index: usize) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (i, w) in words.iter().enumerate() {
        let plain = normalize(&w.text);
        if plain.is_empty() {
            continue;
        }
        // The box needs time to be drawn and seen.
        if p.leave - w.start < 0.85 {
            continue;
        }
        let small = SMALL_WORDS.contains(&format!(" {plain} "));
        let mut s = 0.0;
        if title.contains(&plain) {
            s += 3.0;
        }
        if !small {
            s += 0.6 + (plain.chars().count() as f64 * 0.09).min(0.7);
        }
        if w.icon.is_some() {
            s += 0.4;
        }
        s += ((w.end - w.start) - 0.35).clamp(0.0, 1.2);
        if small && s < 2.0 {
            continue;
        }
        if best.is_none_or(|b| s > b.0) {
            best = Some((s, i));
        }
    }
    let (score, i) = best?;
    // Not every phrase, or it stops meaning anything. The index makes it look
    // unplanned while staying the same on every play.
    let dice = (index.wrapping_mul(2_654_435_761) >> 7) % 100;
    (score > 3.0 || dice < 45).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_lrc;

    fn song(lrc: &str, title: &str) -> Song {
        Song::new(&Track { title: title.into(), ..Default::default() }, &parse_lrc(lrc, "t").unwrap())
    }

    #[test]
    fn a_song_knows_which_way_it_is_read() {
        assert!(song("[00:01.00]يا قمر الليل baby\n[00:04.00]قلبي معك", "x").rtl);
        assert!(!song("[00:01.00]hold on habibi يا\n[00:04.00]until the morning", "x").rtl);
        assert!(!song("[00:01.00]दिन बीते सारा", "x").rtl);
    }

    #[test]
    fn names_are_not_sung() {
        let l = crate::parse::parse_lrc("[00:01.00]Mo & Ann - Paper Boats\n[00:03.00]we float\n[00:06.00]\n[00:08.00]Ann:\n[00:09.00]he told me:\n[00:12.00]float on", "t").unwrap();
        let s = Song::new(&Track { title: "Paper Boats".into(), artist: "Mo & Ann".into(), ..Default::default() }, &l);
        assert_eq!((0..s.lines.len()).map(|i| s.line_text(i)).collect::<Vec<_>>(), ["we float", "he told me:", "float on"]);
        assert_eq!(s.lines.iter().map(|l| l.opens.is_some()).collect::<Vec<_>>(), [false, true, false]);
    }

    #[test]
    fn it_looks_the_same_until_something_differs() {
        let sing = |text: &str| Song::new(&Track::default(), &crate::parse::parse_lrc(text, "t").unwrap());
        let a = sing("[00:01.00]paper boats\n[00:05.00]on the river\n[00:09.00]float on");
        let mut b = a.clone();
        b.lines[1].opens = Some(Section::Chorus);
        b.lines[2].agreed = 1.0;
        assert!(a != b && a.same_until(&b, 100.0));
        let c = sing("[00:01.00]paper boats\n[00:05.00]on the river\n[00:09.00]let them go");
        assert!(a.same_until(&c, 4.0) && a.same_until(&c, 8.9) && !a.same_until(&c, 9.5));
        // A part that ends sooner is the same until its end is near.
        assert!(a.slice(0..3).same_until(&a.slice(0..2), 4.0) && !a.slice(0..3).same_until(&a.slice(0..2), 9.0));
        assert!(!a.slice(0..2).same_until(&a.slice(1..2), 0.0));
    }

    #[test]
    fn long_lines_become_short_phrases_that_cover_every_word() {
        let s = song("[00:01.00]we folded all the letters into little paper boats, and let the river read them\n[00:09.00]hold on", "x");
        assert!(s.phrases.len() >= 4);
        let covered: Vec<usize> = s.phrases.iter().flat_map(|p| p.rows.iter().cloned().flatten()).collect();
        assert_eq!(covered, (0..s.words.len()).collect::<Vec<_>>());
        for p in &s.phrases {
            for r in &p.rows {
                assert!(s.words[r.clone()].iter().map(room).sum::<f64>() < ROW * 1.4);
            }
        }
        assert!(s.phrases.windows(2).all(|p| p[0].leave <= p[1].start + 1e-9));
    }

    #[test]
    fn medium_line_takes_two_rows() {
        let s = song("[00:01.00]your heart is in my hands", "x");
        assert_eq!(s.phrases.len(), 1);
        assert_eq!(s.phrases[0].rows.len(), 2);
    }

    #[test]
    fn a_part_is_a_song_of_its_own() {
        let s = song("[00:01.00]we folded all the letters into little paper boats\n[00:06.00]and let the river\n[00:08.00]read them\n[00:15.00]hold on", "boats");
        let p = s.slice(1..3);
        assert_eq!((p.lines.len(), p.line_text(0), p.line_text(1)), (2, "and let the river".into(), "read them".into()));
        assert_eq!(p.words.iter().map(|w| w.line).collect::<Vec<_>>(), [0, 0, 0, 0, 1, 1]);
        assert_eq!(p.phrases.iter().map(|p| p.words()).collect::<Vec<_>>(), [0..4, 4..6]);
        assert_eq!((p.before, p.after, p.finale()), (Some(s.lines[0].end), Some(15.0), s.end()));
        assert!(p.intro(4.5).is_none() && song("[00:09.00]hold on", "boats").intro(4.5) == Some(9.0));
        assert_eq!(p.phrases[1].leave, p.phrases[1].end + LINGER);
        let all = s.slice(0..4);
        assert_eq!((all.words.clone(), all.lines.clone(), all.phrases.clone(), all.before, all.after), (s.words.clone(), s.lines.clone(), s.phrases.clone(), None, None));
        assert_ne!(p.luck, s.luck);
    }

    #[test]
    fn title_word_is_boxed_and_only_one_per_phrase() {
        let s = song("[00:01.00]folded paper boats\n[00:06.00]drifting home", "Boats");
        let boxed: Vec<_> = s.words.iter().filter(|w| w.emphasis).map(|w| w.text.as_str()).collect();
        assert!(boxed.contains(&"boats"));
        for p in &s.phrases {
            assert!(s.words[p.words()].iter().filter(|w| w.emphasis).count() <= 1);
        }
    }

    #[test]
    fn words_stay_in_order_when_lines_overlap() {
        let s = song("[00:01.00]<00:01.00>hold <00:01.50>on <00:03.50>tight\n[00:02.00]<00:02.00>while <00:01.10>we <00:02.60>sing", "x");
        let starts: Vec<f64> = s.words.iter().map(|w| w.start).collect();
        let want = [1.0, 1.5, 2.0, 2.05, 2.1, 2.6];
        assert!(starts.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9), "{starts:?}");
        assert!(s.words.iter().all(|w| w.end > w.start));
        assert!(s.phrases.windows(2).all(|p| p[0].start <= p[1].start && p[0].leave <= p[1].start + 1e-9));
    }

    #[test]
    fn lookups_at_the_edges() {
        let s = song("[00:01.00]one two\n[00:05.00]three", "x");
        assert_eq!(s.line_at(0.5), None);
        assert_eq!(s.line_at(1.0), Some(0));
        assert_eq!(s.line_at(99.0), Some(1));
        assert_eq!(s.word_at(5.0), Some(2));
        assert_eq!(s.line_text(0), "one two");
    }
}
