//! What the app knows: settings, the song, and where the lyrics stand.

use crate::audio::Beat;
use crate::lyrics::{Found, Outcome, Store};
use crate::player::{Event, Kind, Playing};
use lyra_core::chain::{Change, Turns};
use lyra_core::settings::{Backdrop, Pick, Within};
use lyra_core::{demo, Facts, PlaybackClock, Settings, Song, Theme, Track, Vibe};
use lyra_engine::cast;
use lyra_engine::edit::{self, Brief, Edit};
use lyra_engine::gpu::{self, Picture};
use lyra_engine::{styles, STYLES};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum LyricState {
    Idle,
    Looking,
    /// Where they came from, and whether words are timed.
    Ready(String, bool),
    Missing,
    Instrumental,
    Offline(String),
}

pub struct Display {
    /// Stable enough to remember a choice by.
    pub id: String,
    pub label: String,
}

#[derive(Default)]
pub struct Search {
    /// The song lyrics are wanted for. Another may have begun by the time one is picked.
    about: Track,
    pub title: String,
    pub artist: String,
    pub busy: bool,
    pub results: Vec<Found>,
    pub error: Option<String>,
}

pub enum Reply {
    /// For which look-up they are, the last being the one that counts.
    Lyrics(u64, Outcome),
    Results(u64, Result<Vec<Found>, String>),
    /// What is known about a song.
    About(String, Facts),
    /// The song it is for, which one it was, and its pixels and colours.
    Cover(String, u64, Option<(Vec<u8>, Theme)>),
    /// The listener's own picture, by its path.
    Picture(String, Option<Picture>),
    /// A picture file was chosen for the stage.
    Chosen(PathBuf),
}

type Cover = Option<(Arc<Vec<u8>>, Theme)>;

/// Seconds one cover takes to give way to the next, or to none.
pub const COVER_GOES: f32 = 0.9;
/// Seconds one takes to come where there was none. Until then the colours are nobody's.
pub const COVER_COMES: f32 = 0.35;
/// How long the first words wait for a cover to have the colours of. Some songs have none, and
/// it takes a while to be sure of that.
const PATIENCE: Duration = Duration::from_millis(600);

/// The picture that stands for the cover.
#[derive(Clone, Copy, PartialEq)]
enum Art {
    /// A song's own, by its number.
    Cover(u64),
    /// For a song that has none, or not yet.
    Plain,
    /// The demo's, for the previews, while nothing plays.
    Demo,
    /// None that anyone would know of.
    Lost,
}

/// Seconds before asking again when nobody could be reached, and the longest they grow to.
const RETRY: [u64; 2] = [15, 240];
/// Players can name a new song and still give the length and position of the last one, for so long.
const SETTLING: Duration = Duration::from_secs(6);
/// What did not last this long was skipped, or half a change, and no reason for another style.
const HEARD: Duration = Duration::from_secs(2);
/// How long to wait for word of what kind of song it is before a style is picked without it.
const CURIOUS: Duration = Duration::from_secs(4);

/// What an edit was planned from.
#[derive(Default)]
struct Plan {
    round: usize,
    song: u64,
    facts: Option<Facts>,
    style: String,
    within: Within,
    list: Vec<String>,
}

pub struct Model {
    pub settings: Settings,
    pub dir: PathBuf,
    pub store: Arc<Store>,
    changed: Option<Instant>,

    pub playing: Option<Playing>,
    pub demo: bool,
    demo_from: Instant,
    /// How often it has been through.
    demo_rounds: u64,
    /// The last song from a player, and since when.
    heard: Option<(String, Instant)>,
    turns: Turns,
    /// Another number whenever a song begins, so that no two edits of one are alike.
    pub round: usize,
    /// The song is to have the style that suits it, and has been waiting for it since then.
    fitting: Option<Instant>,
    facts: Option<Facts>,
    pub vibe: Vibe,
    /// Which style plays which part of the song.
    pub edit: Arc<Edit>,
    plan: Plan,
    pub key: String,
    pub track: Track,
    /// Title and artist of the song before, and when it gave way to this one.
    pub before: (String, String),
    pub track_at: Instant,
    pub song: Arc<Song>,
    /// Goes up with every new `song`, so its letters can be prepared.
    pub song_id: u64,
    pub state: LyricState,
    /// When to look for lyrics again, and how long the wait was.
    retry: Option<(Instant, u64)>,
    /// Goes up with every look-up, so that the threads of older ones can see they are late.
    look: Arc<AtomicU64>,
    searched: u64,
    pub clock: PlaybackClock,
    /// Cover pixels, square, and a number that goes up when they change.
    pub cover: Option<Arc<Vec<u8>>>,
    cover_id: u64,
    /// The last cover the player gave, by song. The demo covers it up for a while.
    given: (String, Cover),
    asked: u64,
    /// The listener's own picture: the file it came from, its pixels until the GPU has them,
    /// and whether there is one to show.
    picture_from: String,
    pub picture: Option<Picture>,
    pub has_picture: bool,
    /// The one the GPU has.
    art: Art,
    theme_from: Theme,
    theme_to: Theme,
    theme_at: Instant,
    /// Seconds from one to the other.
    theme_takes: f32,

    pub open: Vec<Kind>,
    pub broken: Option<String>,
    pub displays: Vec<Display>,
    pub beat: Beat,
    pub search: Search,
    pub notice: Option<(String, Instant)>,
    pub gpu_name: String,
    pub key_errors: Vec<String>,

    reply_tx: Sender<Reply>,
    reply_rx: Receiver<Reply>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// By its name.
pub fn is_picture(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    ["jpg", "jpeg", "png", "webp", "bmp"].contains(&ext.as_str())
}

impl Model {
    pub fn new(dir: PathBuf, wake: Arc<dyn Fn() + Send + Sync>) -> Model {
        let settings = Settings::load(&dir.join("settings.json"));
        let (reply_tx, reply_rx) = channel();
        let now = Instant::now();
        let luck = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Model {
            store: Arc::new(Store::new(&dir)),
            settings,
            dir,
            changed: None,
            playing: None,
            demo: false,
            demo_from: now,
            demo_rounds: 0,
            heard: None,
            turns: Turns::new(luck),
            round: (luck % 1_000_003) as usize,
            fitting: None,
            facts: None,
            vibe: Vibe::default(),
            edit: Default::default(),
            plan: Plan::default(),
            key: String::new(),
            track: Track::default(),
            before: Default::default(),
            track_at: now,
            song: Arc::new(Song::default()),
            song_id: 0,
            state: LyricState::Idle,
            retry: None,
            look: Default::default(),
            searched: 0,
            clock: PlaybackClock::new(now),
            cover: None,
            cover_id: 0,
            given: Default::default(),
            asked: 0,
            picture_from: String::new(),
            picture: None,
            has_picture: false,
            art: Art::Lost,
            theme_from: Theme::default(),
            theme_to: Theme::default(),
            theme_at: now,
            theme_takes: COVER_COMES,
            open: Vec::new(),
            broken: None,
            displays: Vec::new(),
            beat: Beat::default(),
            search: Search::default(),
            notice: None,
            gpu_name: String::new(),
            key_errors: Vec::new(),
            reply_tx,
            reply_rx,
            wake,
        }
    }

    /// Call after changing a setting.
    pub fn touch(&mut self) {
        self.changed.get_or_insert_with(Instant::now);
    }

    /// Writes settings a moment after they stop changing.
    pub fn save_if_due(&mut self, now: bool) {
        if self.changed.is_some_and(|c| now || c.elapsed() > Duration::from_millis(700)) {
            self.changed = None;
            if let Err(e) = self.settings.save(&self.dir.join("settings.json")) {
                self.say(format!("Settings could not be saved: {e}"));
            }
        }
    }

    pub fn unsaved(&self) -> bool {
        self.changed.is_some()
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.notice = Some((s.into(), Instant::now()));
    }

    pub fn is_playing(&self) -> bool {
        self.demo || self.clock.playing()
    }

    pub fn has_song(&self) -> bool {
        self.demo || self.playing.is_some()
    }

    pub fn duration(&self) -> f64 {
        self.track.duration
    }

    /// Where the player is.
    pub fn position(&self, now: Instant) -> f64 {
        if self.demo {
            return now.saturating_duration_since(self.demo_from).as_secs_f64() % demo::LENGTH;
        }
        self.clock.position(now)
    }

    /// Where the lyrics are, with the listener's own timing.
    pub fn lyric_time(&self, now: Instant) -> f64 {
        self.position(now) - self.settings.offset - self.song_offset()
    }

    pub fn song_offset(&self) -> f64 {
        self.settings.song_offsets.get(&self.key).copied().unwrap_or(0.0)
    }

    pub fn nudge(&mut self, by: f64) {
        if self.key.is_empty() {
            return;
        }
        let v = ((self.song_offset() + by) * 100.0).round() / 100.0;
        let v = v.clamp(-10.0, 10.0);
        if v.abs() < 0.005 {
            self.settings.song_offsets.remove(&self.key);
        } else {
            self.settings.song_offsets.insert(self.key.clone(), v);
        }
        self.say(match v {
            v if v.abs() < 0.005 => "Lyrics on time".to_string(),
            v if v > 0.0 => format!("Lyrics {v:.1} s later"),
            v => format!("Lyrics {:.1} s earlier", -v),
        });
        self.touch();
    }

    /// How far the change from the last cover to this one has come, 0 to 1.
    pub fn cover_fade(&self, now: Instant) -> f32 {
        if self.theme_takes <= 0.0 {
            return 1.0;
        }
        lyra_engine::ease::smooth(now.saturating_duration_since(self.theme_at).as_secs_f32() / self.theme_takes)
    }

    pub fn cover_theme(&self, now: Instant) -> Theme {
        self.theme_from.mix(self.theme_to, self.cover_fade(now))
    }

    /// Nobody has seen the last cover or its colours, so there is nothing to blend.
    pub fn skip_fade(&mut self) {
        self.theme_takes = 0.0;
    }

    /// Whether a song has only just come, and its cover, which would be the first, has not.
    pub fn waits_for_cover(&self, now: Instant) -> bool {
        let known = self.cover.is_some() || self.given.0 == self.key;
        self.has_song() && !known && now.saturating_duration_since(self.track_at) < PATIENCE
    }

    fn set_cover(&mut self, new: Cover) {
        let now = Instant::now();
        self.theme_from = self.cover_theme(now);
        self.theme_takes = if self.cover.is_none() { COVER_COMES } else { COVER_GOES };
        (self.cover, self.theme_to) = new.map_or((None, Theme::default()), |(p, t)| (Some(p), t));
        self.theme_at = now;
        self.cover_id += 1;
    }

    /// The pictures the GPU is to have for the cover, one after the other, if that has changed:
    /// the last but one shows through the last until [`Model::cover_fade`] is over. `seen` is
    /// whether anything of a song is on the screen, even if it is over.
    pub fn new_covers(&mut self, seen: bool) -> Vec<(Arc<Vec<u8>>, u32)> {
        let art = match self.cover {
            Some(_) => Art::Cover(self.cover_id),
            None if seen || self.has_song() => Art::Plain,
            None => Art::Demo,
        };
        if art == self.art {
            return Vec::new();
        }
        let was = std::mem::replace(&mut self.art, art);
        let plain = || (Arc::new([46, 40, 42, 255].repeat(4)), 2);
        let new = match (&self.cover, art) {
            (Some(pixels), _) => (pixels.clone(), gpu::COVER),
            (None, Art::Demo) => (Arc::new(demo::cover(gpu::COVER as usize)), gpu::COVER),
            (None, _) => plain(),
        };
        // A song has nothing to do with the picture of the demo, which must not show through.
        let first = matches!(was, Art::Demo | Art::Lost) && art != Art::Demo && !self.demo;
        first.then(plain).into_iter().chain([new]).collect()
    }

    fn set_track(&mut self, track: Track) {
        let old = std::mem::replace(&mut self.track, track);
        self.before = (old.title, old.artist);
        self.track_at = Instant::now();
        self.round += 1;
        self.facts = None;
    }

    fn set_song(&mut self, song: Song) {
        self.song = Arc::new(song);
        self.song_id += 1;
    }

    pub fn start_demo(&mut self) {
        self.demo = true;
        self.seek_demo(0.0);
        self.set_track(demo::track());
        self.key = "demo".into();
        let song = Song::new(&self.track, &demo::lyrics());
        self.set_song(song);
        self.facts = Some(demo::facts());
        self.state = LyricState::Ready("Built-in demo".into(), true);
        self.settle();
        let cover = demo::cover(gpu::COVER as usize);
        let theme = Theme::from_cover(&cover);
        self.set_cover(Some((Arc::new(cover), theme)));
    }

    pub fn seek_demo(&mut self, to: f64) {
        self.demo_from = Instant::now().checked_sub(Duration::from_secs_f64(to.max(0.0))).unwrap_or(self.demo_from);
        self.demo_rounds = 0;
    }

    /// Notices when the demo begins again, which counts as another song.
    pub fn follow_demo(&mut self, now: Instant) {
        let rounds = (now.saturating_duration_since(self.demo_from).as_secs_f64() / demo::LENGTH) as u64;
        if self.demo && rounds > self.demo_rounds {
            self.demo_rounds = rounds;
            self.round += 1;
            self.change_style();
        }
    }

    /// Another song: another style, if that is what the listener wants.
    fn change_style(&mut self) {
        if self.settings.chain.change == Change::Fit {
            self.fitting = Some(Instant::now());
        }
        let all: Vec<&str> = STYLES.iter().map(|s| s.id).collect();
        if let Some(next) = self.turns.next(&self.settings.chain, &all, &self.settings.style) {
            self.settings.style = next;
            self.touch();
        }
    }

    /// Picks the style that suits the song, as soon as there is something to go by.
    fn fit(&mut self, now: Instant) {
        let Some(since) = self.fitting else { return };
        let late = now.saturating_duration_since(since) > CURIOUS;
        let enough = !self.song.words.is_empty() && (late || !self.settings.word_sources || self.facts.is_some());
        if self.settings.chain.change != Change::Fit {
            self.fitting = None;
        } else if enough {
            self.fitting = None;
            let vibe = Vibe::of(&self.song, self.facts.as_ref());
            let style = cast::fitting(&vibe, styles::index(&self.settings.style), self.round);
            self.settings.style = STYLES[style].id.into();
            self.touch();
        }
    }

    /// Plans which style plays which part of the song, whenever anything has changed that this
    /// depends on. What has been played stays as it was, unless another style was picked.
    pub fn plan(&mut self, now: Instant) {
        self.fit(now);
        let (s, p) = (&self.settings, &self.plan);
        let listed = s.within.on && s.within.pick == Pick::Listed;
        let (playing, same_style) = (p.round == self.round, p.style == s.style);
        if playing && same_style && p.song == self.song_id && p.within == s.within && p.facts == self.facts && (!listed || p.list == s.chain.styles) {
            return;
        }
        self.vibe = Vibe::of(&self.song, self.facts.as_ref());
        let list = if listed { edit::numbers(&s.chain.styles) } else { Vec::new() };
        let brief = Brief { song: &self.song, vibe: &self.vibe, within: &s.within, home: styles::index(&s.style), list: &list, seed: self.round };
        let old = playing.then(|| (&*self.edit, self.lyric_time(now)));
        self.edit = Arc::new(Edit::plan(&brief, old, playing && !same_style));
        self.plan = Plan {
            round: self.round,
            song: self.song_id,
            facts: self.facts.clone(),
            style: s.style.clone(),
            within: s.within.clone(),
            list: s.chain.styles.clone(),
        };
    }

    /// The style that is on the screen at the moment, which need not be the one that is set.
    pub fn style_now(&self, now: Instant) -> usize {
        self.edit.style(self.lyric_time(now)).unwrap_or_else(|| styles::index(&self.settings.style))
    }

    pub fn stop_demo(&mut self) {
        if !self.demo {
            return;
        }
        self.demo = false;
        self.clear();
        // Pick up whatever is really playing, as if it had just started.
        if let Some(p) = self.playing.take() {
            self.on_player(Event::Playing(Some(p)));
        }
    }

    fn clear(&mut self) {
        self.key.clear();
        self.set_track(Track::default());
        self.state = LyricState::Idle;
        self.settle();
        self.set_song(Song::default());
        self.set_cover(None);
    }

    pub fn on_player(&mut self, e: Event) {
        let now = Instant::now();
        match e {
            Event::Open(o) => (self.open, self.broken) = (o, None),
            Event::Broken(why) => self.broken = Some(why),
            Event::Playing(None) => {
                self.playing = None;
                self.clock.reset(0.0, false, now);
                if !self.demo {
                    self.clear();
                }
            }
            Event::Playing(Some(p)) => {
                self.broken = None;
                // Real music ends the demo.
                if self.demo {
                    if !p.playing {
                        self.playing = Some(p);
                        return;
                    }
                    self.demo = false;
                    self.key.clear();
                }
                let key = p.track.key();
                if key != self.key {
                    if self.heard.as_ref().is_none_or(|h| h.0 != key) {
                        let long = |since: Instant| now.saturating_duration_since(since) > HEARD;
                        // Every song has a style that suits it, however short the last one was.
                        let fits = self.settings.chain.change == Change::Fit;
                        if self.heard.replace((key.clone(), now)).is_some_and(|h| fits || long(h.1)) {
                            self.change_style();
                        }
                    }
                    self.key = key;
                    self.set_track(p.track.clone());
                    // The cover may have come during the demo, and will not come again.
                    if self.given.0 == self.key {
                        self.set_cover(self.given.1.clone());
                    }
                    // The old song's position can linger for a moment after a change.
                    let fresh = p.at + Duration::from_secs(1) > now || p.position > 4.0;
                    let start = if fresh { p.position } else { 0.0 };
                    self.clock.reset(start, p.playing, now);
                    self.clock.report(p.position, p.at, p.playing, now);
                    self.set_song(Song::default());
                    self.look_up();
                } else {
                    // On repeat: over, and from the top. Unless it has only just come, and was
                    // near its end by the last song's position.
                    let near_end = self.track.duration > 10.0 && self.clock.position(now) > self.track.duration - 2.5;
                    if near_end && p.playing && p.position < 2.5 && self.heard.as_ref().is_some_and(|h| now.saturating_duration_since(h.1) > SETTLING) {
                        // Heard from now on, should another title still be on its way.
                        self.heard = Some((key, now));
                        self.round += 1;
                        self.change_style();
                    }
                    self.clock.report(p.position, p.at, p.playing, now);
                    let length = p.track.duration;
                    if length > 0.0 {
                        let other = (length - self.track.duration).abs() > 2.0;
                        self.track.duration = length;
                        // They were looked for by the wrong length.
                        if other && now.saturating_duration_since(self.track_at) < SETTLING {
                            self.look_up();
                        }
                    }
                }
                self.playing = Some(p);
            }
            Event::Art(key, bytes) => {
                // Unpacking takes long enough to be seen in whatever is moving.
                self.asked += 1;
                let (n, tx, wake) = (self.asked, self.reply_tx.clone(), self.wake.clone());
                std::thread::spawn(move || {
                    let cover = bytes.and_then(|b| gpu::decode_cover(&b)).map(|p| {
                        let theme = Theme::from_cover(&p);
                        (p, theme)
                    });
                    let _ = tx.send(Reply::Cover(key, n, cover));
                    wake();
                });
            }
        }
    }

    /// What has to be done now and then: asking again when there was no connection.
    pub fn tick(&mut self, now: Instant) {
        if let Some((at, wait)) = self.retry.filter(|r| now >= r.0) {
            // Not a third time before the second has been answered.
            self.retry = Some((at + Duration::from_secs(wait + 60), wait));
            self.ask();
            self.ask_about();
        }
        self.want_picture();
    }

    /// Opens the listener's own picture once the stage is to show it.
    pub fn want_picture(&mut self) {
        let s = &self.settings.stage;
        if s.backdrop != Backdrop::Picture || s.picture == self.picture_from {
            return;
        }
        self.picture_from = s.picture.clone();
        self.has_picture = false;
        if s.picture.is_empty() {
            return;
        }
        let (path, tx, wake) = (s.picture.clone(), self.reply_tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let picture = std::fs::read(&path).ok().and_then(|b| Picture::read(&b));
            let _ = tx.send(Reply::Picture(path, picture));
            wake();
        });
    }

    /// The GPU has lost what it was given.
    pub fn picture_lost(&mut self) {
        self.picture_from.clear();
        self.art = Art::Lost;
    }

    pub fn use_picture(&mut self, path: &Path) {
        self.settings.stage.picture = path.to_string_lossy().into_owned();
        self.settings.stage.backdrop = Backdrop::Picture;
        // The same file may have something new in it.
        self.picture_from.clear();
        self.want_picture();
        self.touch();
    }

    /// Answers "choose a picture", from whichever thread asks.
    pub fn on_chosen(&self) -> impl FnOnce(PathBuf) + Send + 'static {
        let (tx, wake) = (self.reply_tx.clone(), self.wake.clone());
        move |path| {
            let _ = tx.send(Reply::Chosen(path));
            wake();
        }
    }

    /// Looks for lyrics for the current song, in the background.
    pub fn look_up(&mut self) {
        if self.demo || self.track.is_empty() {
            return;
        }
        self.state = LyricState::Looking;
        self.settle();
        self.ask();
        self.ask_about();
    }

    /// The same, as if nothing had ever been found for it.
    pub fn look_again(&mut self) {
        self.store.forget(&self.track);
        self.facts = None;
        self.look_up();
    }

    /// What the song has now is what counts: nothing that is still being looked for.
    fn settle(&mut self) {
        self.look.fetch_add(1, Ordering::Relaxed);
        self.retry = None;
    }

    fn ask(&self) {
        let (track, store, look) = (self.track.clone(), self.store.clone(), self.look.clone());
        let n = look.load(Ordering::Relaxed);
        let words = self.settings.word_sources;
        let (tx, wake) = (self.reply_tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let send = |o: Outcome| {
                let _ = tx.send(Reply::Lyrics(n, o));
                wake();
            };
            send(store.find(&track, words, |l| send(Outcome::Found(l)), || look.load(Ordering::Relaxed) == n));
        });
    }

    /// Finds out what kind of song it is, in the background.
    fn ask_about(&self) {
        if self.facts.is_some() || !self.settings.word_sources {
            return;
        }
        let (track, store, look) = (self.track.clone(), self.store.clone(), self.look.clone());
        let (key, n) = (self.key.clone(), look.load(Ordering::Relaxed));
        let (tx, wake) = (self.reply_tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            if let Some(facts) = store.about(&track, || look.load(Ordering::Relaxed) == n) {
                let _ = tx.send(Reply::About(key, facts));
                wake();
            }
        });
    }

    /// Lists what else there is for the current song.
    pub fn search_this(&mut self) {
        let t = self.track.clone();
        self.search = Search { title: t.title.clone(), artist: t.artist.clone(), about: t, ..Default::default() };
        self.start_search();
    }

    pub fn start_search(&mut self) {
        let track = Track {
            title: self.search.title.trim().into(),
            artist: self.search.artist.trim().into(),
            album: String::new(),
            duration: self.search.about.duration,
        };
        if track.is_empty() {
            return;
        }
        self.search.busy = true;
        self.search.error = None;
        self.searched += 1;
        let (n, words) = (self.searched, self.settings.word_sources);
        let (tx, wake) = (self.reply_tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Reply::Results(n, crate::lyrics::search(&track, words)));
            wake();
        });
    }

    /// Uses lyrics picked by hand, now and every time the song they were looked for plays.
    pub fn choose(&mut self, l: lyra_core::Lyrics) {
        let about = self.search.about.clone();
        self.store.choose(&about, &l);
        if about.key() == self.key && !self.demo {
            self.settle();
            self.show(&l);
            self.say("Using these lyrics for this song.");
        } else {
            self.say(format!("Kept for the next time {} plays.", about.title));
        }
    }

    fn show(&mut self, l: &lyra_core::Lyrics) {
        self.state = LyricState::Ready(l.source.clone(), l.sync == lyra_core::Sync::Word);
        let song = Song::new(&self.track, l);
        // The same ones again do not begin again.
        if *self.song != song {
            self.set_song(song);
        }
    }

    pub fn drop_file(&mut self, path: &Path) {
        if is_picture(path) {
            self.use_picture(path);
            self.say("That picture is now behind the lyrics on the stage.");
            return;
        }
        if self.demo || self.track.is_empty() {
            self.say("Play the song first, then drop its lyrics here.");
            return;
        }
        match self.store.adopt(&self.track, path) {
            Ok(l) => {
                self.settle();
                self.show(&l);
                self.say("Your lyrics are now used for this song.");
            }
            Err(e) => self.say(e),
        }
    }

    pub fn on_replies(&mut self) {
        while let Ok(r) = self.reply_rx.try_recv() {
            match r {
                Reply::Lyrics(n, outcome) if n == self.look.load(Ordering::Relaxed) => {
                    let waited = self.retry.take().map_or(0, |r| r.1);
                    if matches!(outcome, Outcome::None | Outcome::Instrumental) && !self.song.words.is_empty() {
                        self.set_song(Song::default());
                    }
                    match outcome {
                        Outcome::Found(l) => self.show(&l),
                        Outcome::None => self.state = LyricState::Missing,
                        Outcome::Instrumental => self.state = LyricState::Instrumental,
                        Outcome::Offline(e) => {
                            self.state = LyricState::Offline(e);
                            let wait = (waited * 2).clamp(RETRY[0], RETRY[1]);
                            self.retry = Some((Instant::now() + Duration::from_secs(wait), wait));
                        }
                    }
                }
                Reply::Lyrics(..) => {}
                Reply::About(key, facts) => {
                    if key == self.key && !self.demo {
                        self.facts = Some(facts);
                    }
                }
                Reply::Cover(key, n, cover) => {
                    // The last one asked for is the one to keep.
                    if n < self.asked {
                        continue;
                    }
                    self.given = (key, cover.map(|(p, t)| (Arc::new(p), t)));
                    if self.given.0 == self.key && !self.demo {
                        self.set_cover(self.given.1.clone());
                    }
                }
                Reply::Picture(path, picture) => {
                    if path == self.picture_from {
                        if picture.is_none() {
                            self.say("That picture could not be opened.");
                        }
                        self.has_picture = picture.is_some();
                        self.picture = picture;
                    }
                }
                Reply::Chosen(path) => self.use_picture(&path),
                Reply::Results(n, _) if n != self.searched => {}
                Reply::Results(_, r) => {
                    self.search.busy = false;
                    match r {
                        Ok(list) => self.search.results = list,
                        Err(e) => self.search.error = Some(e),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        let dir = std::env::temp_dir().join(format!("lyra-model-{}-{:?}", std::process::id(), std::thread::current().id()));
        let store = Store { web: None, known: None, ..Store::new(&dir) };
        Model { store: Arc::new(store), ..Model::new(dir, Arc::new(|| {})) }
    }

    fn playing(title: &str, position: f64, on: bool) -> Playing {
        Playing {
            kind: Kind::Spotify,
            track: Track { title: title.into(), artist: "A".into(), album: String::new(), duration: 100.0 },
            playing: on,
            position,
            at: Instant::now(),
            shuffle: None,
            repeat: None,
            can_seek: true,
        }
    }

    #[test]
    fn demo_gives_way_to_music_and_comes_back_clean() {
        let mut m = model();
        m.start_demo();
        assert!(m.is_playing() && !m.song.words.is_empty());
        m.on_player(Event::Playing(Some(playing("Real", 5.0, false))));
        assert!(m.demo, "a paused player does not end the demo");
        m.on_player(Event::Playing(Some(playing("Real", 5.0, true))));
        assert!(!m.demo && m.track.title == "Real" && m.song.words.is_empty());
        m.on_player(Event::Playing(None));
        assert!(!m.has_song() && m.state == LyricState::Idle);
    }

    #[test]
    fn the_style_changes_with_the_song() {
        use lyra_core::chain::{Chain, Change};
        let mut m = model();
        m.settings.chain = Chain { change: Change::InOrder, styles: ["butter", "wall", "rose"].map(String::from).to_vec() };
        let play = |m: &mut Model, title: &str, position: f64| {
            m.on_player(Event::Playing(Some(playing(title, position, true))));
            m.settings.style.clone()
        };
        let later = |m: &mut Model| m.heard.as_mut().unwrap().1 -= SETTLING * 2;
        assert_eq!(play(&mut m, "One", 5.0), "butter", "the first song has the style that was on");
        later(&mut m);
        assert_eq!(play(&mut m, "One", 9.0), "butter");
        assert_eq!(play(&mut m, "Two", 0.0), "wall");
        assert!(m.unsaved());
        // Skipped on at once, so nobody saw that one.
        assert_eq!(play(&mut m, "Three", 0.0), "wall");
        later(&mut m);
        // The player was closed in between, and the demo looked at.
        m.on_player(Event::Playing(None));
        m.start_demo();
        assert_eq!(play(&mut m, "Three", 3.0), "wall", "still the same song");
        assert_eq!(play(&mut m, "Four", 0.0), "rose");
        // The song on repeat, and then only wound back.
        play(&mut m, "Four", 99.0);
        later(&mut m);
        assert_eq!(play(&mut m, "Four", 0.2), "butter");
        play(&mut m, "Four", 60.0);
        assert_eq!(play(&mut m, "Four", 0.2), "butter");
        // The demo goes round too.
        m.start_demo();
        let now = Instant::now();
        m.follow_demo(now + Duration::from_secs_f64(demo::LENGTH - 1.0));
        assert_eq!(m.settings.style, "butter");
        for _ in 0..3 {
            m.follow_demo(now + Duration::from_secs_f64(demo::LENGTH + 1.0));
        }
        assert_eq!(m.settings.style, "wall");
    }

    #[test]
    fn the_style_changes_within_the_song() {
        let mut m = model();
        m.start_demo();
        let from = Instant::now();
        let at = |s: f64| from + Duration::from_secs_f64(s);
        m.plan(from);
        let ids = |m: &Model| m.edit.styles().map(|s| STYLES[s].id).collect::<Vec<_>>();
        let first = ids(&m);
        // There is a spider's web in its first verse.
        assert!(first.len() == 5 && first[..2] == ["butter", "web"], "{first:?}");
        assert!(m.vibe.words().starts_with("Indie"));
        assert_ne!(m.style_now(at(5.0)), m.style_now(at(15.0)));
        // As long as nothing changes, it is the same one.
        let edit = m.edit.clone();
        m.plan(at(5.0));
        assert!(Arc::ptr_eq(&m.edit, &edit));
        // One picked by hand is there at once, and what has been played stays.
        m.settings.style = "neon".into();
        m.plan(at(15.0));
        assert_eq!(ids(&m)[..3], ["butter", "web", "neon"]);
        // One style for all of it.
        m.settings.within.on = false;
        m.plan(at(15.0));
        assert_eq!(ids(&m), ["neon"]);
        // The next time round is another edit, and it opens with the one that is set.
        m.settings.within.on = true;
        let round = m.round;
        m.follow_demo(at(demo::LENGTH + 1.0));
        m.plan(at(demo::LENGTH + 1.0));
        assert!(m.round > round && ids(&m)[..2] == ["neon", "web"] && ids(&m).len() == 5);
        // Whoever wants none of the web picks another while it is on.
        m.settings.style = "wall".into();
        m.plan(at(demo::LENGTH + 8.0));
        assert_eq!(STYLES[m.style_now(at(demo::LENGTH + 8.0))].id, "wall");
        m.settings.within.words = false;
        m.plan(at(demo::LENGTH + 9.0));
        assert!(ids(&m)[..2] == ["neon", "wall"] && !ids(&m).contains(&"web") && ids(&m).len() == 5, "{:?}", ids(&m));
    }

    #[test]
    fn a_song_gets_the_style_that_suits_it() {
        let mut m = model();
        m.settings.chain.change = Change::Fit;
        let play = |m: &mut Model, title: &str| m.on_player(Event::Playing(Some(playing(title, 1.0, true))));
        let lyrics = |m: &mut Model| m.reply_tx.send(Reply::Lyrics(m.look.load(Ordering::Relaxed), Outcome::Found(demo::lyrics()))).unwrap();
        play(&mut m, "One");
        play(&mut m, "Two");
        let (now, key) = (Instant::now(), m.key.clone());
        lyrics(&mut m);
        m.on_replies();
        m.plan(now);
        assert_eq!(m.settings.style, "butter", "word of what kind of song it is may still come");
        let facts = Facts { genres: vec!["Metal".into()], bpm: Some(180.0), ..Default::default() };
        m.reply_tx.send(Reply::About("another song".into(), Facts::default())).unwrap();
        m.on_replies();
        assert!(m.facts.is_none());
        m.reply_tx.send(Reply::About(key, facts)).unwrap();
        m.on_replies();
        m.plan(now);
        let style = STYLES.iter().find(|s| s.id == m.settings.style).unwrap();
        assert!(style.id != "butter" && style.feel.0 > 0.6, "{}", style.id);
        assert_eq!(m.edit.shots[0].style, styles::index(style.id));
        assert!(m.vibe.words().starts_with("Metal") && m.unsaved());
        // Without word of it, the lyrics have to do.
        play(&mut m, "Three");
        assert!(m.facts.is_none());
        lyrics(&mut m);
        m.on_replies();
        let last = m.settings.style.clone();
        m.plan(now);
        assert_eq!(m.settings.style, last);
        m.plan(now + CURIOUS * 2);
        assert_ne!(m.settings.style, last);
    }

    /// Players seldom tell of the new title and the new position in one breath.
    #[test]
    fn one_song_after_another_is_one_change() {
        use lyra_core::chain::{Chain, Change};
        let start = || {
            let mut m = model();
            m.settings.chain = Chain { change: Change::InOrder, styles: ["butter", "wall", "rose"].map(String::from).to_vec() };
            m.on_player(Event::Playing(Some(playing("One", 98.5, true))));
            m.heard.as_mut().unwrap().1 -= SETTLING * 2;
            m
        };
        let play = |m: &mut Model, title: &str, position: f64| {
            m.on_player(Event::Playing(Some(playing(title, position, true))));
            m.settings.style.clone()
        };
        // The title first, still with the old song's position.
        let mut m = start();
        assert_eq!(play(&mut m, "Two", 99.5), "wall");
        assert_eq!(play(&mut m, "Two", 0.1), "wall");
        // The position first, as if the old song began again.
        let mut m = start();
        assert_eq!(play(&mut m, "One", 0.1), "wall");
        assert_eq!(play(&mut m, "Two", 0.3), "wall");
    }

    #[test]
    fn replies_for_an_old_song_are_dropped() {
        let mut m = model();
        m.on_player(Event::Playing(Some(playing("One", 5.0, true))));
        let l = demo::lyrics();
        let n = m.look.load(Ordering::Relaxed);
        m.reply_tx.send(Reply::Lyrics(n - 1, Outcome::Found(l.clone()))).unwrap();
        m.on_replies();
        assert!(m.song.words.is_empty());
        m.reply_tx.send(Reply::Lyrics(n, Outcome::Found(l))).unwrap();
        m.on_replies();
        assert!(!m.song.words.is_empty());
    }

    #[test]
    fn nudging_is_per_song() {
        let mut m = model();
        m.on_player(Event::Playing(Some(playing("One", 50.0, false))));
        m.nudge(0.1);
        m.nudge(0.1);
        assert!((m.lyric_time(Instant::now()) - 49.8).abs() < 0.01);
        m.on_player(Event::Playing(Some(playing("Two", 50.0, false))));
        assert_eq!(m.song_offset(), 0.0);
        m.on_player(Event::Playing(Some(playing("One", 50.0, false))));
        assert!((m.song_offset() - 0.2).abs() < 1e-9);
    }

    /// Waits for the threads the model has started.
    fn settle(m: &mut Model, done: impl Fn(&Model) -> bool) {
        for _ in 0..500 {
            m.on_replies();
            if done(m) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("nothing came back");
    }

    fn png(color: [u8; 3]) -> Arc<Vec<u8>> {
        // A bitmap needs no encoder: a header, then rows of blue, green, red.
        let (side, row) = (8u32, 24u32);
        let mut b = b"BM".to_vec();
        for v in [54 + row * side, 0, 54, 40, side, side, 1 | 24 << 16, 0, row * side, 0, 0, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        b.extend([color[2], color[1], color[0]].repeat((side * side) as usize));
        Arc::new(b)
    }

    #[test]
    fn the_cover_survives_the_demo() {
        let mut m = model();
        let p = playing("One", 5.0, false);
        let key = p.track.key();
        m.on_player(Event::Playing(Some(p)));
        m.on_player(Event::Art(key.clone(), Some(png([200, 40, 40]))));
        settle(&mut m, |m| m.cover.is_some());
        let real = m.cover.clone().unwrap();
        m.start_demo();
        assert!(!Arc::ptr_eq(m.cover.as_ref().unwrap(), &real));
        m.stop_demo();
        assert!(Arc::ptr_eq(m.cover.as_ref().unwrap(), &real), "the player will not send it twice");
        // One that comes while the demo runs is kept for later.
        m.start_demo();
        m.on_player(Event::Art(key, Some(png([40, 40, 200]))));
        settle(&mut m, |m| m.given.1.as_ref().is_some_and(|c| !Arc::ptr_eq(&c.0, &real)));
        m.stop_demo();
        assert!(!Arc::ptr_eq(m.cover.as_ref().unwrap(), &real) && m.cover.as_ref().unwrap()[2] > 150);
    }

    #[test]
    fn a_cover_never_comes_out_of_the_demos() {
        let mut m = model();
        let sides = |m: &mut Model, seen: bool| m.new_covers(seen).iter().map(|c| c.1).collect::<Vec<_>>();
        let (plain, whole) = (2, gpu::COVER);
        assert_eq!(sides(&mut m, false), [whole], "the demo's, for the previews");
        assert!(sides(&mut m, false).is_empty(), "once is enough");
        // A song has a plain one until its own comes, and nothing else shows through that.
        let p = playing("One", 5.0, true);
        let key = p.track.key();
        m.on_player(Event::Playing(Some(p)));
        assert_eq!(sides(&mut m, true), [plain, plain]);
        m.on_player(Event::Art(key.clone(), Some(png([200, 40, 40]))));
        settle(&mut m, |m| m.cover.is_some());
        assert_eq!(sides(&mut m, true), [whole]);
        // It goes out plain when the music is over, for as long as there is something to see.
        m.on_player(Event::Playing(None));
        assert_eq!(sides(&mut m, true), [plain]);
        assert_eq!(sides(&mut m, false), [whole]);
        // Both at once, or on a new graphics device.
        m.on_player(Event::Playing(Some(playing("One", 5.0, true))));
        assert!(m.cover.is_some());
        assert_eq!(sides(&mut m, true), [plain, whole]);
        m.picture_lost();
        assert_eq!(sides(&mut m, true), [plain, whole]);
        // The demo has the very same one.
        m.on_player(Event::Playing(None));
        sides(&mut m, false);
        m.start_demo();
        assert_eq!(sides(&mut m, true), [whole]);
    }

    #[test]
    fn the_first_words_wait_for_a_cover_but_not_for_long() {
        let mut m = model();
        let soon = |m: &Model| m.track_at + Duration::from_millis(100);
        assert!(!m.waits_for_cover(soon(&m)), "nothing plays");
        let key = |title: &str| playing(title, 5.0, true).track.key();
        m.on_player(Event::Playing(Some(playing("One", 5.0, true))));
        assert!(m.waits_for_cover(soon(&m)) && !m.waits_for_cover(m.track_at + PATIENCE));
        m.on_player(Event::Art(key("One"), None));
        settle(&mut m, |m| m.given.0 == key("One"));
        assert!(!m.waits_for_cover(soon(&m)), "it has none");
        m.on_player(Event::Playing(Some(playing("Two", 5.0, true))));
        assert!(m.waits_for_cover(soon(&m)));
        m.on_player(Event::Art(key("Two"), Some(png([200, 40, 40]))));
        settle(&mut m, |m| m.cover.is_some());
        assert!(!m.waits_for_cover(soon(&m)));
        // From then on there is always one to have the colours of.
        m.on_player(Event::Playing(Some(playing("Three", 5.0, true))));
        assert!(!m.waits_for_cover(soon(&m)));
        m.start_demo();
        assert!(!m.waits_for_cover(soon(&m)));
    }

    #[test]
    fn the_first_cover_is_there_sooner() {
        let mut m = model();
        let cover = |v: u8| Some((Arc::new(vec![v; 4]), Theme::default()));
        let after = |m: &Model, secs: f32| m.cover_fade(m.theme_at + Duration::from_secs_f32(secs));
        m.set_cover(cover(1));
        assert_eq!((after(&m, 0.0), after(&m, 0.4)), (0.0, 1.0));
        m.set_cover(cover(2));
        assert!(after(&m, 0.4) < 0.5 && after(&m, 0.95) == 1.0);
        // Where nobody has seen anything, it is there at once.
        m.skip_fade();
        assert_eq!(after(&m, 0.0), 1.0);
        m.set_cover(cover(3));
        assert_eq!(after(&m, 0.0), 0.0);
    }

    #[test]
    fn the_last_cover_asked_for_wins() {
        let mut m = model();
        let p = playing("One", 5.0, true);
        let key = p.track.key();
        m.on_player(Event::Playing(Some(p)));
        m.asked = 2;
        let cover = |v: u8| Some((vec![v; 4], Theme::default()));
        m.reply_tx.send(Reply::Cover(key.clone(), 2, cover(2))).unwrap();
        m.reply_tx.send(Reply::Cover(key, 1, cover(1))).unwrap();
        m.on_replies();
        assert_eq!(m.cover.as_ref().unwrap()[0], 2);
    }

    #[test]
    fn asks_again_when_there_was_no_connection() {
        let mut m = model();
        m.on_player(Event::Playing(Some(playing("One", 5.0, true))));
        let offline = |m: &mut Model| {
            m.reply_tx.send(Reply::Lyrics(m.look.load(Ordering::Relaxed), Outcome::Offline("no route".into()))).unwrap();
            m.on_replies();
        };
        settle(&mut m, |m| m.state == LyricState::Missing);
        offline(&mut m);
        let (first, wait) = m.retry.unwrap();
        assert_eq!(wait, RETRY[0]);
        m.tick(first - Duration::from_secs(1));
        assert_eq!(m.retry.unwrap().0, first, "not yet");
        m.tick(first);
        assert!(matches!(m.state, LyricState::Offline(_)) && m.retry.unwrap().0 > first);
        settle(&mut m, |m| m.state == LyricState::Missing);
        m.retry = Some((first, wait));
        offline(&mut m);
        assert_eq!(m.retry.unwrap().1, wait * 2, "less often each time");
        // Another song starts afresh.
        m.on_player(Event::Playing(Some(playing("Two", 5.0, true))));
        assert!(m.retry.is_none() && m.state == LyricState::Looking);
    }

    #[test]
    fn a_corrected_length_is_looked_up_again() {
        let mut m = model();
        // The title is new, the length still that of the song before.
        m.on_player(Event::Playing(Some(playing("One", 0.0, true))));
        settle(&mut m, |m| m.state == LyricState::Missing);
        let say = |m: &mut Model, duration: f64| {
            let mut p = playing("One", 0.5, true);
            p.track.duration = duration;
            m.on_player(Event::Playing(Some(p)));
        };
        say(&mut m, 100.6);
        assert_eq!(m.state, LyricState::Missing);
        say(&mut m, 200.0);
        assert!(m.state == LyricState::Looking && m.track.duration == 200.0);
        settle(&mut m, |m| m.state == LyricState::Missing);
        // A live stream that grows is not asked about again and again.
        m.track_at -= SETTLING;
        say(&mut m, 300.0);
        assert!(m.state == LyricState::Missing && m.track.duration == 300.0);
    }

    #[test]
    fn a_pick_belongs_to_the_song_it_was_looked_for() {
        let mut m = model();
        m.on_player(Event::Playing(Some(playing("One", 5.0, true))));
        m.search_this();
        assert!(m.search.busy && m.search.title == "One");
        m.reply_tx.send(Reply::Results(m.searched - 1, Ok(vec![]))).unwrap();
        m.on_replies();
        assert!(m.search.busy, "that was an answer to something else");
        m.reply_tx.send(Reply::Results(m.searched, Err("closed".into()))).unwrap();
        m.on_replies();
        assert!(!m.search.busy && m.search.error.is_some());
        // The next song begins before anything is picked.
        m.on_player(Event::Playing(Some(playing("Two", 0.0, true))));
        settle(&mut m, |m| m.state == LyricState::Missing);
        m.choose(demo::lyrics());
        assert!(m.state == LyricState::Missing && m.song.words.is_empty());
        m.on_player(Event::Playing(Some(playing("One", 0.0, true))));
        settle(&mut m, |m| matches!(m.state, LyricState::Ready(..)));
        assert!(!m.song.words.is_empty());
        // Picked for the song that plays: at once, whatever is still being looked for.
        m.look_up();
        let id = m.song_id;
        m.search_this();
        m.choose(demo::lyrics());
        assert!(matches!(m.state, LyricState::Ready(..)) && m.song_id == id, "the same lyrics do not begin again");
        std::fs::remove_dir_all(&m.dir).unwrap();
    }

    #[test]
    fn a_dropped_picture_goes_behind_the_stage() {
        let mut m = model();
        std::fs::create_dir_all(&m.dir).unwrap();
        let file = m.dir.join("mine.bmp");
        std::fs::write(&file, &**png([10, 200, 10])).unwrap();
        m.drop_file(&file);
        settle(&mut m, |m| m.has_picture);
        assert_eq!(m.settings.stage.backdrop, Backdrop::Picture);
        assert_eq!(m.picture.as_ref().map(|p| (p.width, p.height)), Some((8, 8)));
        std::fs::write(&file, b"not a picture").unwrap();
        m.drop_file(&file);
        settle(&mut m, |m| !m.has_picture && m.notice.as_ref().is_some_and(|n| n.0.contains("could not")));
        std::fs::remove_dir_all(&m.dir).unwrap();
    }
}
