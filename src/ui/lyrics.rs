//! Songtext, bei dem jeder Buchstabe aufleuchtet, sobald er gesungen wird.

use super::{icons::*, parts::*, player};
use crate::{
    api::http_client,
    lyrics::{self, Line, Lyrics},
    state::*,
};
use dioxus::{html::ScrollToOptions, prelude::*};
use std::time::Duration;

#[component]
pub fn LyricsView() -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let item = use_memo(move || app.player.read().as_ref()?.item.clone());
    // Nur bei einem neuen Titel laden, nicht bei jeder Player-Meldung.
    let uri = app.now_uri;
    let mut data = use_resource(move || async move {
        uri.read();
        let t = item.peek().clone().filter(|t| !t.is_episode());
        match t {
            None => Ok(Lyrics::Missing),
            Some(t) if app.api().is_demo() => Ok(lyrics::demo(&t)),
            Some(t) => lyrics::fetch(&http_client(), &t).await,
        }
    });
    let Some(t) = item() else {
        return rsx! {};
    };
    let episode = t.is_episode();
    rsx! {
        div { class: "full lyrics", role: "dialog", "aria-modal": "true", "aria-label": "Songtext", tabindex: "-1",
            onmounted: move |e| async move {
                let _ = e.set_focus(true).await;
            },
            aside { class: "ly-side",
                button { class: "round glass", "aria-label": "Songtext schließen", onclick: move |_| overlay.set(Overlay::None),
                    Ic { icon: Icon::ChevronDown }
                }
                CoverUrl { urls: t.covers(640), size: 300 }
                div { class: "ly-title",
                    h2 { "{t.name}" }
                    p { class: "dim", "{t.byline()}" }
                }
                div { class: "ly-controls",
                    player::Seek { duration: t.duration_ms }
                    player::Transport {}
                }
            }
            match data.read().as_ref() {
                None => rsx! { div { class: "ly-info", Loading { rows: 5 } } },
                Some(Err(e)) => rsx! { div { class: "ly-info", Problem { text: "{e}", onretry: move |_| data.restart() } } },
                Some(Ok(Lyrics::Synced(lines))) => rsx! { Synced { key: "{t.uri}", lines: lines.clone() } },
                Some(Ok(Lyrics::Plain(text))) => rsx! {
                    div { class: "ly-scroll plain",
                        p { class: "dim", "Für diesen Titel gibt es nur den Text, ohne Zeiten zum Mitlaufen." }
                        p { class: "ly-plain", "{text}" }
                        Source {}
                    }
                },
                Some(Ok(Lyrics::Instrumental)) => rsx! {
                    div { class: "ly-info", Empty { icon: Icon::Headphones, title: "Instrumental", text: "Hier singt niemand. Einfach zuhören." } }
                },
                Some(Ok(Lyrics::Missing)) => rsx! {
                    div { class: "ly-info",
                        if episode {
                            Empty { icon: Icon::Mic, title: "Kein Text für Podcasts", text: "Spotify stellt anderen Apps keine Mitschriften von Folgen bereit." }
                        } else {
                            Empty { icon: Icon::Mic, title: "Kein Songtext gefunden", text: "Zu diesem Titel hat noch niemand einen Text bei LRCLIB hinterlegt." }
                        }
                    }
                },
            }
        }
    }
}

#[component]
fn Source() -> Element {
    rsx! {
        p { class: "dim ly-source", "Songtext von LRCLIB, von Hörern beigetragen" }
    }
}

#[component]
fn Synced(lines: Vec<Line>) -> Element {
    let app = use_app();
    let lines = use_signal(|| lines);
    let mut active = use_signal(|| lyrics::active_line(&lines.peek(), app.position()));
    use_future(move || async move {
        loop {
            let now = lyrics::active_line(&lines.peek(), app.position());
            if now != *active.peek() {
                active.set(now);
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    });
    // Welche Zeile zuletzt ins Blickfeld geholt wurde. So stört das Nachführen nicht,
    // wenn jemand innerhalb einer Zeile selbst scrollt.
    let centered = use_signal(|| None::<usize>);
    rsx! {
        div { class: "ly-scroll",
            for (i, l) in lines.read().iter().cloned().enumerate() {
                if active() == Some(i) {
                    Singing { key: "a{i}", line: l, index: i, centered }
                } else {
                    button {
                        key: "{i}",
                        class: if active().is_some_and(|a| i < a) { "ly-line done" } else { "ly-line" },
                        onclick: move |_| app.seek(l.start),
                        if l.text.trim().is_empty() { "♪" } else { "{l.text}" }
                    }
                }
            }
            Source {}
        }
    }
}

/// Die aktuelle Zeile. Rust berechnet für jeden Buchstaben Beginn und Dauer, das
/// Aufleuchten selbst übernimmt eine CSS-Animation und bleibt dadurch flüssig.
#[component]
fn Singing(line: Line, index: usize, centered: Signal<Option<usize>>) -> Element {
    let app = use_app();
    // Nach jedem Abgleich mit dem Player (auch Spulen und Pause) neu ausrichten.
    let synced = *app.synced.read();
    let version = use_memo(use_reactive!(|synced| {
        let _ = synced;
        app.position()
    }));
    let pos = version();
    let playing = *app.playing.read();
    if line.text.trim().is_empty() {
        return rsx! {
            div { class: "ly-line on", onmounted: move |e| center(e, index, centered), Bars {} }
        };
    }
    // Buchstaben wortweise bündeln, damit nie mitten im Wort umbrochen wird.
    let mut words: Vec<Vec<(char, i64, u64)>> = vec![vec![]];
    for (c, (start, len)) in line.text.chars().zip(line.char_times()) {
        words.last_mut().unwrap().push((c, start as i64 - pos as i64, len.max(90)));
        if c.is_whitespace() {
            words.push(vec![]);
        }
    }
    rsx! {
        div {
            class: if playing { "ly-line on" } else { "ly-line on paused" },
            "aria-label": "{line.text}",
            onmounted: move |e| center(e, index, centered),
            for (w, letters) in words.into_iter().enumerate() {
                span { key: "{w}-{pos}", class: "ly-word", "aria-hidden": "true",
                    for (i, (c, delay, len)) in letters.into_iter().enumerate() {
                        i { key: "{i}", style: "animation-delay:{delay}ms;animation-duration:{len}ms", "{c}" }
                    }
                }
            }
        }
    }
}

async fn center(e: Event<MountedData>, index: usize, mut centered: Signal<Option<usize>>) {
    if *centered.peek() == Some(index) {
        return;
    }
    let behavior = if centered.peek().is_none() { ScrollBehavior::Instant } else { ScrollBehavior::Smooth };
    centered.set(Some(index));
    let _ = e
        .scroll_to_with_options(ScrollToOptions {
            behavior,
            vertical: ScrollLogicalPosition::Start,
            horizontal: ScrollLogicalPosition::Nearest,
        })
        .await;
}
