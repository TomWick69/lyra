//! Lists of words, and how they are found in what is sung: whatever their form, in several
//! languages, and phrases as well as words.

use crate::breaks::words;
use crate::icons::inflected;
use crate::prepare::Song;
use std::collections::HashMap;

/// Languages that are written alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tongue {
    English,
    Spanish,
    Portuguese,
    French,
    German,
    Italian,
    /// In Latin letters.
    Hindi,
}

/// The small words of each, by which one knows them.
const SMALL: [(Tongue, &str, &str); 7] = [
    (Tongue::English, "en", " the and you i me my is it to of that in on we your for dont im this with be was are when but all "),
    (Tongue::Spanish, "es", " que de la el no y mi tu te en lo los un una con por para como yo se es si pero esta estoy porque cuando ya "),
    (Tongue::Portuguese, "pt", " que de nao eu voce o um uma com por pra se e meu minha mas ta sao quando na no do da vai tem "),
    (Tongue::French, "fr", " je de la le les et tu que pas un une est dans pour moi toi mon ma ne sur cest jai des nous on "),
    (Tongue::German, "de", " ich du und die der das nicht ist ein eine mir mich wir es auf mit so wie bin hab dich dir "),
    (Tongue::Italian, "it", " che di e la il non un una per mi ti sei sono come con ma io tu ho se piu questa quando "),
    (Tongue::Hindi, "hi", " hai main ki ke ka tu tum mera meri mere tera teri tere se ko hoon hun ho kya dil jo toh bhi nahi nahin yeh ye woh aur mein hain kar "),
];

impl Tongue {
    pub(crate) fn read(name: &str) -> Option<Tongue> {
        SMALL.iter().find(|t| t.1 == name).map(|t| t.0)
    }

    /// The languages a song is in, as far as they are written in Latin letters, and how much of
    /// its words show it.
    pub fn of(song: &Song) -> Vec<(Tongue, f32)> {
        let mut all: Vec<String> = song.words.iter().flat_map(|w| words(&w.text)).collect();
        // A song of "la la la" is in no language.
        let again: Vec<bool> = (0..all.len()).map(|i| i > 0 && all[i - 1] == all[i] || all.get(i + 1) == Some(&all[i])).collect();
        let mut again = again.into_iter();
        all.retain(|_| again.next() == Some(false));
        let share = |list: &str| all.iter().filter(|w| list.contains(&format!(" {w} "))).count() as f32 / all.len().max(1) as f32;
        let all: Vec<(Tongue, f32)> = SMALL.iter().map(|t| (t.0, share(t.2))).collect();
        let most = all.iter().map(|t| t.1).fold(0.0, f32::max);
        all.into_iter().filter(|t| t.1 > 0.08 && t.1 > most * 0.6).collect()
    }
}

/// Korean words carry what other languages say in small words of their own.
fn is_ending(rest: &str) -> bool {
    const ENDINGS: &str = "|이|가|을|를|은|는|에|의|도|만|과|와|로|으로|처럼|들|들이|들을|들은|들의|들도|에서|까지|마저|조차|이란|이야|이고|이라|이라도|야|아|이여|에게|보다|같은|같이|했어|해|하는|";
    rest.is_empty() || ENDINGS.contains(&format!("|{rest}|"))
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{ac00}'..='\u{d7a3}')
}

struct Entry<T> {
    says: T,
    /// What follows its first word.
    rest: Vec<String>,
    /// The languages it counts in, if it means something else in others.
    only: Vec<Tongue>,
}

/// Words and phrases, and what each of them says.
pub(crate) struct Lexicon<T> {
    /// By their first word, the longest first.
    map: HashMap<String, Vec<Entry<T>>>,
}

impl<T: Copy> Lexicon<T> {
    pub(crate) fn new() -> Lexicon<T> {
        Lexicon { map: HashMap::new() }
    }

    /// Puts a word in, or a phrase with underscores for spaces.
    pub(crate) fn add(&mut self, text: &str, says: T, only: &[Tongue]) {
        let mut text = words(&text.replace('_', " ")).into_iter();
        if let Some(first) = text.next() {
            let list = self.map.entry(first).or_default();
            let rest: Vec<String> = text.collect();
            let at = list.partition_point(|e| e.rest.len() >= rest.len());
            list.insert(at, Entry { says, rest, only: only.to_vec() });
        }
    }

    /// Everything that begins with a word of a line, the longest first, and how many words each
    /// takes. The languages are those of the song, if it is known.
    pub(crate) fn at(&self, line: &[String], i: usize, tongues: Option<&[Tongue]>) -> Vec<(T, usize)> {
        let word = &line[i];
        let list = self.map.get(word).or_else(|| {
            if word.starts_with(is_hangul) {
                // The longest beginning of it that is a word, if only an ending follows.
                let ends = word.char_indices().skip(1).map(|c| c.0).collect::<Vec<_>>();
                return ends.into_iter().rev().filter(|e| is_ending(&word[*e..])).find_map(|e| self.map.get(&word[..e]));
            }
            let get = |s: &str| self.map.get(s).filter(|l| l.iter().any(|e| e.rest.is_empty()));
            // By now "runnin'" has lost its apostrophe.
            inflected(word, get).or_else(|| word.strip_suffix("in").filter(|w| w.len() > 2).and_then(|w| inflected(&format!("{w}ing"), get)))
        });
        let same = |a: &String, b: &String| a == b || b.ends_with(is_hangul) && a.strip_prefix(b.as_str()).is_some_and(is_ending);
        let fits = |e: &&Entry<T>| {
            e.rest.iter().enumerate().all(|(k, w)| line.get(i + 1 + k).is_some_and(|l| same(l, w)))
                && (e.only.is_empty() || tongues.is_none_or(|t| t.is_empty() || e.only.iter().any(|o| t.contains(o))))
        };
        list.into_iter().flatten().filter(fits).map(|e| (e.says, 1 + e.rest.len())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_lrc;
    use crate::Track;

    pub(crate) fn sing(text: &str) -> Song {
        let lrc: String = text.lines().enumerate().map(|(i, l)| format!("[00:{:02}.00]{l}\n", i * 3 + 1)).collect();
        Song::new(&Track::default(), &parse_lrc(&lrc, "t").unwrap())
    }

    #[test]
    fn languages_are_told_apart() {
        let of = |text: &str| Tongue::of(&sing(text)).into_iter().map(|t| t.0).collect::<Vec<_>>();
        assert_eq!(of("I don't know what you want from me\nand all of this is for the best"), [Tongue::English]);
        assert_eq!(of("tum hi ho, ab tum hi ho\nzindagi ab tum hi ho\nmera dard meri dawa tu hai"), [Tongue::Hindi]);
        assert_eq!(of("ich weiß nicht wie du mich siehst\nund die Welt ist so weit"), [Tongue::German]);
        assert_eq!(of("yo no sé mañana\nsi te vas por la noche\nque me quede con tu amor").first(), Some(&Tongue::Spanish));
        assert!(of("夜空の星").is_empty());
    }

    #[test]
    fn words_are_found_in_every_form() {
        let mut l = Lexicon::new();
        for (text, says) in [("run", 1), ("run_away", 2), ("별", 3), ("夜空", 4), ("die", 5), ("Étoile", 6), ("별_하나", 7)] {
            l.add(text, says, if text == "die" { &[Tongue::English] } else { &[] });
        }
        let at = |line: &str, i, tongues: Option<&[Tongue]>| l.at(&words(line), i, tongues);
        assert_eq!(at("run away", 0, None), [(2, 2), (1, 1)]);
        assert_eq!(at("I keep runnin' on", 2, None), [(1, 1)]);
        assert_eq!((at("별처럼", 0, None), at("별들이", 0, None), at("별로야", 0, None)), (vec![(3, 1)], vec![(3, 1)], vec![]));
        assert_eq!(at("별 하나를", 0, None), [(7, 2), (3, 1)]);
        assert_eq!(at("あの夜空に", 2, None), [(4, 2)]);
        assert_eq!(at("les étoiles", 1, None), [(6, 1)]);
        assert_eq!((at("die Sterne", 0, Some(&[Tongue::German])), at("die", 0, Some(&[Tongue::English])), at("die", 0, Some(&[]))), (vec![], vec![(5, 1)], vec![(5, 1)]));
    }
}
