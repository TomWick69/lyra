//! Another style after each song: down a list and round again, or whichever comes up.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    /// The style stays until it is changed by hand.
    Never,
    /// The next in the list, and after the last the first again.
    InOrder,
    /// Any of the list, or any at all if there are not two in it.
    Random,
    /// The one that suits the song best, which is for somebody else to say.
    Fit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chain {
    pub change: Change,
    /// Styles by id, in the order they were picked.
    pub styles: Vec<String>,
}

impl Default for Chain {
    fn default() -> Self {
        Chain { change: Change::Never, styles: Vec::new() }
    }
}

impl Chain {
    pub fn place(&self, id: &str) -> Option<usize> {
        self.styles.iter().position(|s| s == id)
    }

    /// Adds a style at the end, or takes it out.
    pub fn toggle(&mut self, id: &str) {
        match self.place(id) {
            Some(i) => drop(self.styles.remove(i)),
            None => self.styles.push(id.into()),
        }
    }

    /// Turns it on or off. A new list begins with the style that is on.
    pub fn set(&mut self, change: Change, now: &str) {
        self.change = change;
        if change == Change::InOrder && self.styles.is_empty() {
            self.styles.push(now.into());
        }
    }
}

/// What has to be remembered from one change to the next.
#[derive(Clone, Debug, Default)]
pub struct Turns {
    /// The style that was chosen last. The listener may have picked another since.
    last: String,
    /// The latest at the end.
    recent: Vec<String>,
    seed: u64,
}

impl Turns {
    pub fn new(seed: u64) -> Turns {
        Turns { seed, ..Default::default() }
    }

    /// The style to go on with after `now`, out of `all` there are. `None` to stay.
    pub fn next(&mut self, chain: &Chain, all: &[&str], now: &str) -> Option<String> {
        // One from a newer version, perhaps.
        let listed: Vec<&str> = chain.styles.iter().map(String::as_str).filter(|s| all.contains(s)).collect();
        let next = match chain.change {
            Change::Never | Change::Fit => return None,
            Change::InOrder => {
                let at = |id: &str| listed.iter().position(|s| *s == id);
                // Picked by hand from outside the list: afterwards it goes on where it was.
                let i = at(now).or_else(|| at(&self.last)).map_or(0, |i| i + 1);
                *listed.get(i % listed.len().max(1))?
            }
            Change::Random => {
                let from = if listed.len() < 2 { all } else { &listed };
                // Not one that was only just on, or chance would seem to have favourites.
                let rest = from.len() / 2;
                self.recent.retain(|s| s != now);
                self.recent.push(now.into());
                self.recent.drain(..self.recent.len().saturating_sub(rest.max(1)));
                let fresh: Vec<&str> = from.iter().copied().filter(|s| !self.recent.iter().any(|r| r == s)).collect();
                *fresh.get(self.roll() as usize % fresh.len().max(1))?
            }
        };
        self.last = next.into();
        (next != now).then(|| next.into())
    }

    /// SplitMix64.
    fn roll(&mut self) -> u64 {
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) >> 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 6] = ["a", "b", "c", "d", "e", "f"];

    fn chain(change: Change, styles: &[&str]) -> Chain {
        Chain { change, styles: styles.iter().map(|s| s.to_string()).collect() }
    }

    /// What is on through so many songs.
    fn play(chain: &Chain, turns: &mut Turns, mut now: String, songs: usize) -> Vec<String> {
        (0..songs)
            .map(|_| {
                now = turns.next(chain, &ALL, &now).unwrap_or(now.clone());
                now.clone()
            })
            .collect()
    }

    #[test]
    fn goes_down_the_list_and_round_again() {
        let c = chain(Change::InOrder, &["c", "a", "gone", "e"]);
        let mut t = Turns::new(1);
        assert_eq!(play(&c, &mut t, "c".into(), 5).join(""), "aecae");
        // Another was picked by hand; the list goes on after "e".
        assert_eq!(play(&c, &mut t, "f".into(), 2).join(""), "ca");
        // From nowhere, it begins at the beginning.
        assert_eq!(play(&c, &mut Turns::new(1), "f".into(), 2).join(""), "ca");
        assert_eq!(Turns::new(1).next(&chain(Change::InOrder, &["b"]), &ALL, "b"), None);
        assert_eq!(Turns::new(1).next(&chain(Change::InOrder, &["b"]), &ALL, "a").as_deref(), Some("b"));
        assert_eq!(Turns::new(1).next(&chain(Change::InOrder, &["gone"]), &ALL, "a"), None);
        assert_eq!(Turns::new(1).next(&chain(Change::Never, &["a", "b"]), &ALL, "a"), None);
    }

    #[test]
    fn chance_keeps_to_the_list_and_never_repeats_itself() {
        for (list, from) in [(&["b", "d", "f"][..], &["b", "d", "f"][..]), (&[], &ALL), (&["b"], &ALL), (&["a", "c"], &["a", "c"])] {
            for seed in 0..20 {
                let on = play(&chain(Change::Random, list), &mut Turns::new(seed), "a".into(), 200);
                assert!(on.iter().all(|s| from.contains(&s.as_str())), "{on:?}");
                assert!(on.windows(2).all(|w| w[0] != w[1]));
                assert!(from.iter().all(|s| on.iter().filter(|o| o == s).count() > 200 / from.len() / 3), "everyone has a turn: {on:?}");
            }
        }
        let on = |seed| play(&chain(Change::Random, &[]), &mut Turns::new(seed), "a".into(), 12);
        assert_ne!(on(1), on(2));
    }

    #[test]
    fn a_new_list_begins_with_what_is_on() {
        let mut c = Chain::default();
        c.set(Change::Random, "b");
        assert!(c.styles.is_empty(), "chance has them all");
        c.set(Change::InOrder, "b");
        c.toggle("d");
        c.toggle("a");
        c.toggle("d");
        assert_eq!(c.styles, ["b", "a"]);
        assert_eq!(c.place("a"), Some(1));
        c.set(Change::InOrder, "f");
        assert_eq!(c.styles, ["b", "a"]);
    }
}
