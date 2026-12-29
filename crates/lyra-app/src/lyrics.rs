//! Finding lyrics: a file of your own, then the cache, then the web.

use lyra_core::matcher::{self, ACCEPT};
use lyra_core::{parse, timing, versions, Lyrics, Sync, Track};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

const AGENT: &str = concat!("Lyra/", env!("CARGO_PKG_VERSION"), " (desktop lyrics)");
const LRCLIB: &str = "LRCLIB";
const NETEASE: &str = "NetEase";
const YOURS: &str = "Your file";

/// How long to hold out for better word times before showing what there is.
const PATIENCE: Duration = Duration::from_secs(3);
/// A song that is skipped sooner than this is not asked about, and the player has time to
/// say how long it is.
const PAUSE: Duration = Duration::from_millis(250);
/// Of one recording, most lines are within this many seconds of each other in any version.
const LOOSE: f64 = 0.8;
/// Lyrics this many seconds from where most versions have them are moved there.
const OFF: f64 = 0.4;
/// What NetEase has for an instrumental: "pure music, please enjoy".
const NO_SINGING: &str = "纯音乐，请欣赏";

/// One set of lyrics that could be shown.
#[derive(Clone, Debug)]
pub struct Found {
    pub track: Track,
    pub lyrics: Lyrics,
    pub score: f64,
    /// The same lines timed by ear, where `lyrics` has word times made apart from them.
    lines: Option<Lyrics>,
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

/// A song's lyrics as they are on disk.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    lyrics: Lyrics,
    /// Picked by the listener, so nothing takes their place unasked.
    #[serde(default)]
    chosen: bool,
    /// How long the song was that they were found for.
    #[serde(default)]
    length: f64,
}

/// Asks the lyric sites about a song, with NetEase among them or not. Lyrics that will do
/// until better ones are there go to the function.
type Web = fn(&Track, bool, &dyn Fn(Lyrics)) -> Outcome;

pub struct Store {
    pub cache: PathBuf,
    /// Lyrics the listener added.
    pub own: PathBuf,
    /// Tests bring their own, or none.
    pub web: Option<Web>,
}

/// When a file was put where it is. Copying one keeps the time it was last changed, but not
/// the time it was made.
fn since(p: &Path) -> Option<SystemTime> {
    p.metadata().ok().and_then(|m| m.modified().ok().max(m.created().ok()))
}

fn read_file(p: &Path, t: &Track) -> Result<Lyrics, String> {
    let text = parse::decode(&std::fs::read(p).map_err(|e| format!("Could not read the file: {e}"))?);
    let l = parse::parse_any(&text, YOURS).or_else(|| parse::from_plain(&text, t.duration, YOURS));
    l.ok_or("There are no timed lyrics in that file.".into())
}

impl Store {
    pub fn new(data: &Path) -> Store {
        Store { cache: data.join("cache"), own: data.join("lyrics"), web: Some(web) }
    }

    /// The listener's files for this song, the one that was put there last first.
    fn own_files(&self, t: &Track) -> Vec<PathBuf> {
        let key = t.key();
        let named = format!("{} - {}", t.artist, t.title);
        let wanted = [matcher::normalize(&named), matcher::normalize(&t.title)];
        let fits = |p: &PathBuf| {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            OWN.contains(&ext.as_str()) && (stem == key || !stem.is_empty() && wanted.contains(&matcher::normalize(stem)))
        };
        let mut all: Vec<PathBuf> = std::fs::read_dir(&self.own).into_iter().flatten().flatten().map(|e| e.path()).filter(fits).collect();
        all.sort_by_key(|p| std::cmp::Reverse(since(p)));
        all
    }

    fn place(&self, t: &Track) -> PathBuf {
        self.cache.join(t.key() + ".json")
    }

    fn kept(&self, t: &Track) -> Option<Kept> {
        let k: Kept = serde_json::from_str(&std::fs::read_to_string(self.place(t)).ok()?).ok()?;
        // Lyra 0.1 took that for lyrics.
        (!k.lyrics.text().contains(NO_SINGING)).then_some(k)
    }

    fn keep(&self, t: &Track, l: &Lyrics, chosen: bool) {
        let _ = std::fs::create_dir_all(&self.cache);
        if let Ok(s) = serde_json::to_string(&Kept { lyrics: l.clone(), chosen, length: t.duration }) {
            let _ = std::fs::write(self.place(t), s);
        }
    }

    /// Keeps lyrics the listener picked.
    pub fn choose(&self, t: &Track, l: &Lyrics) {
        self.keep(t, l, true);
    }

    pub fn forget(&self, t: &Track) {
        let _ = std::fs::remove_file(self.place(t));
    }

    /// Forgets what was found for a song, but not what was picked for it.
    pub fn forget_found(&self, t: &Track) {
        if self.kept(t).is_some_and(|k| !k.chosen) {
            self.forget(t);
        }
    }

    /// Keeps a dropped file as this song's lyrics.
    pub fn adopt(&self, t: &Track, file: &Path) -> Result<Lyrics, String> {
        let l = read_file(file, t)?;
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        // What it is shows from what is in it, so any name will do that is looked for later.
        let ext = OWN.into_iter().find(|o| *o == ext).unwrap_or("lrc");
        let to = self.own.join(format!("{}.{ext}", t.key()));
        std::fs::create_dir_all(&self.own).map_err(|e| e.to_string())?;
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        std::fs::write(to, bytes).map_err(|e| e.to_string())?;
        Ok(l)
    }

    /// Everything, in order. Blocks; run it on its own thread. `early` gets lyrics that will
    /// do until better ones are there, and `wanted` says whether anyone still waits.
    pub fn find(&self, t: &Track, word_sources: bool, early: impl Fn(Lyrics), wanted: impl Fn() -> bool) -> Outcome {
        let at = since(&self.place(t));
        let kept = self.kept(t);
        // Of a file and a pick from a list, the listener's last word counts.
        let picked = kept.as_ref().is_some_and(|k| k.chosen);
        for p in self.own_files(t) {
            if picked && since(&p) < at {
                break;
            }
            if let Ok(l) = read_file(&p, t) {
                return Outcome::Found(l);
            }
        }
        let same_cut = |k: &Kept| k.length <= 0.0 || t.duration <= 0.0 || (k.length - t.duration).abs() < 3.0;
        let old = match kept {
            Some(k) if k.chosen || same_cut(&k) && !stale(&k, at) => return Outcome::Found(k.lyrics),
            Some(k) => {
                early(k.lyrics.clone());
                Some(k)
            }
            None => None,
        };
        std::thread::sleep(PAUSE);
        let Some(web) = self.web.filter(|_| wanted()) else {
            return old.map_or(Outcome::None, |k| Outcome::Found(k.lyrics));
        };
        let found = web(t, word_sources, &|l| {
            if old.is_none() {
                early(l);
            }
        });
        let l = match (found, old) {
            (Outcome::Found(new), Some(old)) if same_cut(&old) && !better(&new, &old.lyrics) => old.lyrics,
            (Outcome::Found(new), _) => new,
            (Outcome::None | Outcome::Instrumental, Some(old)) => old.lyrics,
            (Outcome::Offline(_), Some(old)) => return Outcome::Found(old.lyrics),
            (other, _) => return other,
        };
        self.keep(t, &l, false);
        Outcome::Found(l)
    }
}

/// The kinds of file that may hold lyrics.
const OWN: [&str; 7] = ["lrc", "ttml", "yrc", "txt", "lyricsfile", "yaml", "yml"];

/// Somebody may have timed them since.
fn stale(k: &Kept, at: Option<SystemTime>) -> bool {
    let days = match k.lyrics.sync {
        Sync::Word => return false,
        // Lyra 0.1 kept these, and knew fewer places to find word times.
        _ if k.length <= 0.0 => return true,
        Sync::Line => 7,
        Sync::Plain => 1,
    };
    at.and_then(|a| a.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(days * 86_400))
}

/// Whether to put new lyrics in the place of old ones: for better times, not for other words.
fn better(new: &Lyrics, old: &Lyrics) -> bool {
    new.sync > old.sync && (old.sync == Sync::Plain || matcher::similarity(&new.text(), &old.text()) > 0.85)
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

fn web(t: &Track, word_sources: bool, early: &dyn Fn(Lyrics)) -> Outcome {
    let from = Instant::now();
    std::thread::scope(|s| {
        // Both at once; the slower one is the one with the better word times.
        let (tx, rx) = channel();
        if word_sources {
            s.spawn(move || tx.send(netease(t)));
        } else {
            drop(tx);
        }
        let (mut all, mut instrumental, failed) = match lrclib(t) {
            Ok((all, instrumental)) => (all, instrumental, None),
            Err(e) => (vec![], false, Some(e)),
        };
        let net = rx.recv_timeout(PATIENCE.saturating_sub(from.elapsed())).or_else(|e| {
            if e == RecvTimeoutError::Timeout {
                if let Some(l) = settle(all.clone(), t) {
                    early(l);
                }
            }
            rx.recv()
        });
        if let Ok(Ok((found, none))) = net {
            instrumental |= none;
            // When the library knows the song, these have to be the same words.
            let known: Vec<String> = all.iter().filter(|f| f.score >= ACCEPT).map(|f| f.lyrics.text()).collect();
            all.extend(found.into_iter().filter(|f| {
                let text = f.lyrics.text();
                known.is_empty() || known.iter().any(|k| matcher::similarity(k, &text) > 0.6)
            }));
        }
        // NetEase cannot be reached from everywhere, so only the library's silence counts.
        match (settle(all, t), failed) {
            (Some(l), _) => Outcome::Found(l),
            _ if instrumental => Outcome::Instrumental,
            (None, None) => Outcome::None,
            (None, Some(e)) => Outcome::Offline(e),
        }
    })
}

/// How good a find is: the right song first, then how finely it is timed.
fn worth(f: &Found) -> f64 {
    f.score
        + match f.lyrics.sync {
            Sync::Word if f.lyrics.source == LRCLIB => 0.12,
            Sync::Word => 0.2,
            Sync::Line => 0.05,
            Sync::Plain => -0.25,
        }
}

/// The best of them, moved to where most versions of the song have its lines: now and then
/// one was timed to another cut of it.
fn settle(mut all: Vec<Found>, t: &Track) -> Option<Lyrics> {
    all.retain(|f| f.score >= ACCEPT);
    all.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let near = |f: &Found, by: f64| t.duration <= 0.0 || (f.track.duration - t.duration).abs() <= by;
    let votes = all.iter().filter(|f| f.lyrics.source == LRCLIB && f.lyrics.sync > Sync::Plain && near(f, 2.5));
    let votes: Vec<&Lyrics> = votes.map(|f| f.lines.as_ref().unwrap_or(&f.lyrics)).collect();
    let place = |f: &Found| -> Option<f64> {
        if f.lyrics.sync == Sync::Plain {
            return Some(0.0);
        }
        let seen: Vec<versions::Apart> = votes.iter().filter_map(|v| versions::apart(&f.lyrics, v)).collect();
        let mut by: Vec<f64> = seen.iter().filter(|a| a.loose < LOOSE).map(|a| a.by).collect();
        // Most have these words at quite other times: it is another recording.
        if by.len() * 2 < seen.len() {
            return None;
        }
        if f.lyrics.source != LRCLIB && near(f, 1.5) {
            by.push(0.0);
        }
        Some(middle(by))
    };
    let (best, off) = all.iter().find_map(|f| Some((f, place(f)?))).or_else(|| Some((all.first()?, 0.0)))?;
    let mut l = best.lyrics.clone();
    if off.abs() > OFF {
        l.shift(-off);
    }
    // Others may spell better what this one has better times for.
    if let Some(other) = votes.iter().find(|v| best.lyrics.source != LRCLIB && versions::apart(&l, v).is_some()) {
        versions::mend(&mut l, other);
    }
    Some(l)
}

/// The one in the middle; of two, the one nearer to nothing.
fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n if v[n / 2 - 1].abs() < v[n / 2].abs() => v[n / 2 - 1],
        n => v[n / 2],
    }
}

/// Every candidate, for choosing by hand.
pub fn search(t: &Track, word_sources: bool) -> Result<Vec<Found>, String> {
    let (lib, net) = std::thread::scope(|s| {
        let net = s.spawn(|| if word_sources { netease(t).map(|n| n.0) } else { Ok(vec![]) });
        let lib = lrclib_search(&agent(), t).map(|l| entries(t, &l));
        (lib, net.join().unwrap_or_else(|_| Err("failed".into())))
    });
    if let (Err(e), true) = (&lib, net.as_ref().map_or(true, |n| n.is_empty())) {
        return Err(e.clone());
    }
    let mut all = lib.unwrap_or_default();
    all.extend(net.unwrap_or_default());
    // Somebody who does not like the word times may like the lines.
    let by_line = |f: &Found| Some(Found { lyrics: f.lines.clone()?, lines: None, ..f.clone() });
    all.extend(all.iter().filter_map(by_line).collect::<Vec<_>>());
    all.sort_by(|a, b| b.score.total_cmp(&a.score).then(b.lyrics.sync.cmp(&a.lyrics.sync)));
    // The library has many of them more than once.
    let mut list: Vec<Found> = Vec::new();
    for f in all {
        if list.len() < 24 && !list.iter().any(|o| o.lyrics.lines == f.lyrics.lines) {
            list.push(f);
        }
    }
    Ok(list)
}

/// The open lyrics library at lrclib.net: every version it has, the one of the right length
/// first. Also says whether the song is an instrumental.
fn lrclib(t: &Track) -> Result<(Vec<Found>, bool), String> {
    let a = agent();
    let (exact, more) = std::thread::scope(|s| {
        let more = s.spawn(|| lrclib_search(&a, t));
        (lrclib_exact(&a, t), more.join().unwrap_or_else(|_| Err("failed".into())))
    });
    let failed = exact.as_ref().err().or(more.as_ref().err()).cloned();
    let (exact, more) = (exact.unwrap_or_default(), more.unwrap_or_default());
    if exact["instrumental"].as_bool() == Some(true) {
        return Ok((vec![], true));
    }
    let mut found: Vec<Found> = lrclib_entry(t, &exact).into_iter().collect();
    found.extend(entries(t, &more));
    let silent = more.as_array().into_iter().flatten().any(|e| {
        e["instrumental"].as_bool() == Some(true) && matcher::score(t, &lrclib_track(e)) > 0.9
    });
    match failed {
        Some(e) if found.is_empty() && !silent => Err(e),
        _ => Ok((found, silent)),
    }
}

fn lrclib_exact(a: &ureq::Agent, t: &Track) -> Result<Value, String> {
    // It wants an artist, and no song in it is longer than an hour.
    if t.artist.trim().is_empty() {
        return Ok(Value::Null);
    }
    let title = matcher::clean_title(&t.title);
    let length = (t.duration.round() as i64).to_string();
    let mut q = vec![("track_name", title.as_str()), ("artist_name", t.artist.as_str())];
    if (1.0..=3600.0).contains(&t.duration.round()) {
        q.push(("duration", &length));
    }
    get(a, "https://lrclib.net/api/get", &q)
}

fn lrclib_search(a: &ureq::Agent, t: &Track) -> Result<Value, String> {
    let title = matcher::clean_title(&t.title);
    let artist = matcher::main_artist(&t.artist);
    let mut q = vec![("track_name", title.as_str())];
    if !artist.is_empty() {
        q.push(("artist_name", &artist));
    }
    let list = get(a, "https://lrclib.net/api/search", &q)?;
    if list.as_array().is_some_and(|l| !l.is_empty()) {
        return Ok(list);
    }
    get(a, "https://lrclib.net/api/search", &[("q", format!("{title} {artist}").trim())])
}

fn entries(t: &Track, list: &Value) -> Vec<Found> {
    list.as_array().into_iter().flatten().filter_map(|e| lrclib_entry(t, e)).collect()
}

fn lrclib_track(e: &Value) -> Track {
    let s = |k: &str| e[k].as_str().unwrap_or("").to_string();
    Track { title: s("trackName"), artist: s("artistName"), album: s("albumName"), duration: e["duration"].as_f64().unwrap_or(0.0) }
}

fn lrclib_entry(t: &Track, e: &Value) -> Option<Found> {
    let s = |k: &str| e[k].as_str().unwrap_or("");
    let track = lrclib_track(e);
    let lines = parse::parse_any(s("syncedLyrics"), LRCLIB);
    // Its word times are made by a program, which can lose its place in the song.
    let words = parse::parse_lyricsfile(s("lyricsfile"), LRCLIB).filter(|w| {
        let fits = |l: &Lyrics| versions::apart(w, l).is_some_and(|a| a.by.abs() < 0.5 && a.loose < LOOSE);
        w.sync == Sync::Word && timing::singable(w) && lines.as_ref().is_none_or(fits)
    });
    let (lyrics, lines) = match (words, lines) {
        (Some(w), l) => (w, l),
        (None, Some(l)) => (l, None),
        _ => (parse::from_plain(s("plainLyrics"), t.duration.max(track.duration), LRCLIB)?, None),
    };
    Some(Found { score: matcher::score(t, &track), track, lyrics, lines })
}

/// NetEase Cloud Music, for its word times. Also says whether the song is an instrumental.
fn netease(t: &Track) -> Result<(Vec<Found>, bool), String> {
    let a = agent();
    // It turns people away with a friendly status and an unfriendly code.
    let ask = |url: &str, q: &[(&str, &str)]| {
        get(&a, url, q).and_then(|v| match v["code"].as_i64() {
            Some(c) if c != 200 => Err(format!("code {c}")),
            _ => Ok(v),
        })
    };
    let title = matcher::clean_title(&t.title);
    let q = format!("{title} {}", matcher::main_artist(&t.artist));
    let list = ask("https://music.163.com/api/search/get", &[("s", q.trim()), ("type", "1"), ("limit", "10"), ("offset", "0")])?;
    let mut songs: Vec<(f64, i64, Track)> = netease_songs(&list)
        .into_iter()
        .map(|(id, track)| (matcher::score(t, &track), id, track))
        .filter(|s| s.0 >= ACCEPT)
        .collect();
    songs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut out, mut silent, mut failed) = (Vec::new(), false, None);
    for (score, id, track) in songs.into_iter().take(3) {
        let id = id.to_string();
        let got = ask(
            "https://music.163.com/api/song/lyric/v1",
            &[("id", &id), ("cp", "false"), ("tv", "0"), ("lv", "0"), ("rv", "0"), ("kv", "0"), ("yv", "0"), ("ytv", "0"), ("yrv", "0")],
        );
        match got {
            Ok(v) if no_singing(&v) => silent |= score > 0.9,
            Ok(v) => {
                if let Some(lyrics) = netease_lyrics(&v) {
                    let done = lyrics.sync == Sync::Word;
                    out.push(Found { track, lyrics, score, lines: None });
                    if done {
                        break;
                    }
                }
            }
            Err(e) => failed = Some(e),
        }
    }
    match failed {
        Some(e) if out.is_empty() && !silent => Err(e),
        _ => Ok((out, silent)),
    }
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

fn no_singing(v: &Value) -> bool {
    v["pureMusic"].as_bool() == Some(true) || v["lrc"]["lyric"].as_str().is_some_and(|l| l.contains(NO_SINGING))
}

fn netease_lyrics(v: &Value) -> Option<Lyrics> {
    let text = |k: &str| v[k]["lyric"].as_str().unwrap_or("").to_string();
    let words = parse::parse_any(&text("yrc"), NETEASE).filter(timing::singable);
    words.or_else(|| parse::parse_any(&text("lrc"), NETEASE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want() -> Track {
        Track { title: "Paper Boats".into(), artist: "The Harbour".into(), album: String::new(), duration: 200.0 }
    }

    /// Eight lines, each this many seconds later than they were written down for.
    fn lyrics(source: &str, sync: Sync, late: f64) -> Lyrics {
        let text = "[00:10.00]paper boats on a silver river\n[00:13.00]I let them go where the water goes\n[00:16.50]float on float on\n[00:20.00]every light in the harbour knows\n[00:23.00]how to sing you home\n[00:27.00]float on float on\n[00:30.00]hold the morning in your hands\n[00:34.00]and we float on again";
        let mut l = parse::parse_lrc(text, source).unwrap();
        l.shift(late);
        Lyrics { sync, ..l }
    }

    fn found(source: &str, sync: Sync, late: f64, duration: f64) -> Found {
        let track = Track { duration, ..want() };
        Found { score: matcher::score(&want(), &track), track, lyrics: lyrics(source, sync, late), lines: None }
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
        let none: Value = serde_json::from_str(r#"{"lrc":{"lyric":"[00:05.00]纯音乐，请欣赏\n"},"code":200}"#).unwrap();
        assert!(no_singing(&none) && !no_singing(&l) && !no_singing(&Value::Null));
    }

    #[test]
    fn the_librarys_word_times_are_used_when_they_fit_its_lines() {
        let lines = lyrics(LRCLIB, Sync::Line, 0.0);
        let entry = |late: f64, step: Option<f64>| {
            let mut file = String::from("version: '1.0'\nlines:\n");
            for l in &lines.lines {
                file += &format!("- text: {}\n  start_ms: {}\n  words:\n", l.text(), l.start * 1000.0);
                for (i, w) in l.words.iter().enumerate() {
                    let at = step.map_or(w.start, |s| l.start + s * i as f64) + late;
                    file += &format!("  - text: '{} '\n    start_ms: {}\n", w.text, (at * 1000.0).round());
                }
            }
            let synced: Vec<String> = lines.lines.iter().map(|l| format!("[00:{:05.2}]{}", l.start, l.text())).collect();
            let e = serde_json::json!({"trackName": "Paper Boats", "artistName": "The Harbour", "duration": 200, "syncedLyrics": synced.join("\n"), "lyricsfile": file});
            lrclib_entry(&want(), &e).unwrap()
        };
        let f = entry(0.1, None);
        assert!(f.lyrics.sync == Sync::Word && f.lines.is_some());
        // Elsewhere in the song, or all words of a line at once.
        for f in [entry(2.0, None), entry(0.0, Some(0.02))] {
            assert!(f.lyrics.sync == Sync::Line && f.lines.is_none());
        }
    }

    #[test]
    fn word_times_win_only_for_the_right_song() {
        let lib = found(LRCLIB, Sync::Line, 0.0, 200.0);
        let net = |score| Found { score, ..found(NETEASE, Sync::Word, 0.1, 200.0) };
        let sync = |all: Vec<Found>| settle(all, &want()).map(|l| l.sync);
        assert_eq!(sync(vec![lib.clone(), net(0.95)]), Some(Sync::Word));
        assert_eq!(sync(vec![lib.clone(), net(0.75)]), Some(Sync::Line));
        assert_eq!(sync(vec![net(0.5)]), None);
        assert_eq!(sync(vec![]), None);
        // Of two with word times, the one that people timed.
        let program = Found { lines: Some(lib.lyrics.clone()), ..found(LRCLIB, Sync::Word, 0.0, 200.0) };
        assert_eq!(settle(vec![program.clone(), net(0.96)], &want()).unwrap().source, NETEASE);
        assert_eq!(settle(vec![program, lib], &want()).unwrap().sync, Sync::Word);
    }

    #[test]
    fn lyrics_go_where_most_versions_have_them() {
        let start = |all: Vec<Found>| settle(all, &want()).unwrap().lines[0].start;
        let lib = |late| found(LRCLIB, Sync::Line, late, 200.0);
        // Made for a cut that begins later, as its length shows too.
        assert!((start(vec![lib(0.0), lib(0.1), found(NETEASE, Sync::Word, 1.3, 196.0)]) - 10.0).abs() < 0.11);
        // Three against one, although the length is right.
        assert!((start(vec![lib(0.0), lib(0.0), lib(0.1), found(NETEASE, Sync::Word, 1.3, 200.0)]) - 10.0).abs() < 0.11);
        // One against one: word times are made with more care.
        assert_eq!(start(vec![lib(0.9), found(NETEASE, Sync::Word, 0.0, 200.0)]), 10.0);
        // The first version found is the odd one.
        assert!((start(vec![lib(1.8), lib(0.0), lib(0.0), lib(0.1)]) - 10.0).abs() < 0.11);
        // Small differences are left alone.
        assert!((start(vec![lib(0.3), lib(0.0), lib(0.0)]) - 10.3).abs() < 1e-6);
        // The same words around another break in the middle: a live version, say.
        let mut live = found(NETEASE, Sync::Word, 0.0, 200.0);
        live.lyrics.lines[4..].iter_mut().flat_map(|l| &mut l.words).for_each(|w| w.start += 25.0);
        assert_eq!(settle(vec![live, lib(0.0), lib(0.0)], &want()).unwrap().sync, Sync::Line);
    }

    fn store(name: &str, web: Option<Web>) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("lyra-{name}-{}", std::process::id()));
        let s = Store { web, ..Store::new(&dir) };
        std::fs::create_dir_all(&s.own).unwrap();
        std::fs::create_dir_all(&s.cache).unwrap();
        (s, dir)
    }

    fn text(o: Outcome) -> String {
        if let Outcome::Found(l) = o { l.text() } else { format!("{o:?}") }
    }

    fn one(words: &str, sync: Sync) -> Lyrics {
        Lyrics { sync, ..parse::parse_lrc(&format!("[00:01.00]{words}"), "x").unwrap() }
    }

    #[test]
    fn a_file_or_a_pick_whichever_came_last() {
        let (s, dir) = store("own", None);
        let find = |s: &Store| text(s.find(&want(), true, |_| panic!("nothing is early"), || true));
        let later = || std::thread::sleep(Duration::from_millis(20));
        assert_eq!(find(&s), "None");
        std::fs::write(s.own.join("The Harbour - Paper Boats.lrc"), "[00:01.00]mine").unwrap();
        assert_eq!(find(&s), "mine");
        // Found on the web once: the file still comes first.
        later();
        s.keep(&want(), &one("theirs", Sync::Word), false);
        assert_eq!(find(&s), "mine");
        later();
        s.choose(&want(), &one("picked", Sync::Word));
        assert_eq!(find(&s), "picked");
        // What is dropped on the window takes over, whatever it is called and however it was saved.
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("[00:02.00]déjà".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for (name, bytes, words) in [("a.lrc", wide, "déjà"), ("b.txt", b"[00:03.00]na\xefve".to_vec(), "naïve"), ("c.elrc", b"[00:04.00]odd".to_vec(), "odd")] {
            later();
            let file = dir.join(name);
            std::fs::write(&file, bytes).unwrap();
            assert_eq!(s.adopt(&want(), &file).unwrap().text(), words);
            assert_eq!(find(&s), words);
        }
        s.forget_found(&want());
        assert!(s.kept(&want()).is_some(), "a pick is not forgotten with what was found");
        s.forget(&want());
        assert!(s.kept(&want()).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_was_found_is_kept_and_bettered() {
        /// Knows every song by the words "found again", timed by word.
        fn site(t: &Track, _: bool, early: &dyn Fn(Lyrics)) -> Outcome {
            early(one("for now", Sync::Line));
            match t.artist.as_str() {
                "Nobody" => Outcome::None,
                "Offline" => Outcome::Offline("no".into()),
                _ => Outcome::Found(one("found again", Sync::Word)),
            }
        }
        let (s, dir) = store("kept", Some(site));
        let find = |t: &Track| {
            let early = std::cell::RefCell::new(vec![]);
            let last = text(s.find(t, true, |l| early.borrow_mut().push(l.text()), || true));
            (early.into_inner().join("+"), last)
        };
        let answer = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(find(&want()), answer("for now", "found again"));
        assert_eq!(find(&want()), answer("", "found again"), "the second time it is there");
        // Another cut under the same name.
        s.keep(&want(), &one("the short cut", Sync::Word), false);
        assert_eq!(find(&Track { duration: 260.0, ..want() }), answer("the short cut", "found again"));
        // Lyrics as Lyra 0.1 kept them: better times for the same words are welcome, others are not.
        let old = |t: &Track, l: Lyrics| std::fs::write(s.place(t), serde_json::to_string(&l).unwrap()).unwrap();
        for (l, last) in [
            (one("found again", Sync::Line), "found again"),
            (one("other words", Sync::Line), "other words"),
            (one("other words", Sync::Plain), "found again"),
        ] {
            old(&want(), l.clone());
            assert_eq!(find(&want()), answer(&l.text(), last));
            assert_eq!(find(&want()).0, "", "not every time");
        }
        old(&want(), one("other words", Sync::Word));
        assert_eq!(find(&want()), answer("", "other words"));
        old(&want(), one(NO_SINGING, Sync::Line));
        assert_eq!(find(&want()).1, "found again");
        // What is there is better than nothing.
        for artist in ["Nobody", "Offline"] {
            let t = Track { artist: artist.into(), ..want() };
            assert!(find(&t).1.starts_with(if artist == "Nobody" { "None" } else { "Offline" }));
            old(&t, one("kept", Sync::Line));
            assert_eq!(find(&t), answer("kept", "kept"));
        }
        // Skipped before anyone was asked.
        let t = Track { title: "Skipped".into(), ..want() };
        assert_eq!(text(s.find(&t, true, |_| panic!(), || false)), "None");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Asks the real sites: `cargo test -p lyra-app live -- --ignored --nocapture`.
    /// Whatever is chosen must start its lines when most versions of the song do.
    #[test]
    #[ignore = "needs the internet"]
    fn live_lyrics_are_on_time() {
        const SONGS: [(&str, &str, f64); 24] = [
            ("The Weeknd", "Blinding Lights", 200.0),
            ("Queen", "Bohemian Rhapsody", 354.0),
            ("Rick Astley", "Never Gonna Give You Up", 213.0),
            ("Coldplay", "Yellow", 267.0),
            ("Ed Sheeran", "Shape of You", 234.0),
            ("Billie Eilish", "bad guy", 194.0),
            ("Billie Eilish", "BIRDS OF A FEATHER", 210.0),
            ("Eminem", "Lose Yourself", 326.0),
            ("Adele", "Hello", 295.0),
            ("Adele", "Rolling in the Deep", 228.0),
            ("Adele", "Someone Like You", 285.0),
            ("Dua Lipa", "Levitating", 203.0),
            ("Harry Styles", "As It Was", 167.0),
            ("Nirvana", "Smells Like Teen Spirit", 301.0),
            ("Arijit Singh", "Tum Hi Ho", 262.0),
            ("Arijit Singh", "Kesariya", 268.0),
            ("BTS", "Dynamite", 199.0),
            ("YOASOBI", "Idol", 213.0),
            ("Luis Fonsi", "Despacito", 229.0),
            ("Kendrick Lamar", "HUMBLE.", 177.0),
            ("a-ha", "Take On Me", 225.0),
            ("Miley Cyrus", "Flowers", 200.0),
            ("Sabrina Carpenter", "Espresso", 175.0),
            ("Alex Warren", "Ordinary", 187.0),
        ];
        let late: Vec<String> = std::thread::scope(|s| {
            let jobs = SONGS.chunks(6).map(|some| s.spawn(move || some.iter().filter_map(|song| live(*song)).collect::<Vec<_>>()));
            jobs.collect::<Vec<_>>().into_iter().flat_map(|j| j.join().unwrap()).collect()
        });
        assert!(late.is_empty(), "{late:?}");
    }

    fn live((artist, title, duration): (&str, &str, f64)) -> Option<String> {
        let t = Track { title: title.into(), artist: artist.into(), album: String::new(), duration };
        let from = Instant::now();
        let (lib, _) = lrclib(&t).unwrap();
        let first = from.elapsed().as_secs_f64();
        let net = netease(&t).map_or(vec![], |n| n.0);
        let both = from.elapsed().as_secs_f64();
        let votes: Vec<Lyrics> = lib.iter().filter(|f| f.score >= ACCEPT && (f.track.duration - duration).abs() < 2.5).map(|f| f.lines.clone().unwrap_or(f.lyrics.clone())).filter(|l| l.sync > Sync::Plain).collect();
        let off = |l: &Lyrics| {
            let mut by: Vec<f64> = votes.iter().filter_map(|v| versions::apart(l, v)).map(|a| a.by).collect();
            by.sort_by(f64::total_cmp);
            (!by.is_empty()).then(|| by[by.len() / 2])
        };
        let say = |f: Option<&Found>| f.map_or("none".into(), |f| format!("{:?} {:.2} {:+.2}", f.lyrics.sync, f.score, off(&f.lyrics).unwrap_or(f64::NAN)));
        let top = |all: &[Found]| say(all.iter().filter(|f| f.score >= ACCEPT).max_by(|a, b| worth(a).total_cmp(&worth(b))));
        let at = Instant::now();
        let l = settle(lib.iter().cloned().chain(net.iter().cloned()).collect(), &t);
        let took = at.elapsed().as_millis();
        let end = l.as_ref().and_then(off);
        // Set LYRA_OUT to a folder to read what was chosen.
        if let (Some(dir), Some(l)) = (std::env::var_os("LYRA_OUT"), &l) {
            let line = |l: &lyra_core::Line| l.words.iter().map(|w| format!("{}@{:.2}-{:.2}", w.text, w.start, w.end)).collect::<Vec<_>>().join(" ");
            let all: Vec<String> = l.lines.iter().map(line).collect();
            std::fs::write(Path::new(&dir).join(format!("{artist} - {title}.txt")), all.join("\n")).unwrap();
        }
        println!(
            "{title:<24} {:>2} versions, library {:<18} netease {:<18} -> {} {:?} {:+.2}   {first:.1} s, {both:.1} s, {took} ms",
            votes.len(), top(&lib), top(&net), l.as_ref().map_or("nothing", |l| &l.source), l.as_ref().map(|l| l.sync), end.unwrap_or(f64::NAN)
        );
        (l.is_none() || end.is_some_and(|e| e.abs() > 0.5)).then(|| title.to_string())
    }
}
