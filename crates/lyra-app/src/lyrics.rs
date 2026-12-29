//! Finding lyrics: a file of your own, then the cache, then the web.

use lyra_core::matcher::{self, ACCEPT};
use lyra_core::{parse, Lyrics, Sync, Track};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const AGENT: &str = concat!("Lyra/", env!("CARGO_PKG_VERSION"), " (desktop lyrics)");

/// One set of lyrics that could be shown, best first in a list.
#[derive(Clone, Debug)]
pub struct Found {
    pub track: Track,
    pub lyrics: Lyrics,
    pub score: f64,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Found(Lyrics),
    /// Everything answered, and nobody has it.
    None,
    Instrumental,
    /// Could not ask.
    Offline(String),
}

pub struct Store {
    pub cache: PathBuf,
    /// Lyrics the listener added; these always win.
    pub own: PathBuf,
    /// Ask lyric sites. Off in tests.
    pub web: bool,
}

impl Store {
    pub fn new(data: &Path) -> Store {
        Store { cache: data.join("cache"), own: data.join("lyrics"), web: true }
    }

    /// Of several that fit, the one that was put there last.
    fn own_file(&self, t: &Track) -> Option<PathBuf> {
        let key = t.key();
        let named = format!("{} - {}", t.artist, t.title);
        let wanted = [matcher::normalize(&named), matcher::normalize(&t.title)];
        let fits = |p: &PathBuf| {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            ["lrc", "ttml", "yrc", "txt"].contains(&ext.as_str())
                && (stem == key || !stem.is_empty() && wanted.contains(&matcher::normalize(stem)))
        };
        // Copying a file keeps the time it was last changed, but not the time it was made.
        let since = |p: &PathBuf| p.metadata().ok().map(|m| m.modified().ok().max(m.created().ok()));
        std::fs::read_dir(&self.own).ok()?.flatten().map(|e| e.path()).filter(fits).max_by_key(since)
    }

    pub fn local(&self, t: &Track) -> Option<Lyrics> {
        let text = parse::decode(&std::fs::read(self.own_file(t)?).ok()?);
        parse::parse_any(&text, "Your file").or_else(|| parse::from_plain(&text, t.duration, "Your file"))
    }

    fn cached(&self, t: &Track) -> Option<Lyrics> {
        let path = self.cache.join(t.key() + ".json");
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    pub fn remember(&self, t: &Track, l: &Lyrics) {
        let _ = std::fs::create_dir_all(&self.cache);
        if let Ok(s) = serde_json::to_string(l) {
            let _ = std::fs::write(self.cache.join(t.key() + ".json"), s);
        }
    }

    pub fn forget(&self, t: &Track) {
        let _ = std::fs::remove_file(self.cache.join(t.key() + ".json"));
    }

    /// Keeps a dropped file as this song's lyrics.
    pub fn adopt(&self, t: &Track, file: &Path) -> Result<Lyrics, String> {
        let text = parse::decode(&std::fs::read(file).map_err(|e| format!("Could not read the file: {e}"))?);
        let l = parse::parse_any(&text, "Your file")
            .or_else(|| parse::from_plain(&text, t.duration, "Your file"))
            .ok_or("There are no timed lyrics in that file.")?;
        std::fs::create_dir_all(&self.own).map_err(|e| e.to_string())?;
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("lrc").to_lowercase();
        std::fs::write(self.own.join(format!("{}.{ext}", t.key())), text).map_err(|e| e.to_string())?;
        Ok(l)
    }

    /// Everything, in order. Blocks; run it on its own thread.
    pub fn find(&self, t: &Track, word_sources: bool) -> Outcome {
        if let Some(l) = self.local(t).or_else(|| self.cached(t)) {
            return Outcome::Found(l);
        }
        if !self.web {
            return Outcome::None;
        }
        let out = web(t, word_sources);
        if let Outcome::Found(l) = &out {
            self.remember(t, l);
        }
        out
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .timeout_connect(Some(Duration::from_secs(6)))
        .user_agent(AGENT)
        .http_status_as_error(false)
        .build()
        .into()
}

fn get(a: &ureq::Agent, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let mut r = a.get(url);
    for (k, v) in query {
        r = r.query(k, v);
    }
    let mut r = r.call().map_err(|e| e.to_string())?;
    let status = r.status().as_u16();
    if status == 404 {
        return Ok(Value::Null);
    }
    if status >= 400 {
        return Err(format!("status {status}"));
    }
    r.body_mut().read_json().map_err(|e| e.to_string())
}

fn web(t: &Track, word_sources: bool) -> Outcome {
    // Both at once; the slower one is usually the one with word times.
    let (lib, net) = std::thread::scope(|s| {
        let net = s.spawn(|| if word_sources { netease(t) } else { Ok(vec![]) });
        let lib = lrclib(t);
        (lib, net.join().unwrap_or_else(|_| Err("failed".into())))
    });
    let instrumental = matches!(&lib, Ok((_, true)));
    let errors: Vec<String> = [lib.as_ref().err().cloned(), net.as_ref().err().cloned()].into_iter().flatten().collect();
    let mut all = lib.map(|l| l.0).unwrap_or_default();
    let line_text = all.iter().filter(|f| f.score >= ACCEPT).max_by(|a, b| a.score.total_cmp(&b.score)).map(|f| f.lyrics.text());
    for f in net.unwrap_or_default() {
        // When LRCLIB knows the song, a word-timed version has to be the same words.
        if line_text.as_ref().is_none_or(|t| matcher::similarity(t, &f.lyrics.text()) > 0.6) {
            all.push(f);
        }
    }
    all.retain(|f| f.score >= ACCEPT);
    match best(all) {
        Some(f) => Outcome::Found(f.lyrics),
        None if instrumental => Outcome::Instrumental,
        None if errors.is_empty() => Outcome::None,
        None => Outcome::Offline(errors.join("; ")),
    }
}

fn best(all: Vec<Found>) -> Option<Found> {
    let value = |f: &Found| {
        f.score
            + match f.lyrics.sync {
                Sync::Word => 0.2,
                Sync::Line => 0.05,
                Sync::Plain => -0.25,
            }
    };
    all.into_iter().max_by(|a, b| value(a).total_cmp(&value(b)))
}

/// Every candidate, for choosing by hand.
pub fn search(t: &Track, word_sources: bool) -> Result<Vec<Found>, String> {
    let lib = lrclib_search(&agent(), t);
    let net = if word_sources { netease(t) } else { Ok(vec![]) };
    if let (Err(e), Err(_)) = (&lib, &net) {
        return Err(e.clone());
    }
    let mut all = lib.unwrap_or_default();
    all.extend(net.unwrap_or_default());
    all.sort_by(|a, b| (b.score, b.lyrics.sync).partial_cmp(&(a.score, a.lyrics.sync)).unwrap());
    all.truncate(24);
    Ok(all)
}

/// The open lyrics library at lrclib.net. Also says whether it is instrumental.
fn lrclib(t: &Track) -> Result<(Vec<Found>, bool), String> {
    let a = agent();
    let title = matcher::clean_title(&t.title);
    let dur = (t.duration.round() as i64).to_string();
    let mut q = vec![("track_name", title.as_str()), ("artist_name", t.artist.as_str())];
    if t.duration > 0.0 {
        q.push(("duration", &dur));
    }
    if !t.album.is_empty() {
        q.push(("album_name", &t.album));
    }
    let exact = get(&a, "https://lrclib.net/api/get", &q)?;
    if exact["instrumental"].as_bool() == Some(true) {
        return Ok((vec![], true));
    }
    let mut found: Vec<Found> = lrclib_entry(t, &exact).into_iter().collect();
    if found.iter().any(|f| f.lyrics.sync >= Sync::Line && f.score > 0.9) {
        return Ok((found, false));
    }
    found.extend(lrclib_search(&a, t)?);
    Ok((found, false))
}

fn lrclib_search(a: &ureq::Agent, t: &Track) -> Result<Vec<Found>, String> {
    let title = matcher::clean_title(&t.title);
    let artist = matcher::main_artist(&t.artist);
    let mut q = vec![("track_name", title.as_str())];
    if !artist.is_empty() {
        q.push(("artist_name", &artist));
    }
    let mut list = get(a, "https://lrclib.net/api/search", &q)?;
    if list.as_array().is_none_or(|l| l.is_empty()) {
        let all = format!("{title} {artist}");
        list = get(a, "https://lrclib.net/api/search", &[("q", all.trim())])?;
    }
    Ok(list.as_array().into_iter().flatten().filter_map(|e| lrclib_entry(t, e)).collect())
}

fn lrclib_entry(t: &Track, e: &Value) -> Option<Found> {
    let s = |k: &str| e[k].as_str().unwrap_or("").to_string();
    let track = Track { title: s("trackName"), artist: s("artistName"), album: s("albumName"), duration: e["duration"].as_f64().unwrap_or(0.0) };
    let lyrics = parse::parse_any(&s("syncedLyrics"), "LRCLIB")
        .or_else(|| parse::from_plain(&s("plainLyrics"), t.duration.max(track.duration), "LRCLIB"))?;
    Some(Found { score: matcher::score(t, &track), track, lyrics })
}

/// NetEase Cloud Music, for its word times.
fn netease(t: &Track) -> Result<Vec<Found>, String> {
    let a = agent();
    let title = matcher::clean_title(&t.title);
    let q = format!("{title} {}", matcher::main_artist(&t.artist));
    let list = get(&a, "https://music.163.com/api/search/get", &[("s", q.trim()), ("type", "1"), ("limit", "10"), ("offset", "0")])?;
    let mut songs: Vec<(f64, i64, Track)> = netease_songs(&list)
        .into_iter()
        .map(|(id, track)| (matcher::score(t, &track), id, track))
        .filter(|s| s.0 >= ACCEPT)
        .collect();
    songs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = Vec::new();
    for (score, id, track) in songs.into_iter().take(3) {
        let id = id.to_string();
        let got = get(
            &a,
            "https://music.163.com/api/song/lyric/v1",
            &[("id", &id), ("cp", "false"), ("tv", "0"), ("lv", "0"), ("rv", "0"), ("kv", "0"), ("yv", "0"), ("ytv", "0"), ("yrv", "0")],
        )?;
        if let Some(lyrics) = netease_lyrics(&got) {
            let done = lyrics.sync == Sync::Word;
            out.push(Found { track, lyrics, score });
            if done {
                break;
            }
        }
    }
    Ok(out)
}

fn netease_songs(v: &Value) -> Vec<(i64, Track)> {
    let list = v["result"]["songs"].as_array().into_iter().flatten();
    list.filter_map(|s| {
        // Older and newer replies name these differently.
        let artists = s["artists"].as_array().or(s["ar"].as_array())?;
        let names: Vec<&str> = artists.iter().filter_map(|a| a["name"].as_str()).collect();
        let ms = s["duration"].as_f64().or(s["dt"].as_f64()).unwrap_or(0.0);
        let album = s["album"]["name"].as_str().or(s["al"]["name"].as_str()).unwrap_or("");
        Some((s["id"].as_i64()?, Track { title: s["name"].as_str()?.into(), artist: names.join(", "), album: album.into(), duration: ms / 1000.0 }))
    })
    .collect()
}

fn netease_lyrics(v: &Value) -> Option<Lyrics> {
    let text = |k: &str| v[k]["lyric"].as_str().unwrap_or("").to_string();
    parse::parse_any(&text("yrc"), "NetEase").or_else(|| parse::parse_any(&text("lrc"), "NetEase"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want() -> Track {
        Track { title: "Paper Boats".into(), artist: "The Harbour".into(), album: String::new(), duration: 200.0 }
    }

    #[test]
    fn replies_are_read() {
        let e: Value = serde_json::from_str(r#"{"trackName":"Paper Boats","artistName":"The Harbour","duration":201,"instrumental":false,"plainLyrics":"x","syncedLyrics":"[00:01.00]paper boats"}"#).unwrap();
        let f = lrclib_entry(&want(), &e).unwrap();
        assert!(f.score > 0.95 && f.lyrics.sync == Sync::Line);
        let v: Value = serde_json::from_str(r#"{"result":{"songs":[{"id":7,"name":"Paper Boats","artists":[{"name":"The Harbour"}],"album":{"name":"A"},"duration":200500},{"id":8}]}}"#).unwrap();
        assert_eq!(netease_songs(&v).len(), 1);
        let l: Value = serde_json::from_str(r#"{"yrc":{"lyric":"[1000,900](1000,400,0)paper (1400,500,0)boats"},"lrc":{"lyric":"[00:01.00]paper boats"}}"#).unwrap();
        assert_eq!(netease_lyrics(&l).unwrap().sync, Sync::Word);
        assert!(netease_lyrics(&Value::Null).is_none() && lrclib_entry(&want(), &Value::Null).is_none());
    }

    #[test]
    fn word_times_win_only_for_the_right_song() {
        let l = |sync| Lyrics { lines: vec![], sync, source: String::new() };
        let f = |score, sync| Found { track: want(), lyrics: l(sync), score };
        assert_eq!(best(vec![f(0.97, Sync::Line), f(0.95, Sync::Word)]).unwrap().lyrics.sync, Sync::Word);
        assert_eq!(best(vec![f(0.98, Sync::Line), f(0.73, Sync::Word)]).unwrap().lyrics.sync, Sync::Line);
        assert!(best(vec![]).is_none());
    }

    #[test]
    fn own_files_come_first() {
        let dir = std::env::temp_dir().join(format!("lyra-store-{}", std::process::id()));
        let s = Store::new(&dir);
        std::fs::create_dir_all(&s.own).unwrap();
        assert!(s.local(&want()).is_none());
        std::fs::write(s.own.join("The Harbour - Paper Boats.lrc"), "[00:01.00]mine").unwrap();
        assert_eq!(s.local(&want()).unwrap().text(), "mine");
        let l = s.local(&want()).unwrap();
        s.remember(&want(), &l);
        assert_eq!(s.cached(&want()).unwrap(), l);
        s.forget(&want());
        assert!(s.cached(&want()).is_none());
        // What is dropped on the window takes over, whatever was there and however it was saved.
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("[00:02.00]déjà".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for (name, bytes, text) in [("a.lrc", wide, "déjà"), ("b.txt", b"[00:03.00]na\xefve".to_vec(), "naïve")] {
            std::thread::sleep(Duration::from_millis(20));
            let file = dir.join(name);
            std::fs::write(&file, bytes).unwrap();
            assert_eq!(s.adopt(&want(), &file).unwrap().text(), text);
            assert_eq!(s.local(&want()).unwrap().text(), text);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Asks the real sites: `cargo test -p lyra-app live -- --ignored --nocapture`.
    /// The word-timed lyrics must start their lines when the line-timed ones do.
    #[test]
    #[ignore = "needs the internet"]
    fn live_sources_agree_on_the_time() {
        for (artist, title, duration) in
            [("The Weeknd", "Blinding Lights", 200.0), ("Queen", "Bohemian Rhapsody", 354.0), ("Rick Astley", "Never Gonna Give You Up", 213.0)]
        {
            let t = Track { title: title.into(), artist: artist.into(), album: String::new(), duration };
            let words = netease(&t).unwrap().into_iter().filter(|f| f.score >= ACCEPT).max_by(|a, b| a.score.total_cmp(&b.score)).unwrap();
            let (lines, _) = lrclib(&t).unwrap();
            let lines = lines.into_iter().filter(|f| f.lyrics.sync == Sync::Line).max_by(|a, b| a.score.total_cmp(&b.score)).unwrap();
            // For each line, how far the nearest one with the same words is.
            let mut off: Vec<f64> = words
                .lyrics
                .lines
                .iter()
                .filter_map(|w| {
                    let same = |l: &&lyra_core::Line| matcher::similarity(&l.text(), &w.text()) > 0.85;
                    lines.lyrics.lines.iter().filter(same).map(|l| w.start - l.start).min_by(|a, b| a.abs().total_cmp(&b.abs()))
                })
                .collect();
            off.sort_by(f64::total_cmp);
            let mid = off[off.len() / 2];
            println!("{title}: {} of {} lines matched, {mid:+.2} s apart in the middle, {:+.2} to {:+.2}", off.len(), words.lyrics.lines.len(), off[off.len() / 10], off[off.len() * 9 / 10]);
            let chosen = Store { web: true, ..Store::new(&std::env::temp_dir().join("lyra-live")) }.find(&t, true);
            assert!(matches!(chosen, Outcome::Found(l) if l.sync == Sync::Word), "{title}");
            assert!(mid.abs() < 1.0, "{title}: {mid}");
        }
    }
}
