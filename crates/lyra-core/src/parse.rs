//! Readers for the lyric formats Lyra meets: LRC, word-timed LRC, TTML, YRC and Lyricsfile.

use crate::model::{Line, Lyrics, Section, Sync, Word};
use crate::{parts, timing};

/// Text from a file in any of the ways Windows programs save one.
pub fn decode(bytes: &[u8]) -> String {
    let wide = |b: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| unit([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        // Without a mark: lyrics start with a sign from ASCII, which leaves half of it empty.
        [a, 0, ..] if *a != 0 => wide(bytes, u16::from_le_bytes),
        [0, a, ..] if *a != 0 => wide(bytes, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
            // An old file in the western European code page.
            Err(_) => bytes.iter().map(|b| western(*b)).collect(),
        },
    }
}

fn western(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&b) { HIGH[b as usize - 0x80] } else { b as char }
}

/// Reads any supported format, judged by its content.
pub fn parse_any(text: &str, source: &str) -> Option<Lyrics> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return None;
    }
    if text.starts_with('<') {
        return parse_ttml(text, source);
    }
    if text.lines().any(|l| l.starts_with("lines:")) && text.contains("start_ms:") {
        return parse_lyricsfile(text, source);
    }
    let is_yrc = |l: &str| yrc_header(l.trim()).is_some_and(|(_, _, rest)| rest.starts_with('('));
    if text.lines().any(is_yrc) {
        return parse_yrc(text, source);
    }
    parse_lrc(text, source)
}

/// `[mm:ss.xx]` lines, with optional `<mm:ss.xx>` word stamps.
pub fn parse_lrc(text: &str, source: &str) -> Option<Lyrics> {
    let mut offset = 0.0;
    let mut raw: Vec<(f64, String)> = Vec::new();
    // Headings and blank lines without a time belong to the line after them.
    let mut above: Option<String> = None;
    for line in text.lines() {
        let mut rest = line.trim();
        let mut stamps = Vec::new();
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(close) = inner.find(']') else { break };
            let tag = &inner[..close];
            if let Some(t) = timestamp(tag) {
                stamps.push(t);
            } else if let Some(ms) = tag.strip_prefix("offset:") {
                // A positive LRC offset means the lyrics should come sooner.
                offset = ms.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
            } else if stamps.is_empty() || parts::heading(&rest[..close + 2]).is_some() {
                break;
            }
            rest = inner[close + 1..].trim_start();
        }
        if stamps.is_empty() && !raw.is_empty() | !rest.is_empty() && (rest.is_empty() || parts::heading(rest).is_some()) {
            above = above.filter(|a| !a.is_empty()).or(Some(rest.to_string()));
        }
        for t in &stamps {
            raw.extend(above.iter().map(|a| (*t, a.clone())));
            // "[00:10.00][Chorus] and the first of its lines".
            let (head, body) = rest.find(']').map_or(("", rest), |i| rest.split_at(i + 1));
            if parts::heading(head).is_some() {
                raw.push((*t, head.to_string()));
                if !body.trim().is_empty() {
                    raw.push((*t, body.trim().to_string()));
                }
            } else {
                raw.push((*t, rest.to_string()));
            }
        }
        if !stamps.is_empty() {
            above = None;
        }
    }
    if raw.is_empty() {
        return None;
    }
    raw.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut word_timed = false;
    let mut lines: Vec<Line> = Vec::new();
    let mut blank = false;
    // When the last line with words began, by its stamp.
    let mut last = f64::MIN;
    for i in 0..raw.len() {
        let (t, body) = &raw[i];
        let start = (t - offset).max(0.0);
        if body.chars().all(|c| c.is_whitespace() || is_note(c)) {
            blank = true;
            continue;
        }
        if parts::heading(body).is_some() {
            let words = vec![Word { text: body.clone(), start, end: start, space_after: false }];
            lines.push(Line { start, end: start, words, ..Default::default() });
            continue;
        }
        // Two lines on one stamp are a line and its translation: keep the first.
        if (last - t).abs() < 0.001 || is_credit(body, start) {
            continue;
        }
        last = *t;
        let next = raw[i + 1..].iter().find(|n| n.0 > t + 0.001).map(|n| (n.0 - offset).max(0.0));
        let mut line = match stamped_words(body, start, offset, next) {
            Some(words) => {
                word_timed = true;
                Line { start, end: words.last().unwrap().end, words, ..Default::default() }
            }
            None => timing::estimate_line(body, start, next),
        };
        if !line.words.is_empty() {
            line.opens = std::mem::take(&mut blank).then_some(Section::Any);
            lines.push(line);
        }
    }
    finish(lines, if word_timed { Sync::Word } else { Sync::Line }, source)
}

fn stamped_words(body: &str, start: f64, offset: f64, next: Option<f64>) -> Option<Vec<Word>> {
    if !body.contains('<') {
        return None;
    }
    // Pieces of text, each with the stamp in front of it.
    let mut pieces: Vec<(f64, String)> = vec![(start, String::new())];
    let mut rest = body;
    let mut found = false;
    while let Some(open) = rest.find('<') {
        let Some(close) = rest[open..].find('>') else { break };
        if let Some(t) = timestamp(&rest[open + 1..open + close]) {
            found = true;
            pieces.last_mut().unwrap().1.push_str(&rest[..open]);
            pieces.push(((t - offset).max(0.0), String::new()));
        } else {
            pieces.last_mut().unwrap().1.push_str(&rest[..open + close + 1]);
        }
        rest = &rest[open + close + 1..];
    }
    if !found {
        return None;
    }
    pieces.last_mut().unwrap().1.push_str(rest);
    let mut tokens = Vec::new();
    for i in 0..pieces.len() {
        if pieces[i].1.trim().is_empty() {
            // A space alone still separates words.
            if !pieces[i].1.is_empty() {
                if let Some((_, _, text)) = tokens.last_mut() {
                    let text: &mut String = text;
                    text.push(' ');
                }
            }
            continue;
        }
        let end = pieces.get(i + 1).map(|p| p.0).or(next).unwrap_or(pieces[i].0 + 0.6);
        tokens.push((pieces[i].0, end.min(pieces[i].0 + 4.0), pieces[i].1.clone()));
    }
    let words = join_syllables(tokens);
    (!words.is_empty()).then_some(words)
}

/// NetEase word lyrics: `[start,length](start,length,0)word (start,length,0)word`.
pub fn parse_yrc(text: &str, source: &str) -> Option<Lyrics> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let Some((start, len, mut rest)) = yrc_header(line.trim()) else { continue };
        let mut tokens = Vec::new();
        while let Some(open) = rest.strip_prefix('(') {
            let Some(close) = open.find(')') else { break };
            let nums: Vec<f64> = open[..close].split(',').filter_map(|n| n.trim().parse().ok()).collect();
            let after = &open[close + 1..];
            if nums.len() < 2 {
                break;
            }
            // The words themselves may hold brackets, so look for the next real stamp.
            let end = after
                .char_indices()
                .filter(|(_, c)| *c == '(')
                .map(|(i, _)| i)
                .find(|&i| {
                    after[i + 1..].split_once(')').is_some_and(|(inside, _)| {
                        inside.split(',').count() == 3
                            && inside.split(',').all(|n| n.trim().parse::<i64>().is_ok())
                    })
                })
                .unwrap_or(after.len());
            tokens.push((nums[0] / 1000.0, (nums[0] + nums[1]) / 1000.0, after[..end].to_string()));
            rest = &after[end..];
        }
        let words = join_syllables(tokens);
        let line = Line { start, end: start + len, words, ..Default::default() };
        if !line.words.is_empty() && !is_credit(&line.text(), start) {
            lines.push(line);
        }
    }
    finish(lines, Sync::Word, source)
}

fn yrc_header(line: &str) -> Option<(f64, f64, &str)> {
    let (head, rest) = line.strip_prefix('[')?.split_once(']')?;
    let (a, b) = head.split_once(',')?;
    Some((a.trim().parse::<f64>().ok()? / 1000.0, b.trim().parse::<f64>().ok()? / 1000.0, rest))
}

/// Lyricsfile, the word-timed format of LRCLIB: a small and regular corner of YAML.
pub fn parse_lyricsfile(text: &str, source: &str) -> Option<Lyrics> {
    #[derive(Default)]
    struct Item {
        text: String,
        start: Option<f64>,
        end: Option<f64>,
    }
    let mut found: Vec<(Item, Vec<Item>)> = Vec::new();
    let mut inside = false;
    // How far in the keys of a line stand; those of its words stand further in.
    let mut depth = 0;
    let mut rows = text.lines().peekable();
    let indent = |row: &str| row.len() - row.trim_start_matches(' ').len();
    while let Some(row) = rows.next() {
        let mut at = indent(row);
        let mut body = row[at..].trim_end();
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        if at == 0 && !body.starts_with('-') {
            inside = body.starts_with("lines:");
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(rest) = body.strip_prefix("- ") {
            body = rest.trim_start_matches(' ');
            at += 2 + rest.len() - body.len();
            match found.last_mut() {
                Some((_, words)) if at > depth => words.push(Item::default()),
                _ => {
                    depth = at;
                    found.push(Default::default());
                }
            }
        }
        let (Some((key, value)), Some((line, words))) = (body.split_once(':'), found.last_mut()) else { continue };
        let item = if at <= depth { line } else if let Some(w) = words.last_mut() { w } else { continue };
        let value = value.trim();
        let seconds = value.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).map(|ms| ms / 1000.0);
        match key {
            "start_ms" => item.start = seconds,
            "end_ms" => item.end = seconds,
            "text" if value.starts_with(['|', '>']) => {
                while let Some(more) = rows.next_if(|r| indent(r) > at) {
                    item.text.push_str(more.trim());
                    item.text.push(' ');
                }
            }
            "text" => item.text = scalar(value),
            _ => {}
        }
    }

    let mut word_timed = false;
    let mut lines = Vec::new();
    for (i, (line, words)) in found.iter().enumerate() {
        let timed: Vec<(f64, &Item)> = words.iter().filter_map(|w| Some((w.start?, w))).collect();
        let Some(start) = timed.first().map(|w| w.0).or(line.start) else { continue };
        let next = found[i + 1..].iter().filter_map(|l| l.0.start).find(|n| *n > start);
        let end = line.end.filter(|e| *e > start).or(next);
        if is_credit(&line.text, start) {
            continue;
        }
        if timed.is_empty() {
            lines.push(timing::estimate_line(&line.text, start, end));
            continue;
        }
        word_timed = true;
        // Pieces end in a space where the word does. Some tools leave all of those out.
        let bare = line.text.trim().contains(' ') && !timed.iter().any(|(_, w)| w.text.contains(' '));
        let tokens = (0..timed.len()).map(|k| {
            let (from, w) = timed[k];
            let to = w.end.or(timed.get(k + 1).map(|n| n.0)).unwrap_or_else(|| {
                // Where the last word ends is often a guess, and too early to have been sung.
                end.unwrap_or(from).max(from + 0.15 * timing::weight(&w.text))
            });
            (from, to.min(from + 4.0), w.text.clone() + if bare { " " } else { "" })
        });
        lines.push(Line { start, end: start, words: join_syllables(tokens.collect()), ..Default::default() });
    }
    lines.retain(|l| !l.words.is_empty());
    finish(lines, if word_timed { Sync::Word } else { Sync::Line }, source)
}

/// A YAML value on one row, always as text: a sung "yes" or "1999" is only that.
fn scalar(s: &str) -> String {
    let mut out = String::new();
    if let Some(s) = s.strip_prefix('\'') {
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' && chars.next_if_eq(&'\'').is_none() {
                break;
            }
            out.push(c);
        }
    } else if let Some(s) = s.strip_prefix('"') {
        let mut chars = s.chars();
        while let Some(c) = chars.next().filter(|c| *c != '"') {
            if c != '\\' {
                out.push(c);
                continue;
            }
            let code = match chars.next() {
                Some('n' | 'r' | 't' | '_' | 'N' | 'L' | 'P') => Some(' '),
                Some(k @ ('x' | 'u' | 'U')) => {
                    let digits: String = chars.by_ref().take(if k == 'x' { 2 } else if k == 'u' { 4 } else { 8 }).collect();
                    u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32)
                }
                other => other,
            };
            out.extend(code);
        }
    } else {
        out.push_str(s.split(" #").next().unwrap_or(s).trim_end());
    }
    out
}

/// TTML, as Apple Music and most word-timing tools write it.
pub fn parse_ttml(text: &str, source: &str) -> Option<Lyrics> {
    let doc = roxmltree::Document::parse(text).ok()?;
    let attr = |n: roxmltree::Node, name: &str| -> Option<String> {
        n.attributes().find(|a| a.name() == name).map(|a| a.value().to_string())
    };
    let mut word_timed = false;
    let (mut inside, mut missed) = (None, None);
    let mut singers: Vec<String> = Vec::new();
    let mut lines = Vec::new();
    for p in doc.descendants().filter(|n| n.has_tag_name_local("p")) {
        let Some(start) = attr(p, "begin").and_then(|t| timestamp(&t)) else { continue };
        let end = attr(p, "end").and_then(|t| timestamp(&t)).unwrap_or(start + 3.0);
        // The part it is in: the first line of each is where that begins.
        let part = p.ancestors().find(|n| n.has_tag_name_local("div"));
        let opens = part.filter(|d| Some(d.id()) != inside).map(|d| {
            let name = attr(d, "song-part").or(attr(d, "songPart")).unwrap_or_default();
            parts::heading(&format!("[{name}]")).map_or(Section::Any, |h| h.0)
        });
        inside = part.map(|d| d.id());
        let singer = attr(p, "agent").map(|a| {
            singers.iter().position(|s| *s == a).unwrap_or_else(|| {
                singers.push(a);
                singers.len() - 1
            })
        });
        let mut tokens: Vec<(f64, f64, String)> = Vec::new();
        for child in p.children() {
            if child.is_text() {
                let t = child.text().unwrap_or("");
                if let Some(last) = tokens.last_mut() {
                    if t.starts_with(char::is_whitespace) {
                        last.2.push(' ');
                    }
                }
                continue;
            }
            // Translations, romanisation and backing vocals are not the sung line.
            if attr(child, "role").is_some() {
                continue;
            }
            let Some(b) = attr(child, "begin").and_then(|t| timestamp(&t)) else { continue };
            let e = attr(child, "end").and_then(|t| timestamp(&t)).unwrap_or(b + 0.4);
            tokens.push((b, e, child.text().unwrap_or("").to_string()));
        }
        let mut line = if tokens.is_empty() {
            let t: String = p.descendants().filter_map(|n| n.is_text().then(|| n.text()).flatten()).collect();
            timing::estimate_line(&t, start, Some(end))
        } else {
            word_timed = true;
            Line { start, end, words: join_syllables(tokens), ..Default::default() }
        };
        line.singer = singer.unwrap_or(0).min(u8::MAX as usize) as u8;
        line.other_voice = line.singer % 2 == 1;
        line.opens = opens.or(std::mem::take(&mut missed));
        if line.words.is_empty() {
            missed = line.opens;
        } else {
            lines.push(line);
        }
    }
    finish(lines, if word_timed { Sync::Word } else { Sync::Line }, source)
}

trait LocalName {
    fn has_tag_name_local(&self, name: &str) -> bool;
}
impl LocalName for roxmltree::Node<'_, '_> {
    fn has_tag_name_local(&self, name: &str) -> bool {
        self.is_element() && self.tag_name().name() == name
    }
}

/// Lyrics without times, spread over the song so there is still something to follow.
pub fn from_plain(text: &str, duration: f64, source: &str) -> Option<Lyrics> {
    let mut body: Vec<(&str, bool)> = Vec::new();
    let mut blank = false;
    for l in text.lines().map(str::trim) {
        blank |= l.is_empty();
        if !l.is_empty() {
            body.push((l, std::mem::take(&mut blank)));
        }
    }
    if body.is_empty() || duration < 20.0 {
        return None;
    }
    let weight = |l: &str| l.chars().count().max(8) as f64;
    let total: f64 = body.iter().map(|l| weight(l.0)).sum();
    let (from, span) = (duration * 0.06, duration * 0.86);
    let mut t = from;
    let mut lines = Vec::new();
    for (l, blank) in body {
        let len = weight(l) / total * span;
        let opens = blank.then_some(Section::Any);
        lines.push(Line { opens, ..timing::estimate_line(l, t, Some(t + len)) });
        t += len;
    }
    finish(lines, Sync::Plain, source)
}

/// Joins timed syllables into words: a piece that does not end in a space
/// belongs to the piece after it, except in scripts that do not use spaces.
fn join_syllables(tokens: Vec<(f64, f64, String)>) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut open = false;
    for (start, end, text) in tokens {
        let end = end.max(start + 0.02);
        let ends_word = text.ends_with(char::is_whitespace);
        if text.starts_with(char::is_whitespace) {
            open = false;
            if let Some(w) = words.last_mut() {
                w.space_after = true;
            }
        }
        // One stamp can cover several words.
        let parts: Vec<&str> = text.split_whitespace().collect();
        let n = parts.len();
        for (i, part) in parts.iter().enumerate() {
            let (a, b) = (
                start + (end - start) * i as f64 / n as f64,
                start + (end - start) * (i + 1) as f64 / n as f64,
            );
            let unspaced = part.chars().any(timing::is_unspaced);
            match words.last_mut() {
                Some(w) if open && !unspaced && !w.text.chars().any(timing::is_unspaced) => {
                    w.text.push_str(part);
                    w.end = b;
                    w.space_after = i + 1 < n || ends_word;
                }
                _ => words.push(Word {
                    text: part.to_string(),
                    start: a,
                    end: b,
                    space_after: i + 1 < n || ends_word,
                }),
            }
            open = i + 1 == n && !ends_word;
        }
    }
    words
}

/// A sign that music plays, which nobody sings.
fn is_note(c: char) -> bool {
    matches!(c, '\u{2669}'..='\u{266c}' | '\u{1f3b5}' | '\u{1f3b6}')
}

/// Takes out what is not sung: who plays the drums, notes, and dots by the dozen.
pub fn tidy(lines: &mut Vec<Line>) {
    let mut opens = None;
    lines.retain_mut(|line| {
        opens = line.opens.or(opens);
        if is_credit(&line.text(), line.start) {
            return false;
        }
        for w in line.words.iter_mut().filter(|w| w.text.contains(is_note) || w.text.contains("....")) {
            let mut text = String::new();
            let mut dots = 0;
            for c in w.text.chars().filter(|c| !is_note(*c)) {
                dots = if c == '.' { dots + 1 } else { 0 };
                match dots {
                    0..=3 => text.push(c),
                    // Three were there already.
                    4 => {
                        text.truncate(text.len() - 3);
                        text.push('\u{2026}');
                    }
                    _ => {}
                }
            }
            w.text = text;
        }
        line.words.retain(|w| !w.text.is_empty());
        if !line.words.is_empty() {
            line.opens = opens.take();
        }
        !line.words.is_empty()
    });
}

fn finish(mut lines: Vec<Line>, sync: Sync, source: &str) -> Option<Lyrics> {
    lines.sort_by(|a, b| a.start.total_cmp(&b.start));
    tidy(&mut lines);
    parts::mark(&mut lines);
    for line in &mut lines {
        // Chinese files put wide brackets and commas around English words too.
        if !line.words.iter().any(|w| w.text.chars().any(timing::is_unspaced)) {
            let narrow = |c: char| if matches!(c, '\u{ff01}'..='\u{ff5e}') { char::from_u32(c as u32 - 0xfee0).unwrap_or(c) } else { c };
            line.words.iter_mut().for_each(|w| w.text = w.text.chars().map(narrow).collect());
        }
        if let (Some(first), Some(last)) = (line.words.first(), line.words.last()) {
            line.start = first.start;
            line.end = last.end.max(line.start + 0.1);
        }
    }
    (!lines.is_empty()).then(|| Lyrics { lines, sync, source: source.to_string() })
}

/// `mm:ss.xx`, `h:mm:ss.xxx`, `ss.xx`, `12.3s` or `1500ms`, in seconds.
fn timestamp(s: &str) -> Option<f64> {
    let s = s.trim();
    if !s.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    if let Some(ms) = s.strip_suffix("ms") {
        return ms.parse::<f64>().ok().map(|v| v / 1000.0);
    }
    let s = s.strip_suffix('s').unwrap_or(s);
    let mut parts: Vec<&str> = s.split(':').collect();
    // Some files write mm:ss:xx.
    let mut extra = 0.0;
    if parts.len() == 3 && !parts[2].contains('.') && parts[0].len() == 2 && parts[2].len() == 2 {
        extra = parts.pop()?.parse::<f64>().ok()? / 100.0;
    }
    let mut total = 0.0;
    for p in parts {
        total = total * 60.0 + p.parse::<f64>().ok().filter(|v| v.is_finite())?;
    }
    Some(total + extra)
}

/// "Written by: ..." and its Chinese forms, which open many files, and who plays the drums,
/// with which some end.
fn is_credit(text: &str, start: f64) -> bool {
    let t = text.trim().to_lowercase();
    const CJK: [&str; 28] = [
        "作词", "作曲", "编曲", "制作", "混音", "母带", "录音", "监制", "出品", "吉他", "贝斯", "鼓", "和声", "作詞", "編曲", "发行",
        "编辑", "歌词", "歌手", "演唱", "原唱", "翻唱", "策划", "统筹", "后期", "弦乐", "键盘", "钢琴",
    ];
    const LATIN: [&str; 12] = [
        "written by", "produced by", "composed by", "lyrics by", "music by", "lyricist", "composer",
        "producer", "arranged by", "mixed by", "mastered by", "mixing engineer",
    ];
    // What people do on a record, and what else is written on its sleeve.
    const ROLES: &str = " writer writers songwriter songwriters lyricist lyricists lyrics composer composers composition author authors \
        producer producers coproducer coproducers production produced arranger arrangers arrangement arranged programmer programming programmed \
        engineer engineers engineering engineered mixer mixers mixing mixed mix master mastering mastered recording recorded recordist audio sound \
        studio studios personnel vocal vocals vocalist vocalists singer singers voice voices choir choirs lead backing background operatic \
        additional assistant associated executive co guest featured featuring performer performers performed musician musicians \
        guitar guitars guitarist bass bassist drum drums drummer percussion percussionist piano pianist keyboard keyboards synth synths \
        synthesizer synthesizers organ strings string violin violins viola cello saxophone sax trumpet trombone horn horns brass flute clarinet \
        harmonica harp banjo mandolin ukulele accordion timpani gong handclaps clapping stamping loop loops sampler sample samples conducting \
        conductor conducted orchestra orchestration acoustic electric electronic rhythm slide steel pedal string 12string 6string double lyricon emulator rhodes \
        album title artist artists label publisher published copyright and by the of on ";
    const PLACES: [&str; 8] = ["recorded at ", "recorded by ", "mixed at ", "mixed by ", "mastered at ", "mastered by ", "engineered by ", "published by "];
    let Some((head, rest)) = t.split_once([':', '：']) else {
        return start < 1.0 && LATIN.iter().any(|k| t.starts_with(k)) || PLACES.iter().any(|k| t.starts_with(k));
    };
    let bare: String = head.chars().filter(|c| !c.is_whitespace()).collect();
    let roles: Vec<String> = head.split(|c: char| c.is_whitespace() || "&/,+".contains(c)).map(|w| w.replace(['-', '.'], "")).filter(|w| !w.is_empty()).collect();
    let is_role = |w: &String| ROLES.contains(&format!(" {w} "));
    // "Yamaha CS-80 Synthesizer : Somebody", with a space that nobody writes in a sentence.
    let who = text.split_once([':', '：']).map_or("", |t| t.1.trim_start());
    let named = || head.ends_with(' ') && roles.len() < 8 && roles.last().is_some_and(is_role) && who.starts_with(char::is_uppercase);
    CJK.iter().any(|k| bare.starts_with(k)) || LATIN.iter().any(|k| t.starts_with(k)) || !rest.trim().is_empty() && !roles.is_empty() && (roles.iter().all(is_role) || named())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_from_any_editor() {
        let want = "[00:01.00]déjà vu — “señor”";
        let wide = |f: fn(u16) -> [u8; 2]| want.encode_utf16().flat_map(f).collect::<Vec<u8>>();
        for bytes in [
            want.as_bytes().to_vec(),
            [&[0xef, 0xbb, 0xbf], want.as_bytes()].concat(),
            wide(u16::to_le_bytes),
            wide(u16::to_be_bytes),
            [vec![0xff, 0xfe], wide(u16::to_le_bytes)].concat(),
            [vec![0xfe, 0xff], wide(u16::to_be_bytes)].concat(),
            b"[00:01.00]d\xe9j\xe0 vu \x97 \x93se\xf1or\x94".to_vec(),
        ] {
            assert_eq!(decode(&bytes), want);
        }
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn lrc_reads_stamps_offset_repeats_and_translation() {
        let l = parse_lrc(
            "[ar:Someone]\n[offset:+500]\n[00:10.50]paper boats\n[00:10.50]translated\n[00:14.00][00:20.00]float on\n[00:24.00]\n",
            "t",
        )
        .unwrap();
        let texts: Vec<_> = l.lines.iter().map(Line::text).collect();
        assert_eq!(texts, ["paper boats", "float on", "float on"]);
        assert!((l.lines[0].start - 10.0).abs() < 1e-6);
        assert_eq!(l.sync, Sync::Line);
        // The empty stamp ends the last line.
        assert!(l.lines[2].end <= 23.5 + 1e-6);
    }

    #[test]
    fn only_what_is_sung_is_left() {
        for text in [
            "Bass Guitar : John Deacon", "Drums, Timpani & Gong : Roger Taylor", "Writers:Jeff Bhasker/Pusha T", "12-String Acoustic Guitar : Glenn Frey",
            "Co-producers: Emile", "编 辑 ：Moonspell", "作词 : 方文山", "Backing Vocals & Choirs : Axl Rose / Slash", "Album:A Fever", "Lyrics by: Somebody",
            "Yamaha CS-80 Synthesizer : Michael Jackson", "12- & 6-String Electric Guitars : Don Felder", "Recorded at Westlake Recording Studios",
        ] {
            assert!(is_credit(text, 90.0), "{text}");
        }
        for text in ["I'm a woman's man: no time to talk", "She's coming in 12:30 flight", "Lead me on", "Drums", "Singin: don't worry", "女：你好", "Both: sing", ": on", "Voices:", "I hear the drums : boom", "\u{130}\u{130}: \u{130}"] {
            assert!(!is_credit(text, 90.0), "{text}");
        }
        let text = "[00:00.50]Writers: Mo\n[00:10.00]paper boats ♪\n[00:13.00]♪\n[00:20.00]float.......on......\n[00:24.00]Piano : Bo\n[00:26.00]wait... for me\n[00:30.00]Mixer : Bo";
        let l = parse_lrc(text, "t").unwrap();
        assert_eq!(l.lines.iter().map(Line::text).collect::<Vec<_>>(), ["paper boats", "float\u{2026}on\u{2026}", "wait... for me"]);
        // Where only music plays, a part is over.
        assert_eq!(l.lines.iter().map(|l| l.opens.is_some()).collect::<Vec<_>>(), [false, true, false]);
        assert!(l.lines[0].end <= 13.0);
    }

    #[test]
    fn lrc_word_stamps() {
        let l = parse_lrc("[00:01.00]<00:01.00>paper <00:01.50>boats <00:02.25>\n[00:05.00]x", "t").unwrap();
        assert_eq!(l.sync, Sync::Word);
        let w = &l.lines[0].words;
        assert_eq!((w[0].text.as_str(), w[1].text.as_str()), ("paper", "boats"));
        assert!((w[1].start - 1.5).abs() < 1e-6 && (w[1].end - 2.25).abs() < 1e-6);
    }

    #[test]
    fn yrc_joins_syllables_and_drops_credits() {
        let y = "{\"t\":0,\"c\":[{\"tx\":\"x\"}]}\n[0,900](0,900,0)作词: someone\n[1000,2000](1000,300,0)pa(1300,200,0)per (1500,500,0)boats (2000,400,0)(hey)";
        let l = parse_any(y, "t").unwrap();
        assert_eq!(l.lines.len(), 1);
        assert_eq!(l.lines[0].text(), "paper boats (hey)");
        assert!((l.lines[0].words[0].end - 1.5).abs() < 1e-6);
    }

    #[test]
    fn yrc_keeps_chinese_characters_apart() {
        let l = parse_any("[1000,900](1000,300,0)月(1300,300,0)亮", "t").unwrap();
        assert_eq!(l.lines[0].words.len(), 2);
        assert_eq!(l.lines[0].text(), "月亮");
    }

    #[test]
    fn wide_brackets_only_around_wide_letters() {
        let l = parse_any("[1000,900](1000,300,0)（Ooh， (1300,300,0)no）\n[3000,900](3000,300,0)（月(3300,300,0)）", "t").unwrap();
        let texts: Vec<_> = l.lines.iter().map(Line::text).collect();
        assert_eq!(texts, ["(Ooh, no)", "（月）"]);
    }

    #[test]
    fn ttml_words_voices_and_skipped_roles() {
        let x = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata"><body><div>
        <p begin="1.0" end="3.0" ttm:agent="v1"><span begin="1.0" end="1.3">pa</span><span begin="1.3" end="1.5">per</span> <span begin="1.5" end="2.0">boats</span><span ttm:role="x-translation">nope</span></p>
        <p begin="0:04.0" end="0:05.0" ttm:agent="v2">plain line</p></div></body></tt>"#;
        let l = parse_any(x, "t").unwrap();
        assert_eq!(l.lines[0].text(), "paper boats");
        assert!(!l.lines[0].other_voice && l.lines[1].other_voice);
        assert_eq!(l.lines[1].words.len(), 2);
    }

    #[test]
    fn lyricsfile_words_quotes_and_gaps() {
        let y = r#"version: '1.0'
metadata:
  title: 'Paper: Boats'
  duration_ms: 200000
lines:
- text: Paper boats don't
  start_ms: 14030
  end_ms: 17670
  words:
  - text: 'Pa'
    start_ms: 14030
  - text: 'per '
    start_ms: 14300
  - text: 'boats '
    start_ms: 14600
    end_ms: 15000
  - text: 'don''t'
    start_ms: 15400
- text: ''
  start_ms: 18000
  end_ms: 19000
- text: "Say \"yes\" \u00e9"
  start_ms: 20000
  end_ms: 20900
  words:
  - text: "Say "
    start_ms: 20000
  - text: "\"yes\" "
    start_ms: 20400
  - text: "\u00e9"
    start_ms: 20800
- text: no
  start_ms: 30000
  end_ms: 31000
  words: []
plain: |-
  - text: Paper boats don't
    start_ms: 1
"#;
        let l = parse_any(y, "t").unwrap();
        assert_eq!(l.sync, Sync::Word);
        let texts: Vec<_> = l.lines.iter().map(Line::text).collect();
        assert_eq!(texts, ["Paper boats don't", "Say \"yes\" é", "no"]);
        let w = &l.lines[0].words;
        assert_eq!(w.len(), 3);
        assert!((w[0].end - 14.6).abs() < 1e-6 && (w[1].end - 15.0).abs() < 1e-6 && (w[2].end - 17.67).abs() < 1e-6);
        // 100 ms is too short for the last one.
        assert!(l.lines[1].end > 20.94 && l.lines[1].end < 21.5);
    }

    #[test]
    fn lyricsfile_as_other_tools_might_write_it() {
        let y = "lines:\n    - start_ms: 1000\n      end_ms: 3000\n      words:\n        - start_ms: 1000\n          text: float\n        - start_ms: 1500\n          text: on\n      text: float on\n\n    # a note\n    - text: >-\n        a long\n        line\n      start_ms: 5000\n    - words\n    - text: untimed\n";
        let l = parse_any(y, "t").unwrap();
        let texts: Vec<_> = l.lines.iter().map(Line::text).collect();
        assert_eq!(texts, ["float on", "a long line"]);
        assert_eq!(l.lines[0].words[1].start, 1.5);
        assert!(parse_any("lines: []\nplain: 'start_ms: 1'", "t").is_none());
    }

    #[test]
    fn garbage_is_not_lyrics() {
        for bad in ["", "   ", "no stamps here", "<tt", "[ar:only tags]", "[99999999999999999999,1](", "lines:\n- \n  - x\nstart_ms:"] {
            assert!(parse_any(bad, "t").is_none(), "{bad:?}");
        }
    }

    #[test]
    fn odd_timestamps() {
        assert_eq!(timestamp("01:02.50"), Some(62.5));
        assert_eq!(timestamp("1:01:02.5"), Some(3662.5));
        assert_eq!(timestamp("01:02:50"), Some(62.5));
        assert_eq!(timestamp("12.5s"), Some(12.5));
        assert_eq!(timestamp("-3"), None);
        assert_eq!(timestamp("ti:x"), None);
    }
}
