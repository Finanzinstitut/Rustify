//! Zustand der App und alle Aktionen, die die Oberfläche auslöst.

use crate::{
    api::{ApiError, Client, Res},
    config::{self, Settings},
    engine::{self, Engine},
    model::*,
};
use dioxus::{core::spawn_forever, prelude::*};
use std::{
    collections::HashMap,
    future::Future,
    rc::Rc,
    time::{Duration, Instant},
};
use tokio::sync::Notify;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Playlists,
    Albums,
    Artists,
    Podcasts,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Search,
    Library(Tab),
    Liked,
    SavedEpisodes,
    Playlist(String),
    Album(String),
    Artist(String),
    Show(String),
    Settings,
}

impl Route {
    pub fn from_uri(uri: &str) -> Option<Self> {
        let (kind, id) = split_uri(uri)?;
        let id = id.to_string();
        Some(match kind {
            "playlist" => Route::Playlist(id),
            "album" => Route::Album(id),
            "artist" => Route::Artist(id),
            "show" => Route::Show(id),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nav {
    stack: Vec<Route>,
    at: usize,
}

impl Default for Nav {
    fn default() -> Self {
        Self { stack: vec![Route::Home], at: 0 }
    }
}

impl Nav {
    pub fn current(&self) -> &Route {
        &self.stack[self.at]
    }
    pub fn go(&mut self, r: Route) {
        if *self.current() != r {
            self.stack.truncate(self.at + 1);
            self.stack.push(r);
            self.at += 1;
        }
    }
    pub fn can_back(&self) -> bool {
        self.at > 0
    }
    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.stack.len()
    }
    pub fn back(&mut self) {
        self.at = self.at.saturating_sub(1);
    }
    pub fn forward(&mut self) {
        if self.can_forward() {
            self.at += 1;
        }
    }
}

/// Was gerade über der Seite liegt.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Overlay {
    #[default]
    None,
    NowPlaying,
    Devices,
    /// Aktionen zu einem Titel, optional mit der eigenen Playlist, in der er steht.
    TrackMenu(Track, Option<String>),
    AddToPlaylist(Track),
    /// Neue Playlist, optional gleich mit einem Titel.
    NewPlaylist(Option<Track>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    id: u64,
}

/// Woraus abgespielt wird.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Context(String),
    Tracks,
}

#[derive(Clone, Copy, PartialEq)]
pub struct App {
    pub client: Signal<Option<Client>>,
    pub settings: Signal<Settings>,
    pub nav: Signal<Nav>,
    pub overlay: Signal<Overlay>,
    pub toast: Signal<Option<Toast>>,
    pub user: Signal<Option<User>>,
    pub playlists: Signal<Vec<Playlist>>,
    pub saved: Signal<HashMap<String, bool>>,
    pub player: Signal<Option<Playback>>,
    synced: Signal<Instant>,
    /// Zählt Befehle hoch; Antworten auf ältere Abfragen werden verworfen.
    epoch: Signal<u64>,
    pub engine: Signal<Option<Engine>>,
    pub engine_busy: Signal<bool>,
    pub query: Signal<String>,
    /// Zählt entfernte Playlist-Titel, damit die offene Seite neu lädt.
    pub edits: Signal<u32>,
    wake: Signal<Rc<Notify>>,
    pub now_uri: Memo<Option<String>>,
    pub playing: Memo<bool>,
    pub context_uri: Memo<Option<String>>,
}

pub fn use_app() -> App {
    use_context::<App>()
}

/// Legt den Zustand an und startet die Hintergrundaufgaben. Nur in der Wurzel aufrufen.
pub fn use_app_provider() -> App {
    let player = use_signal(|| None::<Playback>);
    let app = App {
        client: use_signal(|| {
            if std::env::var_os("RUSTIFY_DEMO").is_some() {
                return Some(Client::demo());
            }
            config::load_token().map(Client::new)
        }),
        settings: use_signal(config::load_settings),
        nav: use_signal(Nav::default),
        overlay: use_signal(Overlay::default),
        toast: use_signal(|| None),
        user: use_signal(|| None),
        playlists: use_signal(Vec::new),
        saved: use_signal(HashMap::new),
        player,
        synced: use_signal(Instant::now),
        epoch: use_signal(|| 0),
        engine: use_signal(|| None),
        engine_busy: use_signal(|| false),
        query: use_signal(String::new),
        edits: use_signal(|| 0),
        wake: use_signal(|| Rc::new(Notify::new())),
        now_uri: use_memo(move || player.read().as_ref()?.item.as_ref().map(|i| i.uri.clone())),
        playing: use_memo(move || player.read().as_ref().is_some_and(|p| p.is_playing)),
        context_uri: use_memo(move || {
            player.read().as_ref()?.context.as_ref().map(|c| c.uri.clone()).filter(|u| !u.is_empty())
        }),
    };
    use_context_provider(|| app);
    use_future(move || app.poll_player());
    use_effect(move || {
        // Läuft bei jeder An- und Abmeldung.
        if app.client.read().is_some() {
            spawn(app.on_login());
        }
    });
    app
}

impl App {
    // ── Hilfen ─────────────────────────────────────────────────────────────
    pub fn api(&self) -> Client {
        // Während der Abmeldung kann eine Ansicht noch einmal rendern.
        self.client.peek().clone().unwrap_or_else(Client::demo)
    }

    fn notify(mut self, text: String, error: bool) {
        let id = self.toast.peek().as_ref().map_or(0, |t| t.id + 1);
        self.toast.set(Some(Toast { text, error, id }));
        spawn_forever(async move {
            tokio::time::sleep(Duration::from_millis(if error { 6000 } else { 2600 })).await;
            if self.toast.peek().as_ref().is_some_and(|t| t.id == id) {
                self.toast.set(None);
            }
        });
    }
    pub fn info(self, text: impl Into<String>) {
        self.notify(text.into(), false)
    }
    pub fn error(self, text: impl ToString) {
        self.notify(text.to_string(), true)
    }

    pub fn fail(mut self, e: ApiError) {
        match e {
            ApiError::LoggedOut => {
                if self.client.peek().is_some() {
                    self.logout();
                    self.error(e);
                }
            }
            ApiError::NoDevice => {
                self.overlay.set(Overlay::Devices);
                self.error(e);
            }
            e => self.error(e),
        }
    }

    pub fn open(mut self, r: Route) {
        self.overlay.set(Overlay::None);
        self.nav.write().go(r);
    }

    pub fn update_settings(mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.settings.write());
        config::save_settings(&self.settings.peek());
    }

    pub fn open_browser(self, url: &str) {
        if let Err(e) = webbrowser::open(url) {
            self.error(format!("Der Browser ließ sich nicht öffnen: {e}"));
        }
    }

    // ── Konto ──────────────────────────────────────────────────────────────
    pub fn login_with(mut self, client: Client) {
        self.nav.set(Nav::default());
        self.client.set(Some(client));
    }

    pub fn logout(mut self) {
        if !self.api().is_demo() {
            config::clear_credentials();
        }
        self.engine.set(None);
        self.client.set(None);
        self.user.set(None);
        self.playlists.set(vec![]);
        self.saved.write().clear();
        self.player.set(None);
        self.query.set(String::new());
        self.overlay.set(Overlay::None);
        self.nav.set(Nav::default());
    }

    async fn on_login(mut self) {
        let api = self.api();
        self.poke();
        match api.me().await {
            Ok(u) => self.user.set(Some(u)),
            Err(e) => self.fail(e),
        }
        self.reload_playlists().await;
        let (local, rate) = {
            let s = self.settings.peek();
            (s.local_playback, s.bitrate)
        };
        if local && !api.is_demo() && engine::has_credentials() {
            self.start_engine(rate, None).await;
        }
    }

    pub async fn reload_playlists(mut self) {
        let api = self.api();
        let mut all = vec![];
        let mut offset = 0;
        loop {
            match api.my_playlists(offset).await {
                Ok(p) => {
                    offset += p.fetched;
                    all.extend(p.items);
                    if !p.more || p.fetched == 0 {
                        break;
                    }
                }
                Err(e) => return self.fail(e),
            }
        }
        self.playlists.set(all);
    }

    // ── Lokale Wiedergabe ──────────────────────────────────────────────────
    pub fn enable_engine(mut self) {
        if *self.engine_busy.peek() {
            return;
        }
        self.engine_busy.set(true);
        spawn_forever(async move {
            let rate = self.settings.peek().bitrate;
            let token = if engine::has_credentials() { Ok(None) } else { self.engine_login().await.map(Some) };
            match token {
                Ok(t) => self.start_engine(rate, t).await,
                Err(e) => self.error(e),
            }
            self.engine_busy.set(false);
        });
    }

    async fn engine_login(self) -> anyhow::Result<String> {
        let login = engine::begin_login().await?;
        self.open_browser(&login.url);
        let code = login.wait().await?;
        Ok(login.finish(&crate::api::http_client(), &code).await?.access_token)
    }

    async fn start_engine(mut self, rate: u16, token: Option<String>) {
        self.engine.set(None);
        match engine::start(rate, token).await {
            Ok(e) => {
                self.engine.set(Some(e));
                self.update_settings(|s| s.local_playback = true);
                self.info("Rustify ist jetzt ein Wiedergabegerät.");
            }
            Err(e) => self.error(e),
        }
    }

    pub fn disable_engine(mut self) {
        self.engine.set(None);
        self.update_settings(|s| s.local_playback = false);
        self.poke();
    }

    // ── Player ─────────────────────────────────────────────────────────────
    pub fn poke(self) {
        self.wake.peek().notify_one();
    }

    /// Fragt regelmäßig den Player ab, häufiger rund um das Titelende.
    async fn poll_player(mut self) {
        loop {
            let client = self.client.peek().clone();
            if let Some(api) = client {
                let epoch = *self.epoch.peek();
                let res = api.playback().await;
                if *self.epoch.peek() == epoch && self.client.peek().is_some() {
                    match res {
                        Ok(p) => {
                            self.synced.set(Instant::now());
                            self.player.set(p);
                        }
                        Err(ApiError::LoggedOut) => self.fail(ApiError::LoggedOut),
                        Err(ApiError::RateLimited(s)) => tokio::time::sleep(Duration::from_secs(s.min(60))).await,
                        Err(e) => log::debug!("Player-Abfrage: {e}"),
                    }
                }
            }
            let pause = {
                let p = self.player.peek();
                match p.as_ref() {
                    Some(p) if p.is_playing => {
                        let len = p.item.as_ref().map_or(u64::MAX, |i| i.duration_ms);
                        let left = len.saturating_sub(self.position_of(p));
                        Duration::from_millis((left + 700).min(4000))
                    }
                    _ => Duration::from_secs(8),
                }
            };
            let wake = self.wake.peek().clone();
            let _ = tokio::time::timeout(pause, wake.notified()).await;
        }
    }

    fn position_of(&self, p: &Playback) -> u64 {
        let run = if p.is_playing { self.synced.peek().elapsed().as_millis() as u64 } else { 0 };
        (p.progress_ms + run).min(p.item.as_ref().map_or(u64::MAX, |i| i.duration_ms))
    }
    /// Aktuelle Position, zwischen zwei Abfragen hochgerechnet.
    pub fn position(&self) -> u64 {
        self.player.peek().as_ref().map_or(0, |p| self.position_of(p))
    }

    /// Ändert die Anzeige sofort, schickt den Befehl und gleicht danach ab.
    fn command<F>(mut self, instant: impl FnOnce(&mut Playback), run: impl FnOnce(Client) -> F + 'static)
    where
        F: Future<Output = Res<()>> + 'static,
    {
        let pos = self.position();
        if let Some(p) = self.player.write().as_mut() {
            p.progress_ms = pos;
            instant(p);
        }
        self.synced.set(Instant::now());
        *self.epoch.write() += 1;
        let api = self.api();
        spawn_forever(async move {
            if let Err(e) = run(api).await {
                self.fail(e);
            }
            // Spotify braucht einen Moment, bis der neue Zustand abrufbar ist.
            tokio::time::sleep(Duration::from_millis(400)).await;
            *self.epoch.write() += 1;
            self.poke();
        });
    }

    /// Ist kein Gerät aktiv: erst Rustify selbst, dann das erste verfügbare.
    async fn target(self, api: Client) -> Res<Option<String>> {
        let active = self.player.peek().as_ref().and_then(|p| p.device.clone()).is_some_and(|d| d.is_active);
        if active {
            return Ok(None);
        }
        if let Some(e) = self.engine.peek().as_ref() {
            return Ok(Some(e.device_id.clone()));
        }
        let all = api.devices().await?;
        let usable = || all.iter().filter(|d| !d.is_restricted);
        match usable().find(|d| d.is_active).or_else(|| usable().next()) {
            Some(d) => Ok(Some(d.id.clone())),
            None => Err(ApiError::NoDevice),
        }
    }

    pub fn play(self, source: Source, tracks: &[Track], index: usize) {
        let Some(first) = tracks.get(index).cloned() else { return };
        let uri = first.uri.clone();
        // Ohne Kontext schicken wir die Titel ab dem gewählten mit.
        let rest: Vec<String> =
            tracks[index..].iter().filter(|t| t.playable()).take(100).map(|t| t.uri.clone()).collect();
        self.command(
            move |p| {
                p.item = Some(first);
                p.progress_ms = 0;
                p.is_playing = true;
            },
            move |api| async move {
                let dev = self.target(api.clone()).await?;
                match source {
                    Source::Context(c) => api.play_context(&c, Some(&uri), dev.as_deref()).await,
                    Source::Tracks => api.play_uris(&rest, dev.as_deref()).await,
                }
            },
        );
    }

    pub fn play_context(self, uri: String) {
        if self.context_uri.peek().as_ref() == Some(&uri) {
            return self.toggle();
        }
        self.command(
            |_| {},
            move |api| async move {
                let dev = self.target(api.clone()).await?;
                api.play_context(&uri, None, dev.as_deref()).await
            },
        );
    }

    pub fn toggle(self) {
        let playing = *self.playing.peek();
        self.command(
            move |p| p.is_playing = !playing,
            move |api| async move {
                if playing {
                    api.pause().await
                } else {
                    let dev = self.target(api.clone()).await?;
                    api.resume(dev.as_deref()).await
                }
            },
        );
    }
    pub fn next(self) {
        self.command(|p| p.progress_ms = 0, |api| async move { api.next().await });
    }
    pub fn previous(self) {
        // Wie bei jedem Player: erst an den Anfang, dann einen Titel zurück.
        if self.position() > 3000 {
            return self.seek(0);
        }
        self.command(|p| p.progress_ms = 0, |api| async move { api.previous().await });
    }
    pub fn seek(self, ms: u64) {
        self.command(move |p| p.progress_ms = ms, move |api| async move { api.seek(ms).await });
    }
    pub fn volume(self, v: u8) {
        self.command(
            move |p| {
                if let Some(d) = p.device.as_mut() {
                    d.volume_percent = Some(v)
                }
            },
            move |api| async move { api.volume(v).await },
        );
    }
    pub fn toggle_shuffle(self) {
        let on = !self.player.peek().as_ref().is_some_and(|p| p.shuffle_state);
        self.command(move |p| p.shuffle_state = on, move |api| async move { api.shuffle(on).await });
    }
    pub fn cycle_repeat(self) {
        let r = self.player.peek().as_ref().map(|p| p.repeat_state).unwrap_or_default().next();
        self.command(move |p| p.repeat_state = r, move |api| async move { api.repeat(r).await });
    }
    pub fn enqueue(self, t: &Track) {
        let (uri, name) = (t.uri.clone(), t.name.clone());
        self.command(
            |_| {},
            move |api| async move {
                let dev = self.target(api.clone()).await?;
                api.enqueue(&uri, dev.as_deref()).await?;
                self.info(format!("„{name}“ kommt als Nächstes."));
                Ok(())
            },
        );
    }
    pub fn transfer(mut self, d: Device) {
        self.overlay.set(Overlay::None);
        let playing = *self.playing.peek();
        let id = d.id.clone();
        self.command(
            move |p| p.device = Some(Device { is_active: true, ..d }),
            move |api| async move { api.transfer(&id, playing).await },
        );
    }

    // ── Gespeichert ────────────────────────────────────────────────────────
    pub fn is_saved(&self, uri: &str) -> bool {
        self.saved.read().get(uri).copied().unwrap_or(false)
    }

    /// Fragt nur nach, was noch unbekannt ist.
    pub async fn check_saved(mut self, uris: Vec<String>) {
        let mut need: Vec<String> = {
            let known = self.saved.peek();
            uris.into_iter()
                .filter(|u| u.starts_with("spotify:") && !u.starts_with("spotify:local") && !known.contains_key(u))
                .collect()
        };
        need.sort();
        need.dedup();
        if need.is_empty() {
            return;
        }
        match self.api().contains(&need).await {
            Ok(flags) => self.saved.write().extend(flags),
            Err(ApiError::LoggedOut) => self.fail(ApiError::LoggedOut),
            Err(e) => log::warn!("Gespeichert-Status: {e}"),
        }
    }

    pub fn toggle_saved(mut self, uri: String) {
        let on = !self.saved.peek().get(&uri).copied().unwrap_or(false);
        self.saved.write().insert(uri.clone(), on);
        let api = self.api();
        spawn_forever(async move {
            match api.set_saved(&uri, on).await {
                Ok(()) => {
                    self.info(if on { "Zur Sammlung hinzugefügt" } else { "Aus der Sammlung entfernt" });
                    if uri.starts_with("spotify:playlist:") {
                        self.reload_playlists().await;
                    }
                }
                Err(e) => {
                    self.saved.write().insert(uri, !on);
                    self.fail(e);
                }
            }
        });
    }

    // ── Playlists ──────────────────────────────────────────────────────────
    pub fn owns(&self, p: &Playlist) -> bool {
        self.user.read().as_ref().is_some_and(|u| u.id == p.owner.id)
    }

    pub fn add_to_playlist(mut self, id: String, name: String, track: Track) {
        self.overlay.set(Overlay::None);
        let api = self.api();
        spawn_forever(async move {
            match api.playlist_add(&id, &track.uri).await {
                Ok(()) => {
                    self.info(format!("Zu „{name}“ hinzugefügt"));
                    self.reload_playlists().await;
                }
                Err(e) => self.fail(e),
            }
        });
    }

    pub fn remove_from_playlist(mut self, id: String, uri: String) {
        let api = self.api();
        spawn_forever(async move {
            match api.playlist_remove(&id, &uri).await {
                Ok(()) => {
                    self.info("Aus der Playlist entfernt");
                    // Die offene Seite lädt daraufhin neu.
                    *self.edits.write() += 1;
                    self.reload_playlists().await;
                }
                Err(e) => self.fail(e),
            }
        });
    }

    pub fn create_playlist(mut self, name: String, track: Option<Track>) {
        self.overlay.set(Overlay::None);
        let api = self.api();
        spawn_forever(async move {
            let made = async {
                let p = api.create_playlist(&name).await?;
                if let Some(t) = track {
                    api.playlist_add(&p.id, &t.uri).await?;
                }
                Ok(p.id)
            };
            match made.await {
                Ok(id) => {
                    self.reload_playlists().await;
                    self.open(Route::Playlist(id));
                }
                Err(e) => self.fail(e),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_history() {
        let mut n = Nav::default();
        n.go(Route::Search);
        n.go(Route::Search);
        n.go(Route::Liked);
        n.back();
        assert_eq!(n.current(), &Route::Search);
        assert!(n.can_forward());
        n.go(Route::Settings);
        assert!(!n.can_forward());
        n.back();
        n.back();
        n.back();
        assert_eq!(n.current(), &Route::Home);
        assert!(!n.can_back());
    }
}
