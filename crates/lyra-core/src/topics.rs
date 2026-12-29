//! What the words of a song are about, as far as there is a style that shows just that: with a
//! spider in them there may well be a web on the screen.

use crate::breaks::words;
use crate::lexicon::{Lexicon, Tongue};
use crate::prepare::Song;
use std::ops::Range;
use std::sync::OnceLock;

/// Each with its name in the list of words.
macro_rules! topics {
    ($($topic:ident $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Topic { $($topic),* }

        impl Topic {
            pub const ALL: &[Topic] = &[$(Topic::$topic),*];

            pub fn name(self) -> &'static str {
                match self { $(Topic::$topic => $name),* }
            }
        }
    };
}

topics! {
    Spider "spider", Stars "stars", Flowers "flowers", Music "music", Money "money", Message "message",
    Phone "phone", Road "road", Machine "machine", Trees "trees", Lights "lights", Luck "luck",
    Echo "echo", Race "race", Round "round", Bounce "bounce", Wall "wall", Soft "soft",
    Story "story", Loud "loud", Sing "sing", Sea "sea", Eyes "eyes",
}

/// Words of a song that are about something.
#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub topic: Topic,
    /// How sure it is that they are, from 0 to 1.
    pub weight: f32,
    pub line: usize,
    /// As indices into the words of the song.
    pub words: Range<usize>,
}

const WORDS: &str = include_str!("../../../assets/words/topics.txt");

/// How sure a word is to be about what.
fn list() -> &'static Lexicon<(Topic, f32)> {
    static LIST: OnceLock<Lexicon<(Topic, f32)>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut out = Lexicon::new();
        let mut topic = None;
        for line in WORDS.lines().filter(|l| !l.starts_with('#')) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                topic = Topic::ALL.iter().copied().find(|t| t.name() == name);
                continue;
            }
            let mut words = line.split_whitespace();
            let (Some(topic), Some(weight)) = (topic, words.next().and_then(|w| w.parse::<f32>().ok())) else { continue };
            for entry in words {
                let (text, only) = entry.split_once('@').unwrap_or((entry, ""));
                let only: Vec<Tongue> = only.split(',').filter_map(Tongue::read).collect();
                out.add(text, (topic, weight / 100.0), &only);
            }
        }
        out
    })
}

/// What the words of a line are about: how sure that is, and which of them say so.
fn look(line: &[String], tongues: Option<&[Tongue]>) -> Vec<(Topic, f32, Range<usize>)> {
    let mut out = Vec::new();
    // Up to where the words have been used up for each topic.
    let mut done = [0usize; Topic::ALL.len()];
    for i in 0..line.len() {
        for ((topic, weight), n) in list().at(line, i, tongues) {
            if i >= done[topic as usize] {
                done[topic as usize] = i + n;
                if weight > 0.0 {
                    out.push((topic, weight, i..i + n));
                }
            }
        }
    }
    out
}

/// Every mention of anything, in the order they are sung.
pub fn mentions(song: &Song) -> Vec<Mention> {
    let tongues: Vec<Tongue> = Tongue::of(song).into_iter().map(|t| t.0).collect();
    let mut out = Vec::new();
    for (line, l) in song.lines.iter().enumerate() {
        // Each piece that can be compared, and the word that it is of.
        let row: Vec<(String, usize)> = l.words.clone().flat_map(|i| words(&song.words[i].text).into_iter().map(move |w| (w, i))).collect();
        let text: Vec<String> = row.iter().map(|r| r.0.clone()).collect();
        out.extend(look(&text, Some(&tongues)).into_iter().map(|(topic, weight, at)| Mention { topic, weight, line, words: row[at.start].1..row[at.end - 1].1 + 1 }));
    }
    out
}

/// What a title is about.
pub fn of(text: &str) -> Vec<(Topic, f32)> {
    let mut out: Vec<(Topic, f32)> = Vec::new();
    for (topic, weight, _) in look(&words(text), None) {
        add(&mut out, topic, weight);
    }
    out
}

/// Notes the surest there is for each topic.
pub(crate) fn add(all: &mut Vec<(Topic, f32)>, topic: Topic, weight: f32) {
    match all.iter_mut().find(|t| t.0 == topic) {
        Some(t) => t.1 = t.1.max(weight),
        None => all.push((topic, weight)),
    }
}

/// How much some lines are about each topic, from 0 to 1: all of it where half of them are.
pub fn share(mentions: &[Mention], lines: Range<usize>) -> Vec<(Topic, f32)> {
    let mut lined: Vec<(Topic, usize, f32)> = Vec::new();
    for m in mentions.iter().filter(|m| lines.contains(&m.line)) {
        // However often one line says it.
        match lined.iter_mut().find(|l| (l.0, l.1) == (m.topic, m.line)) {
            Some(l) => l.2 = l.2.max(m.weight),
            None => lined.push((m.topic, m.line, m.weight)),
        }
    }
    let half = lines.len().max(4) as f32 / 2.0;
    let mut out: Vec<(Topic, f32)> = Vec::new();
    for (topic, _, weight) in lined {
        // Many words that may mean it are not worth one that does.
        let much = weight * weight / half;
        match out.iter_mut().find(|t| t.0 == topic) {
            Some(t) => t.1 = (t.1 + much).min(1.0),
            None => out.push((topic, much.min(1.0))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_lrc;
    use crate::Track;

    fn sing(text: &str) -> Song {
        let lrc: String = text.lines().enumerate().map(|(i, l)| format!("[00:{:02}.00]{l}\n", i * 3 + 1)).collect();
        Song::new(&Track::default(), &parse_lrc(&lrc, "t").unwrap())
    }

    /// The surest thing a line is about, and the words that say so.
    fn about(line: &str) -> Option<(Topic, String, i32)> {
        let s = sing(line);
        let best = mentions(&s).into_iter().max_by(|a, b| a.weight.total_cmp(&b.weight))?;
        let text = s.words[best.words].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        Some((best.topic, text, (best.weight * 100.0).round() as i32))
    }

    #[test]
    fn words_say_what_they_are_about() {
        use Topic::*;
        for (line, topic, word, sure) in [
            ("I'm walking into spiderwebs", Spider, "spiderwebs", 100),
            ("Spider-Man, Spider-Man", Spider, "Spider-Man", 100),
            ("caught in a web of lies", Spider, "web", 100),
            ("He's a Black Widow, baby", Spider, "Black Widow,", 100),
            ("we'll be counting stars", Stars, "counting stars", 100),
            ("Every star is a light", Stars, "star", 60),
            ("been kissed by a rose on the grey", Flowers, "a rose", 100),
            ("Take that money, watch it burn", Money, "money,", 100),
            ("Racks on racks", Money, "racks", 80),
            ("You used to call me on my cell phone", Phone, "cell phone", 100),
            ("country roads, take me home", Road, "country roads,", 100),
            ("runnin' through the city", Race, "runnin'", 60),
            ("scream and shout", Loud, "scream and shout", 100),
            ("she whispered softly", Soft, "softly", 100),
            ("roll the dice", Luck, "roll the dice", 100),
            ("बदले में तारे तोड़ लाऊँ", Stars, "तारे", 100),
            ("Chaand taaron mein", Stars, "taaron", 100),
            ("夜空の星が降る", Stars, "星が降る", 100),
            ("별이 빛나는 밤", Stars, "별이", 100),
            ("la telaraña de tus besos", Spider, "telaraña", 100),
        ] {
            let got = about(line).unwrap_or_else(|| panic!("{line}: nothing"));
            assert_eq!((got.0, got.2), (topic, sure), "{line}: {got:?}");
            assert!(got.1 == word || topic == Stars, "{line}: {got:?}");
        }
    }

    #[test]
    fn what_only_looks_like_it_is_left_alone() {
        let strong = |line: &str| about(line).filter(|a| a.2 > 60);
        for line in [
            "I'm a rock star", "I wanna be a movie star", "the sun rose over the hill", "for the record I never cared", "she leaves me again",
            "you drive me crazy", "pay attention to me", "call me by your name", "that boy's a slot of trouble", "이별 후에", "특별한 사람", "明星",
            "nobody", "the letters of my name", "I bet you do", "turn it off",
        ] {
            assert_eq!(strong(line), None, "{line}");
        }
        // The same letters in another language.
        let es = sing("ella me dice que no\\nporque yo la quiero\\ny me dice que te vas con el".replace("\\n", "\n").as_str());
        assert!(mentions(&es).iter().all(|m| m.topic != Topic::Luck), "{:?}", mentions(&es));
        assert_eq!(about("roll the dice for me and you").unwrap().0, Topic::Luck);
        assert_eq!(of("Spider-Man: Into the Spider-Verse (Soundtrack From & Inspired by the Motion Picture)")[0], (Topic::Spider, 1.0));
    }

    #[test]
    fn a_part_is_about_what_its_lines_say() {
        let s = sing("roses in the garden\npetals on the floor\nI love you so\nand never let you go\nmoney money money\nis all that I know\nit never rains\nit never pours\nnot in this town\nnot any more");
        let all = mentions(&s);
        let of = |lines, topic| share(&all, lines).iter().find(|t| t.0 == topic).map_or(0.0, |t| t.1);
        assert!(of(0..4, Topic::Flowers) > 0.95 && of(0..4, Topic::Money) == 0.0);
        // However often it is said, one line is one line.
        assert!((of(4..10, Topic::Money) - 1.0 / 3.0).abs() < 0.01, "{}", of(4..10, Topic::Money));
        assert!(of(0..10, Topic::Flowers) < 0.45 && of(0..10, Topic::Spider) == 0.0);
    }

    #[test]
    fn the_list_is_in_order() {
        let mut topics = 0;
        let mut seen: std::collections::HashMap<(usize, &str), usize> = Default::default();
        for (n, line) in WORDS.lines().enumerate().filter(|l| !l.1.starts_with('#') && !l.1.is_empty()) {
            if let Some(name) = line.strip_prefix('[') {
                topics += 1;
                assert!(Topic::ALL.iter().any(|t| Some(t.name()) == name.strip_suffix(']')), "{line}");
                continue;
            }
            let mut list = line.split_whitespace();
            let weight: u32 = list.next().unwrap().parse().unwrap_or_else(|_| panic!("line {}", n + 1));
            assert!(weight <= 100);
            for w in list {
                assert!(!words(&w.split('@').next().unwrap().replace('_', " ")).is_empty(), "{w}");
                assert!(w.split_once('@').is_none_or(|l| l.1.split(',').all(|l| Tongue::read(l).is_some())), "{w}");
                if let Some(before) = seen.insert((topics, w), n + 1) {
                    panic!("{w} is there twice, in lines {before} and {}", n + 1);
                }
            }
        }
        assert_eq!(topics, Topic::ALL.len());
    }
}
