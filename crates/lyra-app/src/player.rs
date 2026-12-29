//! What is playing. On Windows this comes from the system's media controls, which
//! Spotify, Apple Music and most other players report to; no sign-in is needed.

use lyra_core::Track;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Spotify,
    AppleMusic,
    Browser,
    Other,
}

impl Kind {
    pub fn from_app(id: &str) -> Kind {
        let id = id.to_lowercase();
        const BROWSERS: [&str; 8] =
            ["chrome", "msedge", "firefox", "308046b0af4a39cb", "brave", "opera", "vivaldi", "thebrowser"];
        // Too short a name to look for in the middle of others.
        let zen = id.split(|c: char| !c.is_alphanumeric()).any(|p| p == "zen");
        if id.contains("spotify") {
            Kind::Spotify
        } else if id.contains("applemusic") || id.contains("appleinc") || id.contains("itunes") {
            Kind::AppleMusic
        } else if zen || BROWSERS.iter().any(|b| id.contains(b)) {
            Kind::Browser
        } else {
            Kind::Other
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Spotify => "Spotify",
            Kind::AppleMusic => "Apple Music",
            Kind::Browser => "Browser",
            Kind::Other => "Media player",
        }
    }
}

/// Everything known about the player being followed.
#[derive(Clone, Debug)]
pub struct Playing {
    pub kind: Kind,
    pub track: Track,
    pub playing: bool,
    /// Seconds into the song at `at`.
    pub position: f64,
    pub at: Instant,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub can_seek: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    One,
    All,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// `None` when nothing is playing.
    Playing(Option<Playing>),
    /// A cover, for the song with this key. Encoded, as the player gave it.
    Art(String, Option<Arc<Vec<u8>>>),
    /// Which known players are open, for the status dots.
    Open(Vec<Kind>),
    /// The media controls cannot be reached at all.
    Broken(String),
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    Seek(f64),
    /// Also follow videos and web players.
    FollowBrowsers(bool),
}

/// Players put more than the title in the title, and Apple Music puts the album
/// in the artist.
pub fn tidy(kind: Kind, mut t: Track) -> Track {
    if kind == Kind::AppleMusic {
        // "Artist — Album"
        if let Some((artist, album)) = t.artist.clone().split_once(" — ") {
            t.artist = artist.trim().to_string();
            if t.album.is_empty() {
                t.album = album.trim().to_string();
            }
        }
    }
    if kind == Kind::Browser {
        let title = lyra_core::matcher::clean_title(&t.title);
        t.artist = t.artist.trim_end_matches(" - Topic").trim_end_matches("VEVO").to_string();
        t.title = title.clone();
        for dash in [" - ", " – ", " — "] {
            if let Some((a, b)) = title.split_once(dash) {
                t.artist = a.trim().to_string();
                t.title = b.trim().to_string();
                break;
            }
        }
    }
    t
}

/// Players name a new song at once and bring its cover when they have it. Until then many
/// still hand out the one before, so a cover has to show that it belongs to its song.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Default)]
struct Covers {
    key: String,
    album: String,
    /// It is on the album of the song before, and so has the same cover.
    same_album: bool,
    since: Option<Instant>,
    /// The next look at what the player has, and the last.
    next: Option<Instant>,
    until: Option<Instant>,
    /// What the player handed out last, and what it was handing out when this song began.
    seen: Option<Arc<Vec<u8>>>,
    old: Option<Arc<Vec<u8>>>,
    /// The song a cover was sent for last, and that cover.
    sent: Option<(String, Option<Arc<Vec<u8>>>)>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Covers {
    /// The same cover as before is believed after this long.
    const STALE: Duration = Duration::from_millis(2500);
    /// And so is that there is none.
    const NONE: Duration = Duration::from_secs(4);
    /// A late one may still come until then.
    const LATE: Duration = Duration::from_secs(15);

    fn song(&mut self, key: &str, album: &str, now: Instant) {
        if key == self.key {
            return;
        }
        self.same_album = !album.is_empty() && album == self.album;
        (self.key, self.album) = (key.into(), album.into());
        self.old = self.seen.clone();
        (self.since, self.next, self.until) = (Some(now), Some(now), Some(now + Self::LATE));
    }

    /// The player says that something about the song is new.
    fn again(&mut self, now: Instant) {
        self.next = Some(now);
        self.until = self.until.max(Some(now + Duration::from_secs(3)));
    }

    fn due(&self, now: Instant) -> bool {
        Some(now) >= self.next && Some(now) < self.until
    }

    /// Given what the player has now, returns a cover worth sending on, or that there is none.
    fn look(&mut self, bytes: Option<Vec<u8>>, now: Instant) -> Option<Option<Arc<Vec<u8>>>> {
        let age = self.since.map_or(Duration::ZERO, |s| now.saturating_duration_since(s));
        self.next = Some(now + Duration::from_millis(if age < Duration::from_secs(4) { 150 } else { 1000 }));
        let sent = self.sent.as_ref().filter(|s| s.0 == self.key).map(|s| &s.1);
        let new = match bytes {
            None if sent.is_some() || age < Self::NONE => return None,
            None => None,
            Some(b) => {
                let b = match self.seen.take().filter(|s| **s == b) {
                    Some(same) => same,
                    None => Arc::new(b),
                };
                self.seen = Some(b.clone());
                if sent.is_some_and(|s| s.as_ref() == Some(&b)) {
                    return None;
                }
                if self.old.as_ref() == Some(&b) && !self.same_album && age < Self::STALE {
                    return None;
                }
                Some(b)
            }
        };
        self.sent = Some((self.key.clone(), new.clone()));
        Some(new)
    }
}

/// Starts following players. `wake` is called after every event is sent.
pub fn start(
    events: Sender<Event>,
    wake: impl Fn() + Send + Sync + 'static,
    follow_browsers: bool,
) -> Sender<Command> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("players".into())
        .spawn(move || {
            #[cfg(windows)]
            windows_media::run(events, Box::new(wake), rx, follow_browsers);
            #[cfg(not(windows))]
            {
                let _ = follow_browsers;
                pretend(events, wake, rx);
            }
        })
        .expect("start thread");
    tx
}

/// A stand-in player for working on Lyra away from Windows: LYRA_PLAYER=1 plays the demo
/// song as if Spotify did, and LYRA_PLAYER="Adele|Hello|295|60" a real one from its first minute
/// on. A fifth part names a file with its cover, and with ; between there can be several. With
/// one at the end, the player is closed after the last.
#[cfg(not(windows))]
fn pretend(events: Sender<Event>, wake: impl Fn(), commands: std::sync::mpsc::Receiver<Command>) {
    use std::sync::mpsc::RecvTimeoutError;
    let list = std::env::var("LYRA_PLAYER").unwrap_or_default();
    let songs: Vec<Vec<&str>> = list.split(';').filter(|s| !s.is_empty()).map(|s| s.split('|').collect()).collect();
    let open = |i: usize| {
        let parts = &songs[i];
        let secs = |i: usize| parts.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let track = match parts[..] {
            [artist, title, ..] => Track { artist: artist.into(), title: title.into(), album: String::new(), duration: secs(2) },
            _ => lyra_core::demo::track(),
        };
        let p = Playing {
            kind: Kind::from_app("spotify"),
            track: tidy(Kind::Spotify, track),
            playing: true,
            position: if parts.len() > 1 { secs(3) } else { 9.0 },
            at: Instant::now(),
            shuffle: Some(false),
            repeat: Some(Repeat::All),
            can_seek: true,
        };
        (p, parts.get(4).and_then(|f| std::fs::read(f).ok()).map(Arc::new))
    };
    let say = |p: &Playing| {
        let _ = events.send(Event::Playing(Some(p.clone())));
        wake();
    };
    if !songs.is_empty() {
        let _ = events.send(Event::Open(vec![Kind::Spotify]));
        let mut i = 0;
        let start = |i: usize| {
            let (p, cover) = open(i);
            say(&p);
            if cover.is_some() {
                let _ = events.send(Event::Art(p.track.key(), cover));
                wake();
            }
            p
        };
        let mut p = start(i);
        loop {
            let left = (p.track.duration - p.position).max(0.0);
            let ends = p.playing && p.track.duration > 0.0;
            let c = commands.recv_timeout(if ends { Duration::from_secs_f64(left) } else { Duration::from_secs(3600) });
            let now = Instant::now();
            if p.playing {
                p.position += now.duration_since(p.at).as_secs_f64();
            }
            p.at = now;
            let step = match c {
                Ok(Command::Previous) => songs.len() - 1,
                Ok(Command::Next) => 1,
                Err(RecvTimeoutError::Timeout) if ends => 1,
                Err(RecvTimeoutError::Disconnected) => return,
                _ => 0,
            };
            if step > 0 && list.ends_with(';') && i + 1 == songs.len() {
                let _ = events.send(Event::Playing(None));
                wake();
                break;
            }
            if step > 0 && songs.len() > 1 {
                i = (i + step) % songs.len();
                p = start(i);
                continue;
            }
            match c {
                Ok(Command::PlayPause) => p.playing ^= true,
                Ok(Command::Shuffle) => p.shuffle = p.shuffle.map(|s| !s),
                Ok(Command::Repeat) => p.repeat = Some(Repeat::One),
                Ok(Command::Seek(t)) => p.position = t,
                _ if step > 0 => p.position = 0.0,
                _ => {}
            }
            say(&p);
        }
    }
    while commands.recv().is_ok() {}
}

#[cfg(windows)]
mod windows_media {
    use super::*;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::*;
    use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference as Picture};
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    type Manager = GlobalSystemMediaTransportControlsSessionManager;
    type Session = GlobalSystemMediaTransportControlsSession;
    type Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;

    enum Msg {
        Command(Command),
        Changed,
        /// The song's details, its cover perhaps among them.
        Details,
    }

    pub fn run(events: Sender<Event>, wake: Box<dyn Fn() + Send + Sync>, commands: Receiver<Command>, browsers: bool) {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let send = |e: Event| {
            let ok = events.send(e).is_ok();
            wake();
            ok
        };
        // While Windows is starting this may not be there yet, so ask again soon at first.
        let mut wait = Duration::from_millis(200);
        let manager = loop {
            match Manager::RequestAsync().and_then(|r| r.join()) {
                Ok(m) => break m,
                Err(e) => {
                    if wait > Duration::from_secs(1) && !send(Event::Broken(e.message())) {
                        return;
                    }
                    std::thread::sleep(wait);
                    wait = (wait * 2).min(Duration::from_secs(5));
                }
            }
        };
        // It works after all.
        if !send(Event::Open(vec![])) {
            return;
        }
        // Commands and system notifications arrive on one queue, so a change is
        // acted on at once and nothing is polled fast.
        let (tx, rx) = channel::<Msg>();
        let forward = tx.clone();
        std::thread::spawn(move || {
            while let Ok(c) = commands.recv() {
                if forward.send(Msg::Command(c)).is_err() {
                    break;
                }
            }
        });
        let changed = tx.clone();
        let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = changed.send(Msg::Changed);
            Ok(())
        }));
        // Another player has begun.
        let changed = tx.clone();
        let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = changed.send(Msg::Changed);
            Ok(())
        }));

        let mut follow = Follow { browsers, watched: None, last_key: String::new(), covers: Covers::default(), open: vec![], stamp: 0, since: Instant::now(), was_playing: false, resumed: None, running: vec![], looked: None, told: None, tx };
        loop {
            follow.step(&manager, &send);
            let pause = if follow.told.as_ref().is_some_and(|t| t.playing) { 400 } else { 900 };
            match rx.recv_timeout(Duration::from_millis(pause)) {
                Ok(Msg::Command(c)) => follow.command(&manager, c),
                Ok(Msg::Details) => follow.covers.again(Instant::now()),
                Ok(Msg::Changed) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Several notifications tend to arrive together.
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Command(c) => follow.command(&manager, c),
                    Msg::Details => follow.covers.again(Instant::now()),
                    Msg::Changed => {}
                }
            }
        }
    }

    struct Follow {
        browsers: bool,
        watched: Option<(Session, [i64; 3], String)>,
        last_key: String,
        covers: Covers,
        open: Vec<Kind>,
        /// The player's own time stamp on its last position.
        stamp: i64,
        since: Instant,
        was_playing: bool,
        /// Playing again, but the position still has the time stamp from before the pause.
        resumed: Option<Instant>,
        /// Players whose program is running, whether or not they have played yet.
        running: Vec<Kind>,
        looked: Option<Instant>,
        /// What was last sent, so that nothing is sent twice.
        told: Option<Playing>,
        tx: Sender<Msg>,
    }

    /// Which of the two players' programs are running.
    fn running() -> Vec<Kind> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::*;
        let mut list = Vec::new();
        unsafe {
            let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return list };
            let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(all, &mut p).is_ok();
            while more {
                let end = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
                let kind = match String::from_utf16_lossy(&p.szExeFile[..end]).to_lowercase().as_str() {
                    "spotify.exe" => Some(Kind::Spotify),
                    "applemusic.exe" => Some(Kind::AppleMusic),
                    _ => None,
                };
                list.extend(kind.filter(|k| !list.contains(k)));
                more = Process32NextW(all, &mut p).is_ok();
            }
            let _ = CloseHandle(all);
        }
        list
    }

    impl Follow {
        fn pick(&mut self, m: &Manager) -> (Option<Session>, Vec<Kind>) {
            let mut open = Vec::new();
            let mut best: Option<(i32, Session)> = None;
            let current = m.GetCurrentSession().ok().and_then(|s| s.SourceAppUserModelId().ok());
            for s in m.GetSessions().into_iter().flatten() {
                let Ok(id) = s.SourceAppUserModelId() else { continue };
                let kind = Kind::from_app(&id.to_string());
                if !open.contains(&kind) {
                    open.push(kind);
                }
                if kind == Kind::Browser && !self.browsers {
                    continue;
                }
                let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == Status::Playing);
                let mut score = if playing { 100 } else { 0 };
                score += match kind {
                    Kind::Spotify | Kind::AppleMusic => 10,
                    Kind::Browser => 0,
                    _ => 5,
                };
                // Between equals, stay with the one being followed, then the system's choice.
                if self.watched.as_ref().is_some_and(|w| w.2 == id.to_string()) {
                    score += 3;
                } else if current.as_ref() == Some(&id) {
                    score += 2;
                }
                if best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, s));
                }
            }
            (best.map(|b| b.1), open)
        }

        fn watch(&mut self, s: &Session, id: &str) {
            if self.watched.as_ref().is_some_and(|w| w.2 == id && w.0 == *s) {
                return;
            }
            self.unwatch();
            let ping = |tx: &Sender<Msg>| {
                let tx = tx.clone();
                move || {
                    let _ = tx.send(Msg::Changed);
                }
            };
            let details = self.tx.clone();
            let a = move || drop(details.send(Msg::Details));
            let (b, c) = (ping(&self.tx), ping(&self.tx));
            let tokens = [
                s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { a(); Ok(()) })).unwrap_or(0),
                s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { b(); Ok(()) })).unwrap_or(0),
                s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { c(); Ok(()) })).unwrap_or(0),
            ];
            self.watched = Some((s.clone(), tokens, id.to_string()));
        }

        fn unwatch(&mut self) {
            if let Some((s, [a, b, c], _)) = self.watched.take() {
                let _ = s.RemoveMediaPropertiesChanged(a);
                let _ = s.RemovePlaybackInfoChanged(b);
                let _ = s.RemoveTimelinePropertiesChanged(c);
            }
        }

        fn step(&mut self, m: &Manager, send: &dyn Fn(Event) -> bool) {
            let (session, mut open) = self.pick(m);
            if self.looked.is_none_or(|l| l.elapsed() > Duration::from_secs(3)) {
                self.looked = Some(Instant::now());
                self.running = running();
            }
            for k in &self.running {
                if !open.contains(k) {
                    open.push(*k);
                }
            }
            if open != self.open {
                self.open = open.clone();
                send(Event::Open(open));
            }
            let Some(s) = session else {
                self.unwatch();
                self.told = None;
                if !self.last_key.is_empty() {
                    self.last_key.clear();
                    send(Event::Playing(None));
                }
                return;
            };
            let id = s.SourceAppUserModelId().map(|i| i.to_string()).unwrap_or_default();
            self.watch(&s, &id);
            let Ok((playing, picture)) = self.read(&s, Kind::from_app(&id)) else { return };
            if playing.track.is_empty() {
                return;
            }
            let key = playing.track.key();
            self.last_key.clone_from(&key);
            self.covers.song(&key, &playing.track.album, Instant::now());
            let same = self.told.as_ref().is_some_and(|t| {
                (t.playing, t.position, t.shuffle, t.repeat, t.can_seek) == (playing.playing, playing.position, playing.shuffle, playing.repeat, playing.can_seek)
                    && t.kind == playing.kind
                    && t.track == playing.track
                    // The same position with a newer time on it is news too.
                    && t.at.max(playing.at).duration_since(t.at.min(playing.at)) < Duration::from_millis(60)
            });
            if !same {
                self.told = Some(playing.clone());
                if !send(Event::Playing(Some(playing))) {
                    return;
                }
            }
            if self.covers.due(Instant::now()) {
                let bytes = picture.and_then(|p| load(&p).ok());
                if let Some(cover) = self.covers.look(bytes, Instant::now()) {
                    send(Event::Art(key, cover));
                }
            }
        }

        /// What it plays, with the cover it gives for exactly that.
        fn read(&mut self, s: &Session, kind: Kind) -> windows::core::Result<(Playing, Option<Picture>)> {
            let p = s.TryGetMediaPropertiesAsync()?.join()?;
            let info = s.GetPlaybackInfo()?;
            let line = s.GetTimelineProperties()?;
            let secs = |t: windows::Foundation::TimeSpan| t.Duration as f64 / 1e7;
            let artist = p.Artist().map(|a| a.to_string()).unwrap_or_default();
            let artist = if artist.is_empty() { p.AlbumArtist().map(|a| a.to_string()).unwrap_or_default() } else { artist };
            let track = tidy(kind, Track {
                title: p.Title()?.to_string(),
                artist,
                album: p.AlbumTitle().map(|a| a.to_string()).unwrap_or_default(),
                duration: secs(line.EndTime()?) - secs(line.StartTime()?),
            });
            let playing = info.PlaybackStatus()? == Status::Playing;
            let now = Instant::now();
            // Players report a position with the time it was true. Work out how old it is.
            let stamp = line.LastUpdatedTime().map(|t| t.UniversalTime).unwrap_or(0);
            let filetime = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| (d.as_nanos() / 100) as i64)
                + 116_444_736_000_000_000;
            let age = (filetime - stamp) as f64 / 1e7;
            let known = stamp > 0 && (0.0..21_600.0).contains(&age);
            if stamp != self.stamp {
                self.stamp = stamp;
                self.since = now;
                self.resumed = None;
            } else if playing && !self.was_playing {
                self.resumed = Some(now);
            }
            self.was_playing = playing;
            let at = if let Some(at) = self.resumed { at } else if known { now.checked_sub(Duration::from_secs_f64(age)).unwrap_or(now) } else { self.since };
            let controls = info.Controls()?;
            let playing = Playing {
                kind,
                track,
                playing,
                position: secs(line.Position()?),
                at,
                shuffle: info.IsShuffleActive().and_then(|r| r.Value()).ok(),
                repeat: info.AutoRepeatMode().and_then(|r| r.Value()).ok().map(|m| match m {
                    Mode::Track => Repeat::One,
                    Mode::List => Repeat::All,
                    _ => Repeat::Off,
                }),
                can_seek: controls.IsPlaybackPositionEnabled().unwrap_or(false),
            };
            Ok((playing, p.Thumbnail().ok()))
        }

        fn command(&mut self, m: &Manager, c: Command) {
            if let Command::FollowBrowsers(on) = c {
                self.browsers = on;
                return;
            }
            let Some(s) = self.watched.as_ref().map(|w| w.0.clone()).or_else(|| m.GetCurrentSession().ok()) else { return };
            let done = || -> windows::core::Result<()> {
                match c {
                    Command::PlayPause => s.TryTogglePlayPauseAsync()?.join()?,
                    Command::Next => s.TrySkipNextAsync()?.join()?,
                    Command::Previous => s.TrySkipPreviousAsync()?.join()?,
                    Command::Seek(t) => s.TryChangePlaybackPositionAsync((t.max(0.0) * 1e7) as i64)?.join()?,
                    Command::Shuffle => {
                        let on = s.GetPlaybackInfo()?.IsShuffleActive().and_then(|r| r.Value()).unwrap_or(false);
                        s.TryChangeShuffleActiveAsync(!on)?.join()?
                    }
                    Command::Repeat => {
                        let now = s.GetPlaybackInfo()?.AutoRepeatMode().and_then(|r| r.Value()).unwrap_or(Mode::None);
                        let next = match now {
                            Mode::None => Mode::List,
                            Mode::List => Mode::Track,
                            _ => Mode::None,
                        };
                        s.TryChangeAutoRepeatModeAsync(next)?.join()?
                    }
                    Command::FollowBrowsers(_) => true,
                };
                Ok(())
            };
            // Players may refuse; the buttons simply do nothing then.
            let _ = done();
        }
    }

    fn load(p: &Picture) -> windows::core::Result<Vec<u8>> {
        let stream = p.OpenReadAsync()?.join()?;
        let size = stream.Size()?.min(16 << 20) as u32;
        if size == 0 {
            return Err(windows::core::Error::empty());
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        let got = reader.LoadAsync(size)?.join()?;
        let mut out = vec![0; got as usize];
        reader.ReadBytes(&mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, artist: &str) -> Track {
        Track { title: title.into(), artist: artist.into(), ..Default::default() }
    }

    #[test]
    fn players_are_told_apart() {
        assert_eq!(Kind::from_app("Spotify.exe"), Kind::Spotify);
        assert_eq!(Kind::from_app("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), Kind::Spotify);
        assert_eq!(Kind::from_app("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), Kind::AppleMusic);
        assert_eq!(Kind::from_app("MSEdge"), Kind::Browser);
        assert_eq!(Kind::from_app("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), Kind::Other);
        assert_eq!(Kind::from_app("Zen.exe"), Kind::Browser);
        assert_eq!(Kind::from_app("com.sleep.zenmusic"), Kind::Other);
    }

    /// Songs and covers as a player gives them: seconds, song, album, and what it hands out.
    fn covers(steps: &[(f64, &str, &str, Option<&str>)]) -> Vec<(f64, String, Option<String>)> {
        let (mut c, begin) = (Covers::default(), Instant::now());
        let mut sent = Vec::new();
        for (i, &(from, song, album, bytes)) in steps.iter().enumerate() {
            let to = steps.get(i + 1).map_or(from + 20.0, |s| s.0);
            for k in 0..((to - from) / 0.4).ceil() as u32 {
                let at = from + k as f64 * 0.4;
                let now = begin + Duration::from_secs_f64(at);
                c.song(song, album, now);
                if c.due(now) {
                    if let Some(new) = c.look(bytes.map(|b| b.into()), now) {
                        sent.push((at, song.to_string(), new.map(|b| String::from_utf8(b.to_vec()).unwrap())));
                    }
                }
            }
        }
        sent
    }

    #[test]
    fn a_song_never_keeps_the_cover_of_the_one_before() {
        let is = |got: &(f64, String, Option<String>), at: f64, song: &str, cover: Option<&str>| {
            assert!((0.0..1.01).contains(&(got.0 - at)) && got.1 == song && got.2.as_deref() == cover, "{got:?}, not {song} with {cover:?} at {at}");
        };
        // It comes a little after the title, as it mostly does.
        let got = covers(&[(0.0, "a", "", Some("A")), (30.0, "b", "", Some("A")), (30.8, "b", "", Some("B"))]);
        assert_eq!(got.len(), 2);
        is(&got[0], 0.0, "a", Some("A"));
        is(&got[1], 30.8, "b", Some("B"));
        // Late: the old one was believed by then, and gives way all the same.
        let got = covers(&[(0.0, "a", "", Some("A")), (30.0, "b", "", Some("A")), (39.0, "b", "", Some("B"))]);
        assert_eq!(got.len(), 3);
        is(&got[1], 32.5, "b", Some("A"));
        is(&got[2], 39.0, "b", Some("B"));
        // Skipping on before the cover of the one between has come.
        let got = covers(&[(0.0, "a", "", Some("A")), (30.0, "b", "", Some("A")), (30.4, "c", "", Some("B")), (31.2, "c", "", Some("C"))]);
        is(got.last().unwrap(), 31.2, "c", Some("C"));
        // On one album there is nothing to wait for.
        let got = covers(&[(0.0, "a", "X", Some("A")), (30.0, "b", "X", Some("A"))]);
        is(&got[1], 30.0, "b", Some("A"));
        // And a song without one says so.
        let got = covers(&[(0.0, "a", "", Some("A")), (30.0, "b", "", None), (60.0, "a", "", Some("A"))]);
        assert_eq!(got.len(), 3);
        is(&got[1], 34.0, "b", None);
        is(&got[2], 62.5, "a", Some("A"));
    }

    #[test]
    fn apple_music_and_browser_titles_are_untangled() {
        let a = tidy(Kind::AppleMusic, t("Paper Boats", "The Harbour — Low Tide - Single"));
        assert_eq!((a.artist.as_str(), a.album.as_str()), ("The Harbour", "Low Tide - Single"));
        let b = tidy(Kind::Browser, t("The Harbour - Paper Boats (Official Video)", "TheHarbourVEVO"));
        assert_eq!((b.title.as_str(), b.artist.as_str()), ("Paper Boats", "The Harbour"));
        let c = tidy(Kind::Browser, t("Paper Boats", "The Harbour - Topic"));
        assert_eq!((c.title.as_str(), c.artist.as_str()), ("Paper Boats", "The Harbour"));
    }
}
