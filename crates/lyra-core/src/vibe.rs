//! What kind of song it is, as far as anybody says, and how it feels.

use crate::matcher::normalize;
use crate::prepare::Song;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// What a database knows about a song, in its own words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The most fitting first.
    pub genres: Vec<String>,
    pub moods: Vec<String>,
    pub bpm: Option<f32>,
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
    (Genre::Latin, "Latin", 0.7, 0.78, "雷击顿|拉丁|萨尔萨|巴萨诺瓦|latin|reggaeton|salsa|bachata|cumbia|bossa"),
    (Genre::KPop, "K-pop", 0.76, 0.74, "kpop|k-pop|韩国流行"),
    (Genre::Indian, "Indian", 0.55, 0.62, "印度|宝莱坞|bollywood|indian|punjabi|bhangra|desi|hindi|tamil|telugu"),
    (Genre::Anime, "Anime", 0.74, 0.68, "二次元|动漫|acg|anime|vocaloid|jpop|j-pop|日本流行"),
    (Genre::Punk, "Punk", 0.9, 0.52, "朋克|punk|hardcore"),
    (Genre::Metal, "Metal", 0.95, 0.28, "金属|metal"),
    (Genre::Funk, "Funk", 0.74, 0.84, "放克|迪斯科|funk|disco"),
    (Genre::HipHop, "Hip-hop", 0.7, 0.48, "说唱|嘻哈|陷阱|hip hop|hip-hop|rap|trap|drill|grime"),
    (Genre::Soul, "Soul", 0.46, 0.55, "灵魂|soul|gospel|motown"),
    (Genre::RnB, "R&B", 0.44, 0.5, "r&b|rnb|节奏布鲁斯"),
    (Genre::Electronic, "Electronic", 0.78, 0.66, "电子|浩室|合成器|舞曲|electro|house|techno|trance|edm|dubstep|synth|dance|drum and bass"),
    (Genre::Folk, "Folk", 0.3, 0.48, "民谣|folk|acoustic|songwriter"),
    (Genre::Country, "Country", 0.48, 0.6, "乡村|country|bluegrass|americana"),
    (Genre::Jazz, "Jazz", 0.36, 0.56, "爵士|jazz|swing"),
    (Genre::Blues, "Blues", 0.4, 0.36, "蓝调|布鲁斯|blues"),
    (Genre::Reggae, "Reggae", 0.5, 0.74, "雷鬼|reggae|dancehall|ska"),
    (Genre::Classical, "Classical", 0.24, 0.46, "古典|classical|opera|歌剧"),
    (Genre::Ambient, "Ambient", 0.14, 0.46, "新世纪|轻音乐|氛围|ambient|new age|lo-fi|lofi|chillout"),
    (Genre::Rock, "Rock", 0.76, 0.5, "摇滚|rock|grunge"),
    (Genre::Indie, "Indie", 0.5, 0.48, "独立|另类|indie|alternative"),
    (Genre::Pop, "Pop", 0.58, 0.62, "流行|pop"),
    (Genre::Soundtrack, "Soundtrack", 0.46, 0.5, "原声带|影视|soundtrack|score|musical"),
    (Genre::World, "World", 0.5, 0.56, "世界音乐|world"),
];

/// What moods and places add to a song that goes with them.
const MOODS: &str = "\
活力 10 3|欢快 5 11|放松 -9 1|狂欢 14 7|平静 -16 -2|旅游 0 4|自信 9 4|婚礼 -4 7|极限运动 14 0|治愈 -13 0|浪漫 -8 6|夜店 12 4|\
举铁 14 -2|思念 -8 -14|悲伤 -8 -20|伤感 -8 -20|苦情 -6 -22|失恋 -6 -22|孤独 -10 -20|驾车 5 4|甜蜜 -2 16|热血励志 15 6|励志 8 8|有氧 11 6|\
跑步 12 4|散步 -5 3|咖啡厅 -12 0|瑜伽 -13 0|复古感 -2 0|怀旧 -5 -5|足球 10 4|舞蹈 11 8|快乐 5 18|兴奋 14 10|愤怒 16 -16|宣泄 12 -10|\
感动 -8 -4|清新 -6 10|安静 -16 -2|慵懒 -14 2|性感 0 4|助眠 -22 0|睡前 -20 0|学习 -12 0|派对 14 12";

/// The same for words that are sung.
const WORDS: &str = "\
dance 5 6|dancing 5 6|party 6 6|happy 1 8|sunshine 0 7|smile 0 5|love 0 2|kiss 0 4|jump 7 3|loud 6 2|fire 6 0|burn 5 -2|run 4 0|fight 6 -2|\
power 6 2|tonight 3 2|money 4 1|cry -4 -8|crying -4 -8|tears -5 -8|lonely -5 -8|alone -4 -7|goodbye -4 -7|broken -3 -7|hurt -2 -6|hurts -2 -6|\
pain 0 -6|sorry -3 -6|gone -2 -4|die 0 -5|dead 1 -5|hate 4 -6|sleep -6 0|dream -4 1|slow -5 1|quiet -7 0|whisper -7 0|softly -7 1|rain -3 -3|home -2 1";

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
    pub bpm: Option<f32>,
}

impl Default for Vibe {
    fn default() -> Self {
        Vibe { energy: 0.52, joy: 0.55, genres: Vec::new(), bpm: None }
    }
}

impl Vibe {
    pub fn of(song: &Song, facts: Option<&Facts>) -> Vibe {
        let none = Facts::default();
        let facts = facts.unwrap_or(&none);
        let mut v = Vibe { bpm: facts.bpm.filter(|b| (30.0..=300.0).contains(b)), ..Default::default() };
        for g in facts.genres.iter().filter_map(|g| Genre::read(g)) {
            if !v.genres.contains(&g) {
                v.genres.push(g);
            }
        }
        // Nearly everything is pop, and a song from a film can be anything.
        v.genres.sort_by_key(|g| matches!(g, Genre::Pop | Genre::Soundtrack | Genre::World));
        if !v.genres.is_empty() {
            let sum = v.genres.iter().enumerate().fold((0.0, 0.0, 0.0), |s, (i, g)| {
                let (share, row) = (0.6f32.powi(i as i32), g.row());
                (s.0 + row.2 * share, s.1 + row.3 * share, s.2 + share)
            });
            (v.energy, v.joy) = (sum.0 / sum.2, sum.1 / sum.2);
        }
        let mut add = |(energy, joy): (f32, f32), much: f32| {
            v.energy += energy * much;
            v.joy += joy * much;
        };
        // A song may have a dozen moods, and they do not all agree.
        let moods: Vec<_> = facts.moods.iter().filter_map(|m| worth(MOODS, m)).collect();
        let much = 1.0 / (moods.len() as f32).sqrt().max(1.0);
        moods.iter().for_each(|m| add(*m, much));
        let quick = if song.words.is_empty() { 2.3 } else { pace(song, 0..song.lines.len()) };
        // A tempo may be counted at half or twice of what is felt, so it says little.
        if let Some(bpm) = v.bpm {
            let felt = if bpm < 80.0 && quick > 2.4 { bpm * 2.0 } else { bpm };
            add((((felt - 108.0) / 50.0).clamp(-1.0, 1.0) * 0.07, 0.0), 1.0);
        }
        if !song.words.is_empty() {
            add((((quick - 2.3) * 0.08).clamp(-0.12, 0.14), 0.0), 1.0);
            let sung = song.words.iter().filter_map(|w| worth(WORDS, &normalize(&w.text))).fold((0.0, 0.0), |s, w| (s.0 + w.0, s.1 + w.1));
            // Out of a hundred words, five or so say how it feels.
            let share = 16.0 / song.words.len().max(40) as f32;
            add(((sung.0 * share).clamp(-0.12, 0.12), (sung.1 * share).clamp(-0.16, 0.16)), 1.0);
        }
        // Never quite all or nothing.
        let ease = |x: f32| 0.5 + 0.48 * ((x - 0.5) * 2.2).tanh();
        (v.energy, v.joy) = (ease(v.energy), ease(v.joy));
        v
    }

    /// One word for it.
    pub fn feel(&self) -> &'static str {
        let of = |glad: &'static str, neither, sad| if self.joy > 0.62 { glad } else if self.joy > 0.42 { neither } else { sad };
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
        if let Some(bpm) = self.bpm {
            s += &format!(", {bpm:.0} BPM");
        }
        s
    }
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
        for list in [MOODS, WORDS] {
            assert!(list.split('|').all(|e| worth(list, e.split(' ').next().unwrap()).is_some()));
        }
    }

    fn vibe(genres: &[&str], moods: &[&str], bpm: f32) -> Vibe {
        let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Vibe::of(&Song::default(), Some(&Facts { genres: own(genres), moods: own(moods), bpm: Some(bpm) }))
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
        assert_eq!(humble.words(), "Hip-hop, driving, 150 BPM");
        assert_eq!(someone_like_you.words(), "Soul, calm, 67 BPM");
        assert_eq!(Vibe::default().words(), "Steady");
        // From a film, but that is not what one hears.
        assert_eq!(vibe(&["原声带-电影原声", "嘻哈说唱-硬核说唱"], &[], 86.0).genres[0], Genre::HipHop);
    }

    #[test]
    fn words_count_where_nothing_is_known() {
        let sing = |text: &str| Vibe::of(&Song::new(&Track::default(), &parse_lrc(text, "t").unwrap()), None);
        let sad = sing("[00:01.00]I cry alone\n[00:06.00]goodbye my lonely heart\n[00:12.00]tears in the rain");
        let glad = sing("[00:01.00]dance dance dance, jump and dance to the party\n[00:02.50]happy happy we are dancing in the sunshine tonight\n[00:04.00]");
        assert!(sad.energy < 0.45 && sad.joy < 0.45 && glad.energy > 0.6 && glad.joy > 0.6, "{sad:?} {glad:?}");
    }
}
