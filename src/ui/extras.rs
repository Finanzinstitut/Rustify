//! Oberfläche zu `crate::extras`: Verlauf, Sleep-Timer, Schleife, gemerkte Stellen, Rückblick.

use super::{icons::*, parts::*};
use crate::{
    extras::{Cut, Sleep},
    memory::{Heard, Moment, Recent},
    model::*,
    state::*,
};
use dioxus::prelude::*;
use std::time::Duration;

// ── Suchverlauf ────────────────────────────────────────────────────────────

/// Zuletzt in der Suche angetippt.
#[component]
pub fn Recents() -> Element {
    let app = use_app();
    let list = app.memory.read().recent.clone();
    if list.is_empty() {
        return rsx! {
            Empty { icon: Icon::Sparkles, title: "Der ganze Katalog, ein Feld",
                text: "Tippe einen Titel, Namen oder ein Thema ein. Was du dann antippst, findest du später hier wieder." }
        };
    }
    rsx! {
        section {
            div { class: "sec-head",
                h2 { "Zuletzt angetippt" }
                button { class: "link", onclick: move |_| app.forget_all(), "Verlauf löschen" }
            }
            ul { class: "recents",
                for r in list {
                    RecentRow { key: "{r.uri}", r }
                }
            }
        }
    }
}

#[component]
fn RecentRow(r: Recent) -> Element {
    let app = use_app();
    let now = app.now_uri.read().as_ref() == Some(&r.uri);
    let icon = if r.round { Icon::User } else { Icon::Disc3 };
    let uri = r.uri.clone();
    let open = {
        let r = r.clone();
        move |_| {
            app.visited(r.clone());
            match &r.track {
                Some(_) if app.now_uri.peek().as_ref() == Some(&r.uri) => app.toggle(),
                Some(t) => app.play(Source::Tracks, std::slice::from_ref(t), 0),
                None => {
                    if let Some(to) = Route::from_uri(&r.uri) {
                        app.open(to)
                    }
                }
            }
        }
    };
    rsx! {
        li { class: "recent", class: if now { "now" },
            button { class: "t-play", onclick: open,
                if let Some(t) = &r.track {
                    CoverUrl { urls: t.covers(88), size: 44 }
                } else {
                    Cover { images: r.images.clone(), size: 44, round: r.round, icon, playlist: playlist_id(&r.uri) }
                }
                div { class: "t-text",
                    b { "{r.title}" }
                    span { "{r.sub}" }
                }
            }
            button { class: "icon", "aria-label": "Aus dem Verlauf entfernen: {r.title}", onclick: move |_| app.forget(&uri),
                Ic { icon: Icon::X, size: 18 }
            }
        }
    }
}

// ── Werkzeuge im Player ────────────────────────────────────────────────────

/// Zeigt die Restzeit des Sleep-Timers, jede Sekunde neu.
fn use_sleep_left() -> Signal<Option<u64>> {
    let app = use_app();
    let mut left = use_signal(|| app.sleep_left());
    use_effect(move || {
        app.sleep.read();
        left.set(app.sleep_left());
    });
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let now = app.sleep_left();
            if now.map(|l| l / 1000) != (*left.peek()).map(|l| l / 1000) {
                left.set(now);
            }
        }
    });
    left
}

#[component]
pub fn Tools(track: Track) -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let left = use_sleep_left();
    let sleep = *app.sleep.read();
    let cut = app.cut.read().clone().filter(|c| c.uri == track.uri);
    let (cut_on, cut_label) = match &cut {
        None => (false, "Schleife"),
        Some(Cut { to: None, .. }) => (true, "Ende setzen"),
        Some(_) => (true, "Schleife aus"),
    };
    let moments = app.memory.read().moments_in(&track.uri);
    rsx! {
        div { class: "tools",
            button { class: if sleep.is_some() { "tool on" } else { "tool" }, onclick: move |_| overlay.set(Overlay::Sleep),
                Ic { icon: Icon::Moon }
                span {
                    match (sleep, left()) {
                        (Some(Sleep::At(_)), Some(l)) => fmt_ms(l),
                        (Some(Sleep::TrackEnd), _) => "Am Ende".into(),
                        _ => "Sleep-Timer".to_string(),
                    }
                }
            }
            button { class: "tool", onclick: move |_| app.mark_moment(),
                Ic { icon: Icon::BookmarkPlus }
                span { "Stelle merken" }
            }
            button { class: if cut_on { "tool on" } else { "tool" }, "aria-pressed": "{cut_on}", onclick: move |_| app.cut(),
                Ic { icon: Icon::Iterate }
                span { "{cut_label}" }
            }
        }
        if !moments.is_empty() {
            div { class: "marks", role: "group", "aria-label": "Gemerkte Stellen",
                for m in moments {
                    span { key: "{m.at}", class: "chip mark",
                        button { "aria-label": "Zur Stelle {fmt_ms(m.at)}", onclick: { let m = m.clone(); move |_| app.play_moment(&m) },
                            Ic { icon: Icon::Bookmark, size: 14 }
                            "{fmt_ms(m.at)}"
                        }
                        button { "aria-label": "Stelle {fmt_ms(m.at)} löschen", onclick: { let m = m.clone(); move |_| app.drop_moment(&m) },
                            Ic { icon: Icon::X, size: 14 }
                        }
                    }
                }
            }
        }
    }
}

/// Zeigt den Abschnitt der Schleife auf dem Zeitbalken.
#[component]
pub fn CutMark(duration: u64) -> Element {
    let app = use_app();
    let cut = app.cut.read().clone().filter(|c| app.now_uri.read().as_ref() == Some(&c.uri));
    let Some(c) = cut.filter(|_| duration > 0) else { return rsx! {} };
    let part = |ms: u64| ms as f64 * 100.0 / duration as f64;
    let width = c.to.map_or(0.0, |to| part(to - c.from));
    rsx! {
        i { class: "cut", "aria-hidden": "true", style: "left:{part(c.from):.2}%;width:max(4px,{width:.2}%)" }
    }
}

// ── Sleep-Timer ────────────────────────────────────────────────────────────

#[component]
pub fn SleepTimer() -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let left = use_sleep_left();
    let sleep = *app.sleep.read();
    let mut minutes = use_signal(|| 30u64);
    let episode = app.now_uri.read().as_ref().is_some_and(|u| u.starts_with("spotify:episode:"));
    let mut start = move |m: u64| {
        app.sleep_in(m);
        overlay.set(Overlay::None);
    };
    rsx! {
        if let Some(s) = sleep {
            div { class: "sleep-now",
                Ic { icon: Icon::Moon, size: 30 }
                match (s, left()) {
                    (Sleep::At(_), Some(l)) => rsx! { time { "{fmt_ms(l)}" } },
                    _ => rsx! { p { if episode { "Am Ende dieser Folge" } else { "Am Ende dieses Titels" } } },
                }
                div { class: "row center",
                    if matches!(s, Sleep::At(_)) {
                        button { class: "pill", onclick: move |_| app.sleep_longer(5), Ic { icon: Icon::Plus, size: 16 } "5 Minuten" }
                    }
                    button { class: "pill", onclick: move |_| app.set_sleep(None), "Ausschalten" }
                }
            }
        }
        p { class: "dim", "Die Musik wird am Ende langsam leiser und hält dann an." }
        div { class: "sleep-grid",
            for m in [5u64, 10, 15, 30, 45, 60] {
                button { class: "pill", onclick: move |_| start(m), "{m} Min." }
            }
        }
        button { class: "pill wide", onclick: move |_| { app.set_sleep(Some(Sleep::TrackEnd)); overlay.set(Overlay::None) },
            if episode { "Am Ende der Folge" } else { "Am Ende des Titels" }
        }
        div { class: "sleep-own",
            input { r#type: "range", min: "1", max: "180", value: "{minutes}", "aria-label": "Eigene Dauer in Minuten",
                style: "--p:{(minutes() - 1) as f64 * 100.0 / 179.0:.1}%",
                onkeydown: move |e| e.stop_propagation(),
                oninput: move |e| if let Ok(m) = e.value().parse() { minutes.set(m) },
            }
            button { class: "pill accent", onclick: move |_| start(minutes()), "{minutes} Min. starten" }
        }
    }
}

// ── Gemerkte Stellen ───────────────────────────────────────────────────────

#[component]
pub fn Moments() -> Element {
    let app = use_app();
    let list: Vec<Moment> = app.memory.read().moments.clone();
    rsx! {
        h1 { "Gemerkte Stellen" }
        if list.is_empty() {
            Empty { icon: Icon::Bookmark, title: "Noch keine Stelle gemerkt",
                text: "Der eine Refrain, das Solo, der Satz aus dem Podcast: Tippe im Player auf „Stelle merken“, dann springst du von hier direkt dorthin." }
        } else {
            ul { class: "recents",
                for m in list {
                    li { key: "{m.track.uri}{m.at}", class: "recent",
                        button { class: "t-play", onclick: { let m = m.clone(); move |_| app.play_moment(&m) },
                            CoverUrl { urls: m.track.covers(88), size: 44 }
                            div { class: "t-text",
                                b { "{m.track.name}" }
                                span { "{m.track.byline()}" }
                            }
                        }
                        span { class: "chip", Ic { icon: Icon::Bookmark, size: 14 } "{fmt_ms(m.at)}" }
                        button { class: "icon", "aria-label": "Stelle löschen: {m.track.name}, {fmt_ms(m.at)}",
                            onclick: { let m = m.clone(); move |_| app.drop_moment(&m) },
                            Ic { icon: Icon::X, size: 18 }
                        }
                    }
                }
            }
        }
    }
}

// ── Rückblick ──────────────────────────────────────────────────────────────

fn listened(ms: u64) -> String {
    match ms / 60_000 {
        m if m < 60 => format!("{m} Min."),
        m => format!("{} Std. {} Min.", m / 60, m % 60),
    }
}

#[component]
pub fn Stats() -> Element {
    let app = use_app();
    let today = app.today();
    let stats = app.stats.read();
    let week = stats.week(today);
    let top: Vec<Heard> = stats.top_tracks(10);
    let artists = stats.top_artists(5);
    let streak = stats.streak(today);
    let total: u64 = week.iter().sum();
    let most = week.iter().copied().max().unwrap_or(0).max(1);
    // Tag 0 war ein Donnerstag.
    let name = |i: usize| ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"][(today - 6 + i as i64 + 3).rem_euclid(7) as usize];
    let lead = artists.first().map_or(1, |a| a.1.max(1));
    let tracks: Vec<Track> = top.iter().map(|h| h.track.clone()).collect();
    rsx! {
        div {
            h1 { "Dein Rückblick" }
            p { class: "dim", "Jederzeit, nicht nur im Dezember. Gezählt wird, was läuft, solange Rustify offen ist. Die Zahlen bleiben auf diesem Gerät." }
        }
        div { class: "facts",
            div { class: "fact glass", b { "{listened(week[6])}" } span { "heute" } }
            div { class: "fact glass", b { "{listened(total)}" } span { "letzte 7 Tage" } }
            div { class: "fact glass", b { "{plural(streak, \"Tag\", \"Tage\")}" } span { "in Folge gehört" } }
        }
        section { class: "week glass", "aria-label": "Gehörte Zeit pro Tag",
            for (i, ms) in week.into_iter().enumerate() {
                div { key: "{i}", class: if i == 6 { "day today" } else { "day" }, title: "{listened(ms)}",
                    div { class: "bar", i { style: "height:{ms * 100 / most}%" } }
                    span { {name(i)} }
                }
            }
        }
        if top.is_empty() {
            Empty { icon: Icon::ChartColumn, title: "Hier wächst bald etwas", text: "Hör ein paar Songs, dann stehen hier deine meistgehörten Titel und Künstler." }
        } else {
            section {
                h2 { "Deine Künstler" }
                ol { class: "ranks",
                    for (i, (artist, ms)) in artists.into_iter().enumerate() {
                        li { key: "{artist}",
                            i { style: "width:{ms * 100 / lead}%" }
                            em { "{i + 1}" }
                            b { "{artist}" }
                            span { "{listened(ms)}" }
                        }
                    }
                }
            }
            section {
                h2 { "Am meisten gehört" }
                TrackList { tracks, source: Source::Tracks, numbered: true, hide_album: true }
            }
        }
    }
}
