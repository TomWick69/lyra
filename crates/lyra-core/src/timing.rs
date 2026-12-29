//! Word times for lyrics that only say when each line starts, and a judgement of those that
//! come with them.

use crate::model::{Line, Lyrics, Word};

/// Longest a syllable is assumed to last, in seconds. Without it, a line before
/// an instrumental break would crawl across the whole break.
const MAX_SYLLABLE: f64 = 0.42;

/// Scripts written without spaces between words.
pub fn is_unspaced(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x2ffff)
}

/// Scripts read from right to left: Hebrew, Arabic, and their neighbours.
pub fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfefe)
}

/// Splits a line into words; Chinese and Japanese are split per character.
pub fn split_words(text: &str) -> Vec<(String, bool)> {
    let opens = |c: char| "\u{300c}\u{300e}\u{3010}\u{300a}\u{3008}\u{ff08}([{\u{201c}\u{2018}\u{ab}".contains(c);
    let mut out: Vec<(String, bool)> = Vec::new();
    for chunk in text.split_whitespace() {
        let mut run = String::new();
        let mut parts: Vec<String> = Vec::new();
        for c in chunk.chars() {
            if is_unspaced(c) {
                // A bracket that opens belongs to what it holds.
                if !run.chars().all(opens) {
                    parts.push(std::mem::take(&mut run));
                }
                run.push(c);
                parts.push(std::mem::take(&mut run));
            } else if run.is_empty() && !c.is_alphanumeric() && !opens(c) && parts.last().is_some() {
                // Punctuation stays with the character before it.
                parts.last_mut().unwrap().push(c);
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            parts.push(run);
        }
        let n = parts.len();
        out.extend(parts.into_iter().enumerate().map(|(i, p)| (p, i + 1 == n)));
    }
    out
}

/// Roughly how long a word takes to sing, in syllables.
pub fn weight(word: &str) -> f64 {
    let mut syllables = 0.0f64;
    let mut in_vowel = false;
    let mut letters = 0;
    for c in word.chars().flat_map(char::to_lowercase) {
        if is_unspaced(c) {
            syllables += 1.0;
            continue;
        }
        if c.is_alphabetic() {
            letters += 1;
        }
        let v = "aeiouyáéíóúàèìòùâêîôûäëïöüåæøœãõ".contains(c);
        if v && !in_vowel {
            syllables += 1.0;
        }
        in_vowel = v;
    }
    let lower = word.trim_end_matches(|c: char| !c.is_alphabetic()).to_lowercase();
    if syllables > 1.0 && lower.ends_with('e') && !lower.ends_with("le") {
        syllables -= 1.0;
    }
    if syllables == 0.0 {
        // No vowels we know: other alphabets, or "hmm".
        syllables = (letters as f64 / 2.5).max(0.6);
    }
    let pause = match word.chars().last() {
        Some(',' | ';' | '，' | '、') => 0.5,
        Some('.' | '!' | '?' | '…' | '。') => 0.7,
        _ => 0.0,
    };
    syllables.max(0.6) + pause
}

/// Lays the words of `text` out from `start`, by syllable, ending before `next`.
pub fn estimate_line(text: &str, start: f64, next: Option<f64>) -> Line {
    let parts = split_words(text);
    let weights: Vec<f64> = parts.iter().map(|(w, _)| weight(w)).collect();
    let total: f64 = weights.iter().sum::<f64>().max(0.1);
    let room = next.map_or(f64::MAX, |n| (n - start).max(0.2) * 0.92);
    let length = room.min(total * MAX_SYLLABLE);
    let mut t = start;
    let words = parts
        .into_iter()
        .zip(weights)
        .map(|((text, space_after), w)| {
            let len = length * w / total;
            let word = Word { text, start: t, end: t + len, space_after };
            t += len;
            word
        })
        .collect();
    Line { start, end: start + length, words, ..Default::default() }
}

/// Whether anyone could sing it like this. A program that lost its place while timing the
/// words puts many of them on one spot.
pub fn singable(l: &Lyrics) -> bool {
    let (mut steps, mut rushed) = (0, 0);
    for line in l.lines.iter().filter(|l| l.words.len() > 2) {
        for w in line.words.windows(2) {
            steps += 1;
            rushed += (w[1].start - w[0].start < 0.07 * (weight(&w[0].text) * 0.8).max(1.0)) as usize;
        }
    }
    rushed * 7 <= steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_fill_the_line_in_order() {
        let l = estimate_line("paper boats on a silver river", 10.0, Some(13.0));
        assert_eq!(l.words.len(), 6);
        assert_eq!(l.words[0].start, 10.0);
        assert!(l.words.windows(2).all(|w| w[1].start >= w[0].end - 1e-9));
        assert!(l.end <= 13.0);
        // "silver" takes longer than "a".
        assert!(l.words[4].end - l.words[4].start > l.words[3].end - l.words[3].start);
    }

    #[test]
    fn long_gap_does_not_stretch_words() {
        let l = estimate_line("float on", 0.0, Some(40.0));
        assert!(l.end < 1.5);
    }

    #[test]
    fn japanese_splits_by_character() {
        let w = split_words("月が綺麗、ね ok");
        let t: Vec<_> = w.iter().map(|w| w.0.as_str()).collect();
        assert_eq!(t, ["月", "が", "綺", "麗、", "ね", "ok"]);
        assert!(w[4].1 && !w[0].1);
        let t: Vec<_> = split_words("君は「大丈夫」と(yeah)笑").into_iter().map(|w| w.0).collect();
        assert_eq!(t, ["君", "は", "「大", "丈", "夫」", "と", "(yeah)", "笑"]);
    }

    #[test]
    fn nobody_sings_ten_words_at_once() {
        let line = |i: usize| estimate_line("hold the morning in your hands", i as f64 * 3.0, Some(i as f64 * 3.0 + 3.0));
        let good = Lyrics { lines: (0..8).map(line).collect(), sync: crate::Sync::Line, source: String::new() };
        assert!(singable(&good));
        let mut bad = good.clone();
        for l in bad.lines.iter_mut().step_by(2) {
            let start = l.start;
            l.words.iter_mut().enumerate().for_each(|(i, w)| w.start = start + 0.03 * i as f64);
        }
        assert!(!singable(&bad));
        bad.lines.clear();
        assert!(singable(&bad));
    }
}
