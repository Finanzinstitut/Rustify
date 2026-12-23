//! Schlanker Client für die Spotify Web API (Stand: Umstellung vom Februar 2026).
//!
//! Alle Aufrufe laufen durch [`Client::call`]. Im Demo-Modus beantwortet
//! [`crate::demo::Demo`] dieselben Pfade mit erfundenen Daten im selben Format.

use crate::{
    auth::{self, TokenError},
    config::{self, Token},
    demo::Demo,
    model::*,
};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const BASE: &str = "https://api.spotify.com/v1";
const CACHE_TTL: Duration = Duration::from_secs(120);
/// Seitengröße für Bibliothekslisten.
const PAGE: u32 = 50;
/// Obergrenze für Suchen im „Development Mode“.
const SMALL_PAGE: u32 = 10;

#[derive(Clone, Debug, PartialEq)]
pub enum ApiError {
    /// Anmeldung ungültig oder widerrufen.
    LoggedOut,
    /// Das Konto steht nicht auf der Nutzerliste der App im Spotify Dashboard.
    NotRegistered,
    NoDevice,
    PremiumRequired,
    Forbidden(String),
    NotFound,
    RateLimited(u64),
    Network(String),
    Other(u16, String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LoggedOut => f.write_str("Deine Anmeldung ist abgelaufen. Bitte melde dich neu an."),
            Self::NotRegistered => f.write_str(
                "Dein Spotify-Konto ist für Rustify noch nicht freigeschaltet. Bitte die Person, von der du die App hast, dich im Spotify Dashboard einzutragen.",
            ),
            Self::NoDevice => f.write_str("Kein Gerät aktiv. Wähle aus, wo die Musik laufen soll."),
            Self::PremiumRequired => f.write_str("Dafür verlangt Spotify ein Premium-Abo."),
            Self::Forbidden(m) if m.is_empty() => f.write_str("Spotify erlaubt das dieser App nicht."),
            Self::Forbidden(m) => write!(f, "Spotify erlaubt das nicht: {m}"),
            Self::NotFound => f.write_str("Das wurde bei Spotify nicht gefunden."),
            Self::RateLimited(s) => write!(f, "Zu viele Anfragen. Spotify bittet um {s} Sekunden Pause."),
            Self::Network(_) => f.write_str("Spotify ist gerade nicht erreichbar. Prüfe deine Verbindung."),
            Self::Other(c, m) => write!(f, "Spotify meldet einen Fehler ({c}): {m}"),
        }
    }
}
impl std::error::Error for ApiError {}

pub type Res<T> = Result<T, ApiError>;

enum Transport {
    Http { http: reqwest::Client, base: String, token: tokio::sync::Mutex<Token> },
    Demo(Mutex<Demo>),
}

struct Inner {
    transport: Transport,
    cache: Mutex<HashMap<String, (Instant, Value)>>,
}

#[derive(Clone)]
pub struct Client(Arc<Inner>);

impl PartialEq for Client {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .user_agent(concat!("Rustify/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP-Client")
}

type Query<'a> = &'a [(&'a str, String)];

impl Client {
    pub fn new(token: Token) -> Self {
        Self::with_base(BASE, token)
    }

    pub fn with_base(base: &str, token: Token) -> Self {
        Self(Arc::new(Inner {
            transport: Transport::Http {
                http: http_client(),
                base: base.into(),
                token: tokio::sync::Mutex::new(token),
            },
            cache: Default::default(),
        }))
    }

    pub fn demo() -> Self {
        Self(Arc::new(Inner {
            transport: Transport::Demo(Mutex::new(Demo::new())),
            cache: Default::default(),
        }))
    }

    pub fn is_demo(&self) -> bool {
        matches!(self.0.transport, Transport::Demo(_))
    }

    /// Liefert einen gültigen Access-Token und erneuert ihn bei Bedarf. `stale` ist ein
    /// Token, den der Server gerade abgelehnt hat. Durch die Sperre erneuert immer
    /// nur eine Anfrage, alle anderen warten und nutzen das Ergebnis.
    async fn access_token(&self, stale: Option<&str>) -> Res<String> {
        let Transport::Http { http, token, .. } = &self.0.transport else {
            return Ok(String::new());
        };
        let mut t = token.lock().await;
        let expired = t.expires_at <= auth::now() + 60;
        if expired || stale == Some(t.access_token.as_str()) {
            match auth::refresh(http, &t).await {
                Ok(new) => {
                    config::save_token(&new);
                    *t = new;
                }
                Err(TokenError::Rejected(m)) => {
                    log::warn!("Token abgelehnt: {m}");
                    return Err(ApiError::LoggedOut);
                }
                Err(TokenError::Network(m)) => return Err(ApiError::Network(m)),
            }
        }
        Ok(t.access_token.clone())
    }

    /// Für das Web Playback SDK.
    pub async fn token(&self) -> Res<String> {
        self.access_token(None).await
    }

    async fn call(&self, method: Method, path: &str, query: Query<'_>, body: Option<Value>) -> Res<Value> {
        let is_player = path.starts_with("me/player");
        let key = (method == Method::GET && !is_player).then(|| format!("{path}?{query:?}"));
        if let Some(k) = &key {
            let cache = self.0.cache.lock().unwrap();
            if let Some((at, v)) = cache.get(k)
                && at.elapsed() < CACHE_TTL
            {
                return Ok(v.clone());
            }
        }
        let out = match &self.0.transport {
            Transport::Demo(d) => d.lock().unwrap().handle(method.as_str(), path, query, body)?,
            Transport::Http { http, base, .. } => {
                self.http_call(http, base, method.clone(), path, query, body).await?
            }
        };
        let mut cache = self.0.cache.lock().unwrap();
        if let Some(k) = key {
            cache.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
            cache.insert(k, (Instant::now(), out.clone()));
        } else if method != Method::GET && !is_player {
            cache.clear();
        }
        Ok(out)
    }

    async fn http_call(
        &self,
        http: &reqwest::Client,
        base: &str,
        method: Method,
        path: &str,
        query: Query<'_>,
        body: Option<Value>,
    ) -> Res<Value> {
        let net = |e: reqwest::Error| ApiError::Network(e.without_url().to_string());
        let mut stale: Option<String> = None;
        let mut waited = false;
        loop {
            let token = self.access_token(stale.as_deref()).await?;
            let mut req = http.request(method.clone(), format!("{base}/{path}")).query(query).bearer_auth(&token);
            req = match &body {
                Some(b) => req.json(b),
                // Spotify verlangt bei leeren PUT/POST-Anfragen eine Länge.
                None if method != Method::GET => req.header("Content-Length", "0"),
                None => req,
            };
            let res = req.send().await.map_err(net)?;
            let status = res.status().as_u16();
            let retry_after: u64 = res
                .headers()
                .get("retry-after")
                .and_then(|h| h.to_str().ok()?.parse().ok())
                .unwrap_or(1);
            let bytes = res.bytes().await.map_err(net)?;
            if (200..300).contains(&status) {
                // Player-Befehle antworten leer oder mit Text statt JSON.
                return Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null));
            }
            if status == 401 && stale.is_none() {
                stale = Some(token);
                continue;
            }
            if status == 429 && !waited && retry_after <= 5 {
                waited = true;
                tokio::time::sleep(Duration::from_secs(retry_after)).await;
                continue;
            }
            let err: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            let msg = err["error"]["message"].as_str().unwrap_or("").to_string();
            let reason = err["error"]["reason"].as_str().unwrap_or("");
            log::warn!("{method} {path}: {status} {msg} {reason}");
            return Err(match (status, reason) {
                (401, _) => ApiError::LoggedOut,
                // Kommt teils als reiner Text statt als JSON.
                (403, _) if String::from_utf8_lossy(&bytes).contains("registered") => ApiError::NotRegistered,
                (_, "NO_ACTIVE_DEVICE") => ApiError::NoDevice,
                (_, "PREMIUM_REQUIRED") => ApiError::PremiumRequired,
                (403, _) => ApiError::Forbidden(msg),
                (404, _) if path.starts_with("me/player") => ApiError::NoDevice,
                (404, _) => ApiError::NotFound,
                (429, _) => ApiError::RateLimited(retry_after),
                _ => ApiError::Other(status, msg),
            });
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, query: Query<'_>) -> Res<T> {
        parse(self.call(Method::GET, path, query, None).await?)
    }

    /// Eine Listenseite. Weist Spotify die Seitengröße zurück (im Development Mode
    /// gelten teils kleinere Grenzen), wird es einmal mit einer kleinen versucht.
    async fn page<T: DeserializeOwned>(
        &self,
        path: &str,
        extra: Query<'_>,
        offset: u32,
        limit: u32,
        keys: &[&str],
    ) -> Res<Page<T>> {
        let mut limit = limit;
        loop {
            let mut q = extra.to_vec();
            q.push(("limit", limit.to_string()));
            q.push(("offset", offset.to_string()));
            match self.call(Method::GET, path, &q, None).await {
                Err(ApiError::Other(400, _)) if limit > SMALL_PAGE => limit = SMALL_PAGE,
                r => return Ok(Page::parse(r?, keys)),
            }
        }
    }

    // ── Profil & Startseite ────────────────────────────────────────────────
    pub async fn me(&self) -> Res<User> {
        self.get("me", &[]).await
    }
    pub async fn recently_played(&self) -> Res<Page<Track>> {
        let v = self.call(Method::GET, "me/player/recently-played", &[("limit", "30".into())], None).await?;
        let mut p = Page::<Track>::parse(v, &["track"]);
        let mut seen = std::collections::HashSet::new();
        p.items.retain(|t| seen.insert(t.uri.clone()));
        Ok(p)
    }
    pub async fn top_tracks(&self) -> Res<Page<Track>> {
        self.page("me/top/tracks", &[("time_range", "short_term".into())], 0, 20, &[]).await
    }
    pub async fn top_artists(&self) -> Res<Page<Artist>> {
        self.page("me/top/artists", &[("time_range", "medium_term".into())], 0, 20, &[]).await
    }

    // ── Bibliothek ─────────────────────────────────────────────────────────
    pub async fn my_playlists(&self, offset: u32) -> Res<Page<Playlist>> {
        self.page("me/playlists", &[], offset, PAGE, &[]).await
    }
    pub async fn liked_tracks(&self, offset: u32) -> Res<Page<Track>> {
        self.page("me/tracks", &[], offset, PAGE, &["track", "item"]).await
    }
    pub async fn my_albums(&self, offset: u32) -> Res<Page<Album>> {
        self.page("me/albums", &[], offset, PAGE, &["album"]).await
    }
    pub async fn my_shows(&self, offset: u32) -> Res<Page<Show>> {
        self.page("me/shows", &[], offset, PAGE, &["show"]).await
    }
    pub async fn my_episodes(&self, offset: u32) -> Res<Page<Track>> {
        self.page("me/episodes", &[], offset, PAGE, &["episode"]).await
    }
    pub async fn my_artists(&self) -> Res<Page<Artist>> {
        // Einzige Liste mit Cursor statt Offset.
        let mut all = Page::default();
        let mut after: Option<String> = None;
        for _ in 0..10 {
            let mut q = vec![("type", "artist".to_string()), ("limit", PAGE.to_string())];
            q.extend(after.take().map(|a| ("after", a)));
            let mut v = self.call(Method::GET, "me/following", &q, None).await?;
            let inner = v["artists"].take();
            after = inner["cursors"]["after"].as_str().map(Into::into);
            let p = Page::<Artist>::parse(inner, &[]);
            all.total = p.total;
            all.fetched += p.fetched;
            all.items.extend(p.items);
            if after.is_none() {
                break;
            }
        }
        Ok(all)
    }

    /// Welche dieser URIs hat der Nutzer gespeichert bzw. abonniert?
    pub async fn contains(&self, uris: &[String]) -> Res<Vec<(String, bool)>> {
        let mut out = Vec::with_capacity(uris.len());
        for chunk in uris.chunks(40) {
            let flags: Vec<bool> = self.get("me/library/contains", &[("uris", chunk.join(","))]).await?;
            out.extend(chunk.iter().cloned().zip(flags));
        }
        Ok(out)
    }
    pub async fn set_saved(&self, uri: &str, saved: bool) -> Res<()> {
        let m = if saved { Method::PUT } else { Method::DELETE };
        self.call(m, "me/library", &[("uris", uri.to_string())], None).await.map(drop)
    }

    // ── Katalog ────────────────────────────────────────────────────────────
    /// `kinds`: z. B. `["track", "album"]`
    pub async fn search(&self, q: &str, kinds: &[&str], offset: u32) -> Res<SearchResults> {
        let query = [
            ("q", q.to_string()),
            ("type", kinds.join(",")),
            ("limit", SMALL_PAGE.to_string()),
            ("offset", offset.to_string()),
        ];
        let mut v = self.call(Method::GET, "search", &query, None).await?;
        Ok(SearchResults {
            tracks: Page::parse(v["tracks"].take(), &[]),
            artists: Page::parse(v["artists"].take(), &[]),
            albums: Page::parse(v["albums"].take(), &[]),
            playlists: Page::parse(v["playlists"].take(), &[]),
            shows: Page::parse(v["shows"].take(), &[]),
            episodes: Page::parse(v["episodes"].take(), &[]),
        })
    }
    pub async fn playlist(&self, id: &str) -> Res<Playlist> {
        self.get(&format!("playlists/{id}"), &[]).await
    }
    pub async fn playlist_items(&self, id: &str, offset: u32) -> Res<Page<Track>> {
        let extra = [("additional_types", "track,episode".to_string())];
        self.page(&format!("playlists/{id}/items"), &extra, offset, PAGE, &["item", "track"]).await
    }
    pub async fn album(&self, id: &str) -> Res<Album> {
        self.get(&format!("albums/{id}"), &[]).await
    }
    pub async fn album_tracks(&self, id: &str, offset: u32) -> Res<Page<Track>> {
        self.page(&format!("albums/{id}/tracks"), &[], offset, PAGE, &[]).await
    }
    pub async fn artist(&self, id: &str) -> Res<Artist> {
        self.get(&format!("artists/{id}"), &[]).await
    }
    pub async fn artist_albums(&self, id: &str, offset: u32) -> Res<Page<Album>> {
        let extra = [("include_groups", "album,single".to_string())];
        self.page(&format!("artists/{id}/albums"), &extra, offset, PAGE, &[]).await
    }
    /// Den Endpunkt für Top-Titel hat Spotify entfernt, die Suche liefert Ersatz.
    pub async fn artist_tracks(&self, artist: &Artist) -> Res<Vec<Track>> {
        let q = format!("artist:\"{}\"", artist.name.replace('"', " "));
        let mut t = self.search(&q, &["track"], 0).await?.tracks.items;
        t.retain(|t| t.artists.iter().any(|a| a.id == artist.id));
        Ok(t)
    }
    pub async fn show(&self, id: &str) -> Res<Show> {
        self.get(&format!("shows/{id}"), &[]).await
    }
    pub async fn show_episodes(&self, id: &str, offset: u32) -> Res<Page<Track>> {
        self.page(&format!("shows/{id}/episodes"), &[], offset, PAGE, &[]).await
    }

    // ── Playlists bearbeiten ───────────────────────────────────────────────
    pub async fn create_playlist(&self, name: &str) -> Res<Playlist> {
        let body = json!({"name": name, "public": false});
        parse(self.call(Method::POST, "me/playlists", &[], Some(body)).await?)
    }
    pub async fn playlist_add(&self, id: &str, uri: &str) -> Res<()> {
        let body = json!({"uris": [uri]});
        self.call(Method::POST, &format!("playlists/{id}/items"), &[], Some(body)).await.map(drop)
    }
    pub async fn playlist_remove(&self, id: &str, uri: &str) -> Res<()> {
        let body = json!({"items": [{"uri": uri}]});
        self.call(Method::DELETE, &format!("playlists/{id}/items"), &[], Some(body)).await.map(drop)
    }

    // ── Player ─────────────────────────────────────────────────────────────
    pub async fn playback(&self) -> Res<Option<Playback>> {
        let q = [("additional_types", "track,episode".to_string())];
        match self.call(Method::GET, "me/player", &q, None).await {
            Ok(Value::Null) | Err(ApiError::NoDevice) => Ok(None),
            Ok(v) => parse(v).map(Some),
            Err(e) => Err(e),
        }
    }
    pub async fn queue(&self) -> Res<Vec<Track>> {
        let mut v = self.call(Method::GET, "me/player/queue", &[], None).await?;
        Ok(Page::parse(json!({"items": v["queue"].take()}), &[]).items)
    }
    pub async fn devices(&self) -> Res<Vec<Device>> {
        let mut v = self.call(Method::GET, "me/player/devices", &[], None).await?;
        let mut d: Vec<Device> = parse(v["devices"].take()).unwrap_or_default();
        d.retain(|d| !d.id.is_empty());
        Ok(d)
    }

    async fn player_cmd(
        &self,
        method: Method,
        cmd: &str,
        mut query: Vec<(&str, String)>,
        body: Option<Value>,
        device: Option<&str>,
    ) -> Res<()> {
        query.extend(device.map(|d| ("device_id", d.to_string())));
        self.call(method, &format!("me/player/{cmd}"), &query, body).await.map(drop)
    }

    /// Album, Playlist, Podcast oder Künstler abspielen, optional ab einem Titel.
    pub async fn play_context(&self, uri: &str, from: Option<&str>, device: Option<&str>) -> Res<()> {
        let mut body = json!({"context_uri": uri});
        if let Some(t) = from {
            body["offset"] = json!({"uri": t});
        }
        self.player_cmd(Method::PUT, "play", vec![], Some(body), device).await
    }
    pub async fn play_uris(&self, uris: &[String], device: Option<&str>) -> Res<()> {
        self.player_cmd(Method::PUT, "play", vec![], Some(json!({"uris": uris})), device).await
    }
    /// Ein einzelner Titel ab einer bestimmten Stelle.
    pub async fn play_at(&self, uri: &str, ms: u64, device: Option<&str>) -> Res<()> {
        let body = json!({"uris": [uri], "position_ms": ms});
        self.player_cmd(Method::PUT, "play", vec![], Some(body), device).await
    }
    pub async fn resume(&self, device: Option<&str>) -> Res<()> {
        self.player_cmd(Method::PUT, "play", vec![], None, device).await
    }
    pub async fn pause(&self) -> Res<()> {
        self.player_cmd(Method::PUT, "pause", vec![], None, None).await
    }
    pub async fn next(&self) -> Res<()> {
        self.player_cmd(Method::POST, "next", vec![], None, None).await
    }
    pub async fn previous(&self) -> Res<()> {
        self.player_cmd(Method::POST, "previous", vec![], None, None).await
    }
    pub async fn seek(&self, ms: u64) -> Res<()> {
        self.player_cmd(Method::PUT, "seek", vec![("position_ms", ms.to_string())], None, None).await
    }
    pub async fn volume(&self, percent: u8) -> Res<()> {
        self.player_cmd(Method::PUT, "volume", vec![("volume_percent", percent.to_string())], None, None).await
    }
    pub async fn shuffle(&self, on: bool) -> Res<()> {
        self.player_cmd(Method::PUT, "shuffle", vec![("state", on.to_string())], None, None).await
    }
    pub async fn repeat(&self, r: Repeat) -> Res<()> {
        self.player_cmd(Method::PUT, "repeat", vec![("state", r.as_str().into())], None, None).await
    }
    pub async fn enqueue(&self, uri: &str, device: Option<&str>) -> Res<()> {
        self.player_cmd(Method::POST, "queue", vec![("uri", uri.into())], None, device).await
    }
    pub async fn transfer(&self, device: &str, play: bool) -> Res<()> {
        let body = json!({"device_ids": [device], "play": play});
        self.call(Method::PUT, "me/player", &[], Some(body)).await.map(drop)
    }
}

fn parse<T: DeserializeOwned>(v: Value) -> Res<T> {
    serde_json::from_value(v).map_err(|e| ApiError::Other(200, format!("unerwartete Antwort ({e})")))
}
