//! Zustand der App und alle Aktionen, die die Oberfläche auslöst.

use crate::{
    api::{ApiError, Client, Res},
    config::{self, Player, Settings},
    engine::{self, Engine, WebEvent, librespot},
    extras::{Cut, Sleep},
    memory::{Memory, Stats},
    model::*,
};
use dioxus::{
    core::spawn_forever,
    document::{self, Eval},
    prelude::*,
};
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
    /// Gemerkte Stellen in Titeln
    Moments,
    /// Rückblick auf die eigenen Hörzeiten
    Stats,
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

    /// Platz in der Tab-Leiste, falls die Seite dort direkt erreichbar ist.
    fn tab(&self) -> Option<usize> {
        match self {
            Route::Home => Some(0),
            Route::Search => Some(1),
            Route::Library(_) | Route::Liked | Route::SavedEpisodes | Route::Moments | Route::Stats => Some(2),
            Route::Settings => Some(3),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nav {
    stack: Vec<Route>,
    at: usize,
    /// Woher die neue Seite kommt: 1 von rechts, -1 von links, 0 blendet nur ein.
    dir: i8,
}

impl Default for Nav {
    fn default() -> Self {
        Self { stack: vec![Route::Home], at: 0, dir: 0 }
    }
}

impl Nav {
    pub fn current(&self) -> &Route {
        &self.stack[self.at]
    }
    pub fn go(&mut self, r: Route) {
        if *self.current() != r {
            self.dir = match (self.current().tab(), r.tab()) {
                (Some(a), Some(b)) => (b as i8 - a as i8).signum(),
                _ => 1,
            };
            self.stack.truncate(self.at + 1);
            self.stack.push(r);
            self.at += 1;
        }
    }
    pub fn dir(&self) -> i8 {
        self.dir
    }
    /// Der Bereich der Tab-Leiste, zu dem die aktuelle Seite gehört. Unterseiten
    /// zählen zu dem Bereich, aus dem sie geöffnet wurden.
    pub fn tab(&self) -> usize {
        self.stack[..=self.at].iter().rev().find_map(Route::tab).unwrap_or(0)
    }
    pub fn can_back(&self) -> bool {
        self.at > 0
    }
    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.stack.len()
    }
    pub fn back(&mut self) {
        self.dir = -1;
        self.at = self.at.saturating_sub(1);
    }
    pub fn forward(&mut self) {
        if self.can_forward() {
            self.dir = 1;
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
    Lyrics,
    Devices,
    Sleep,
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
    /// Ersatzbilder für Playlists, deren eigenes Bild fehlt oder nicht lädt.
    covers: Signal<HashMap<String, Vec<String>>>,
    pub toast: Signal<Option<Toast>>,
    pub memory: Signal<Memory>,
    pub stats: Signal<Stats>,
    pub utc_offset: Signal<i64>,
    pub sleep: Signal<Option<Sleep>>,
    pub sleep_runs: Signal<bool>,
    pub cut: Signal<Option<Cut>>,
    pub user: Signal<Option<User>>,
    pub playlists: Signal<Vec<Playlist>>,
    pub saved: Signal<HashMap<String, bool>>,
    pub player: Signal<Option<Playback>>,
    /// Wann `player` zuletzt gesetzt wurde, Grundlage für die Hochrechnung der Position.
    pub synced: Signal<Instant>,
    /// Zählt Befehle hoch; Antworten auf ältere Abfragen werden verworfen.
    pub epoch: Signal<u64>,
    pub engine: Signal<Option<Engine>>,
    pub engine_busy: Signal<bool>,
    web: Signal<Option<Eval>>,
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
        covers: use_signal(HashMap::new),
        toast: use_signal(|| None),
        memory: use_signal(Memory::default),
        stats: use_signal(Stats::default),
        utc_offset: use_signal(|| 0),
        sleep: use_signal(|| None),
        sleep_runs: use_signal(|| false),
        cut: use_signal(|| None),
        user: use_signal(|| None),
        playlists: use_signal(Vec::new),
        saved: use_signal(HashMap::new),
        player,
        synced: use_signal(Instant::now),
        epoch: use_signal(|| 0),
        engine: use_signal(|| None),
        engine_busy: use_signal(|| false),
        web: use_signal(|| None),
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
    use_future(move || app.count_listening());
    #[cfg(target_os = "android")]
    app.sync_notification();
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

    /// Cover der ersten Titel einer Playlist: vier für ein Mosaik oder eines, wenn es nicht
    /// für vier reicht. Leer, solange nichts bekannt ist.
    pub fn playlist_covers(&self, id: &str) -> Vec<String> {
        self.covers.read().get(id).cloned().unwrap_or_default()
    }

    pub async fn load_playlist_covers(mut self, id: String) {
        if self.covers.peek().contains_key(&id) {
            return;
        }
        self.covers.write().insert(id.clone(), vec![]);
        match self.api().playlist_items(&id, 0).await {
            Ok(page) => {
                let mut urls: Vec<String> = Vec::new();
                for url in page.items.iter().filter_map(|t| t.cover(300)) {
                    if !urls.contains(&url) {
                        urls.push(url);
                    }
                }
                urls.truncate(if urls.len() >= 4 { 4 } else { 1 });
                self.covers.write().insert(id, urls);
            }
            // Fremde Playlists bleiben gesperrt, alles andere darf später noch einmal versucht werden.
            Err(ApiError::Forbidden(_) | ApiError::NotFound) => {}
            Err(_) => drop(self.covers.write().remove(&id)),
        }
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
            ApiError::LoggedOut | ApiError::NotRegistered => {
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

    /// Anmeldung im Browser. Danach immer [`Self::close_login`] aufrufen.
    pub fn open_login(self, url: &str) {
        #[cfg(target_os = "android")]
        if let Err(e) = crate::android::open_login(url) {
            log::warn!("Anmeldung öffnen: {e}");
            self.open_browser(url);
        }
        #[cfg(not(target_os = "android"))]
        self.open_browser(url);
    }

    pub fn close_login(self, _back: bool) {
        #[cfg(target_os = "android")]
        crate::android::close_login(_back);
    }

    // ── Konto ──────────────────────────────────────────────────────────────
    pub fn login_with(mut self, client: Client) {
        self.nav.set(Nav::default());
        self.client.set(Some(client));
    }

    pub fn logout(mut self) {
        self.save_stats();
        self.set_sleep(None);
        self.cut.set(None);
        self.memory.set(Memory::default());
        self.stats.set(Stats::default());
        if !self.api().is_demo() {
            config::clear_credentials();
        }
        self.stop_web();
        self.engine.set(None);
        self.engine_busy.set(false);
        self.client.set(None);
        self.user.set(None);
        self.playlists.set(vec![]);
        self.saved.write().clear();
        self.covers.write().clear();
        self.player.set(None);
        self.query.set(String::new());
        self.overlay.set(Overlay::None);
        self.nav.set(Nav::default());
    }

    async fn on_login(mut self) {
        let api = self.api();
        self.poke();
        match api.me().await {
            Ok(u) => {
                self.user.set(Some(u));
                self.load_memory();
            }
            Err(e) => {
                let stop = matches!(e, ApiError::LoggedOut | ApiError::NotRegistered);
                self.fail(e);
                if stop {
                    return;
                }
            }
        }
        self.reload_playlists().await;
        // Der Web-Player braucht keine weitere Freigabe, librespot fragt nur beim ersten Mal.
        let start = {
            let s = self.settings.peek();
            s.play_here && (s.player == Player::Web || librespot::has_credentials())
        };
        if start && !api.is_demo() {
            self.enable_engine();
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

    // ── Wiedergabe in Rustify ──────────────────────────────────────────────
    /// Schaltet die Wiedergabe in Rustify ein, notfalls mit Freigabe im Browser.
    pub fn enable_engine(mut self) {
        if *self.engine_busy.peek() || self.api().is_demo() {
            return;
        }
        self.update_settings(|s| s.play_here = true);
        self.engine_busy.set(true);
        self.engine.set(None);
        let (kind, rate) = {
            let s = self.settings.peek();
            (s.player, s.bitrate)
        };
        spawn_forever(async move {
            match kind {
                Player::Web => self.start_web().await,
                Player::Librespot => {
                    let token = if librespot::has_credentials() { Ok(None) } else { self.engine_login().await.map(Some) };
                    let started = match token {
                        Ok(t) => librespot::start(rate, t).await,
                        Err(e) => Err(e),
                    };
                    match started {
                        Ok(e) => self.engine_ready(Engine::Librespot(e)),
                        Err(e) => self.error(e),
                    }
                    self.engine_busy.set(false);
                }
            }
        });
    }

    async fn engine_login(self) -> anyhow::Result<String> {
        let login = librespot::begin_login().await?;
        self.open_login(&login.url);
        let code = login.wait().await;
        self.close_login(code.is_ok());
        let code = code?;
        Ok(login.finish(&crate::api::http_client(), &code).await?.access_token)
    }

    fn engine_ready(mut self, e: Engine) {
        let id = e.device_id().to_string();
        self.engine.set(Some(e));
        self.engine_busy.set(false);
        // Läuft gerade nirgends etwas, wird Rustify gleich das aktive Gerät.
        if !*self.playing.peek() {
            let api = self.api();
            spawn_forever(async move {
                if let Err(e) = api.transfer(&id, false).await {
                    log::info!("Übernahme noch nicht möglich: {e}");
                }
                self.poke();
            });
        }
    }

    async fn start_web(mut self) {
        self.stop_web();
        let mut eval = document::eval(engine::WEB_PLAYER);
        self.web.set(Some(eval));
        // Meldet sich das SDK gar nicht, soll der Schalter nicht ewig warten.
        spawn_forever(async move {
            tokio::time::sleep(Duration::from_secs(25)).await;
            if *self.engine_busy.peek() && self.web.peek().is_some() {
                self.engine_busy.set(false);
                self.error(engine::web_error("connect", ""));
            }
        });
        spawn_forever(async move {
            while let Ok(event) = eval.recv::<WebEvent>().await {
                match event {
                    WebEvent::Token => match self.api().token().await {
                        Ok(t) => drop(eval.send(t)),
                        Err(e) => self.fail(e),
                    },
                    WebEvent::Ready { id } => self.engine_ready(Engine::Web { device_id: id }),
                    WebEvent::Offline => self.engine.set(None),
                    WebEvent::Inactive => self.poke(),
                    WebEvent::Error { code, text } => {
                        log::warn!("Web-Player: {code} {text}");
                        if code != "playback_error" && code != "autoplay" {
                            self.engine_busy.set(false);
                            self.engine.set(None);
                        }
                        self.error(engine::web_error(&code, &text));
                    }
                    WebEvent::State(s) => {
                        let Some(id) = self.engine.peek().as_ref().map(|e| e.device_id().to_string()) else { continue };
                        let volume = self.player.peek().as_ref().and_then(|p| p.device.as_ref()?.volume_percent);
                        let device = Device {
                            id,
                            is_active: true,
                            name: "Rustify".into(),
                            kind: "Smartphone".into(),
                            volume_percent: volume,
                            ..Default::default()
                        };
                        // Direkt vom Player, also neuer als jede laufende Abfrage.
                        *self.epoch.write() += 1;
                        self.synced.set(Instant::now());
                        self.player.set(Some(s.into_playback(device)));
                    }
                }
            }
        });
    }

    fn stop_web(mut self) {
        if let Some(e) = self.web.write().take() {
            let _ = e.send(None::<String>);
        }
    }

    pub fn disable_engine(mut self) {
        self.stop_web();
        self.engine.set(None);
        self.engine_busy.set(false);
        self.update_settings(|s| s.play_here = false);
        self.poke();
    }

    /// Anderer Weg gewählt: läuft die Wiedergabe schon, startet sie damit neu.
    pub fn choose_player(self, p: Player) {
        let on = self.settings.peek().play_here;
        self.disable_engine();
        self.update_settings(|s| s.player = p);
        if on {
            self.enable_engine();
        }
    }

    /// Hält Benachrichtigung und Sperrbildschirm aktuell und nimmt deren Tasten an.
    #[cfg(target_os = "android")]
    fn sync_notification(self) {
        use crate::android::{self, Command};
        // (Titel, läuft, Startzeitpunkt in Sekunden): ändert sich nur bei echten Ereignissen.
        let mut shown = use_signal(|| None::<(String, bool, u64)>);
        let began = use_hook(Instant::now);
        use_effect(move || {
            let on = self.engine.read().is_some();
            let player = self.player.read();
            let item = player.as_ref().and_then(|p| Some((p, p.item.as_ref()?)));
            match item {
                Some((p, t)) if on => {
                    let pos = self.position_of(p);
                    // Verschiebt sich beim Spulen, bleibt beim normalen Abspielen gleich.
                    let anchor = if p.is_playing {
                        (began.elapsed().as_millis() as u64 + 86_400_000).saturating_sub(pos) / 1000
                    } else {
                        pos / 1000
                    };
                    let same = shown.peek().as_ref().is_some_and(|(u, playing, a)| {
                        *u == t.uri && *playing == p.is_playing && a.abs_diff(anchor) <= 2
                    });
                    if !same {
                        android::show(t, p.is_playing, pos);
                        shown.set(Some((t.uri.clone(), p.is_playing, anchor)));
                    }
                }
                _ => {
                    if shown.peek().is_some() {
                        android::hide();
                        shown.set(None);
                    }
                }
            }
        });
        use_future(move || async move {
            let Some(mut rx) = android::commands() else { return };
            while let Some(c) = rx.recv().await {
                let playing = *self.playing.peek();
                match c {
                    Command::Play if !playing => self.toggle(),
                    Command::Pause if playing => self.toggle(),
                    Command::Next => self.next(),
                    Command::Previous => self.previous(),
                    Command::Seek(ms) => self.seek(ms),
                    _ => {}
                }
            }
        });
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
            return Ok(Some(e.device_id().to_string()));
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

    /// Spielt einen einzelnen Titel ab einer Stelle.
    pub fn play_at(self, t: Track, ms: u64) {
        let uri = t.uri.clone();
        self.command(
            move |p| {
                p.item = Some(t);
                p.progress_ms = ms;
                p.is_playing = true;
            },
            move |api| async move {
                let dev = self.target(api.clone()).await?;
                api.play_at(&uri, ms, dev.as_deref()).await
            },
        );
    }

    /// Spielt gerade der Web-Player in Rustify selbst?
    pub fn web_active(&self) -> bool {
        let engine = self.engine.peek();
        let Some(Engine::Web { device_id }) = engine.as_ref() else { return false };
        self.player.peek().as_ref().and_then(|p| p.device.as_ref()).is_some_and(|d| d.id == *device_id)
    }

    /// Pausiert ohne Umweg über das Netz, wenn die Musik aus Rustify kommt.
    pub fn halt(self) {
        if self.web_active() {
            document::eval("window.rustifyPlayer?.pause()");
            self.command(|p| p.is_playing = false, |_| async { Ok(()) });
        } else if *self.playing.peek() {
            self.toggle();
        }
    }

    /// Wie `seek`, in Rustify selbst aber ohne Umweg über das Netz.
    pub fn jump(self, ms: u64) {
        if self.web_active() {
            document::eval(&format!("window.rustifyPlayer?.seek({ms})"));
            self.command(move |p| p.progress_ms = ms, |_| async { Ok(()) });
        } else {
            self.seek(ms);
        }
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
        assert_eq!(n.dir(), -1);
        n.go(Route::Settings);
        assert!(!n.can_forward());
        assert_eq!((n.dir(), n.tab()), (1, 3));
        n.go(Route::Search);
        assert_eq!(n.dir(), -1);
        n.go(Route::Artist("a".into()));
        // Unterseiten gehören zu dem Bereich, aus dem sie geöffnet wurden.
        assert_eq!((n.dir(), n.tab()), (1, 1));
        n.back();
        n.back();
        n.back();
        n.back();
        n.back();
        assert_eq!(n.current(), &Route::Home);
        assert!(!n.can_back());
    }
}
