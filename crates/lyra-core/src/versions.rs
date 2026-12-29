//! Several versions of one song's lyrics: how far apart they are in time, and what one can
//! learn from another.

use crate::matcher::normalize;
use crate::model::{Lyrics, Section, Word};
use crate::timing::is_unspaced;

/// How two versions of the same words differ in time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    /// How much later the lines of the first start than those of the second.
    pub by: f64,
    /// Three of four lines are within this of `by`.
    pub loose: f64,
}

/// None when most of their words are not the same.
pub fn apart(a: &Lyrics, b: &Lyrics) -> Option<Apart> {
    let (a, b) = (spell(a), spell(b));
    let pairs = shared(&a, &b);
    if pairs.is_empty() || pairs.len() * 2 < a.len().min(b.len()) {
        return None;
    }
    // A word alone can be the same by chance; three in a row are the same place.
    let sure = |p: &&[(usize, usize)]| p[2] == (p[0].0 + 2, p[0].1 + 2) && b[p[0].1].opens;
    let mut off: Vec<f64> = pairs.windows(3).filter(sure).map(|p| a[p[0].0].start - b[p[0].1].start).collect();
    if off.len() < 4 {
        return None;
    }
    off.sort_by(f64::total_cmp);
    let by = off[off.len() / 2];
    off.iter_mut().for_each(|o| *o = (*o - by).abs());
    off.sort_by(f64::total_cmp);
    Some(Apart { by, loose: off[off.len() * 3 / 4] })
}

/// Mends words that were torn apart, "clock s" say, where the other version has the same
/// letters in one, and those that were starred out. The times stay.
pub fn mend(l: &mut Lyrics, by: &Lyrics) {
    let (a, b) = (spell(l), spell(by));
    let mut pairs = shared(&a, &b);
    pairs.push((a.len(), b.len()));
    // Between the words that both have: where others stand, how many, and what belongs there.
    let mut wrong = Vec::new();
    let mut from = (0, 0);
    for (i, j) in pairs {
        let (mut here, there) = (&a[from.0..i], &b[from.1..j]);
        from = (i + 1, j + 1);
        let mut words = Vec::new();
        while let Some(first) = here.first() {
            let whole = there.iter().filter(|t| t.alone).find_map(|t| Some((pieces(here, &t.text)?, t)));
            let n = whole.map_or(1, |w| w.0);
            words.push((first, n, whole.map(|w| w.1)));
            here = &here[n..];
        }
        let even = words.len() == there.len();
        for (k, (first, n, whole)) in words.into_iter().enumerate() {
            let starred = even && first.text == STARS && there[k].alone;
            if let Some(word) = whole.or_else(|| starred.then(|| &there[k])) {
                wrong.push((first, n, word));
            }
        }
    }
    // From the end, so that the places before stay what they are.
    for (first, n, word) in wrong.into_iter().rev() {
        let words = &mut l.lines[first.line].words;
        let last = &words[first.word + n - 1];
        let (end, space_after) = (last.end, last.space_after);
        let mut text = by.lines[word.line].words[word.word].text.clone();
        // The other may begin a line there, or not.
        let was = Some(&words[first.word].text).filter(|w| n > 1 && *w != "i").and_then(|w| w.chars().next());
        if let (Some(was), Some(is)) = (was, text.chars().next()) {
            if was.to_lowercase().eq(is.to_lowercase()) {
                text.replace_range(..is.len_utf8(), was.encode_utf8(&mut [0; 4]));
            }
        }
        words.splice(first.word..first.word + n, [Word { text, start: first.start, end, space_after }]);
    }
}

fn named(l: &Lyrics) -> bool {
    l.lines.iter().any(|l| l.opens.is_some_and(|o| o != Section::Any))
}

/// Learns from another version of the same words what the parts of the song are called and who
/// sings which line, as far as this one does not say so itself. Words and times stay.
pub fn learn(l: &mut Lyrics, from: &Lyrics) {
    let marked = |l: &Lyrics| l.lines.iter().skip(1).any(|l| l.opens.is_some());
    let parts = !marked(l) && marked(from) || !named(l) && named(from);
    let voices = !l.voices() && from.voices();
    if !parts && !voices {
        return;
    }
    let (a, b) = (spell(l), spell(from));
    let pairs = shared(&a, &b);
    if pairs.len() * 2 < a.len().min(b.len()) {
        return;
    }
    if parts {
        for (line, n) in places(l, from, &a, &b, &pairs) {
            // Where the others agree on the line before or after it, they know better.
            let agreed = |i: &usize| l.lines.get(*i).is_some_and(|l| l.agreed > 0.5);
            let line = [line, line + 1, line.wrapping_sub(1)].into_iter().find(agreed).unwrap_or(line);
            l.lines[line].opens = from.lines[n].opens;
        }
    }
    if voices {
        let mut votes = vec![Vec::new(); l.lines.len()];
        pairs.iter().for_each(|(i, j)| votes[a[*i].line].push(b[*j].line));
        let mut last = (0, false);
        for (line, votes) in l.lines.iter_mut().zip(votes) {
            let singer = |n: &usize| (from.lines[*n].singer, from.lines[*n].other_voice);
            let count = |s| votes.iter().filter(|v| singer(v) == s).count();
            last = votes.iter().map(singer).max_by_key(|s| count(*s)).unwrap_or(last);
            (line.singer, line.other_voice) = last;
        }
    }
}

/// Learns from others who wrote the same words down where the parts of the song begin. They do not
/// all agree, so every line gets to know how many of them have a part begin with it.
pub fn agree<'a>(l: &mut Lyrics, others: impl IntoIterator<Item = &'a Lyrics>) {
    let a = spell(l);
    let mut seen: Vec<Vec<(String, bool)>> = Vec::new();
    let mut all: Vec<Vec<usize>> = Vec::new();
    for o in others {
        // Whoever copied it from another has nothing of their own to say.
        let text: Vec<_> = o.lines.iter().map(|l| (l.text(), l.opens.is_some())).collect();
        if seen.contains(&text) {
            continue;
        }
        seen.push(text);
        let b = spell(o);
        let pairs = shared(&a, &b);
        if pairs.len() * 2 >= a.len().min(b.len()) {
            let lines: Vec<usize> = places(l, o, &a, &b, &pairs).into_iter().map(|p| p.0).filter(|i| *i > 0).collect();
            if sound(&lines, l.lines.len()) && !all.contains(&lines) {
                all.push(lines);
            }
        }
    }
    if all.is_empty() {
        return;
    }
    let any = |o: Option<Section>| o.is_none_or(|o| o == Section::Any);
    for (i, line) in l.lines.iter_mut().enumerate() {
        line.agreed = all.iter().filter(|m| m.contains(&i)).count() as f32 / all.len() as f32;
        if any(line.opens) {
            line.opens = (line.agreed >= 0.5).then_some(Section::Any);
        }
    }
    // A name that nobody else has a part begin at belongs to the line beside it where they all do.
    for i in 1..l.lines.len() {
        let there = |j: &usize| l.lines.get(*j).is_some_and(|l| l.agreed > 0.9 && any(l.opens));
        if let Some(j) = [i - 1, i + 1].into_iter().find(there).filter(|_| !any(l.lines[i].opens) && l.lines[i].agreed < 0.1) {
            l.lines[j].opens = l.lines[i].opens.take();
        }
    }
}

/// Takes over from another version, of which more is known, where the parts begin and who sings.
pub fn follow(l: &mut Lyrics, from: &Lyrics) {
    let (a, b) = (spell(l), spell(from));
    let pairs = shared(&a, &b);
    if pairs.len() * 2 >= a.len().min(b.len()) {
        let places = places(l, from, &a, &b, &pairs);
        if places.len() > 1 {
            let own = named(l);
            l.lines.iter_mut().filter(|l| !own || l.opens == Some(Section::Any)).for_each(|l| l.opens = None);
            for (line, n) in places {
                let line = &mut l.lines[line];
                line.agreed = from.lines[n].agreed;
                line.opens = line.opens.or(from.lines[n].opens);
            }
        }
    }
    learn(l, from);
}

/// Whether these can be the first lines of the parts of a song of so many lines. Some texts have
/// hardly a blank line in them, and some one after every line.
pub fn sound(marks: &[usize], lines: usize) -> bool {
    let ends = || marks.iter().copied().chain([lines]);
    let short = std::iter::once(0).chain(marks.iter().copied()).zip(ends()).filter(|(a, b)| b - a < 2).count();
    let long = lines as f32 / (marks.len() + 1) as f32;
    marks.len() > 1 && (1.8..=14.0).contains(&long) && short * 2 <= marks.len()
}

/// The lines with which a part begins in another version: each as a line of this one, and there.
fn places(l: &Lyrics, from: &Lyrics, a: &[Spelled], b: &[Spelled], pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for n in (0..from.lines.len()).filter(|n| from.lines[*n].opens.is_some()) {
        // The first of its lines that is also here.
        let end = (n + 1..from.lines.len()).find(|k| from.lines[*k].opens.is_some()).unwrap_or(from.lines.len());
        let at = |k: usize| {
            // Its first words, most of which stand in the same line here. One alone may only look like it.
            let first = pairs.iter().skip_while(|p| b[p.1].line < k).take_while(|p| b[p.1].line == k && b[p.1].word < 5);
            let first: Vec<(&Spelled, &Spelled)> = first.map(|p| (&a[p.0], &b[p.1])).collect();
            let count = |line: usize| first.iter().filter(|f| f.0.line == line).count();
            let here = first.iter().map(|f| f.0.line).max_by_key(|l| (count(*l), std::cmp::Reverse(*l)))?;
            let (was, word) = first.iter().find(|f| f.0.line == here)?;
            // It may be the end of a longer line here, and what begins is the next one.
            let late = was.word > word.word + 2 && was.word * 2 > l.lines[here].words.len();
            Some(here + late as usize).filter(|h| *h < l.lines.len())
        };
        let Some(here) = (n..end).find_map(at) else { continue };
        // Not before the part that came before it.
        if out.last().is_none_or(|o| o.0 < here) {
            out.push((here, n));
        }
    }
    out
}

/// How many of these, two at least, spell the word together.
fn pieces(a: &[Spelled], word: &str) -> Option<usize> {
    let mut rest = word;
    for (n, t) in a.iter().enumerate() {
        if !t.alone || n > 0 && (t.line, t.word) != (a[0].line, a[0].word + n) {
            return None;
        }
        rest = rest.strip_prefix(t.text.as_str())?;
        if rest.is_empty() {
            return (n > 0).then_some(n + 1);
        }
    }
    None
}

/// How a word is spelled that was starred out.
const STARS: &str = "*";

/// A word in a form that can be compared, and where it stands.
struct Spelled {
    text: String,
    start: f64,
    line: usize,
    word: usize,
    /// It is all there is of that word.
    alone: bool,
    /// The first of its line.
    opens: bool,
}

fn spell(l: &Lyrics) -> Vec<Spelled> {
    let mut out = Vec::new();
    for (line, words) in l.lines.iter().map(|l| &l.words).enumerate() {
        let mut opens = true;
        for (word, w) in words.iter().enumerate() {
            let text = if w.text.contains("**") { STARS.into() } else { normalize(&w.text) };
            // Some time these scripts by the character, and others by the word.
            let parts: Vec<String> = if text.chars().any(is_unspaced) {
                text.chars().filter(|c| *c != ' ').map(String::from).collect()
            } else {
                text.split(' ').filter(|p| !p.is_empty()).map(String::from).collect()
            };
            let alone = parts.len() == 1 && !text.chars().any(is_unspaced);
            out.extend(parts.into_iter().map(|text| Spelled { text, start: w.start, line, word, alone, opens: std::mem::take(&mut opens) }));
        }
    }
    // Longer than any song; a file with more would only take long.
    out.truncate(3000);
    out
}

/// The longest run of words, with gaps, that both have, as places in each.
fn shared(a: &[Spelled], b: &[Spelled]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    // Numbers are quicker to compare than words.
    let mut known = std::collections::HashMap::new();
    let mut number = |s: &[Spelled]| -> Vec<usize> {
        s.iter()
            .map(|t| {
                let next = known.len();
                *known.entry(t.text.clone()).or_insert(next)
            })
            .collect()
    };
    let (x, y) = (number(a), number(b));
    // How many of them are left from the i-th word of one and the j-th of the other.
    let mut left = vec![0u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            left[at(i, j)] = if x[i] == y[j] { left[at(i + 1, j + 1)] + 1 } else { left[at(i + 1, j)].max(left[at(i, j + 1)]) };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if x[i] == y[j] {
            pairs.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if left[at(i + 1, j)] >= left[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::estimate_line;

    fn lines(all: &[(f64, &str)]) -> Lyrics {
        let next = |i: usize| all.get(i + 1).map(|n| n.0);
        let lines = all.iter().enumerate().map(|(i, (t, w))| estimate_line(w, *t, next(i))).collect();
        Lyrics { lines, sync: crate::Sync::Line, source: String::new() }
    }

    const VERSE: [(f64, &str); 8] = [
        (10.0, "Paper boats on a silver river"),
        (13.0, "I let them go where the water goes"),
        (16.5, "float on, float on"),
        (20.0, "Every light in the harbour knows"),
        (23.0, "how to sing you home"),
        (27.0, "float on, float on"),
        (30.0, "hold the morning in your hands"),
        (34.0, "and we float on again"),
    ];

    #[test]
    fn versions_are_compared_by_their_lines() {
        let a = lines(&VERSE);
        assert_eq!(apart(&a, &a), Some(Apart { by: 0.0, loose: 0.0 }));
        // Later, spelled a little differently, a line split in two and another one missing.
        let late = lines(&[
            (11.2, "paper boats on a silver river!"),
            (14.2, "I let them go"),
            (15.0, "where the water goes"),
            (17.7, "Float on, float on"),
            (21.3, "every light in the harbor knows"),
            (24.2, "how to sing you home"),
            (31.2, "hold the mornin\u{2019} in your hands"),
            (35.2, "and we float on again"),
        ]);
        let d = apart(&late, &a).unwrap();
        assert!((d.by - 1.2).abs() < 0.05 && d.loose < 0.15, "{d:?}");
        let back = apart(&a, &late).unwrap();
        assert!((back.by + 1.2).abs() < 0.05, "{back:?}");
        // The same words around a longer break.
        let mut other = VERSE;
        other[4..].iter_mut().for_each(|l| l.0 += 20.0);
        assert!(apart(&lines(&other), &a).unwrap().loose > 5.0);
        let song = lines(&[(1.0, "another song"), (2.0, "with other words in it"), (3.0, "about something else"), (4.0, "and no boats")]);
        assert_eq!(apart(&song, &a), None);
        assert_eq!(apart(&song, &Lyrics { lines: vec![], ..song.clone() }), None);
    }

    #[test]
    fn scripts_without_spaces_are_compared_too() {
        let a = lines(&[(1.0, "月が綺麗ですね"), (4.0, "川の上の紙の舟"), (7.0, "銀色の光の中"), (10.0, "また会える日まで")]);
        let mut b = a.clone();
        b.shift(0.8);
        // Timed by the word, where the other is timed by the character.
        for l in &mut b.lines {
            let (first, text) = (l.words[0].clone(), l.text());
            l.words = vec![Word { text, ..first }];
        }
        assert!((apart(&b, &a).unwrap().by - 0.8).abs() < 1e-6);
        let same = b.clone();
        mend(&mut b, &a);
        assert_eq!(b, same);
    }

    #[test]
    fn parts_and_singers_are_learned_from_another_version() {
        let mut a = lines(&VERSE);
        // The same with other line breaks, blank lines, and a heading with a name.
        let text = "[00:01.00]paper boats\n[00:02.00]on a silver river\n[00:03.00]I let them go where the water goes float on, float on\n\n[00:06.00]Every light in the harbor knows\n[00:07.00]how to sing you home\n[Chorus: Bo]\n[00:09.00]float on, float on\n[00:12.00]hold the morning in your hands and we float on again";
        let b = crate::parse::parse_lrc(text, "").unwrap();
        learn(&mut a, &b);
        let opens: Vec<_> = a.lines.iter().map(|l| l.opens).collect();
        assert_eq!(opens, [None, None, None, Some(Section::Any), None, Some(Section::Chorus), None, None]);
        assert_eq!(a.lines.iter().map(|l| l.singer).collect::<Vec<_>>(), [0, 0, 0, 0, 0, 1, 1, 1]);
        assert!(a.lines[6].other_voice && !a.lines[4].other_voice);
        assert_eq!(a.text(), lines(&VERSE).text());
        // What it knows by now it keeps.
        let was = a.clone();
        learn(&mut a, &lines(&VERSE));
        learn(&mut a, &b);
        assert_eq!(a, was);
        let mut song = lines(&[(1.0, "another song"), (2.0, "with other words in it"), (3.0, "about something else")]);
        let was = song.clone();
        learn(&mut song, &b);
        assert_eq!(song, was);
    }

    #[test]
    fn most_decide_where_a_part_begins() {
        // The text of the verse with a blank line, or a heading, before each of these lines.
        let version = |marks: &[(usize, &str)]| {
            let mut text = String::new();
            for (i, (_, line)) in VERSE.iter().enumerate() {
                marks.iter().filter(|m| m.0 == i).for_each(|m| text += &format!("{}\n", m.1));
                text += &format!("{line}\n");
            }
            crate::parse::from_plain(&text, 60.0, "").unwrap()
        };
        let opens = |l: &Lyrics| l.lines.iter().map(|l| l.opens).collect::<Vec<_>>();
        let blanks = |marks: &[usize]| version(&marks.iter().map(|m| (*m, "")).collect::<Vec<_>>());
        let mut a = lines(&VERSE);
        // Two say so, one not, and one has only copied. A text with one blank, or with one after
        // every line, says nothing.
        let others = [blanks(&[3, 6]), blanks(&[3, 5]), blanks(&[3, 6]), blanks(&[2, 6]), blanks(&[4]), blanks(&[1, 2, 3, 4, 5, 6, 7])];
        agree(&mut a, &others);
        let any = Some(Section::Any);
        assert_eq!(opens(&a), [None, None, None, any, None, None, any, None]);
        assert_eq!(a.lines.iter().map(|l| (l.agreed * 3.0).round() as i32).collect::<Vec<_>>(), [0, 0, 1, 2, 0, 1, 2, 0]);
        // What a part is called may be a line off.
        let mut b = lines(&VERSE);
        b.lines[4].opens = Some(Section::Verse);
        agree(&mut b, &others[..1]);
        assert_eq!(opens(&b), [None, None, None, Some(Section::Verse), None, None, any, None]);
        learn(&mut a, &version(&[(2, "[Verse 1]"), (6, "[Chorus: Bo]")]));
        assert_eq!(opens(&a), [None, None, None, Some(Section::Verse), None, None, Some(Section::Chorus), None]);
        // An older one follows what is known by now. Its own names it keeps.
        let mut old = lines(&VERSE);
        old.lines[1].opens = any;
        let mut own = old.clone();
        own.lines[6].opens = Some(Section::Bridge);
        follow(&mut old, &a);
        follow(&mut own, &a);
        assert_eq!((opens(&old), old.lines[6].agreed), (opens(&a), a.lines[6].agreed));
        assert_eq!((own.lines[1].opens, own.lines[3].opens, own.lines[6].opens), (None, Some(Section::Verse), Some(Section::Bridge)));
        let song = lines(&[(1.0, "another song"), (2.0, "with other words in it"), (3.0, "about something else")]);
        let mut same = a.clone();
        agree(&mut same, [&song]);
        follow(&mut same, &song);
        assert_eq!(same, a);
    }

    #[test]
    fn torn_words_are_mended() {
        let right = lines(&[
            (1.0, "The clock's run out, time's up, over"),
            (4.0, "It's What's left; a way"),
            (7.0, "and l'amour won't go away"),
            (9.0, "you\u{2019}re"),
        ]);
        let mut torn = lines(&[
            (2.0, "The clock s run out time s up over bloah!"),
            (5.0, "it s what s left a way"),
            (8.0, "and l amour ***\u{2019}t go a way"),
            (9.5, "you re"),
        ]);
        let before = torn.clone();
        mend(&mut torn, &right);
        let text: Vec<_> = torn.lines.iter().map(|l| l.text()).collect();
        assert_eq!(text, ["The clock's run out time's up over bloah!", "it's what's left a way", "and l'amour won't go away", "you\u{2019}re"]);
        let (new, old) = (&torn.lines[0].words, &before.lines[0].words);
        assert_eq!((new[1].start, new[1].end), (old[1].start, old[2].end));
        assert_eq!(new[2], old[3]);
        let (new, old) = (&torn.lines[1].words, &before.lines[1].words);
        assert_eq!((new[1].start, new[1].end), (old[2].start, old[3].end));
        // Nothing to learn.
        let mut l = right.clone();
        mend(&mut l, &right);
        assert_eq!(l, right);
        mend(&mut l, &before);
        assert_eq!(l, right);
        mend(&mut l, &Lyrics { lines: vec![], ..right.clone() });
        assert_eq!(l, right);
    }
}
