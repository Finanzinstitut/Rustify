//! Wiederverwendbare Bausteine.

use super::icons::{Ic, Icon};
use crate::{api::Res, memory::Recent, model::*, state::*};
use dioxus::prelude::*;
use std::future::Future;

/// Das Logo: eine Schallplatte als Zahnrad.
#[component]
pub fn Logo(size: u32) -> Element {
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 64 64", role: "img", "aria-label": "Rustify",
            defs {
                linearGradient { id: "lg", x2: "1", y2: "1",
                    stop { offset: "0", stop_color: "var(--a)" }
                    stop { offset: "1", stop_color: "var(--b)" }
                }
            }
            g { fill: "url(#lg)",
                for i in 0..10 {
                    rect { x: "27", y: "1", width: "10", height: "14", rx: "3.5", transform: "rotate({i * 36} 32 32)" }
                }
                circle { cx: "32", cy: "32", r: "25" }
            }
            g { fill: "none", stroke: "#1a1119", stroke_width: "3.6", stroke_linecap: "round",
                path { d: "M16.5 32a15.5 15.5 0 0 1 15.5-15.5" }
                path { d: "M47.5 32A15.5 15.5 0 0 1 32 47.5" }
            }
            circle { cx: "32", cy: "32", r: "6.5", fill: "#1a1119" }
        }
    }
}

#[component]
pub fn Cover(
    images: Vec<Image>,
    size: u32,
    #[props(default)] round: bool,
    #[props(default = Icon::Disc3)] icon: Icon,
    /// ID der Playlist: Fehlt ihr Bild, treten die Cover ihrer Titel an die Stelle.
    #[props(default)]
    playlist: Option<String>,
) -> Element {
    // Doppelte Auflösung für scharfe Displays.
    let urls = rank_images(&images, size * 2);
    rsx! {
        CoverUrl { urls, size, round, icon, playlist }
    }
}

#[component]
pub fn CoverUrl(
    urls: Vec<String>,
    size: u32,
    #[props(default)] round: bool,
    #[props(default = Icon::Disc3)] icon: Icon,
    #[props(default)] playlist: Option<String>,
) -> Element {
    rsx! {
        // Der Schlüssel setzt die Versuche zurück, sobald ein anderes Bild gemeint ist.
        for urls in [urls] {
            CoverImage { key: "{urls:?}", urls, size, round, icon, playlist: playlist.clone() }
        }
    }
}

/// Lädt ein Bild nicht, kommt die nächste Größe dran, danach alles noch zweimal mit Pause.
/// In den Pausen und am Ende steht der Ersatz da, nie eine leere Fläche.
#[component]
fn CoverImage(urls: Vec<String>, size: u32, round: bool, icon: Icon, playlist: Option<String>) -> Element {
    const PAUSES: [u64; 2] = [2, 15];
    let app = use_app();
    let mut tries = use_signal(|| 0usize);
    let mut waiting = use_signal(|| false);
    let count = urls.len();
    let current = (count > 0 && !waiting() && tries() < count * (PAUSES.len() + 1))
        .then(|| (tries(), urls[tries() % count].clone()));
    let missing = current.is_none();
    let id = playlist.clone();
    use_effect(use_reactive!(|missing| {
        if missing && let Some(id) = id.clone() {
            // Unabhängig von dieser Ansicht, das Ergebnis nutzen auch andere.
            dioxus::core::spawn_forever(app.load_playlist_covers(id));
        }
    }));
    let onerror = move |_| {
        let n = tries() + 1;
        tries.set(n);
        if n % count == 0 && let Some(secs) = PAUSES.get(n / count - 1) {
            waiting.set(true);
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(*secs)).await;
                waiting.set(false);
            });
        }
    };
    let spare = playlist.filter(|_| missing).map(|id| app.playlist_covers(&id)).unwrap_or_default();
    let (bare, four) = (missing && spare.is_empty(), spare.len() == 4);
    rsx! {
        div {
            class: "cover",
            class: if round { "rnd" },
            class: if bare { "bare" },
            class: if four { "four" },
            for (n, u) in current {
                img { key: "{n}", src: "{u}", alt: "", loading: "lazy", draggable: "false", referrerpolicy: "no-referrer", onerror }
            }
            if bare {
                Ic { icon, size: (size / 3).max(16) }
            }
            for u in spare {
                img { key: "{u}", src: "{u}", alt: "", draggable: "false", referrerpolicy: "no-referrer" }
            }
        }
    }
}

/// Ein Karteninhalt, unabhängig davon, was dahintersteckt.
#[derive(Clone, PartialEq)]
pub struct CardData {
    pub title: String,
    pub sub: String,
    pub images: Vec<Image>,
    pub uri: String,
    pub round: bool,
    pub icon: Icon,
}

impl From<CardData> for Recent {
    fn from(c: CardData) -> Self {
        let kind = match split_uri(&c.uri).map(|(k, _)| k) {
            Some("album") => "Album",
            Some("playlist") => "Playlist",
            Some("show") => "Podcast",
            // Hier steht die Art schon in der zweiten Zeile.
            _ => "",
        };
        let sub = [kind, c.sub.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        Self { uri: c.uri, title: c.title, sub, images: c.images, round: c.round, track: None }
    }
}

impl From<Album> for CardData {
    fn from(a: Album) -> Self {
        let sub = match a.year() {
            "" => join_artists(&a.artists),
            y => format!("{} · {y}", join_artists(&a.artists)),
        };
        Self { title: a.name, sub, images: a.images, uri: a.uri, round: false, icon: Icon::Disc3 }
    }
}
impl From<Artist> for CardData {
    fn from(a: Artist) -> Self {
        Self { title: a.name, sub: "Künstler".into(), images: a.images, uri: a.uri, round: true, icon: Icon::User }
    }
}
impl From<Playlist> for CardData {
    fn from(p: Playlist) -> Self {
        let sub = match p.total() {
            Some(n) => plural(n, "Titel", "Titel"),
            None => p.owner.name().to_string(),
        };
        Self { title: p.name, sub, images: p.images, uri: p.uri, round: false, icon: Icon::ListMusic }
    }
}
impl From<Show> for CardData {
    fn from(s: Show) -> Self {
        Self { title: s.name, sub: s.publisher, images: s.images, uri: s.uri, round: false, icon: Icon::Podcast }
    }
}

/// Die ID, wenn die Adresse eine Playlist meint.
pub fn playlist_id(uri: &str) -> Option<String> {
    split_uri(uri).filter(|(kind, _)| *kind == "playlist").map(|(_, id)| id.to_string())
}

pub fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[component]
pub fn Card(data: CardData) -> Element {
    let app = use_app();
    let playlist = playlist_id(&data.uri);
    let uri = data.uri.clone();
    let on = app.context_uri.read().as_ref() == Some(&uri) && *app.playing.read();
    rsx! {
        div { class: if data.round { "card artist" } else { "card" },
            button {
                class: "card-main",
                onclick: {
                    let (uri, data) = (uri.clone(), data.clone());
                    move |_| {
                        app.visited(data.clone());
                        if let Some(r) = Route::from_uri(&uri) {
                            app.open(r)
                        }
                    }
                },
                Cover { images: data.images.clone(), size: 180, round: data.round, icon: data.icon, playlist }
                b { "{data.title}" }
                span { "{data.sub}" }
            }
            // Bewusst neben statt auf dem Cover.
            button {
                class: if on { "card-play on" } else { "card-play" },
                "aria-label": if on { "Pause: {data.title}" } else { "Abspielen: {data.title}" },
                onclick: {
                    let data = data.clone();
                    move |_| {
                        app.visited(data.clone());
                        app.play_context(uri.clone())
                    }
                },
                Ic { icon: if on { Icon::Pause } else { Icon::Play }, size: 15 }
            }
        }
    }
}

#[component]
pub fn Shelf(title: String, cards: Vec<CardData>, #[props(default)] more: Option<Route>) -> Element {
    let app = use_app();
    if cards.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "shelf",
            div { class: "sec-head",
                h2 { "{title}" }
                if let Some(r) = more {
                    button { class: "link", onclick: move |_| app.open(r.clone()), "Alle anzeigen" }
                }
            }
            div { class: "shelf-row",
                for (i, c) in cards.into_iter().enumerate() {
                    Card { key: "{i}{c.uri}", data: c }
                }
            }
        }
    }
}

#[component]
pub fn Grid(cards: Vec<CardData>) -> Element {
    rsx! {
        div { class: "grid",
            for (i, c) in cards.into_iter().enumerate() {
                Card { key: "{i}{c.uri}", data: c }
            }
        }
    }
}

#[component]
pub fn Heart(uri: String, #[props(default = 18)] size: u32, #[props(default)] class: String) -> Element {
    let app = use_app();
    let on = app.is_saved(&uri);
    if uri.starts_with("spotify:local") {
        return rsx! {};
    }
    rsx! {
        button {
            class: if on { "icon heart on {class}" } else { "icon heart {class}" },
            "aria-label": "In der Sammlung",
            "aria-pressed": "{on}",
            onclick: move |e| {
                e.stop_propagation();
                app.toggle_saved(uri.clone())
            },
            Ic { icon: Icon::Heart, size, fill: on }
        }
    }
}

/// Künstlernamen als einzelne Links.
#[component]
pub fn ArtistLinks(artists: Vec<Artist>) -> Element {
    let app = use_app();
    let last = artists.len().saturating_sub(1);
    rsx! {
        for (i, a) in artists.into_iter().enumerate() {
            button {
                class: "link plain",
                disabled: a.id.is_empty(),
                onclick: {
                    let id = a.id.clone();
                    move |e: MouseEvent| {
                        e.stop_propagation();
                        app.open(Route::Artist(id.clone()))
                    }
                },
                "{a.name}"
            }
            if i < last { ", " }
        }
    }
}

/// Songliste. `playlist` ist gesetzt, wenn Titel daraus entfernt werden dürfen.
#[component]
pub fn TrackList(
    tracks: Vec<Track>,
    source: Source,
    #[props(default)] numbered: bool,
    #[props(default)] hide_album: bool,
    #[props(default)] playlist: Option<String>,
) -> Element {
    let app = use_app();
    let all = use_memo(use_reactive!(|tracks| tracks));
    use_effect(move || {
        let uris = all.read().iter().map(|t| t.uri.clone()).collect();
        spawn(app.check_saved(uris));
    });
    let now = app.now_uri.read().clone();
    let playing = *app.playing.read();
    let mut overlay = app.overlay;
    rsx! {
        ol { class: if hide_album { "tracks no-album" } else { "tracks" },
            for (i, t) in all.read().iter().cloned().enumerate() {
                li {
                    key: "{i}{t.uri}",
                    class: "track",
                    class: if now.as_ref() == Some(&t.uri) { "now" },
                    class: if !t.playable() { "off" },
                    button {
                        class: "t-play",
                        disabled: !t.playable(),
                        "aria-label": "Abspielen: {t.name}",
                        onclick: {
                            let source = source.clone();
                            let uri = t.uri.clone();
                            move |_| {
                                app.visited(&all.peek()[i]);
                                if app.now_uri.peek().as_ref() == Some(&uri) {
                                    app.toggle()
                                } else {
                                    app.play(source.clone(), &all.peek(), i)
                                }
                            }
                        },
                        if now.as_ref() == Some(&t.uri) && playing {
                            Bars {}
                        } else if numbered {
                            em { "{i + 1}" }
                            Ic { icon: Icon::Play, size: 16 }
                        } else {
                            CoverUrl { urls: t.covers(88), size: 44 }
                        }
                        div { class: "t-text",
                            b { "{t.name}" }
                            span {
                                if t.explicit {
                                    abbr { title: "Expliziter Inhalt", "E" }
                                }
                                "{t.byline()}"
                            }
                        }
                    }
                    if !hide_album {
                        button {
                            class: "t-album link plain",
                            onclick: {
                                let to = t.album.as_ref().map(|a| Route::Album(a.id.clone()))
                                    .or(t.show.as_ref().map(|s| Route::Show(s.id.clone())));
                                move |_| {
                                    if let Some(r) = to.clone() {
                                        app.open(r)
                                    }
                                }
                            },
                            {t.album.as_ref().map(|a| a.name.clone()).or(t.show.as_ref().map(|s| s.name.clone())).unwrap_or_default()}
                        }
                    }
                    Heart { uri: t.uri.clone() }
                    time { "{fmt_ms(t.duration_ms)}" }
                    button {
                        class: "icon",
                        "aria-label": "Weitere Aktionen",
                        onclick: {
                            let t = t.clone();
                            let playlist = playlist.clone();
                            move |_| overlay.set(Overlay::TrackMenu(t.clone(), playlist.clone()))
                        },
                        Ic { icon: Icon::Ellipsis, size: 18 }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Bars() -> Element {
    rsx! {
        div { class: "bars", "aria-label": "Läuft gerade", i {} i {} i {} }
    }
}

#[component]
pub fn EpisodeList(episodes: Vec<Track>, source: Source, #[props(default)] show_name: bool) -> Element {
    let app = use_app();
    let all = use_memo(use_reactive!(|episodes| episodes));
    use_effect(move || {
        let uris = all.read().iter().map(|t| t.uri.clone()).collect();
        spawn(app.check_saved(uris));
    });
    let now = app.now_uri.read().clone();
    let playing = *app.playing.read();
    let mut overlay = app.overlay;
    rsx! {
        div { class: "episodes",
            for (i, t) in all.read().iter().cloned().enumerate() {
                article { key: "{t.uri}", class: "episode glass", class: if now.as_ref() == Some(&t.uri) { "now" },
                    CoverUrl { urls: t.covers(168), size: 84, icon: Icon::Podcast }
                    div { class: "ep-body",
                        h3 { "{t.name}" }
                        span { class: "ep-meta dim",
                            if show_name { "{t.byline()} · " }
                            "{german_date(&t.release_date)}"
                        }
                        p { "{t.description}" }
                        div { class: "ep-foot",
                            button {
                                class: "pill small",
                                disabled: !t.playable(),
                                onclick: {
                                    let source = source.clone();
                                    let uri = t.uri.clone();
                                    move |_| {
                                        app.visited(&all.peek()[i]);
                                        if app.now_uri.peek().as_ref() == Some(&uri) {
                                            app.toggle()
                                        } else {
                                            app.play(source.clone(), &all.peek(), i)
                                        }
                                    }
                                },
                                if now.as_ref() == Some(&t.uri) && playing {
                                    Ic { icon: Icon::Pause, size: 13 }
                                    "Pause"
                                } else {
                                    Ic { icon: Icon::Play, size: 13 }
                                    "{episode_length(&t)}"
                                }
                            }
                            span { class: "grow" }
                            Heart { uri: t.uri.clone() }
                            button {
                                class: "icon",
                                "aria-label": "Weitere Aktionen",
                                onclick: {
                                    let t = t.clone();
                                    move |_| overlay.set(Overlay::TrackMenu(t.clone(), None))
                                },
                                Ic { icon: Icon::Ellipsis, size: 18 }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn episode_length(t: &Track) -> String {
    let min = |ms: u64| ms.div_ceil(60_000);
    match &t.resume_point {
        Some(r) if r.fully_played => "Gehört".into(),
        Some(r) if r.resume_position_ms > 0 => {
            format!("noch {} Min.", min(t.duration_ms.saturating_sub(r.resume_position_ms)))
        }
        _ => format!("{} Min.", min(t.duration_ms)),
    }
}

/// `2026-02-13` → `13. Februar 2026`
pub fn german_date(iso: &str) -> String {
    const M: [&str; 12] = [
        "Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November",
        "Dezember",
    ];
    let mut p = iso.split('-');
    let (Some(y), m, d) = (p.next(), p.next().and_then(|m| m.parse::<usize>().ok()), p.next()) else {
        return iso.into();
    };
    match (m.and_then(|m| M.get(m.wrapping_sub(1))), d) {
        (Some(m), Some(d)) => format!("{}. {m} {y}", d.trim_start_matches('0')),
        (Some(m), None) => format!("{m} {y}"),
        _ => y.into(),
    }
}

#[component]
pub fn Loading(#[props(default = 6)] rows: usize) -> Element {
    rsx! {
        div { class: "skel", role: "status", "aria-label": "Wird geladen",
            for i in 0..rows {
                i { key: "{i}" }
            }
        }
    }
}

#[component]
pub fn Problem(text: String, #[props(default)] onretry: Option<EventHandler<()>>) -> Element {
    rsx! {
        div { class: "empty glass", role: "alert",
            Ic { icon: Icon::CircleAlert, size: 26 }
            p { "{text}" }
            if let Some(retry) = onretry {
                button { class: "pill", onclick: move |_| retry.call(()), "Erneut versuchen" }
            }
        }
    }
}

#[component]
pub fn Empty(icon: Icon, title: String, text: String, children: Element) -> Element {
    rsx! {
        div { class: "empty glass",
            Ic { icon, size: 26 }
            h3 { "{title}" }
            p { "{text}" }
            {children}
        }
    }
}

// ── Nachladbare Listen ─────────────────────────────────────────────────────

pub struct Paged<T: 'static> {
    pub items: Signal<Vec<T>>,
    pub total: Signal<u32>,
    pub more: Signal<bool>,
    pub busy: Signal<bool>,
    pub error: Signal<Option<crate::api::ApiError>>,
    pub load: Callback<()>,
}
impl<T> Clone for Paged<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Paged<T> {}
impl<T> PartialEq for Paged<T> {
    fn eq(&self, o: &Self) -> bool {
        self.items == o.items
    }
}

/// Lädt die erste Seite sofort und weitere mit `load`.
pub fn use_paged<T, F, Fut>(fetch: F) -> Paged<T>
where
    T: 'static,
    F: Fn(u32) -> Fut + 'static,
    Fut: Future<Output = Res<Page<T>>> + 'static,
{
    let app = use_app();
    let mut items = use_signal(Vec::new);
    let mut total = use_signal(|| 0);
    let mut more = use_signal(|| true);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(|| None);
    let mut offset = use_signal(|| 0u32);
    let load = use_callback(move |_: ()| {
        if *busy.peek() || !*more.peek() {
            return;
        }
        busy.set(true);
        error.set(None);
        let next = fetch(*offset.peek());
        spawn(async move {
            match next.await {
                Ok(p) => {
                    *offset.write() += p.fetched;
                    total.set(p.total);
                    more.set(p.more && p.fetched > 0);
                    items.write().extend(p.items);
                }
                Err(e @ crate::api::ApiError::LoggedOut) => app.fail(e),
                Err(e) => error.set(Some(e)),
            }
            busy.set(false);
        });
    });
    use_hook(move || load.call(()));
    Paged { items, total, more, busy, error, load }
}

/// Steht unter einer Liste: lädt nach, sobald es ins Bild kommt.
#[component]
pub fn LoadMore<T: 'static>(list: Paged<T>) -> Element {
    if let Some(e) = list.error.read().as_ref() {
        return rsx! {
            Problem { text: "{e}", onretry: move |_| list.load.call(()) }
        };
    }
    if *list.busy.read() {
        return rsx! {
            Loading { rows: if list.items.read().is_empty() { 7 } else { 2 } }
        };
    }
    if !*list.more.read() {
        return rsx! {};
    }
    let n = list.items.read().len();
    rsx! {
        div { key: "{n}", class: "more",
            onvisible: move |e| {
                if e.data().is_intersecting().unwrap_or(false) {
                    list.load.call(())
                }
            },
            button { class: "pill", onclick: move |_| list.load.call(()), "Mehr laden" }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::german_date("2026-02-03"), "3. Februar 2026");
        assert_eq!(super::german_date("2026-02"), "Februar 2026");
        assert_eq!(super::german_date("1999"), "1999");
        assert_eq!(super::german_date(""), "");
    }
}
