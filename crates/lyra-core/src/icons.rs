//! The little pictures beside words, and which word gets which.

use std::collections::HashMap;
use std::sync::OnceLock;

/// An icon by name; `struck` draws a line through it ("lost").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon {
    pub name: &'static str,
    pub struck: bool,
}

const WORDS: &str = include_str!("../../../assets/icons/words.txt");
const PATHS: &str = include_str!("../../../assets/icons/icons.txt");

/// SVG path data on a 256 by 256 grid.
pub fn path(name: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| PATHS.lines().filter_map(|l| l.split_once('\t')).collect()).get(name).copied()
}

fn words() -> &'static HashMap<&'static str, Icon> {
    static MAP: OnceLock<HashMap<&'static str, Icon>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::new();
        for line in WORDS.lines().filter(|l| !l.starts_with('#')) {
            let Some((name, list)) = line.split_once(':') else { continue };
            let (struck, name) = match name.strip_prefix('/') {
                Some(n) => (true, n),
                None => (false, name),
            };
            for w in list.split_whitespace() {
                // The first icon to claim a word keeps it.
                map.entry(w).or_insert(Icon { name, struck });
            }
        }
        map
    })
}

/// The icon for a word as it appears in a lyric, punctuation and all.
pub fn for_word(word: &str) -> Option<Icon> {
    let w: String = word
        .trim_matches(|c: char| !c.is_alphanumeric() && (c as u32) < 0x900)
        .replace('’', "'")
        .to_lowercase();
    inflected(&w, |s| words().get(s).copied())
}

/// What there is for a word, or for the one that it is a form of: "swimmin'" is "swim".
pub(crate) fn inflected<T>(word: &str, get: impl Fn(&str) -> Option<T>) -> Option<T> {
    if word.is_empty() {
        return None;
    }
    if let Some(i) = get(word) {
        return Some(i);
    }
    let base = word.strip_suffix("'s").unwrap_or(word);
    if let Some(i) = get(base) {
        return Some(i);
    }
    for (suffix, with) in [("in'", "ing"), ("in", "ing"), ("ies", "y"), ("ier", "y"), ("es", ""), ("s", ""),
        ("ing", ""), ("ing", "e"), ("in'", ""), ("in'", "e"), ("ed", ""), ("ed", "e"), ("er", ""), ("ly", "")]
    {
        let Some(stem) = base.strip_suffix(suffix) else { continue };
        if stem.chars().count() < 3 {
            continue;
        }
        if let Some(i) = get(&format!("{stem}{with}")) {
            return Some(i);
        }
        // running -> run
        let mut c = stem.chars().rev();
        if with.is_empty() && c.next() == c.next() {
            if let Some(i) = get(&stem[..stem.len() - stem.chars().last().unwrap().len_utf8()]) {
                return Some(i);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_named_exists() {
        for (w, i) in words() {
            assert!(path(i.name).is_some(), "{w} -> {}", i.name);
        }
    }

    #[test]
    fn words_find_their_icons() {
        let name = |w: &str| for_word(w).map(|i| i.name);
        assert_eq!(name("Love,"), Some("heart"));
        assert_eq!(name("YOUR"), Some("user"));
        assert_eq!(name("swimmin'"), Some("waves"));
        assert_eq!(name("drippin"), Some("drop"));
        assert_eq!(name("heart’s"), Some("heart"));
        assert_eq!(name("दिल"), Some("heart"));
        assert_eq!(for_word("lost"), Some(Icon { name: "navigation-arrow", struck: true }));
        for none in ["the", "in", "is", "her", "", "'", "thing", "being", "sing-"] {
            let got = name(none);
            assert!(got.is_none() || none == "sing-", "{none} -> {got:?}");
        }
    }
}
