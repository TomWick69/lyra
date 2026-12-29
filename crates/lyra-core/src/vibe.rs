//! What kind of song it is, as far as anybody says, and how it feels.

use crate::breaks;
use crate::lexicon::{Lexicon, Tongue};
use crate::parts::{hums, Hints};
use crate::prepare::Song;
use crate::topics::{self, Topic};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::sync::OnceLock;

/// What a database knows about a song, in its own words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The most fitting first.
    pub genres: Vec<String>,
    pub moods: Vec<String>,
    pub bpm: Option<f32>,
    /// When its chorus begins and ends, in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chorus: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    Ambient,
    Anime,
    Blues,
    Classical,
    Country,
    Electronic,
    Folk,
    Funk,
    HipHop,
    Indian,
    Indie,
    Jazz,
    KPop,
    Latin,
    Metal,
    Pop,
    Punk,
    Reggae,
    RnB,
    Rock,
    Soul,
    Soundtrack,
    World,
}

/// Its name, how much is going on in it and how glad it is, and the words that give it away.
/// What is more special comes first, so that pop punk is punk.
const GENRES: [(Genre, &str, f32, f32, &str); 23] = [
    (Genre::Latin, "Latin", 0.60, 0.65, "雷击顿|拉丁|萨尔萨|巴萨诺瓦|latin|reggaeton|salsa|bachata|cumbia|bossa"),
    (Genre::KPop, "K-pop", 0.70, 0.57, "kpop|k-pop|韩国流行"),
    (Genre::Indian, "Indian", 0.41, 0.46, "印度|宝莱坞|bollywood|indian|punjabi|bhangra|desi|hindi|tamil|telugu"),
    (Genre::Anime, "Anime", 0.72, 0.57, "二次元|动漫|acg|anime|vocaloid|jpop|j-pop|日本流行"),
    (Genre::Punk, "Punk", 0.82, 0.47, "朋克|punk|hardcore"),
    (Genre::Metal, "Metal", 0.76, 0.25, "金属|metal"),
    (Genre::Funk, "Funk", 0.67, 0.76, "放克|迪斯科|funk|disco"),
    (Genre::HipHop, "Hip-hop", 0.53, 0.41, "说唱|嘻哈|陷阱|hip hop|hip-hop|rap|trap|drill|grime"),
    (Genre::Soul, "Soul", 0.44, 0.50, "灵魂|soul|gospel|motown"),
    (Genre::RnB, "R&B", 0.49, 0.47, "r&b|rnb|节奏布鲁斯"),
    (Genre::Electronic, "Electronic", 0.67, 0.52, "电子|浩室|合成器|舞曲|electro|house|techno|trance|edm|dubstep|synth|dance|drum and bass"),
    (Genre::Folk, "Folk", 0.36, 0.42, "民谣|folk|acoustic|songwriter"),
    (Genre::Country, "Country", 0.48, 0.56, "乡村|country|bluegrass|americana"),
    (Genre::Jazz, "Jazz", 0.34, 0.53, "爵士|jazz|swing"),
    (Genre::Blues, "Blues", 0.40, 0.32, "蓝调|布鲁斯|blues"),
    (Genre::Reggae, "Reggae", 0.43, 0.69, "雷鬼|reggae|dancehall|ska"),
    (Genre::Classical, "Classical", 0.19, 0.35, "古典|classical|opera|歌剧"),
    (Genre::Ambient, "Ambient", 0.12, 0.41, "新世纪|轻音乐|氛围|ambient|new age|lo-fi|lofi|chillout"),
    (Genre::Rock, "Rock", 0.60, 0.47, "摇滚|rock|grunge"),
    (Genre::Indie, "Indie", 0.54, 0.47, "独立|另类|indie|alternative"),
    (Genre::Pop, "Pop", 0.59, 0.52, "流行|pop"),
    (Genre::Soundtrack, "Soundtrack", 0.47, 0.48, "原声带|影视|soundtrack|score|musical"),
    (Genre::World, "World", 0.49, 0.52, "世界音乐|world"),
];

/// For a song of which nobody says what kind it is.
const NO_GENRE: (f32, f32) = (0.49, 0.5);

/// Names of genres that are livelier, gladder or darker than others of their kind, and by how much.
const SHADES: [(&str, f32, f32); 3] = [
    ("硬|重金属|激流|工业|车库|hard|heavy|thrash", 0.05, 0.02),
    ("舞曲|浩室|合成器|disco|dance|house", 0.0, 0.04),
    ("陷阱|trap|drill", -0.02, -0.06),
];

/// What moods and places add to a song that goes with them, in hundredths. These, the genres and
/// all else that is added up for a song were learned from 464 that everybody knows.
const MOODS: &str = "\
活力 10 7|欢快 1 7|放松 -8 -6|狂欢 13 9|平静 -12 -4|旅游 3 3|自信 5 -6|婚礼 2 5|极限运动 8 4|治愈 -11 -8|浪漫 -3 3|夜店 5 1|举铁 7 2|\
思念 -7 -13|悲伤 -10 -20|伤感 -8 -20|苦情 -6 -24|失恋 -6 -22|孤独 -10 -17|驾车 8 3|甜蜜 2 11|热血励志 11 7|励志 8 8|有氧 11 6|跑步 12 4|\
散步 0 6|咖啡厅 -8 3|瑜伽 -12 -1|复古感 -4 0|怀旧 -5 -5|足球 12 2|舞蹈 8 7|快乐 5 18|兴奋 14 10|愤怒 16 -16|宣泄 12 -10|感动 -8 -4|\
清新 -6 10|安静 -16 -2|慵懒 -14 2|性感 0 4|助眠 -22 0|睡前 -20 0|学习 -12 -1|派对 14 12|KTV 4 4|冥想 -3 -2|家务 1 2|抑郁 4 -3|暴走 0 1|\
校园 2 2|篮球 3 1|舞会 2 2|通勤 -2 -1|酒吧 -2 -3";

/// How words that are sung feel.
const WORDS: &str = include_str!("../../../assets/words/moods.txt");

fn words() -> &'static Lexicon<(f32, f32)> {
    static LIST: OnceLock<Lexicon<(f32, f32)>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut out = Lexicon::new();
        let mut only: Vec<Tongue> = Vec::new();
        for line in WORDS.lines().filter(|l| !l.starts_with('#')) {
            if let Some(names) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                only = names.split(' ').filter_map(Tongue::read).collect();
            } else if let [word, energy, joy] = line.split(' ').collect::<Vec<_>>()[..] {
                let much = |n: &str| n.parse::<f32>().unwrap_or(0.0) / 100.0;
                out.add(word, (much(energy), much(joy)), &only);
            }
        }
        out
    })
}

/// How the words of some lines feel, all added up.
fn sung(song: &Song, lines: Range<usize>, tongues: &[Tongue]) -> (f32, f32) {
    let mut sum = (0.0, 0.0);
    for line in &song.lines[lines] {
        let row: Vec<String> = song.words[line.words.clone()].iter().flat_map(|w| breaks::words(&w.text)).collect();
        let mut i = 0;
        while i < row.len() {
            let found = words().at(&row, i, Some(tongues));
            if let Some(((energy, joy), n)) = found.first() {
                sum = (sum.0 + energy, sum.1 + joy);
                i += n - 1;
            }
            i += 1;
        }
    }
    sum
}

fn worth(list: &str, name: &str) -> Option<(f32, f32)> {
    let entry = list.split('|').find(|e| e.split(' ').next() == Some(name))?;
    let mut n = entry.split(' ').skip(1).map(|v| v.parse::<f32>().unwrap_or(0.0) / 100.0);
    Some((n.next()?, n.next()?))
}

impl Genre {
    /// From what a database calls it, in English or Chinese.
    pub fn read(name: &str) -> Option<Genre> {
        let name = name.to_lowercase();
        GENRES.iter().find(|g| g.4.split('|').any(|w| name.contains(w))).map(|g| g.0)
    }

    fn row(self) -> &'static (Genre, &'static str, f32, f32, &'static str) {
        GENRES.iter().find(|g| g.0 == self).unwrap_or(&GENRES[0])
    }

    pub fn name(self) -> &'static str {
        self.row().1
    }
}

/// How a song feels, each from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Vibe {
    /// How much is going on.
    pub energy: f32,
    /// How glad it is.
    pub joy: f32,
    /// The most telling first. Empty if nobody says.
    pub genres: Vec<Genre>,
    /// What it is about, and how much.
    pub about: Vec<(Topic, f32)>,
    /// What helps to find its parts.
    pub hints: Hints,
}

impl Default for Vibe {
    fn default() -> Self {
        Vibe { energy: 0.52, joy: 0.55, genres: Vec::new(), about: Vec::new(), hints: Hints::default() }
    }
}

impl Vibe {
    pub fn of(song: &Song, facts: Option<&Facts>) -> Vibe {
        let none = Facts::default();
        let facts = facts.unwrap_or(&none);
        let bpm = facts.bpm.filter(|b| (30.0..=300.0).contains(b));
        let tongues: Vec<Tongue> = Tongue::of(song).into_iter().map(|t| t.0).collect();
        let mut v = Vibe { hints: Hints { bpm, chorus: facts.chorus }, about: about(song), ..Default::default() };
        for g in facts.genres.iter().filter_map(|g| Genre::read(g)) {
            if !v.genres.contains(&g) {
                v.genres.push(g);
            }
        }
        // What it is sung in says more than that it is pop, or rock.
        if let Some(g) = native(song, &tongues).filter(|g| !v.genres.contains(g)) {
            v.genres.insert(if g == Genre::Latin { v.genres.len() } else { 0 }, g);
        }
        // Nearly everything is pop, and a song from a film can be anything.
        v.genres.sort_by_key(|g| matches!(g, Genre::Pop | Genre::Soundtrack | Genre::World));
        let share = |i: usize| 0.6f32.powi(i as i32);
        let all: f32 = (0..v.genres.len()).map(share).sum();
        let base = v.genres.iter().enumerate().fold((0.0, 0.0), |s, (i, g)| (s.0 + g.row().2 * share(i) / all, s.1 + g.row().3 * share(i) / all));
        (v.energy, v.joy) = if v.genres.is_empty() { NO_GENRE } else { base };
        let mut add = |much: f32, (energy, joy): (f32, f32)| {
            v.energy += energy * much;
            v.joy += joy * much;
        };
        for (names, energy, joy) in SHADES {
            let has = |g: &String| names.split('|').any(|n| g.to_lowercase().contains(n));
            add(facts.genres.iter().any(has) as u8 as f32, (energy, joy));
        }
        // A song may have a dozen moods, and they do not all agree.
        let moods: Vec<_> = facts.moods.iter().filter_map(|m| worth(MOODS, m)).collect();
        moods.iter().for_each(|m| add(1.0 / (moods.len() as f32).sqrt(), *m));
        add(moods.is_empty() as u8 as f32, (0.13, 0.05));
        let quick = if song.words.is_empty() { 2.2 } else { pace(song, 0..song.lines.len()) };
        add((quick - 2.2).clamp(-1.5, 1.8), (0.05, 0.05));
        // A tempo may be counted at half or twice of what is felt, so it says little.
        if let Some(bpm) = v.hints.bpm {
            let felt = if bpm < 80.0 && quick > 2.4 { bpm * 2.0 } else { bpm };
            add(((felt - 108.0) / 50.0).clamp(-1.0, 1.0), (0.025, 0.03));
        }
        if !song.words.is_empty() {
            let words: Vec<Vec<String>> = (0..song.lines.len()).map(|l| breaks::words(&song.line_text(l))).collect();
            let many = song.words.len().max(40) as f32;
            // Out of a hundred words, five or so say how it feels.
            let sung = sung(song, 0..song.lines.len(), &tongues);
            add((sung.0 * 16.0 / many).clamp(-0.2, 0.2), (0.82, 0.41));
            add((sung.1 * 16.0 / many).clamp(-0.25, 0.25), (0.03, 1.1));
            // Who is in a good mood sings oh and yeah, and the same again.
            add(words.iter().flatten().filter(|w| hums(w)).count() as f32 / many, (0.17, 0.31));
            let lines: std::collections::HashSet<&Vec<String>> = words.iter().collect();
            add(1.0 - lines.len() as f32 / words.len() as f32, (0.07, 0.03));
        }
        (v.energy, v.joy) = (v.energy.clamp(0.04, 0.97), v.joy.clamp(0.04, 0.97));
        v
    }

    /// One word for it.
    pub fn feel(&self) -> &'static str {
        let of = |glad: &'static str, neither, sad| if self.joy > 0.6 { glad } else if self.joy > 0.42 { neither } else { sad };
        if self.energy > 0.7 {
            of("euphoric", "driving", "fierce")
        } else if self.energy > 0.46 {
            of("upbeat", "steady", "moody")
        } else {
            of("sweet", "calm", "wistful")
        }
    }

    /// "Pop, upbeat, 171 BPM"
    pub fn words(&self) -> String {
        let mut s = self.genres.first().map(|g| format!("{}, ", g.name())).unwrap_or_default();
        s += self.feel();
        if self.genres.is_empty() {
            s[..1].make_ascii_uppercase();
        }
        if let Some(bpm) = self.hints.bpm {
            s += &format!(", {bpm:.0} BPM");
        }
        s
    }
}

/// What a song is about: what its title says, the album it is from, and most of its words.
fn about(song: &Song) -> Vec<(Topic, f32)> {
    let mut out = Vec::new();
    // "Sunflower - Spider-Man: Into the Spider-Verse" is about a flower, and then a spider.
    let end = song.title.find(" - ").into_iter().chain(song.title.find(['(', '['])).min().filter(|i| *i > 0).unwrap_or(song.title.len());
    topics::of(&song.title[..end]).into_iter().for_each(|(t, w)| topics::add(&mut out, t, w));
    // "Metro Boomin Presents" is no thunder.
    let names = breaks::words(&song.artist);
    for text in [&song.title[end..], &song.album] {
        let text: Vec<String> = breaks::words(text).into_iter().filter(|w| !names.contains(w)).collect();
        topics::of(&text.join(" ")).into_iter().for_each(|(t, w)| topics::add(&mut out, t, w * 0.6));
    }
    let mentions = topics::mentions(song);
    let lines = song.lines.len().max(12) as f32;
    for topic in Topic::ALL {
        let all: f32 = mentions.iter().filter(|m| m.topic == *topic && m.weight > 0.5).map(|m| m.weight).sum();
        let share = all / lines;
        if share > 0.06 {
            topics::add(&mut out, *topic, (share * 2.2).min(0.7));
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// What kind of music a song is likely to be if all one has is its words.
fn native(song: &Song, tongues: &[Tongue]) -> Option<Genre> {
    let letters = song.words.iter().flat_map(|w| w.text.chars()).filter(|c| c.is_alphabetic());
    let (mut all, mut korean, mut japanese, mut indian) = (0, 0, 0, 0);
    for c in letters {
        all += 1;
        korean += matches!(c, '\u{ac00}'..='\u{d7a3}') as usize;
        japanese += matches!(c, '\u{3040}'..='\u{30ff}') as usize;
        indian += matches!(c, '\u{900}'..='\u{d7f}') as usize;
    }
    let some = |n: usize| n * 8 > all;
    match () {
        _ if some(korean) => Some(Genre::KPop),
        _ if some(japanese) => Some(Genre::Anime),
        _ if some(indian) || tongues.contains(&Tongue::Hindi) => Some(Genre::Indian),
        _ if tongues.contains(&Tongue::Spanish) || tongues.contains(&Tongue::Portuguese) => Some(Genre::Latin),
        _ => None,
    }
}

/// How each part of a song feels next to all of it: how much more is going on, and how much gladder.
pub fn apart(song: &Song, parts: impl Iterator<Item = Range<usize>>) -> Vec<(f32, f32)> {
    let tongues: Vec<Tongue> = Tongue::of(song).into_iter().map(|t| t.0).collect();
    let lines: Vec<(f32, f32)> = (0..song.lines.len()).map(|l| sung(song, l..l + 1, &tongues)).collect();
    let mean = |at: Range<usize>| {
        let many: usize = song.lines[at.clone()].iter().map(|l| l.words.len()).sum();
        let share = 16.0 / many.max(24) as f32;
        let sum = lines[at].iter().fold((0.0, 0.0), |s, l| (s.0 + l.0, s.1 + l.1));
        (sum.0 * share, sum.1 * share)
    };
    let all = mean(0..song.lines.len());
    parts.map(mean).map(|part| ((part.0 - all.0).clamp(-0.1, 0.1), (part.1 - all.1).clamp(-0.16, 0.16))).collect()
}

/// Words a second while somebody sings.
pub fn pace(song: &Song, lines: Range<usize>) -> f32 {
    let lines = &song.lines[lines];
    let long: f64 = lines.iter().map(|l| (l.end - l.start).max(0.2)).sum();
    lines.iter().map(|l| l.words.len()).sum::<usize>() as f32 / long.max(0.2) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_lrc;
    use crate::Track;

    #[test]
    fn genres_are_read_in_both_languages() {
        use Genre::*;
        for (name, genre) in [
            ("流行-欧美流行", Pop), ("流行-合成器流行", Electronic), ("流行-KPop", KPop), ("流行-印度流行", Indian), ("嘻哈说唱-陷阱说唱", HipHop),
            ("嘻哈说唱-雷击顿", Latin), ("摇滚-流行摇滚", Rock), ("R&B-流行灵魂乐", Soul), ("R&B-另类R&B", RnB), ("金属-激流金属", Metal), ("电子-Disco", Funk),
            ("二次元-动漫主题曲", Anime), ("原声带-宝莱坞电影原声", Indian), ("原声带-电影原声", Soundtrack), ("另类/独立-独立流行", Indie), ("Alternative Rock", Rock),
            ("Hip-Hop/Rap", HipHop), ("Pop", Pop), ("世界音乐", World),
        ] {
            assert_eq!(Genre::read(name), Some(genre), "{name}");
        }
        assert_eq!(Genre::read("没有"), None);
        for g in GENRES {
            assert_eq!(g.0.name(), g.1);
        }
        assert!(MOODS.split('|').all(|e| worth(MOODS, e.split(' ').next().unwrap()).is_some()));
    }

    fn vibe(genres: &[&str], moods: &[&str], bpm: f32) -> Vibe {
        let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Vibe::of(&Song::default(), Some(&Facts { genres: own(genres), moods: own(moods), bpm: Some(bpm), chorus: None }))
    }

    #[test]
    fn songs_feel_as_they_should() {
        // What the database says about songs everybody knows.
        let sandman = vibe(&["金属-激流金属"], &["欢快"], 123.0);
        let someone_like_you = vibe(&["R&B-流行灵魂乐"], &["治愈", "放松"], 67.0);
        let get_lucky = vibe(&["放克", "电子-浩室舞曲", "电子-Electronica"], &["活力", "酒吧", "放松", "欢快", "极限运动", "举铁"], 116.0);
        let blinding = vibe(&["流行-欧美流行", "流行-合成器流行"], &["思念", "活力", "夜店", "酒吧", "狂欢", "欢快"], 171.0);
        let humble = vibe(&["嘻哈说唱-陷阱说唱", "嘻哈说唱-意识说唱"], &["活力", "夜店", "酒吧"], 150.0);
        let perfect = vibe(&["流行-欧美流行", "流行-成人当代音乐"], &["浪漫", "咖啡厅", "婚礼", "酒吧", "平静", "放松", "复古感"], 63.0);
        let energy = [&someone_like_you, &perfect, &blinding, &sandman].map(|v| v.energy);
        assert!(energy.is_sorted(), "{energy:?}");
        assert!(sandman.joy < 0.5 && get_lucky.joy > 0.7);
        assert_eq!(blinding.words(), "Electronic, euphoric, 171 BPM");
        assert!(humble.words().starts_with("Hip-hop, ") && humble.energy > 0.6 && humble.joy < 0.5);
        assert_eq!(someone_like_you.words(), "Soul, wistful, 67 BPM");
        assert_eq!(Vibe::default().words(), "Steady");
        // From a film, but that is not what one hears.
        assert_eq!(vibe(&["原声带-电影原声", "嘻哈说唱-硬核说唱"], &[], 86.0).genres[0], Genre::HipHop);
    }

    #[test]
    fn words_count_in_the_language_of_the_song() {
        let sing = |text: &str| {
            let lrc: String = text.lines().enumerate().map(|(i, l)| format!("[00:{:02}.00]{l}\n", i * 3 + 1)).collect();
            Vibe::of(&Song::new(&Track::default(), &parse_lrc(&lrc, "t").unwrap()), None)
        };
        let glad = |text: &str| sing(text).joy;
        assert!(glad("lloro por ti y no estás aquí\nmi corazón roto de dolor\nadiós mi amor, que triste es") < glad("bailamos toda la noche\nque alegría y felicidad\nla fiesta es para ti y para mí") - 0.2);
        // "Die" and "also" say nothing in German.
        assert!((glad("ich weiß nicht was die Leute sagen\nund die Zeit die geht so weiter\nwir sind die Kinder also bleib") - glad("ich weiß nicht was sie alle sagen\nund es geht so weiter mit mir\nwir sind hier und du bist nicht")).abs() < 0.1);
        // One does not have to be told what is sung in Korean, or in Hindi.
        assert_eq!(sing("별이 빛나는 밤에 너를 생각해\n내 마음을 알아줘\n사랑해").genres, [Genre::KPop]);
        assert_eq!(sing("tum hi ho ab tum hi ho\nzindagi ab tum hi ho\nchain bhi mera dard bhi").genres, [Genre::Indian]);
        assert_eq!(sing("夜空の星が降る\nあなたのことを想う").genres, [Genre::Anime]);
        assert!(sing("I don't know what you want from me\nall of this is for the best").genres.is_empty());
        // A song of la la la is in no language.
        assert!(sing("la la la la la la la\nna na na na na na na\nda da da da da").genres.is_empty());
    }

    #[test]
    fn a_song_is_about_its_title_and_what_it_says_most() {
        let of = |title: &str, album: &str, text: &str| {
            let lrc: String = text.lines().enumerate().map(|(i, l)| format!("[00:{:02}.00]{l}\n", i * 3 + 1)).collect();
            let track = Track { title: title.into(), album: album.into(), ..Default::default() };
            Vibe::of(&Song::new(&track, &parse_lrc(&lrc, "t").unwrap()), None).about
        };
        let plain = "I keep a check on you\nyou are the one for me\nI never said it was easy\nbut here we are";
        let about = of("Sunflower - Spider-Man: Into the Spider-Verse", "", plain);
        assert_eq!(about, [(Topic::Flowers, 1.0), (Topic::Spider, 0.6)]);
        assert_eq!(of("Danger", "Spider-Man: Across the Spider-Verse", plain), [(Topic::Spider, 0.6)]);
        assert!(of("Home", "Home", plain).is_empty() && of("Home", "Somebody Presents: Home", plain).is_empty());
        let said = of("Home", "Home", "money on the table\nmoney in the bank\nI never said it was easy\nbut here we are");
        assert!(said[0].0 == Topic::Money && said[0].1 > 0.3 && said[0].1 <= 0.7, "{said:?}");
    }

    #[test]
    fn parts_are_quieter_or_louder_than_the_song() {
        let song = Song::new(&Track::default(), &parse_lrc("[00:01.00]hush now, sleep softly my dear\n[00:05.00]a gentle whisper in the night\n[00:09.00]scream and shout, burn it down\n[00:13.00]we fight and we run, dance and jump\n[00:17.00]", "t").unwrap());
        let of = apart(&song, [0..2, 2..4, 0..4].into_iter());
        assert!(of[0].0 < -0.04 && of[1].0 > 0.04 && of[2] == (0.0, 0.0), "{of:?}");
    }

    #[test]
    fn words_count_where_nothing_is_known() {
        let sing = |text: &str| Vibe::of(&Song::new(&Track::default(), &parse_lrc(text, "t").unwrap()), None);
        let sad = sing("[00:01.00]I cry alone\n[00:06.00]goodbye my lonely heart\n[00:12.00]tears in the rain");
        let glad = sing("[00:01.00]dance dance dance, jump and dance to the party\n[00:02.50]happy happy we are dancing in the sunshine tonight\n[00:04.00]");
        assert!(sad.energy < 0.55 && sad.joy < 0.4 && glad.energy > 0.7 && glad.joy > 0.6, "{sad:?} {glad:?}");
    }
}
