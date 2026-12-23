//! Datentypen der Spotify Web API.
//!
//! Alles wird bewusst tolerant gelesen: Fehlende Felder bekommen Standardwerte und
//! kaputte Listeneinträge werden übersprungen, damit ein einzelnes unerwartetes
//! Feld nie eine ganze Seite lahmlegt.

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::Value;

/// `null` wird wie ein fehlendes Feld behandelt.
fn nullable<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Liest eine Liste und überspringt Einträge, die nicht passen (z. B. `null`).
fn lenient_vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = Option::<Vec<Value>>::deserialize(d)?.unwrap_or_default();
    Ok(raw.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
}

/// Alle Bilder, das passendste zuerst: das kleinste mit mindestens `want` Pixeln Breite,
/// dann die größeren, dann die kleineren. Lädt eines nicht, kommt das nächste dran.
pub fn rank_images(images: &[Image], want: u32) -> Vec<String> {
    let mut all: Vec<_> = images.iter().filter(|i| !i.url.is_empty()).collect();
    all.sort_by_key(|i| match i.width.unwrap_or(u32::MAX) {
        w if w >= want => (0, w),
        w => (1, u32::MAX - w),
    });
    let mut urls: Vec<String> = Vec::new();
    for i in all {
        // Unverschlüsselte Bilder blockiert Android.
        let url = i.url.replacen("http://", "https://", 1);
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct User {
    pub id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub display_name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
}

impl User {
    pub fn name(&self) -> &str {
        if self.display_name.is_empty() { &self.id } else { &self.display_name }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    #[serde(default, deserialize_with = "nullable")]
    pub id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub uri: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "nullable")]
    pub genres: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Album {
    #[serde(default, deserialize_with = "nullable")]
    pub id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub uri: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub artists: Vec<Artist>,
    #[serde(default, deserialize_with = "nullable")]
    pub release_date: String,
    #[serde(default, deserialize_with = "nullable")]
    pub album_type: String,
    #[serde(default, deserialize_with = "nullable")]
    pub total_tracks: u32,
}

impl Album {
    pub fn year(&self) -> &str {
        self.release_date.get(..4).unwrap_or("")
    }
    pub fn kind(&self) -> &'static str {
        match self.album_type.as_str() {
            "single" => "Single",
            "compilation" => "Compilation",
            _ => "Album",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Show {
    #[serde(default, deserialize_with = "nullable")]
    pub id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub uri: String,
    pub name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub publisher: String,
    #[serde(default, deserialize_with = "nullable")]
    pub description: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "nullable")]
    pub total_episodes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResumePoint {
    #[serde(default, deserialize_with = "nullable")]
    pub fully_played: bool,
    #[serde(default, deserialize_with = "nullable")]
    pub resume_position_ms: u64,
}

/// Ein abspielbarer Eintrag: Song oder Podcast-Folge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default, deserialize_with = "nullable")]
    pub id: String,
    pub uri: String,
    pub name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub duration_ms: u64,
    #[serde(default, deserialize_with = "nullable")]
    pub explicit: bool,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub artists: Vec<Artist>,
    #[serde(default)]
    pub album: Option<Album>,
    #[serde(default)]
    pub is_playable: Option<bool>,
    // Nur bei Podcast-Folgen:
    #[serde(default)]
    pub show: Option<Show>,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "nullable")]
    pub description: String,
    #[serde(default, deserialize_with = "nullable")]
    pub release_date: String,
    #[serde(default)]
    pub resume_point: Option<ResumePoint>,
}

impl Track {
    pub fn is_episode(&self) -> bool {
        self.uri.starts_with("spotify:episode:")
    }
    pub fn playable(&self) -> bool {
        self.is_playable != Some(false)
    }
    pub fn covers(&self, want: u32) -> Vec<String> {
        let album = self.album.iter().map(|a| &a.images);
        let show = self.show.iter().map(|s| &s.images);
        album.chain([&self.images]).chain(show).flat_map(|i| rank_images(i, want)).collect()
    }
    pub fn cover(&self, want: u32) -> Option<String> {
        self.covers(want).into_iter().next()
    }
    pub fn byline(&self) -> String {
        match &self.show {
            Some(s) if self.artists.is_empty() => s.name.clone(),
            _ => join_artists(&self.artists),
        }
    }
}

pub fn join_artists(artists: &[Artist]) -> String {
    artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Total {
    #[serde(default, deserialize_with = "nullable")]
    pub total: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Playlist {
    pub id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub uri: String,
    #[serde(default, deserialize_with = "nullable")]
    pub name: String,
    #[serde(default, deserialize_with = "nullable")]
    pub description: String,
    #[serde(default, deserialize_with = "lenient_vec")]
    pub images: Vec<Image>,
    #[serde(default, deserialize_with = "nullable")]
    pub owner: User,
    #[serde(default, deserialize_with = "nullable")]
    pub collaborative: bool,
    // Seit Februar 2026 heißt das Feld `items`, vorher `tracks`.
    #[serde(default)]
    items: Option<Total>,
    #[serde(default)]
    tracks: Option<Total>,
}

impl Playlist {
    pub fn total(&self) -> Option<u32> {
        self.items.as_ref().or(self.tracks.as_ref()).map(|t| t.total)
    }
}

/// Eine Seite einer Liste. `fetched` zählt die Roh-Einträge (auch übersprungene),
/// damit das Nachladen beim richtigen Offset weitermacht.
#[derive(Clone, Debug, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub fetched: u32,
    pub total: u32,
    pub more: bool,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Self { items: vec![], fetched: 0, total: 0, more: false }
    }
}

impl<T: DeserializeOwned> Page<T> {
    /// `keys`: Verpackungen, aus denen der eigentliche Eintrag geholt wird
    /// (z. B. `{"added_at": …, "track": {…}}`).
    pub fn parse(mut v: Value, keys: &[&str]) -> Self {
        let raw = match v.get_mut("items").map(Value::take) {
            Some(Value::Array(a)) => a,
            _ => vec![],
        };
        let fetched = raw.len() as u32;
        let items = raw
            .into_iter()
            .filter_map(|mut it| {
                let inner = keys.iter().find_map(|k| match it.get(*k) {
                    Some(Value::Object(_)) => it.get_mut(*k).map(Value::take),
                    _ => None,
                });
                serde_json::from_value(inner.unwrap_or(it)).ok()
            })
            .collect();
        Self {
            items,
            fetched,
            total: v["total"].as_u64().unwrap_or(0) as u32,
            more: v["next"].is_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub tracks: Page<Track>,
    pub artists: Page<Artist>,
    pub albums: Page<Album>,
    pub playlists: Page<Playlist>,
    pub shows: Page<Show>,
    pub episodes: Page<Track>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Device {
    #[serde(default, deserialize_with = "nullable")]
    pub id: String,
    #[serde(default, deserialize_with = "nullable")]
    pub is_active: bool,
    #[serde(default, deserialize_with = "nullable")]
    pub is_restricted: bool,
    #[serde(default, deserialize_with = "nullable")]
    pub name: String,
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    pub kind: String,
    #[serde(default)]
    pub volume_percent: Option<u8>,
    #[serde(default)]
    pub supports_volume: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Context,
    Track,
    #[default]
    #[serde(other)]
    Off,
}

impl Repeat {
    pub fn as_str(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::Context => "context",
            Repeat::Track => "track",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::Context,
            Repeat::Context => Repeat::Track,
            Repeat::Track => Repeat::Off,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct PlayContext {
    #[serde(default, deserialize_with = "nullable")]
    pub uri: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Playback {
    #[serde(default)]
    pub device: Option<Device>,
    #[serde(default, deserialize_with = "nullable")]
    pub shuffle_state: bool,
    #[serde(default, deserialize_with = "nullable")]
    pub repeat_state: Repeat,
    #[serde(default, deserialize_with = "nullable")]
    pub is_playing: bool,
    #[serde(default, deserialize_with = "nullable")]
    pub progress_ms: u64,
    #[serde(default)]
    pub item: Option<Track>,
    #[serde(default)]
    pub context: Option<PlayContext>,
}

pub fn fmt_ms(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `spotify:album:abc` → (`album`, `abc`)
pub fn split_uri(uri: &str) -> Option<(&str, &str)> {
    let mut p = uri.rsplitn(3, ':');
    let id = p.next()?;
    let kind = p.next()?;
    p.next()?;
    Some((kind, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn images_ranked_and_repaired() {
        let list: Playlist = serde_json::from_value(json!({"id": "1", "images": [
            {"url": "https://a/64", "width": 64}, {"url": null}, {"url": "", "width": 300},
            {"url": "http://a/640", "width": 640}, {"url": "https://a/300", "width": 300}
        ]}))
        .unwrap();
        assert_eq!(rank_images(&list.images, 200), ["https://a/300", "https://a/640", "https://a/64"]);
        assert_eq!(rank_images(&list.images, 900), ["https://a/640", "https://a/300", "https://a/64"]);
        // Bilder ohne Maße, etwa selbst hochgeladene Playlist-Cover.
        let bare = [Image { url: "https://a/x".into(), width: None }];
        assert_eq!(rank_images(&bare, 112), ["https://a/x"]);
    }

    #[test]
    fn page_skips_broken_entries_but_counts_them() {
        let p = Page::<Track>::parse(
            json!({"total": 9, "next": "x", "items": [
                {"added_at": "…", "track": null},
                {"item": {"uri": "spotify:track:a", "name": "A"}},
                {"track": {"uri": "spotify:track:b", "name": "B"}},
                null
            ]}),
            &["item", "track"],
        );
        assert_eq!(p.items.iter().map(|t| &*t.name).collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!((p.fetched, p.total, p.more), (4, 9, true));
    }

    #[test]
    fn playlist_reads_old_and_new_total() {
        for key in ["items", "tracks"] {
            let p: Playlist =
                serde_json::from_value(json!({"id": "1", "images": null, key: {"total": 7}})).unwrap();
            assert_eq!(p.total(), Some(7));
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(fmt_ms(65_000), "1:05");
        assert_eq!(fmt_ms(3_725_000), "1:02:05");
        assert_eq!(split_uri("spotify:show:xyz"), Some(("show", "xyz")));
        assert_eq!(split_uri("kaputt"), None);
        let imgs = [640, 300, 64].map(|w| Image { url: w.to_string(), width: Some(w) });
        assert_eq!(rank_images(&imgs, 200)[0], "300");
        assert_eq!(rank_images(&imgs, 2000)[0], "640");
    }
}
