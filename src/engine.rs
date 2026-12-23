//! Wiedergabe direkt in Rustify (nur PC, optional).
//!
//! Rustify meldet sich mit der freien Bibliothek `librespot` als Spotify-Connect-Gerät
//! an. Gesteuert wird es wie jedes andere Gerät über die Web API. `librespot` ist nicht
//! von Spotify und braucht eine eigene, einmalige Freigabe im Browser sowie Premium.
//! Auf dem Handy übernimmt die offizielle Spotify-App die Wiedergabe.

#[cfg(all(feature = "local-playback", not(any(target_os = "android", target_os = "ios"))))]
mod imp {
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

    pub const AVAILABLE: bool = true;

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

    /// Einmalige Freigabe im Browser, wie sie librespot vorsieht.
    pub async fn begin_login() -> Result<Login> {
        Login::start(&SessionConfig::default().client_id, "/login", &["streaming"]).await
    }

    /// `access_token` nur direkt nach der Freigabe, danach reicht der Cache.
    pub async fn start(bitrate: u16, access_token: Option<String>) -> Result<Engine> {
        let cache = cache()?;
        let credentials = match access_token {
            Some(t) => Credentials::with_access_token(t),
            None => cache.credentials().context("Die Freigabe für die lokale Wiedergabe fehlt.")?,
        };
        let session = Session::new(SessionConfig::default(), Some(cache));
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
        let connect = ConnectConfig {
            name: "Rustify".into(),
            device_type: DeviceType::Computer,
            ..Default::default()
        };
        let (spirc, task) = Spirc::new(connect, session.clone(), credentials, player, mixer)
            .await
            .map_err(|e| anyhow!("Verbindung zu Spotify fehlgeschlagen: {e}"))?;
        tokio::spawn(task);
        Ok(Engine { spirc, device_id: session.device_id().to_string() })
    }
}

#[cfg(not(all(feature = "local-playback", not(any(target_os = "android", target_os = "ios")))))]
mod imp {
    use crate::auth::Login;
    use anyhow::{Result, bail};

    pub const AVAILABLE: bool = false;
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

pub use imp::*;
