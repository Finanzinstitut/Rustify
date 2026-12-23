//! Alles, was sich über die Seite legt: Vollbild-Player, Geräte, Titelaktionen, Playlists.

use super::{icons::*, parts::*, player};
use crate::{config::Player, model::*, state::*};
use dioxus::prelude::*;

#[component]
pub fn Overlays() -> Element {
    let app = use_app();
    // Beim Schließen bleibt der Inhalt stehen, bis er aus dem Bild gefahren ist.
    let mut shown = use_signal(Overlay::default);
    use_effect(move || {
        let next = app.overlay.read().clone();
        if next != Overlay::None {
            shown.set(next);
        } else if *shown.peek() != Overlay::None {
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(230)).await;
                if *app.overlay.peek() == Overlay::None {
                    shown.set(Overlay::None);
                }
            });
        }
    });
    let closing = *app.overlay.read() == Overlay::None;
    let content = match shown.read().clone() {
        Overlay::None => rsx! {},
        Overlay::NowPlaying => rsx! { FullPlayer {} },
        Overlay::Lyrics => rsx! { super::lyrics::LyricsView {} },
        Overlay::Devices => rsx! { Sheet { title: "Wo soll es laufen?", Devices {} } },
        Overlay::Sleep => rsx! { Sheet { title: "Sleep-Timer", super::extras::SleepTimer {} } },
        Overlay::TrackMenu(track, playlist) => rsx! {
            Sheet { title: track.name.clone(), TrackMenu { track, playlist } }
        },
        Overlay::AddToPlaylist(track) => rsx! { Sheet { title: "Zu Playlist hinzufügen", AddTo { track } } },
        Overlay::NewPlaylist(track) => rsx! { Sheet { title: "Neue Playlist", focus: false, NewPlaylist { track } } },
    };
    rsx! {
        div { class: if closing { "over closing" } else { "over" }, {content} }
    }
}

#[component]
fn Sheet(title: String, #[props(default = true)] focus: bool, children: Element) -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    rsx! {
        div { class: "scrim", onclick: move |_| overlay.set(Overlay::None),
            div { class: "sheet glass", role: "dialog", "aria-modal": "true", "aria-label": "{title}",
                tabindex: "-1",
                onmounted: move |e| async move {
                    if focus {
                        let _ = e.set_focus(true).await;
                    }
                },
                onclick: move |e| e.stop_propagation(),
                header {
                    h2 { "{title}" }
                    button { class: "icon", "aria-label": "Schließen", onclick: move |_| overlay.set(Overlay::None), Ic { icon: Icon::X } }
                }
                {children}
            }
        }
    }
}

#[component]
fn FullPlayer() -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    rsx! {
        div { class: "full", role: "dialog", "aria-modal": "true", "aria-label": "Player", tabindex: "-1",
            onmounted: move |e| async move {
                let _ = e.set_focus(true).await;
            },
            button { class: "round glass full-close", "aria-label": "Player schließen", onclick: move |_| overlay.set(Overlay::None),
                Ic { icon: Icon::ChevronDown }
            }
            player::NowPanel {}
        }
    }
}

#[component]
fn Devices() -> Element {
    let app = use_app();
    let mut list = use_resource(move || async move { app.api().devices().await });
    let demo = app.api().is_demo();
    let engine_on = app.engine.read().is_some();
    let busy = *app.engine_busy.read();
    rsx! {
        match list.read().as_ref() {
            None => rsx! { Loading { rows: 2 } },
            Some(Err(e)) => rsx! { Problem { text: "{e}", onretry: move |_| list.restart() } },
            Some(Ok(d)) if d.is_empty() => rsx! {
                p { class: "dim pad",
                    "Spotify sieht gerade kein Gerät. Öffne die Spotify-App auf dem Handy, PC oder Lautsprecher, "
                    "spiel dort kurz etwas ab und aktualisiere dann die Liste."
                }
            },
            Some(Ok(d)) => rsx! {
                ul { class: "menu",
                    for d in d.iter().cloned() {
                        li { key: "{d.id}",
                            button { class: if d.is_active { "on" } else { "" }, disabled: d.is_restricted,
                                onclick: { let d = d.clone(); move |_| app.transfer(d.clone()) },
                                Ic { icon: player::device_icon(&d.kind) }
                                span { "{d.name}" }
                                if d.is_active { Ic { icon: Icon::Check, size: 18 } }
                            }
                        }
                    }
                }
            },
        }
        div { class: "row pad",
            button { class: "pill", onclick: move |_| list.restart(), Ic { icon: Icon::RefreshCw, size: 15 } "Aktualisieren" }
            if !demo {
                button { class: "pill", onclick: move |_| app.open_browser("https://open.spotify.com/"),
                    Ic { icon: Icon::ExternalLink, size: 15 } "Spotify öffnen" }
            }
            if !Player::AVAILABLE.is_empty() && !demo && !engine_on {
                button { class: "pill accent", disabled: busy, onclick: move |_| app.enable_engine(),
                    Ic { icon: Icon::Headphones, size: 15 }
                    if busy { "Warte auf Freigabe …" } else { "Hier abspielen" }
                }
            }
        }
    }
}

#[component]
fn TrackMenu(track: Track, playlist: Option<String>) -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let t = track;
    let close = move || {
        let mut o = overlay;
        o.set(Overlay::None)
    };
    let web = split_uri(&t.uri).map(|(k, id)| format!("https://open.spotify.com/{k}/{id}"));
    rsx! {
        div { class: "menu-head",
            CoverUrl { urls: t.covers(112), size: 56 }
            span { class: "dim", "{t.byline()}" }
        }
        ul { class: "menu",
            li { button {
                onclick: { let t = t.clone(); move |_| { app.enqueue(&t); close() } },
                Ic { icon: Icon::ListPlus } span { "In die Warteschlange" }
            } }
            li { button {
                onclick: { let t = t.clone(); move |_| overlay.set(Overlay::AddToPlaylist(t.clone())) },
                Ic { icon: Icon::Plus } span { "Zu Playlist hinzufügen" }
            } }
            if let Some(a) = t.album.clone().filter(|a| !a.id.is_empty()) {
                li { button { onclick: move |_| app.open(Route::Album(a.id.clone())),
                    Ic { icon: Icon::Disc3 } span { "Zum Album" }
                } }
            }
            if let Some(s) = t.show.clone() {
                li { button { onclick: move |_| app.open(Route::Show(s.id.clone())),
                    Ic { icon: Icon::Podcast } span { "Zum Podcast" }
                } }
            }
            for a in t.artists.iter().filter(|a| !a.id.is_empty()).cloned() {
                li { key: "{a.id}", button { onclick: move |_| app.open(Route::Artist(a.id.clone())),
                    Ic { icon: Icon::User } span { "Zu {a.name}" }
                } }
            }
            if let Some(url) = web.filter(|_| !app.api().is_demo()) {
                li { button { onclick: move |_| { app.open_browser(&url); close() },
                    Ic { icon: Icon::ExternalLink } span { "In Spotify öffnen" }
                } }
            }
            if let Some(id) = playlist {
                li { button { class: "danger",
                    onclick: {
                        let uri = t.uri.clone();
                        move |_| {
                            let (id, uri) = (id.clone(), uri.clone());
                            close();
                            app.remove_from_playlist(id, uri)
                        }
                    },
                    Ic { icon: Icon::Trash2 } span { "Aus dieser Playlist entfernen" }
                } }
            }
        }
    }
}

#[component]
fn AddTo(track: Track) -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let own: Vec<Playlist> =
        app.playlists.read().iter().filter(|p| app.owns(p) || p.collaborative).cloned().collect();
    rsx! {
        ul { class: "menu",
            li { button { onclick: { let t = track.clone(); move |_| overlay.set(Overlay::NewPlaylist(Some(t.clone()))) },
                Ic { icon: Icon::Plus } span { "Neue Playlist" }
            } }
            for p in own {
                li { key: "{p.id}",
                    button {
                        onclick: {
                            let (p, t) = (p.clone(), track.clone());
                            move |_| app.add_to_playlist(p.id.clone(), p.name.clone(), t.clone())
                        },
                        Cover { images: p.images.clone(), size: 36, icon: Icon::ListMusic, playlist: p.id.clone() }
                        span { "{p.name}" }
                    }
                }
            }
        }
    }
}

#[component]
fn NewPlaylist(track: Option<Track>) -> Element {
    let app = use_app();
    let mut name = use_signal(String::new);
    rsx! {
        form { class: "row pad",
            onsubmit: move |e| {
                e.prevent_default();
                let n = name.peek().trim().to_string();
                if !n.is_empty() {
                    app.create_playlist(n, track.clone())
                }
            },
            input { class: "field", r#type: "text", maxlength: "100", placeholder: "Name der Playlist", "aria-label": "Name der Playlist",
                oninput: move |e| name.set(e.value()),
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            }
            button { class: "pill accent", r#type: "submit", disabled: name.read().trim().is_empty(), "Anlegen" }
        }
    }
}
