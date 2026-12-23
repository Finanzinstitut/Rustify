//! Prüft den API-Client gegen einen kleinen nachgestellten Server und die
//! Demo-Daten gegen dieselben Methoden.

use rustify::{
    api::{ApiError, Client},
    auth,
    config::Token,
    model::Repeat,
};
use std::sync::{Arc, Mutex};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

type Log = Arc<Mutex<Vec<String>>>;

/// Antwortet der Reihe nach mit `replies` und schreibt die Anfragen mit.
async fn server(replies: Vec<(u16, &'static str, &'static str)>) -> (Client, Log) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Default::default();
    let out = log.clone();
    tokio::spawn(async move {
        for (status, extra, body) in replies {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = Vec::new();
            loop {
                let mut chunk = [0; 4096];
                let n = s.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                let Some((head, got)) = text.split_once("\r\n\r\n") else { continue };
                let want: usize = head
                    .lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("content-length: ").and_then(|v| v.parse().ok()))
                    .unwrap_or(0);
                if got.len() >= want {
                    log.lock().unwrap().push(format!("{} {got}", head.lines().next().unwrap()));
                    break;
                }
            }
            let res = format!(
                "HTTP/1.1 {status} X\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(res.as_bytes()).await.unwrap();
        }
    });
    let token = Token {
        access_token: "t".into(),
        refresh_token: "r".into(),
        expires_at: auth::now() + 3600,
        scope: String::new(),
        client_id: "c".into(),
    };
    (Client::with_base(&base, token), out)
}

#[tokio::test]
async fn playlist_items_use_new_path_and_smaller_page_after_400() {
    let (c, log) = server(vec![
        (400, "", r#"{"error":{"status":400,"message":"Invalid limit"}}"#),
        (200, "", r#"{"total":2,"next":null,"items":[{"item":{"uri":"spotify:track:a","name":"A"}},{"item":null}]}"#),
    ])
    .await;
    let p = c.playlist_items("p1", 0).await.unwrap();
    assert_eq!((p.items.len(), p.fetched), (1, 2));
    let log = log.lock().unwrap();
    assert!(log[0].starts_with("GET /playlists/p1/items?") && log[0].contains("limit=50"));
    assert!(log[1].contains("limit=10"));
}

#[tokio::test]
async fn accounts_missing_in_the_dashboard_are_recognised() {
    let (c, _) = server(vec![
        (403, "", "User not registered in the Developer Dashboard"),
        (403, "", r#"{"error":{"status":403,"message":"the user may not be registered."}}"#),
        (403, "", r#"{"error":{"status":403,"message":"Insufficient client scope"}}"#),
    ])
    .await;
    assert_eq!(c.me().await.err(), Some(ApiError::NotRegistered));
    assert_eq!(c.me().await.err(), Some(ApiError::NotRegistered));
    assert!(matches!(c.me().await.err(), Some(ApiError::Forbidden(_))));
}

#[tokio::test]
async fn library_and_playback_requests() {
    let (c, log) = server(vec![(200, "", ""), (204, "", ""), (204, "", "")]).await;
    c.set_saved("spotify:track:x", true).await.unwrap();
    c.play_context("spotify:album:y", Some("spotify:track:x"), Some("dev")).await.unwrap();
    c.pause().await.unwrap();
    let log = log.lock().unwrap();
    assert!(log[0].starts_with("PUT /me/library?uris=spotify%3Atrack%3Ax "), "{}", log[0]);
    assert!(log[1].starts_with("PUT /me/player/play?device_id=dev "), "{}", log[1]);
    assert!(log[1].contains(r#""context_uri":"spotify:album:y""#) && log[1].contains(r#""offset":{"uri":"spotify:track:x"}"#));
    assert!(log[2].starts_with("PUT /me/player/pause "));
}

#[tokio::test]
async fn errors_are_understood() {
    let (c, _) = server(vec![
        (404, "", r#"{"error":{"status":404,"message":"x","reason":"NO_ACTIVE_DEVICE"}}"#),
        (403, "", r#"{"error":{"status":403,"message":"x","reason":"PREMIUM_REQUIRED"}}"#),
        (429, "Retry-After: 3600\r\n", ""),
        (429, "Retry-After: 0\r\n", ""),
        (200, "", r#"{"id":"me","display_name":null}"#),
        (204, "", ""),
    ])
    .await;
    assert_eq!(c.next().await, Err(ApiError::NoDevice));
    assert_eq!(c.next().await, Err(ApiError::PremiumRequired));
    assert_eq!(c.next().await, Err(ApiError::RateLimited(3600)));
    assert_eq!(c.me().await.unwrap().name(), "me");
    assert_eq!(c.playback().await, Ok(None));
}

#[tokio::test]
async fn demo_covers_every_feature() {
    let c = Client::demo();
    for p in c.my_playlists(0).await.unwrap().items {
        assert!(!c.playlist_items(&p.id, 0).await.unwrap().items.is_empty(), "{}", p.name);
    }
    assert_eq!(c.album_tracks("al0", 0).await.unwrap().items.len(), 9);
    assert!(!c.my_shows(0).await.unwrap().items.is_empty());
    assert!(!c.show_episodes("sh1", 0).await.unwrap().items.is_empty());
    assert!(!c.my_episodes(0).await.unwrap().items.is_empty());
    assert!(!c.my_artists().await.unwrap().items.is_empty());
    assert!(!c.recently_played().await.unwrap().items.is_empty());
    let a = c.artist("ar4").await.unwrap();
    assert!(!c.artist_tracks(&a).await.unwrap().is_empty());

    let first = c.search("neon", &["track"], 0).await.unwrap().tracks;
    assert!(first.total > 0 && first.items.len() <= 10);

    // Abspielen, weiter, zurück, Wiederholung
    c.play_context("spotify:album:al4", Some("spotify:track:tr66"), None).await.unwrap();
    let now = || async { c.playback().await.unwrap().unwrap() };
    assert_eq!(now().await.item.unwrap().uri, "spotify:track:tr66");
    c.next().await.unwrap();
    assert_eq!(now().await.item.unwrap().uri, "spotify:track:tr67");
    c.previous().await.unwrap();
    assert_eq!(now().await.item.unwrap().uri, "spotify:track:tr66");
    c.repeat(Repeat::Track).await.unwrap();
    c.seek(100_000).await.unwrap();
    let p = now().await;
    assert!(p.is_playing && p.repeat_state == Repeat::Track && p.progress_ms >= 100_000);

    // Playlist anlegen, füllen, leeren
    let pl = c.create_playlist("Test").await.unwrap();
    c.playlist_add(&pl.id, "spotify:track:tr1").await.unwrap();
    assert_eq!(c.playlist_items(&pl.id, 0).await.unwrap().items.len(), 1);
    c.playlist_remove(&pl.id, "spotify:track:tr1").await.unwrap();
    assert!(c.playlist_items(&pl.id, 0).await.unwrap().items.is_empty());

    // Herz an und aus
    let u = "spotify:track:tr5".to_string();
    c.set_saved(&u, true).await.unwrap();
    assert!(c.contains(std::slice::from_ref(&u)).await.unwrap()[0].1);
    c.set_saved(&u, false).await.unwrap();
    assert!(!c.contains(&[u]).await.unwrap()[0].1);
}
