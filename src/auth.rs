//! Anmeldung bei Spotify: OAuth 2.0 „Authorization Code mit PKCE“.
//!
//! Das Passwort gibt man nur auf der Spotify-Seite im Browser ein. Rustify öffnet
//! dafür kurz einen Server auf 127.0.0.1, der den Rückruf entgegennimmt, und braucht
//! kein Client-Secret.

use crate::config::Token;
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::{Rng, distr::Alphanumeric};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{Mutex, mpsc},
    task::{JoinHandle, JoinSet},
};
use url::Url;

pub const REDIRECT_URI: &str = "http://127.0.0.1:8898/callback";
const PORT: u16 = 8898;
const ACCOUNTS: &str = "https://accounts.spotify.com";
/// So lange bleibt eine Anmeldung offen, genug für Passwort-Reset oder Code per E-Mail.
const LOGIN_TIME: Duration = Duration::from_secs(600);
/// Öffnet auf Android die App wieder, falls sie nicht von selbst nach vorne kommt.
const BACK: &str = if cfg!(target_os = "android") {
    "<a href='intent://open#Intent;scheme=rustify;package=app.rustify.client;end'>Zurück zu Rustify</a>"
} else {
    ""
};

pub const SCOPES: &[&str] = &[
    // Abspielen direkt in Rustify; das Web Playback SDK verlangt alle drei.
    "streaming",
    "user-read-email",
    "user-read-private",
    "user-read-playback-state",
    "user-modify-playback-state",
    "user-read-currently-playing",
    "user-read-recently-played",
    "user-read-playback-position",
    "user-top-read",
    "user-library-read",
    "user-library-modify",
    "user-follow-read",
    "user-follow-modify",
    "playlist-read-private",
    "playlist-read-collaborative",
    "playlist-modify-private",
    "playlist-modify-public",
];

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn random(len: usize) -> String {
    rand::rng().sample_iter(Alphanumeric).take(len).map(char::from).collect()
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

type Outcome = std::result::Result<String, String>;

/// Ein laufender Anmeldevorgang.
pub struct Login {
    client_id: String,
    verifier: String,
    state: String,
    redirect_uri: String,
    pub url: String,
    /// Der kleine Server für den Rückruf. Er läuft unabhängig von der Oberfläche.
    server: JoinHandle<()>,
    result: Mutex<mpsc::Receiver<Outcome>>,
}

impl Drop for Login {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Login {
    /// `path` ist der Pfad der Redirect-URI, z. B. `/callback`.
    pub async fn start(client_id: &str, path: &str, scopes: &[&str]) -> Result<Self> {
        // Ist der Standard-Port belegt, nehmen wir einen freien: Bei PKCE akzeptiert
        // Spotify für Loopback-Adressen jeden Port.
        let listener = match TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(l) => l,
            Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
        };
        let redirect_uri = format!("http://127.0.0.1:{}{path}", listener.local_addr()?.port());
        let (verifier, state) = (random(96), random(24));
        let url = Url::parse_with_params(
            &format!("{ACCOUNTS}/authorize"),
            [
                ("client_id", client_id),
                ("response_type", "code"),
                ("redirect_uri", &redirect_uri),
                ("code_challenge_method", "S256"),
                ("code_challenge", &challenge(&verifier)),
                ("state", &state),
                ("scope", &scopes.join(" ")),
            ],
        )?
        .into();
        let (tx, rx) = mpsc::channel(1);
        let server = tokio::spawn(serve(listener, state.clone(), tx));
        Ok(Self { client_id: client_id.into(), verifier, state, redirect_uri, url, server, result: Mutex::new(rx) })
    }

    /// Wartet auf den Rückruf aus dem Browser und liefert den Code.
    pub async fn wait(&self) -> Result<String> {
        let mut result = self.result.lock().await;
        let outcome = tokio::time::timeout(LOGIN_TIME, result.recv())
            .await
            .context("Zeitüberschreitung: Die Anmeldung wurde nicht abgeschlossen.")?;
        outcome.context("Die Anmeldung wurde unterbrochen. Versuche es noch einmal.")?.map_err(|e| anyhow!(e))
    }

    /// Für den Fall, dass der Browser nicht zurückfindet: eingefügte Adresse auswerten.
    pub fn code_from_url(&self, pasted: &str) -> Result<String> {
        parse(pasted.trim(), &self.state)?.map_err(|e| anyhow!(e))
    }

    pub async fn finish(&self, http: &reqwest::Client, code: &str) -> Result<Token> {
        token_request(
            http,
            &self.client_id,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &self.redirect_uri),
                ("client_id", &self.client_id),
                ("code_verifier", &self.verifier),
            ],
            None,
        )
        .await
        .map_err(Into::into)
    }
}

/// Äußerer Fehler: gehört nicht zu diesem Vorgang. Innerer: Spotify meldet Abbruch.
fn parse(url: &str, state: &str) -> Result<Outcome> {
    let url = Url::parse(url).context("Das ist keine gültige Adresse.")?;
    let get = |k: &str| url.query_pairs().find(|(q, _)| q == k).map(|(_, v)| v.into_owned());
    if get("state").as_deref() != Some(state) {
        bail!("Diese Adresse gehört nicht zur aktuellen Anmeldung.");
    }
    if let Some(e) = get("error") {
        return Ok(Err(match e.as_str() {
            "access_denied" => "Du hast den Zugriff bei Spotify abgelehnt.".into(),
            _ => format!("Spotify meldet: {e}"),
        }));
    }
    get("code").map(Ok).context("In der Adresse fehlt der Code.")
}

/// Browser öffnen gern vorab Verbindungen, über die erst einmal nichts kommt. Deshalb
/// bekommt jede ihre eigene Aufgabe, sonst müsste der echte Rückruf darauf warten.
async fn serve(listener: TcpListener, state: String, tx: mpsc::Sender<Outcome>) {
    let mut open = JoinSet::new();
    while let Ok((mut sock, _)) = listener.accept().await {
        let (state, tx) = (state.clone(), tx.clone());
        open.spawn(async move {
            let read = tokio::time::timeout(Duration::from_secs(30), read_target(&mut sock));
            let Ok(Ok(target)) = read.await else { return };
            // Favicon-Anfragen und Fremdes ignorieren, nur unser `state` zählt.
            let Ok(outcome) = parse(&format!("http://127.0.0.1{target}"), &state) else {
                return respond(&mut sock, "404 Not Found", "Nicht gefunden", "").await;
            };
            let (title, text) = match &outcome {
                Ok(_) => ("Du bist angemeldet", "Du kannst dieses Fenster schließen und zu Rustify zurückkehren."),
                Err(_) => ("Anmeldung abgebrochen", "Kehre zu Rustify zurück und versuche es noch einmal."),
            };
            respond(&mut sock, "200 OK", title, text).await;
            let _ = tx.try_send(outcome);
        });
        while open.try_join_next().is_some() {}
    }
}

async fn read_target(sock: &mut tokio::net::TcpStream) -> Result<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16_384 {
        match sock.read(&mut chunk).await? {
            0 => break,
            n => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let mut parts = head.split_whitespace();
    match (parts.next(), parts.next()) {
        (Some("GET"), Some(t)) => Ok(t.to_string()),
        _ => bail!("keine GET-Anfrage"),
    }
}

async fn respond(sock: &mut tokio::net::TcpStream, status: &str, title: &str, text: &str) {
    let body = format!(
        "<!doctype html><html lang=de><meta charset=utf-8><meta name=viewport content='width=device-width'>\
         <title>Rustify</title><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;\
         font:17px/1.5 system-ui;color:#f6efec;background:radial-gradient(circle at 25% 20%,#7a3322,#17101a 60%)}}\
         main{{padding:40px;max-width:26rem}}h1{{margin:0 0 8px;font-size:28px}}p{{margin:0;opacity:.8}}\
         a{{display:inline-block;margin-top:24px;padding:14px 24px;border-radius:99px;background:#ff8a5c;color:#17101a;\
         font-weight:600;text-decoration:none}}</style>\
         <main><h1>{title}</h1><p>{text}</p>{BACK}</main></html>"
    );
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = sock.write_all((head + &body).as_bytes()).await;
    let _ = sock.shutdown().await;
}

#[derive(Debug)]
pub enum TokenError {
    /// Spotify hat die Anmeldung endgültig verworfen, neu anmelden nötig.
    Rejected(String),
    /// Vorübergehend, z. B. kein Internet.
    Network(String),
}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenError::Rejected(m) => write!(f, "Spotify hat die Anmeldung abgelehnt: {m}"),
            TokenError::Network(m) => write!(f, "Spotify ist nicht erreichbar: {m}"),
        }
    }
}
impl std::error::Error for TokenError {}

async fn token_request(
    http: &reqwest::Client,
    client_id: &str,
    form: &[(&str, &str)],
    old: Option<&Token>,
) -> Result<Token, TokenError> {
    #[derive(Deserialize)]
    struct Ok_ {
        access_token: String,
        refresh_token: Option<String>,
        expires_in: u64,
        scope: Option<String>,
    }
    let net = |e: reqwest::Error| TokenError::Network(e.without_url().to_string());
    let res = http.post(format!("{ACCOUNTS}/api/token")).form(form).send().await.map_err(net)?;
    let status = res.status();
    let body = res.bytes().await.map_err(net)?;
    if status.is_client_error() && status.as_u16() != 429 {
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let msg = v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("unbekannter Fehler");
        return Err(TokenError::Rejected(msg.into()));
    }
    if !status.is_success() {
        return Err(TokenError::Network(format!("Status {status}")));
    }
    let t: Ok_ = serde_json::from_slice(&body).map_err(|e| TokenError::Network(e.to_string()))?;
    Ok(Token {
        access_token: t.access_token,
        // Beim Erneuern schickt Spotify nicht immer einen neuen Refresh-Token mit.
        refresh_token: t.refresh_token.or(old.map(|o| o.refresh_token.clone())).unwrap_or_default(),
        scope: t.scope.or(old.map(|o| o.scope.clone())).unwrap_or_default(),
        expires_at: now() + t.expires_in,
        client_id: client_id.into(),
    })
}

pub async fn refresh(http: &reqwest::Client, old: &Token) -> Result<Token, TokenError> {
    token_request(
        http,
        &old.client_id,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &old.refresh_token),
            ("client_id", &old.client_id),
        ],
        Some(old),
    )
    .await
}

/// Client-IDs bestehen aus 32 Hex-Zeichen.
pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[tokio::test]
    async fn callback_ignores_strangers_and_returns_code() {
        let login = Login::start("abc", "/callback", &["streaming"]).await.unwrap();
        assert!(login.url.contains("code_challenge_method=S256"));
        let addr = Url::parse(&login.redirect_uri).unwrap().socket_addrs(|| None).unwrap()[0];
        // Eine stumme Verbindung, wie Browser sie vorab öffnen, darf nichts aufhalten.
        let _silent = tokio::net::TcpStream::connect(addr).await.unwrap();
        let begin = std::time::Instant::now();
        let good = format!("GET /callback?code=GEHEIM&state={} HTTP/1.1\r\n\r\n", login.state);
        let client = tokio::spawn(async move {
            for req in ["GET /favicon.ico HTTP/1.1\r\n\r\n", "GET /callback?code=x&state=falsch HTTP/1.1\r\n\r\n", &good] {
                let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
                s.write_all(req.as_bytes()).await.unwrap();
                let mut out = String::new();
                s.read_to_string(&mut out).await.unwrap();
                assert_eq!(out.contains("200 OK"), req == good);
            }
        });
        assert_eq!(login.wait().await.unwrap(), "GEHEIM");
        client.await.unwrap();
        assert!(begin.elapsed() < Duration::from_secs(3));
        let denied = format!("http://127.0.0.1/callback?error=access_denied&state={}", login.state);
        assert!(login.code_from_url(&denied).unwrap_err().to_string().contains("abgelehnt"));
        assert!(login.code_from_url("quatsch").is_err());
    }
}
