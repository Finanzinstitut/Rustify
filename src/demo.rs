//! Demo-Modus: erfundene Künstler, Songs und Podcasts im Format der Web API.
//!
//! Damit lässt sich die komplette Oberfläche ohne Konto ausprobieren (ohne Ton)
//! und in den Tests durchspielen. Alle Namen und Cover sind frei erfunden.

use crate::api::ApiError;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Instant};

const ARTISTS: &[(&str, &str)] = &[
    ("Nordlicht Kollektiv", "Synthwave"),
    ("Mira Solano", "Indie Pop"),
    ("Kupferregen", "Downtempo"),
    ("The Paper Comets", "Alternative"),
    ("Juno Falk", "Electronic"),
    ("Hafenkind", "Deutschrap"),
    ("Ada & die Automaten", "Krautrock"),
    ("Velvet Meridian", "Soul"),
];
const ALBUMS: &[(&str, usize, &str, &str)] = &[
    ("Polarnacht", 0, "2026-02-13", "album"),
    ("Orangenhain", 1, "2025-06-20", "album"),
    ("Patina", 2, "2024-10-04", "album"),
    ("Origami Orbit", 3, "2023-03-17", "album"),
    ("Nullpunkt", 4, "2026-08-28", "album"),
    ("Kaimauer", 5, "2025-11-07", "album"),
    ("Zahnradwalzer", 6, "2022-05-06", "album"),
    ("Soft Longitude", 7, "2024-01-26", "album"),
    ("Eisfunk", 0, "2024-12-01", "single"),
    ("Sommer in Aluminium", 2, "2026-05-15", "single"),
];
const SONGS: &[&str] = &[
    "Erste Wärme", "Glasfaser", "Neon unter Null", "Langsam zurück", "Halbmond", "Satellitenstadt",
    "Kein Signal", "Zitronenlicht", "Atlas", "Nachtfähre", "Fernweh in Moll", "Tausend Fenster",
    "Papierflieger", "Echo Park Süd", "Silberfaden", "Letzte Bahn",
];
const SHOWS: &[(&str, &str, &str)] = &[
    ("Rost & Rauschen", "Studio Neun", "Zwei Menschen reparieren alte Technik und erzählen, was sie dabei über neue lernen."),
    ("Flurfunk", "Halle 7", "Kurze Gespräche aus Berufen, von denen man selten hört."),
    ("Weltall, kurz erklärt", "Kuppelwerk", "Astronomie in fünfzehn Minuten, ohne Formeln."),
    ("Spätschicht", "Studio Neun", "Geschichten von Leuten, die arbeiten, wenn andere schlafen."),
];
const EPISODES: &[&str] = &[
    "Der Verstärker vom Dachboden", "Warum Dinge leiser werden", "Ein Tag ohne Uhr", "Das vergessene Kabel",
    "Kaffee um drei Uhr nachts", "Was der Mond nicht zeigt", "Schrauben, die niemand kennt", "Rückwärts gedacht",
];
const PLAYLISTS: &[(&str, &str, &[usize])] = &[
    ("Morgens am Fenster", "Leise anfangen, langsam wach werden.", &[17, 33, 34, 113, 114, 20, 36, 115]),
    ("Fokus im Zug", "Kaum Text, viel Strecke.", &[0, 1, 2, 64, 65, 66, 3, 67, 32, 35, 4, 68]),
    ("Dachterrasse", "Für den Moment, wenn die Lichter angehen.", &[16, 18, 48, 49, 112, 116, 19, 50]),
    ("Kellerstudio 1978", "Analoge Maschinen und viel Bandrauschen.", &[96, 97, 98, 99, 100, 128, 129]),
    ("Laut im Auto", "Fenster runter.", &[51, 52, 80, 81, 82, 53, 144, 83]),
    ("Regenkarte", "Tropfen auf Blech, Bass im Bauch.", &[37, 38, 145, 146, 84, 85, 117]),
];
const HUES: &[(u16, u16)] = &[
    (222, 190), (24, 48), (14, 340), (262, 310), (160, 205), (200, 236), (44, 8), (328, 280), (190, 260), (30, 90),
];

/// Ein kleines, geometrisches Cover als SVG.
fn cover(seed: usize, round: bool) -> Value {
    let (a, b) = HUES[seed % HUES.len()];
    let shapes = match seed % 5 {
        0 => format!("<circle cx='300' cy='110' r='150' fill='hsl({b} 90% 72%)'/><path d='M0 300Q100 220 200 290T400 260V400H0Z' fill='hsl({a} 70% 18%)'/>"),
        1 => format!("<g fill='none' stroke='hsl({b} 95% 76%)' stroke-width='16'><circle cx='200' cy='200' r='60'/><circle cx='200' cy='200' r='110'/><circle cx='200' cy='200' r='160'/></g><circle cx='200' cy='200' r='26' fill='hsl({a} 80% 16%)'/>"),
        2 => format!("<g fill='hsl({b} 85% 70%)'><rect x='50' y='190' width='44' height='160' rx='22'/><rect x='114' y='110' width='44' height='240' rx='22'/><rect x='178' y='50' width='44' height='300' rx='22'/><rect x='242' y='140' width='44' height='210' rx='22'/><rect x='306' y='230' width='44' height='120' rx='22'/></g>"),
        3 => format!("<path d='M200 40L360 330H40Z' fill='hsl({b} 88% 70%)'/><path d='M200 170L285 330H115Z' fill='hsl({a} 75% 20%)'/>"),
        _ => format!("<path d='M0 0H200A200 200 0 0 1 0 200Z' fill='hsl({b} 90% 72%)'/><path d='M400 400H200A200 200 0 0 1 400 200Z' fill='hsl({b} 80% 58%)'/><circle cx='270' cy='130' r='44' fill='hsl({a} 80% 18%)'/>"),
    };
    let spin = if round { "rotate(35 200 200)" } else { "" };
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='400' height='400' viewBox='0 0 400 400'><defs><linearGradient id='g' x2='1' y2='1'><stop stop-color='hsl({a} 75% 52%)'/><stop offset='1' stop-color='hsl({b} 65% 30%)'/></linearGradient></defs><rect width='400' height='400' fill='url(#g)'/><g transform='{spin}'>{shapes}</g></svg>"
    );
    json!([{"url": format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg)), "width": 400}])
}

fn artist(i: usize) -> Value {
    let (name, genre) = ARTISTS[i];
    json!({"id": format!("ar{i}"), "uri": format!("spotify:artist:ar{i}"), "name": name, "genres": [genre], "images": cover(i + 3, true)})
}
fn album(i: usize) -> Value {
    let (name, ar, date, kind) = ALBUMS[i];
    json!({"id": format!("al{i}"), "uri": format!("spotify:album:al{i}"), "name": name, "artists": [artist(ar)],
        "images": cover(i, false), "release_date": date, "album_type": kind, "total_tracks": album_len(i)})
}
fn album_len(i: usize) -> usize {
    if ALBUMS[i].3 == "single" { 2 } else { 9 }
}
/// Song-Nummer = Album × 16 + Position
fn track(n: usize) -> Value {
    let (al, pos) = (n / 16, n % 16);
    let ar = ALBUMS[al].1;
    let mut artists = vec![artist(ar)];
    if n % 7 == 3 {
        artists.push(artist((ar + 3) % ARTISTS.len()));
    }
    json!({"id": format!("tr{n}"), "uri": format!("spotify:track:tr{n}"), "name": SONGS[(al * 5 + pos * 3) % SONGS.len()],
        "duration_ms": 142_000 + (n * 37 % 160) * 1000, "explicit": n % 9 == 4, "artists": artists, "album": album(al)})
}
fn show(i: usize) -> Value {
    let (name, publisher, text) = SHOWS[i];
    json!({"id": format!("sh{i}"), "uri": format!("spotify:show:sh{i}"), "name": name, "publisher": publisher,
        "description": text, "images": cover(i * 3 + 1, false), "total_episodes": EPISODES.len()})
}
fn episode(n: usize) -> Value {
    let (sh, pos) = (n / 16, n % 16);
    let resume = match pos {
        1 => json!({"fully_played": false, "resume_position_ms": 900_000}),
        3 => json!({"fully_played": true, "resume_position_ms": 0}),
        _ => json!({"fully_played": false, "resume_position_ms": 0}),
    };
    json!({"id": format!("ep{n}"), "uri": format!("spotify:episode:ep{n}"), "name": EPISODES[(sh * 3 + pos) % EPISODES.len()],
        "duration_ms": 1_500_000 + (n * 53 % 40) * 60_000, "explicit": false, "show": show(sh), "images": cover(sh * 3 + 1, false),
        "description": SHOWS[sh].2, "release_date": format!("2026-{:02}-{:02}", 12 - pos, 5 + sh * 4), "resume_point": resume})
}
fn item(uri: &str) -> Option<Value> {
    let (kind, id) = crate::model::split_uri(uri)?;
    let n = num(id)?;
    match kind {
        "track" if n / 16 < ALBUMS.len() => Some(track(n)),
        "episode" if n / 16 < SHOWS.len() => Some(episode(n)),
        _ => None,
    }
}
fn num(id: &str) -> Option<usize> {
    id.get(2..)?.parse().ok()
}
fn uri(v: &Value) -> String {
    v["uri"].as_str().unwrap_or_default().into()
}

struct List {
    name: String,
    text: String,
    tracks: Vec<String>,
}

pub struct Demo {
    lists: Vec<List>,
    saved: HashSet<String>,
    queue: Vec<String>,
    pos: usize,
    context: String,
    playing: bool,
    progress: u64,
    since: Instant,
    shuffle: bool,
    repeat: String,
    volume: u64,
    device: usize,
}

const DEVICES: &[(&str, &str)] =
    &[("Rustify (Demo)", "Computer"), ("Wohnzimmer", "Speaker"), ("Handy", "Smartphone")];

impl Default for Demo {
    fn default() -> Self {
        Self::new()
    }
}

impl Demo {
    pub fn new() -> Self {
        let mut saved: HashSet<String> =
            [0, 1, 17, 33, 36, 50, 64, 67, 81, 98, 112, 116, 128].map(|n| format!("spotify:track:tr{n}")).into();
        saved.extend([0, 2, 4, 7].map(|i| format!("spotify:album:al{i}")));
        saved.extend([0, 1, 2, 5].map(|i| format!("spotify:artist:ar{i}")));
        saved.extend([0, 1, 2].map(|i| format!("spotify:show:sh{i}")));
        saved.extend([1, 18].map(|i| format!("spotify:episode:ep{i}")));
        let lists: Vec<List> = PLAYLISTS
            .iter()
            .map(|(n, t, tr)| List {
                name: n.to_string(),
                text: t.to_string(),
                tracks: tr.iter().map(|n| format!("spotify:track:tr{n}")).collect(),
            })
            .collect();
        saved.extend((0..lists.len()).map(|i| format!("spotify:playlist:pl{i}")));
        Self {
            queue: lists[1].tracks.clone(),
            lists,
            saved,
            pos: 0,
            context: "spotify:playlist:pl1".into(),
            playing: false,
            progress: 48_000,
            since: Instant::now(),
            shuffle: false,
            repeat: "off".into(),
            volume: 62,
            device: 0,
        }
    }

    fn playlist(&self, i: usize) -> Value {
        let l = &self.lists[i];
        json!({"id": format!("pl{i}"), "uri": format!("spotify:playlist:pl{i}"), "name": l.name, "description": l.text,
            "images": if l.tracks.is_empty() { json!(null) } else { cover(i * 7 + 2, false) },
            "owner": {"id": "demo", "display_name": "Du"}, "items": {"total": l.tracks.len()}})
    }

    fn context_tracks(&self, ctx: &str) -> Vec<String> {
        let Some((kind, id)) = crate::model::split_uri(ctx) else { return vec![] };
        let Some(n) = num(id) else { return vec![] };
        match kind {
            "playlist" => self.lists.get(n).map(|l| l.tracks.clone()).unwrap_or_default(),
            "album" if n < ALBUMS.len() => (0..album_len(n)).map(|p| uri(&track(n * 16 + p))).collect(),
            "artist" => all_tracks().filter(|t| ALBUMS[t / 16].1 == n).map(|t| uri(&track(t))).collect(),
            "show" if n < SHOWS.len() => (0..EPISODES.len()).map(|p| uri(&episode(n * 16 + p))).collect(),
            _ => vec![],
        }
    }

    fn current(&self) -> Option<Value> {
        item(self.queue.get(self.pos)?)
    }

    fn jump(&mut self, pos: usize) {
        self.pos = pos;
        self.progress = 0;
        self.since = Instant::now();
    }

    fn advance(&mut self) {
        if self.pos + 1 < self.queue.len() {
            self.jump(self.pos + 1);
        } else {
            self.jump(0);
            self.playing = self.playing && self.repeat != "off";
        }
    }

    /// Lässt die Zeit weiterlaufen, inklusive Titelwechsel.
    fn tick(&mut self) {
        if self.playing {
            self.progress += self.since.elapsed().as_millis() as u64;
        }
        self.since = Instant::now();
        let len = self.current().and_then(|t| t["duration_ms"].as_u64()).unwrap_or(0);
        if self.playing && self.progress >= len {
            if self.repeat == "track" { self.jump(self.pos) } else { self.advance() }
        }
    }

    pub fn handle(
        &mut self,
        method: &str,
        path: &str,
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<Value, ApiError> {
        self.tick();
        let q = |k: &str| query.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str()).unwrap_or("");
        let body = body.unwrap_or(Value::Null);
        let offset: usize = q("offset").parse().unwrap_or(0);
        let limit: usize = q("limit").parse().unwrap_or(20);
        let page = |all: Vec<Value>| -> Value {
            let more = offset + limit < all.len();
            json!({"total": all.len(), "next": more.then_some("…"),
                "items": all.into_iter().skip(offset).take(limit).collect::<Vec<_>>()})
        };
        let saved = |kind: &str| -> Vec<usize> {
            let pre = format!("spotify:{kind}:");
            let mut v: Vec<usize> =
                self.saved.iter().filter_map(|u| u.strip_prefix(&pre).and_then(num)).collect();
            v.sort();
            v
        };
        let seg: Vec<&str> = path.split('/').collect();
        let idx = |max: usize| seg.get(1).and_then(|s| num(s)).filter(|n| *n < max).ok_or(ApiError::NotFound);

        Ok(match (method, &seg[..]) {
            ("GET", ["me"]) => json!({"id": "demo", "display_name": "Demo", "images": []}),
            ("GET", ["me", "top", "tracks"]) => page([64, 17, 0, 81, 33, 112, 50, 98, 2, 145].map(track).into()),
            ("GET", ["me", "top", "artists"]) => page([4, 1, 0, 5, 2, 7, 3, 6].map(artist).into()),
            ("GET", ["me", "playlists"]) => {
                page(saved("playlist").into_iter().map(|i| self.playlist(i)).collect())
            }
            ("GET", ["me", "tracks"]) => page(saved("track").into_iter().map(|i| json!({"track": track(i)})).collect()),
            ("GET", ["me", "albums"]) => page(saved("album").into_iter().map(|i| json!({"album": album(i)})).collect()),
            ("GET", ["me", "shows"]) => page(saved("show").into_iter().map(|i| json!({"show": show(i)})).collect()),
            ("GET", ["me", "episodes"]) => {
                page(saved("episode").into_iter().map(|i| json!({"episode": episode(i)})).collect())
            }
            ("GET", ["me", "following"]) => json!({"artists": page(saved("artist").into_iter().map(artist).collect())}),
            ("GET", ["me", "library", "contains"]) => q("uris").split(',').map(|u| self.saved.contains(u)).collect(),
            ("PUT", ["me", "library"]) => {
                self.saved.extend(q("uris").split(',').map(String::from));
                Value::Null
            }
            ("DELETE", ["me", "library"]) => {
                for u in q("uris").split(',') {
                    self.saved.remove(u);
                }
                Value::Null
            }
            ("POST", ["me", "playlists"]) => {
                let name = body["name"].as_str().unwrap_or("Neue Playlist").to_string();
                self.lists.push(List { name, text: String::new(), tracks: vec![] });
                let i = self.lists.len() - 1;
                self.saved.insert(format!("spotify:playlist:pl{i}"));
                self.playlist(i)
            }

            ("GET", ["search"]) => search(q("q"), &page),
            ("GET", ["playlists", _]) => self.playlist(idx(self.lists.len())?),
            ("GET", ["playlists", _, "items"]) => {
                let l = &self.lists[idx(self.lists.len())?];
                page(l.tracks.iter().filter_map(|u| item(u)).map(|t| json!({"item": t})).collect())
            }
            ("POST", ["playlists", _, "items"]) => {
                let i = idx(self.lists.len())?;
                let new = body["uris"].as_array().cloned().unwrap_or_default();
                self.lists[i].tracks.extend(new.iter().filter_map(|u| u.as_str().map(String::from)));
                Value::Null
            }
            ("DELETE", ["playlists", _, "items"]) => {
                let i = idx(self.lists.len())?;
                self.lists[i].tracks.retain(|t| body["items"][0]["uri"] != t.as_str());
                Value::Null
            }
            ("GET", ["albums", _]) => album(idx(ALBUMS.len())?),
            ("GET", ["albums", _, "tracks"]) => {
                let i = idx(ALBUMS.len())?;
                page((0..album_len(i)).map(|p| track(i * 16 + p)).collect())
            }
            ("GET", ["artists", _]) => artist(idx(ARTISTS.len())?),
            ("GET", ["artists", _, "albums"]) => {
                let i = idx(ARTISTS.len())?;
                page((0..ALBUMS.len()).filter(|a| ALBUMS[*a].1 == i).map(album).collect())
            }
            ("GET", ["shows", _]) => show(idx(SHOWS.len())?),
            ("GET", ["shows", _, "episodes"]) => {
                let i = idx(SHOWS.len())?;
                page((0..EPISODES.len()).map(|p| episode(i * 16 + p)).collect())
            }

            ("GET", ["me", "player"]) => json!({
                "device": self.device(self.device), "is_playing": self.playing, "progress_ms": self.progress,
                "shuffle_state": self.shuffle, "repeat_state": self.repeat, "item": self.current(),
                "context": {"uri": self.context},
            }),
            ("PUT", ["me", "player"]) => {
                self.device = body["device_ids"][0].as_str().and_then(num).unwrap_or(0);
                Value::Null
            }
            ("GET", ["me", "player", "devices"]) => {
                json!({"devices": (0..DEVICES.len()).map(|i| self.device(i)).collect::<Vec<_>>()})
            }
            ("GET", ["me", "player", "queue"]) => {
                let next = self.queue.iter().skip(self.pos + 1).take(20).filter_map(|u| item(u));
                json!({"queue": next.collect::<Vec<_>>()})
            }
            ("GET", ["me", "player", "recently-played"]) => {
                page([36, 3, 65, 115, 82, 18, 49, 129, 34].map(|n| json!({"track": track(n)})).into())
            }
            (_, ["me", "player", cmd]) => {
                self.player(cmd, q("state"), query, &body);
                Value::Null
            }
            _ => return Err(ApiError::NotFound),
        })
    }

    fn device(&self, i: usize) -> Value {
        let (name, kind) = DEVICES[i.min(DEVICES.len() - 1)];
        json!({"id": format!("dv{i}"), "name": name, "type": kind, "is_active": i == self.device,
            "volume_percent": self.volume, "supports_volume": true})
    }

    fn player(&mut self, cmd: &str, state: &str, query: &[(&str, String)], body: &Value) {
        let arg = |k: &str| query.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default();
        match cmd {
            "play" => {
                if let Some(ctx) = body["context_uri"].as_str() {
                    self.queue = self.context_tracks(ctx);
                    self.context = ctx.into();
                    let from = body["offset"]["uri"].as_str();
                    self.jump(from.and_then(|f| self.queue.iter().position(|t| t == f)).unwrap_or(0));
                } else if let Some(uris) = body["uris"].as_array() {
                    self.queue = uris.iter().filter_map(|u| u.as_str().map(String::from)).collect();
                    self.context.clear();
                    self.jump(0);
                }
                if let Some(ms) = body["position_ms"].as_u64() {
                    self.progress = ms;
                }
                self.playing = true;
            }
            "pause" => self.playing = false,
            "next" => self.advance(),
            "previous" => {
                let back = usize::from(self.progress < 3000 && self.pos > 0);
                self.jump(self.pos - back);
            }
            "seek" => self.progress = arg("position_ms").parse().unwrap_or(0),
            "volume" => self.volume = arg("volume_percent").parse().unwrap_or(50),
            "shuffle" => self.shuffle = state == "true",
            "repeat" => self.repeat = state.into(),
            "queue" => {
                let at = (self.pos + 1).min(self.queue.len());
                self.queue.insert(at, arg("uri"));
            }
            _ => {}
        }
    }
}

fn all_tracks() -> impl Iterator<Item = usize> {
    (0..ALBUMS.len()).flat_map(|a| (0..album_len(a)).map(move |p| a * 16 + p))
}

fn search(q: &str, page: &dyn Fn(Vec<Value>) -> Value) -> Value {
    let q = q.to_lowercase().replace("artist:", "").replace('"', "");
    let q = q.trim();
    let hit = |fields: &[&Value]| {
        fields.iter().any(|f| f.as_str().is_some_and(|s| s.to_lowercase().contains(q)))
    };
    let pick = |all: Vec<Value>, f: &dyn Fn(&Value) -> bool| page(all.into_iter().filter(|v| f(v)).collect());
    let demo = Demo::new();
    json!({
        "tracks": pick(all_tracks().map(track).collect(), &|t| hit(&[&t["name"], &t["artists"][0]["name"], &t["album"]["name"]])),
        "artists": pick((0..ARTISTS.len()).map(artist).collect(), &|a| hit(&[&a["name"], &a["genres"][0]])),
        "albums": pick((0..ALBUMS.len()).map(album).collect(), &|a| hit(&[&a["name"], &a["artists"][0]["name"]])),
        "playlists": pick((0..PLAYLISTS.len()).map(|i| demo.playlist(i)).collect(), &|p| hit(&[&p["name"], &p["description"]])),
        "shows": pick((0..SHOWS.len()).map(show).collect(), &|s| hit(&[&s["name"], &s["publisher"]])),
        "episodes": pick((0..SHOWS.len()).flat_map(|s| (0..EPISODES.len()).map(move |p| episode(s * 16 + p))).collect(),
            &|e| hit(&[&e["name"], &e["show"]["name"]])),
    })
}
