//! Einstellungen und Anmeldedaten auf der Festplatte.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, io::Write, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Selbst eingetragene Client-ID, nur nötig ohne [`BUILT_IN_CLIENT_ID`].
    pub client_id: String,
    pub accent: Accent,
    /// Farbiger Hintergrund passend zum laufenden Cover.
    pub ambient: bool,
    /// Wiedergabe direkt in Rustify. Auf dem Handy von Anfang an eingeschaltet.
    pub play_here: bool,
    pub player: Player,
    pub bitrate: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            accent: Accent::Rost,
            ambient: true,
            play_here: cfg!(any(target_os = "android", target_os = "ios")),
            player: Player::default(),
            bitrate: 320,
        }
    }
}

/// Beim Bauen fest eingebaute Client-ID, siehe `.cargo/config.toml`. Dann muss niemand
/// etwas einrichten. Sie ist nicht geheim: die Anmeldung mit PKCE kommt ohne Client-Secret aus.
pub const BUILT_IN_CLIENT_ID: Option<&str> = match option_env!("RUSTIFY_CLIENT_ID") {
    Some(id) if !id.is_empty() => Some(id),
    _ => None,
};

impl Settings {
    pub fn client_id(&self) -> &str {
        BUILT_IN_CLIENT_ID.unwrap_or(&self.client_id)
    }
}

/// Womit Rustify selbst abspielt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Player {
    /// Spotifys offizielles Web Playback SDK im Webview.
    Web,
    /// Die inoffizielle Bibliothek librespot.
    Librespot,
}

impl Player {
    /// Auf diesem Gerät verfügbar, der erste ist die Voreinstellung.
    pub const AVAILABLE: &[Player] = if cfg!(target_os = "ios") {
        &[Player::Web]
    } else if cfg!(target_os = "android") {
        if cfg!(feature = "local-playback") { &[Player::Web, Player::Librespot] } else { &[Player::Web] }
    } else if cfg!(feature = "local-playback") {
        &[Player::Librespot]
    } else {
        &[]
    };
}

impl Default for Player {
    fn default() -> Self {
        Self::AVAILABLE.first().copied().unwrap_or(Player::Librespot)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Rost,
    Gletscher,
    Orchidee,
    Limette,
}

impl Accent {
    pub const ALL: [Accent; 4] = [Accent::Rost, Accent::Gletscher, Accent::Orchidee, Accent::Limette];
    /// (Akzentfarbe, zweite Farbe für Verläufe)
    pub fn colors(self) -> (&'static str, &'static str) {
        match self {
            Accent::Rost => ("#ff8a5c", "#e0457b"),
            Accent::Gletscher => ("#6fd3ff", "#5b7cfa"),
            Accent::Orchidee => ("#e29bff", "#7a5cff"),
            Accent::Limette => ("#d8f26b", "#38c9a7"),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Accent::Rost => "Rost",
            Accent::Gletscher => "Gletscher",
            Accent::Orchidee => "Orchidee",
            Accent::Limette => "Limette",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Token {
    pub access_token: String,
    pub refresh_token: String,
    /// Unix-Sekunden
    pub expires_at: u64,
    /// Von Spotify erteilte Rechte, durch Leerzeichen getrennt.
    #[serde(default)]
    pub scope: String,
    /// Mit welcher Client-ID der Token ausgestellt wurde.
    pub client_id: String,
}

#[cfg(not(target_os = "android"))]
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("RUSTIFY_DATA_DIR") {
        return d.into();
    }
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("rustify")
}

/// Auf Android liegt alles im privaten `filesDir` der App.
#[cfg(target_os = "android")]
pub fn data_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        crate::android::files_dir().unwrap_or_else(|e| {
            log::error!("filesDir nicht gefunden: {e}");
            std::env::temp_dir()
        })
    })
    .clone()
}

pub fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
    let raw = fs::read(data_dir().join(name)).ok()?;
    serde_json::from_slice(&raw).map_err(|e| log::warn!("{name} ist unlesbar: {e}")).ok()
}

/// Schreibt erst in eine Nebendatei und benennt dann um, damit ein Absturz
/// nie eine halbe Datei hinterlässt. Unter Unix nur für den Nutzer lesbar.
fn store<T: Serialize>(name: &str, value: &T) -> anyhow::Result<()> {
    let dir = data_dir();
    fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(&tmp)?.write_all(&serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, dir.join(name))?;
    Ok(())
}

pub fn save<T: Serialize>(name: &str, value: &T) {
    if let Err(e) = store(name, value) {
        log::error!("{name} nicht gespeichert: {e}");
    }
}

pub fn load_settings() -> Settings {
    load("settings.json").unwrap_or_default()
}
pub fn save_settings(s: &Settings) {
    if let Err(e) = store("settings.json", s) {
        log::error!("Einstellungen nicht gespeichert: {e}");
    }
}
pub fn load_token() -> Option<Token> {
    // Ältere Anmeldungen durften noch nicht abspielen, dann einmal neu anmelden.
    load("token.json").filter(|t: &Token| t.scope.split(' ').any(|s| s == "streaming"))
}
pub fn save_token(t: &Token) {
    if let Err(e) = store("token.json", t) {
        log::error!("Anmeldung nicht gespeichert: {e}");
    }
}
/// Löscht alle Anmeldedaten (Web-API und lokale Wiedergabe).
pub fn clear_credentials() {
    let _ = fs::remove_file(data_dir().join("token.json"));
    let _ = fs::remove_dir_all(engine_dir());
}
pub fn engine_dir() -> PathBuf {
    data_dir().join("engine")
}
