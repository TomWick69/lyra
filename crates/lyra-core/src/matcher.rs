//! Deciding whether a search result is the song that is playing.

use crate::model::Track;

/// Lower case, no accents we can drop cheaply, no punctuation, single spaces.
pub fn normalize(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            '&' => {
                out.push_str(" and ");
                continue;
            }
            '\'' | '’' | '`' => continue,
            // Vowel signs in Hindi and friends are not alphanumeric, but matter.
            c if c.is_alphanumeric() || (c as u32) > 0x2ff && !c.is_ascii_punctuation() && !is_symbol(c) => c,
            _ => ' ',
        };
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_symbol(c: char) -> bool {
    matches!(c as u32, 0x2000..=0x2bff | 0x3000..=0x303f | 0xff00..=0xff0f)
}

/// Drops "(feat. X)", "- Remastered 2011", "[Deluxe]" and the like.
pub fn clean_title(title: &str) -> String {
    const NOISE: [&str; 16] = [
        "feat", "ft.", "ft ", "with ", "remaster", "deluxe", "bonus", "explicit", "official", "audio",
        "video", "from \"", "from “", "radio edit", "single version", "album version",
    ];
    let noisy = |s: &str| {
        let l = s.trim().to_lowercase();
        NOISE.iter().any(|n| l.starts_with(n) || (!n.starts_with("ft") && *n != "with " && l.contains(n)))
    };
    let mut out = String::new();
    let mut rest = title;
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest[i..].starts_with('(') { ')' } else { ']' };
        let Some(j) = rest[i..].find(close) else { break };
        out.push_str(&rest[..i]);
        if !noisy(&rest[i + 1..i + j]) {
            out.push_str(&rest[i..i + j + 1]);
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    if let Some((head, tail)) = out.split_once(" - ") {
        if noisy(tail) {
            out = head.to_string();
        }
    }
    let lower = out.to_ascii_lowercase();
    for cut in [" feat. ", " ft. ", " featuring "] {
        if let Some(i) = lower.find(cut) {
            out.truncate(i);
            break;
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { title.trim().to_string() } else { out }
}

/// First credited artist, for sources that index only one.
pub fn main_artist(artist: &str) -> String {
    let mut end = artist.len();
    let lower = artist.to_ascii_lowercase();
    for sep in [", ", "; ", " feat", " ft.", " x ", " & ", " / "] {
        if let Some(i) = lower.find(sep) {
            if i > 0 {
                end = end.min(i);
            }
        }
    }
    artist[..end].trim().to_string()
}

/// Dice similarity on character pairs, 0 to 1.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (normalize(a), normalize(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let pairs = |s: &str| -> Vec<(char, char)> {
        let c: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (pa, mut pb) = (pairs(&a), pairs(&b));
    if pa.is_empty() || pb.is_empty() {
        return 0.0;
    }
    let total = pa.len() + pb.len();
    let mut hits = 0;
    for p in pa {
        if let Some(i) = pb.iter().position(|q| *q == p) {
            pb.swap_remove(i);
            hits += 1;
        }
    }
    2.0 * hits as f64 / total as f64
}

/// 0 to 1. Below [`ACCEPT`] it is a different song.
pub fn score(want: &Track, got: &Track) -> f64 {
    let title = similarity(&clean_title(&want.title), &clean_title(&got.title));
    let artist = if want.artist.trim().is_empty() {
        0.8
    } else {
        let full = similarity(&want.artist, &got.artist);
        let main = similarity(&main_artist(&want.artist), &main_artist(&got.artist));
        let (w, g) = (normalize(&main_artist(&want.artist)), normalize(&got.artist));
        full.max(main).max(if !w.is_empty() && g.contains(&w) { 0.95 } else { 0.0 })
    };
    let duration = if want.duration <= 0.0 || got.duration <= 0.0 {
        0.85
    } else {
        // Two seconds off is the same recording; ten is another version.
        let off = (want.duration - got.duration).abs();
        (1.0 - (off - 2.0).max(0.0) / 8.0).max(0.0)
    };
    if title < 0.5 {
        return title * 0.5;
    }
    title * 0.45 + artist * 0.3 + duration * 0.25
}

pub const ACCEPT: f64 = 0.72;

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, artist: &str, duration: f64) -> Track {
        Track { title: title.into(), artist: artist.into(), album: String::new(), duration }
    }

    #[test]
    fn titles_lose_their_baggage() {
        assert_eq!(clean_title("Paper Boats (feat. Somebody) - Remastered 2011"), "Paper Boats");
        assert_eq!(clean_title("Paper Boats [Deluxe Edition]"), "Paper Boats");
        assert_eq!(clean_title("Paper Boats (Slow)"), "Paper Boats (Slow)");
        assert_eq!(clean_title("Tide - Live at Home"), "Tide - Live at Home");
        assert_eq!(clean_title("Lift Off"), "Lift Off");
        assert_eq!(clean_title("(feat. X)"), "(feat. X)");
    }

    #[test]
    fn same_song_beats_lookalikes() {
        let want = t("Paper Boats (feat. Mo)", "The Harbour & Mo", 201.0);
        assert!(score(&want, &t("Paper Boats", "The Harbour", 202.0)) > 0.9);
        assert!(score(&want, &t("Paper Boats", "Someone Else", 260.0)) < ACCEPT);
        assert!(score(&want, &t("Stone Boats", "The Harbour", 201.0)) < 0.95);
        assert!(score(&want, &t("Other", "The Harbour", 201.0)) < ACCEPT);
    }

    #[test]
    fn hindi_titles_survive() {
        assert_eq!(normalize("तेरी याद"), "तेरी याद");
        assert!(similarity("तेरी याद", "तेरी बात") < 0.95);
    }
}
