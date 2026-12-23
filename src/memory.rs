//! Was sich Rustify selbst merkt, nur auf diesem Gerät: Suchverlauf, gemerkte Stellen, Hörzeiten.

use crate::model::{Image, Track};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

const RECENT_MAX: usize = 30;
const HEARD_MAX: usize = 200;

/// In der Suche angetippt: ein Song, eine Folge, ein Künstler, ein Album …
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub uri: String,
    pub title: String,
    pub sub: String,
    pub images: Vec<Image>,
    #[serde(default)]
    pub round: bool,
    /// Nur bei Songs und Folgen, damit sie sofort abspielen.
    #[serde(default)]
    pub track: Option<Track>,
}

impl From<&Track> for Recent {
    fn from(t: &Track) -> Self {
        let kind = if t.is_episode() { "Folge" } else { "Song" };
        let sub = match t.byline() {
            b if b.is_empty() => kind.into(),
            b => format!("{kind} · {b}"),
        };
        Self { uri: t.uri.clone(), title: t.name.clone(), sub, images: vec![], round: false, track: Some(slim(t)) }
    }
}

/// Eine gemerkte Stelle in einem Titel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub track: Track,
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub recent: Vec<Recent>,
    pub moments: Vec<Moment>,
}

impl Memory {
    /// Setzt den Eintrag nach oben, jeder kommt nur einmal vor.
    pub fn visit(&mut self, r: Recent) {
        self.recent.retain(|o| o.uri != r.uri);
        self.recent.insert(0, r);
        self.recent.truncate(RECENT_MAX);
    }

    /// `false`, wenn die Stelle schon gemerkt ist.
    pub fn mark(&mut self, track: &Track, at: u64) -> bool {
        if self.moments.iter().any(|m| m.track.uri == track.uri && m.at.abs_diff(at) < 1000) {
            return false;
        }
        self.moments.insert(0, Moment { track: slim(track), at });
        true
    }

    /// Stellen eines Titels in zeitlicher Reihenfolge.
    pub fn moments_in(&self, uri: &str) -> Vec<Moment> {
        let mut v: Vec<_> = self.moments.iter().filter(|m| m.track.uri == uri).cloned().collect();
        v.sort_by_key(|m| m.at);
        v
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    pub track: Track,
    pub ms: u64,
    pub plays: u32,
}

/// Gehörte Zeit pro Tag (Tage seit 1970, Ortszeit) und pro Titel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub days: BTreeMap<i64, u64>,
    pub tracks: HashMap<String, Heard>,
}

impl Stats {
    pub fn hear(&mut self, t: &Track, day: i64, ms: u64, played: bool) {
        *self.days.entry(day).or_default() += ms;
        if !self.tracks.contains_key(&t.uri) && self.tracks.len() >= HEARD_MAX {
            let least = self.tracks.iter().min_by_key(|(_, h)| h.ms).map(|(u, _)| u.clone());
            least.and_then(|u| self.tracks.remove(&u));
        }
        let h = self.tracks.entry(t.uri.clone()).or_insert_with(|| Heard { track: slim(t), ..Default::default() });
        h.ms += ms;
        h.plays += u32::from(played);
    }

    /// Die letzten sieben Tage, der älteste zuerst.
    pub fn week(&self, today: i64) -> [u64; 7] {
        std::array::from_fn(|i| self.days.get(&(today - 6 + i as i64)).copied().unwrap_or(0))
    }

    /// Tage in Folge mit mindestens einer Minute Musik. Heute zählt erst, wenn schon etwas lief.
    pub fn streak(&self, today: i64) -> u32 {
        let heard = |d: i64| self.days.get(&d).is_some_and(|ms| *ms >= 60_000);
        let from = if heard(today) { today } else { today - 1 };
        (0..).take_while(|i| heard(from - i)).count() as u32
    }

    pub fn top_tracks(&self, n: usize) -> Vec<Heard> {
        let mut v: Vec<_> = self.tracks.values().filter(|h| h.plays > 0).cloned().collect();
        v.sort_by(|a, b| b.ms.cmp(&a.ms).then_with(|| a.track.uri.cmp(&b.track.uri)));
        v.truncate(n);
        v
    }

    /// (Name, gehörte Millisekunden)
    pub fn top_artists(&self, n: usize) -> Vec<(String, u64)> {
        let mut by: HashMap<&str, u64> = HashMap::new();
        for h in self.tracks.values() {
            if let Some(a) = h.track.artists.first() {
                *by.entry(&a.name).or_default() += h.ms;
            }
        }
        let mut v: Vec<_> = by.into_iter().map(|(a, ms)| (a.to_string(), ms)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

/// Ohne lange Beschreibungen, die beim Speichern nur Platz kosten.
fn slim(t: &Track) -> Track {
    let mut t = t.clone();
    t.description.clear();
    if let Some(s) = t.show.as_mut() {
        s.description.clear();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track(n: u32) -> Track {
        serde_json::from_value(json!({"uri": format!("spotify:track:{n}"), "name": format!("T{n}"),
            "artists": [{"name": format!("A{}", n % 2), "id": null}], "album": null, "images": null}))
        .unwrap()
    }

    #[test]
    fn recent_moves_up_without_duplicates() {
        let mut m = Memory::default();
        for n in 0..40 {
            m.visit((&track(n)).into());
        }
        m.visit((&track(20)).into());
        assert_eq!(m.recent.len(), RECENT_MAX);
        assert_eq!(m.recent[0].title, "T20");
        assert_eq!(m.recent[0].sub, "Song · A0");
        assert_eq!(m.recent.iter().filter(|r| r.title == "T20").count(), 1);
    }

    #[test]
    fn memory_survives_saving() {
        let mut m = Memory::default();
        m.visit((&track(1)).into());
        assert!(m.mark(&track(1), 61_000));
        assert!(!m.mark(&track(1), 61_400));
        assert!(m.mark(&track(1), 9_000));
        let back: Memory = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.moments_in("spotify:track:1").iter().map(|m| m.at).collect::<Vec<_>>(), [9_000, 61_000]);
    }

    #[test]
    fn stats_add_up() {
        let mut s = Stats::default();
        for day in [96, 98, 99] {
            s.hear(&track(1), day, 120_000, true);
        }
        s.hear(&track(2), 99, 500_000, true);
        s.hear(&track(3), 99, 5_000, false);
        assert_eq!(s.week(100), [0, 0, 120_000, 0, 120_000, 625_000, 0]);
        assert_eq!((s.streak(100), s.streak(99), s.streak(97)), (2, 2, 1));
        assert_eq!(s.top_tracks(5).iter().map(|h| h.track.name.as_str()).collect::<Vec<_>>(), ["T2", "T1"]);
        assert_eq!(s.top_artists(1), [("A0".to_string(), 500_000)]);
        let back: Stats = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
