//! Einstellungen und Anmeldedaten auf der Festplatte.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, io::Write, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Client-ID der eigenen App aus dem Spotify Developer Dashboard.
    pub client_id: String,
    pub accent: Accent,
    /// Farbiger Hintergrund passend zum laufenden Cover.
    pub ambient: bool,
    /// Wiedergabe direkt in Rustify (nur PC).
    pub local_playback: bool,
    pub bitrate: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: option_env!("RUSTIFY_CLIENT_ID").unwrap_or_default().to_string(),
            accent: Accent::Rost,
            ambient: true,
            local_playback: false,
            bitrate: 320,
        }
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
    use std::sync::OnceLock;
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    fn lookup() -> anyhow::Result<PathBuf> {
        use jni::objects::{JObject, JString};
        let ctx = ndk_context::android_context();
        // SAFETY: Dioxus/tao initialisiert VM und Activity vor dem App-Start.
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
        let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
        let mut env = vm.attach_current_thread()?;
        let file = env.call_method(&activity, "getFilesDir", "()Ljava/io/File;", &[])?.l()?;
        let path: JString =
            env.call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])?.l()?.into();
        let path: String = env.get_string(&path)?.into();
        Ok(PathBuf::from(path))
    }
    DIR.get_or_init(|| {
        lookup().unwrap_or_else(|e| {
            log::error!("filesDir nicht gefunden: {e}");
            std::env::temp_dir()
        })
    })
    .clone()
}

fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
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

pub fn load_settings() -> Settings {
    load("settings.json").unwrap_or_default()
}
pub fn save_settings(s: &Settings) {
    if let Err(e) = store("settings.json", s) {
        log::error!("Einstellungen nicht gespeichert: {e}");
    }
}
pub fn load_token() -> Option<Token> {
    load("token.json")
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
