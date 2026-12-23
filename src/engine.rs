//! Wiedergabe direkt in Rustify.
//!
//! Es gibt zwei Wege, beide melden Rustify als Spotify-Connect-Gerät an, das dann wie
//! jedes andere über die Web API gesteuert wird. Beide brauchen Premium.
//!
//! * [`Player::Web`]: Spotifys offizielles Web Playback SDK im Webview (`webplayer.js`).
//!   Standard auf dem Handy, dort ist der nötige Kopierschutz (Widevine) eingebaut.
//! * [`Player::Librespot`]: die freie, inoffizielle Bibliothek librespot mit einer
//!   eigenen Freigabe im Browser. Standard am PC, auf Android die Alternative.

use crate::{config::Player, model::*};
use serde::Deserialize;

pub enum Engine {
    Web { device_id: String },
    Librespot(librespot::Engine),
}

impl Engine {
    pub fn device_id(&self) -> &str {
        match self {
            Engine::Web { device_id } => device_id,
            Engine::Librespot(e) => &e.device_id,
        }
    }
    pub fn player(&self) -> Player {
        match self {
            Engine::Web { .. } => Player::Web,
            Engine::Librespot(_) => Player::Librespot,
        }
    }
}

// ── Web Playback SDK ───────────────────────────────────────────────────────

pub const WEB_PLAYER: &str = include_str!("webplayer.js");

/// Nachrichten aus `webplayer.js`.
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WebEvent {
    Token,
    Ready { id: String },
    Offline,
    Inactive,
    Error { code: String, text: String },
    State(Box<WebState>),
}

#[derive(Deserialize, Debug)]
pub struct WebState {
    paused: bool,
    position: f64,
    shuffle: bool,
    repeat: u8,
    context: Option<String>,
    track: Option<Track>,
}

impl WebState {
    pub fn into_playback(self, device: Device) -> Playback {
        // Das SDK liefert bei Künstlern und Album nur URIs, die IDs stecken darin.
        let id = |uri: &str| split_uri(uri).map(|(_, id)| id.to_string()).unwrap_or_default();
        let item = self.track.map(|mut t| {
            t.artists.iter_mut().filter(|a| a.id.is_empty()).for_each(|a| a.id = id(&a.uri));
            if let Some(a) = t.album.as_mut().filter(|a| a.id.is_empty()) {
                a.id = id(&a.uri);
            }
            t
        });
        Playback {
            device: Some(device),
            shuffle_state: self.shuffle,
            repeat_state: match self.repeat {
                1 => Repeat::Context,
                2 => Repeat::Track,
                _ => Repeat::Off,
            },
            is_playing: !self.paused,
            progress_ms: self.position.max(0.0) as u64,
            item,
            context: self.context.map(|uri| PlayContext { uri }),
        }
    }
}

/// Verständliche Meldung zu einem Fehler des SDK.
pub fn web_error(code: &str, text: &str) -> String {
    match code {
        "initialization_error" => {
            "Der Web-Player läuft auf diesem Gerät nicht. Stelle in den Einstellungen auf „librespot“ um.".into()
        }
        "account_error" => "Zum Abspielen in Rustify verlangt Spotify ein Premium-Abo.".into(),
        "authentication_error" => "Spotify hat die Wiedergabe abgelehnt. Melde dich ab und neu an.".into(),
        "autoplay" => "Tippe noch einmal auf Abspielen.".into(),
        "load" | "connect" => "Der Spotify-Player ließ sich nicht laden. Prüfe deine Verbindung.".into(),
        _ => format!("Die Wiedergabe ist gestört: {text}"),
    }
}

// ── librespot ──────────────────────────────────────────────────────────────

#[cfg(all(feature = "local-playback", not(target_os = "ios")))]
pub mod librespot {
    use crate::{auth::Login, config};
    use anyhow::{Context, Result, anyhow};
    use librespot_connect::{ConnectConfig, Spirc};
    use librespot_core::{
        SessionConfig, authentication::Credentials, cache::Cache, config::DeviceType, session::Session,
    };
    use librespot_playback::{
        audio_backend,
        config::{AudioFormat, Bitrate, PlayerConfig},
        mixer::{self, MixerConfig},
        player::Player,
    };

    pub struct Engine {
        spirc: Spirc,
        pub device_id: String,
    }

    impl Drop for Engine {
        fn drop(&mut self) {
            let _ = self.spirc.shutdown();
        }
    }

    fn cache() -> Result<Cache> {
        let dir = config::engine_dir();
        Cache::new(Some(&dir), Some(&dir), None, None).map_err(|e| anyhow!("{e}"))
    }

    pub fn has_credentials() -> bool {
        cache().is_ok_and(|c| c.credentials().is_some())
    }

    fn session_config() -> SessionConfig {
        #[allow(unused_mut)]
        let mut c = SessionConfig::default();
        #[cfg(target_os = "android")]
        {
            // So sieht es librespot für Android vor: dieselbe Kennung wie bei der
            // Freigabe im Browser (siehe Login5Manager in librespot-core).
            c.client_id = "65b708073fc0480ea92a077233ca87bd".into();
            // Das übliche Temp-Verzeichnis ist auf Android nicht beschreibbar.
            c.tmp_dir = config::engine_dir().join("tmp");
            let _ = std::fs::create_dir_all(&c.tmp_dir);
        }
        c
    }

    /// Einmalige Freigabe im Browser, wie sie librespot vorsieht.
    pub async fn begin_login() -> Result<Login> {
        Login::start(&session_config().client_id, "/login", &["streaming"]).await
    }

    /// `access_token` nur direkt nach der Freigabe, danach reicht der Cache.
    pub async fn start(bitrate: u16, access_token: Option<String>) -> Result<Engine> {
        let cache = cache()?;
        let credentials = match access_token {
            Some(t) => Credentials::with_access_token(t),
            None => cache.credentials().context("Die Freigabe für die lokale Wiedergabe fehlt.")?,
        };
        let session = Session::new(session_config(), Some(cache));
        let mixer = mixer::find(None).context("kein Mixer")?(MixerConfig::default()).map_err(|e| anyhow!("{e}"))?;
        let sink = audio_backend::find(None).context("keine Audioausgabe")?;
        // librespot bricht ohne Audiogerät hart ab, deshalb vorher einmal probeweise öffnen.
        let probe = tokio::task::spawn_blocking(move || drop(sink(None, AudioFormat::default())));
        probe.await.map_err(|_| anyhow!("Es wurde keine Audioausgabe gefunden."))?;
        let player = Player::new(
            PlayerConfig {
                bitrate: match bitrate {
                    96 => Bitrate::Bitrate96,
                    160 => Bitrate::Bitrate160,
                    _ => Bitrate::Bitrate320,
                },
                gapless: true,
                ..Default::default()
            },
            session.clone(),
            mixer.get_soft_volume(),
            move || sink(None, AudioFormat::default()),
        );
        let mobile = cfg!(target_os = "android");
        let connect = ConnectConfig {
            name: "Rustify".into(),
            device_type: if mobile { DeviceType::Smartphone } else { DeviceType::Computer },
            // Am Handy regeln die Lautstärketasten, deshalb hier volle Lautstärke.
            initial_volume: if mobile { u16::MAX } else { u16::MAX / 2 },
            ..Default::default()
        };
        let (spirc, task) = Spirc::new(connect, session.clone(), credentials, player, mixer)
            .await
            .map_err(|e| anyhow!("Verbindung zu Spotify fehlgeschlagen: {e}"))?;
        tokio::spawn(task);
        Ok(Engine { spirc, device_id: session.device_id().to_string() })
    }
}

#[cfg(not(all(feature = "local-playback", not(target_os = "ios"))))]
pub mod librespot {
    use crate::auth::Login;
    use anyhow::{Result, bail};

    pub struct Engine {
        pub device_id: String,
    }
    pub fn has_credentials() -> bool {
        false
    }
    pub async fn begin_login() -> Result<Login> {
        bail!("Auf diesem Gerät nicht verfügbar.")
    }
    pub async fn start(_: u16, _: Option<String>) -> Result<Engine> {
        bail!("Auf diesem Gerät nicht verfügbar.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn web_player_state_becomes_playback() {
        let e: WebEvent = serde_json::from_value(json!({
            "kind": "state", "paused": false, "position": 1234.5, "shuffle": true, "repeat": 2,
            "context": "spotify:album:xyz", "track": {
                "uri": "spotify:track:t1", "id": "t1", "name": "Rost", "duration_ms": 200000,
                "artists": [{"name": "Kupferregen", "uri": "spotify:artist:a1"}],
                "album": {"name": "Patina", "uri": "spotify:album:xyz", "images": [{"url": "u", "height": 300, "width": 300}]}
            }
        }))
        .unwrap();
        let WebEvent::State(s) = e else { panic!() };
        let p = s.into_playback(Device::default());
        let t = p.item.unwrap();
        assert!(p.is_playing && p.shuffle_state && p.repeat_state == Repeat::Track);
        assert_eq!((p.progress_ms, t.artists[0].id.as_str(), t.album.as_ref().unwrap().id.as_str()), (1234, "a1", "xyz"));
        assert_eq!(t.cover(200).as_deref(), Some("u"));
        for m in [json!({"kind": "token"}), json!({"kind": "ready", "id": "d"}), json!({"kind": "error", "code": "x", "text": "y"})] {
            serde_json::from_value::<WebEvent>(m).unwrap();
        }
    }
}
