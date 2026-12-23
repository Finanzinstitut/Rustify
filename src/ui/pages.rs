//! Die einzelnen Seiten.

use super::{icons::*, parts::*};
use crate::{
    api::{ApiError, Client, Res},
    config::{Accent, Player},
    model::*,
    state::*,
};
use dioxus::prelude::*;
use std::{future::Future, time::Duration};

/// Lädt etwas einmalig und meldet abgelaufene Anmeldungen zentral.
fn use_fetch<T, F, Fut>(f: F) -> Resource<Res<T>>
where
    T: 'static,
    F: Fn(Client) -> Fut + Copy + 'static,
    Fut: Future<Output = Res<T>> + 'static,
{
    let app = use_app();
    use_resource(move || async move {
        let r = f(app.api()).await;
        if matches!(r, Err(ApiError::LoggedOut)) {
            app.fail(ApiError::LoggedOut);
        }
        r
    })
}

fn cards<T: Clone + Into<CardData>>(v: &[T]) -> Vec<CardData> {
    v.iter().cloned().map(Into::into).collect()
}

// ── Start ──────────────────────────────────────────────────────────────────

fn greeting() -> &'static str {
    // Ortszeit ohne Zusatzbibliothek: Der Webview kennt sie, bis dahin neutral.
    "Hallo"
}

#[component]
pub fn Home() -> Element {
    let app = use_app();
    let recent = use_fetch(|c| async move { c.recently_played().await });
    let tracks = use_fetch(|c| async move { c.top_tracks().await });
    let artists = use_fetch(|c| async move { c.top_artists().await });
    let shows = use_fetch(|c| async move { c.my_shows(0).await });
    let albums = use_fetch(|c| async move { c.my_albums(0).await });
    let mut hello = use_signal(greeting);
    use_future(move || async move {
        if let Ok(h) = document::eval("return new Date().getHours()").await
            && let Some(h) = h.as_u64()
        {
            hello.set(match h {
                5..=10 => "Guten Morgen",
                11..=17 => "Guten Tag",
                18..=22 => "Guten Abend",
                _ => "Gute Nacht",
            });
        }
    });
    let name = app.user.read().as_ref().map(|u| u.name().to_string());
    let recent_tracks: Vec<Track> = match recent.read().as_ref() {
        Some(Ok(p)) => p.items.iter().take(6).cloned().collect(),
        _ => vec![],
    };
    // Schlagen alle Abschnitte fehl, zeigen wir den Grund statt einer leeren Seite.
    let problem = match (tracks.read().as_ref(), recent.read().as_ref()) {
        (Some(Err(e)), Some(Err(_))) => Some(e.to_string()),
        _ => None,
    };
    rsx! {
        h1 {
            "{hello}"
            if let Some(n) = name { ", {n}" }
        }
        if let Some(text) = problem {
            Problem { text }
        }
        div { class: "tiles",
            button { class: "tile glass liked", onclick: move |_| app.open(Route::Liked),
                Ic { icon: Icon::Heart, size: 22, fill: true }
                b { "Lieblingssongs" }
            }
            button { class: "tile glass", onclick: move |_| app.open(Route::SavedEpisodes),
                Ic { icon: Icon::Mic, size: 22 }
                b { "Gemerkte Folgen" }
            }
            button { class: "tile glass", onclick: move |_| app.surprise(),
                Ic { icon: Icon::Dices, size: 22 }
                b { "Überrasch mich" }
            }
            button { class: "tile glass", onclick: move |_| app.open(Route::Stats),
                Ic { icon: Icon::ChartColumn, size: 22 }
                b { "Dein Rückblick" }
            }
            for p in app.playlists.read().iter().take(4).cloned() {
                button { key: "{p.id}", class: "tile glass",
                    onclick: { let id = p.id.clone(); move |_| app.open(Route::Playlist(id.clone())) },
                    Cover { images: p.images.clone(), size: 56, icon: Icon::ListMusic, playlist: p.id.clone() }
                    b { "{p.name}" }
                }
            }
        }
        if !recent_tracks.is_empty() {
            section {
                h2 { "Zuletzt gehört" }
                TrackList { tracks: recent_tracks, source: Source::Tracks }
            }
        }
        match artists.read().as_ref() {
            Some(Ok(p)) => rsx! { Shelf { title: "Deine Künstler", cards: cards(&p.items) } },
            None => rsx! { Loading { rows: 3 } },
            _ => rsx! {},
        }
        if let Some(Ok(p)) = shows.read().as_ref() {
            Shelf { title: "Deine Podcasts", cards: cards(&p.items), more: Route::Library(Tab::Podcasts) }
        }
        if let Some(Ok(p)) = albums.read().as_ref() {
            Shelf { title: "Deine Alben", cards: cards(&p.items[..p.items.len().min(20)]), more: Route::Library(Tab::Albums) }
        }
        if let Some(Ok(p)) = tracks.read().as_ref() {
            if !p.items.is_empty() {
                section {
                    h2 { "Was dich gerade begleitet" }
                    TrackList { tracks: p.items.clone(), source: Source::Tracks, numbered: true }
                }
            }
        }
        Attribution {}
    }
}

#[component]
fn Attribution() -> Element {
    rsx! {
        footer { class: "dim attribution",
            "Musik, Podcasts und Cover stammen von Spotify, Songtexte von LRCLIB. Rustify ist ein unabhängiges Projekt und gehört nicht zu Spotify."
        }
    }
}

// ── Suche ──────────────────────────────────────────────────────────────────

const KINDS: [(&str, &str); 7] = [
    ("", "Alles"),
    ("track", "Songs"),
    ("artist", "Künstler"),
    ("album", "Alben"),
    ("playlist", "Playlists"),
    ("show", "Podcasts"),
    ("episode", "Folgen"),
];

#[component]
pub fn Search() -> Element {
    let app = use_app();
    let mut query = app.query;
    // Das Feld verwaltet seinen Text selbst (`initial_value`). Würden wir ihn bei jedem
    // Tastendruck zurückschreiben, gingen bei schnellem Tippen Buchstaben verloren.
    let mut cleared = use_signal(|| 0u32);
    let mut settled = use_signal(|| query.peek().trim().to_string());
    let mut kind = use_signal(|| "");
    // Erst suchen, wenn kurz nicht mehr getippt wurde.
    let _debounce = use_resource(move || {
        let q = query.read().trim().to_string();
        async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            if *settled.peek() != q {
                settled.set(q);
            }
        }
    });
    let q = settled();
    rsx! {
        div { class: "searchbar glass",
            Ic { icon: Icon::Search, size: 22 }
            // Schlüssel wirken nur in Listen: Ein neuer Wert legt ein leeres Feld an.
            for n in [cleared()] {
                input {
                    key: "{n}",
                    r#type: "text",
                    placeholder: "Songs, Künstler, Alben, Podcasts",
                    "aria-label": "Suche",
                    autocomplete: "off",
                    spellcheck: "false",
                    initial_value: query.peek().clone(),
                    oninput: move |e| query.set(e.value()),
                    onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                }
            }
            if !query.read().is_empty() {
                button { class: "icon", "aria-label": "Suche leeren", onclick: move |_| { query.set(String::new()); kind.set(""); *cleared.write() += 1; }, Ic { icon: Icon::X } }
            }
        }
        if q.is_empty() {
            super::extras::Recents {}
        } else {
            div { class: "chips", role: "group", "aria-label": "Suchbereich",
                for (k, label) in KINDS {
                    button { key: "{k}", class: if kind() == k { "chip on" } else { "chip" }, "aria-pressed": "{kind() == k}",
                        onclick: move |_| kind.set(k), "{label}" }
                }
            }
            if kind().is_empty() {
                SearchAll { key: "{q}", q: q.clone(), onkind: move |k| kind.set(k) }
            } else {
                SearchKind { key: "{kind}{q}", q: q.clone(), kind: kind() }
            }
        }
    }
}

#[component]
fn SearchAll(q: String, onkind: EventHandler<&'static str>) -> Element {
    let app = use_app();
    let query = use_signal(|| q.clone());
    let mut res = use_resource(move || async move {
        app.api().search(&query(), &["track", "artist", "album", "playlist", "show", "episode"], 0).await
    });
    let read = res.read();
    let r = match read.as_ref() {
        None => return rsx! { Loading {} },
        Some(Err(e)) => return rsx! { Problem { text: "{e}", onretry: move |_| res.restart() } },
        Some(Ok(r)) => r,
    };
    let nothing = r.tracks.items.is_empty()
        && r.artists.items.is_empty()
        && r.albums.items.is_empty()
        && r.playlists.items.is_empty()
        && r.shows.items.is_empty()
        && r.episodes.items.is_empty();
    if nothing {
        return rsx! {
            Empty { icon: Icon::Search, title: "Nichts gefunden", text: "Für „{q}“ gibt es keine Treffer. Prüfe die Schreibweise oder suche kürzer." }
        };
    }
    rsx! {
        if !r.tracks.items.is_empty() {
            section {
                div { class: "sec-head",
                    h2 { "Songs" }
                    button { class: "link", onclick: move |_| onkind.call("track"), "Alle Songs" }
                }
                TrackList { tracks: r.tracks.items.iter().take(5).cloned().collect::<Vec<_>>(), source: Source::Tracks }
            }
        }
        Shelf { title: "Künstler", cards: cards(&r.artists.items) }
        Shelf { title: "Alben", cards: cards(&r.albums.items) }
        Shelf { title: "Podcasts", cards: cards(&r.shows.items) }
        if !r.episodes.items.is_empty() {
            section {
                div { class: "sec-head",
                    h2 { "Folgen" }
                    button { class: "link", onclick: move |_| onkind.call("episode"), "Alle Folgen" }
                }
                EpisodeList { episodes: r.episodes.items.iter().take(3).cloned().collect::<Vec<_>>(), source: Source::Tracks, show_name: true }
            }
        }
        Shelf { title: "Playlists", cards: cards(&r.playlists.items) }
    }
}

#[component]
fn SearchKind(q: String, kind: &'static str) -> Element {
    match kind {
        "track" => rsx! { SearchTracks { q } },
        "episode" => rsx! { SearchEpisodes { q } },
        _ => rsx! { SearchCards { q, kind } },
    }
}

#[component]
fn SearchTracks(q: String) -> Element {
    let app = use_app();
    let list = use_paged(move |o| {
        let (c, q) = (app.api(), q.clone());
        async move { Ok(c.search(&q, &["track"], o).await?.tracks) }
    });
    rsx! {
        TrackList { tracks: list.items.read().clone(), source: Source::Tracks }
        LoadMore { list }
    }
}

#[component]
fn SearchEpisodes(q: String) -> Element {
    let app = use_app();
    let list = use_paged(move |o| {
        let (c, q) = (app.api(), q.clone());
        async move { Ok(c.search(&q, &["episode"], o).await?.episodes) }
    });
    rsx! {
        EpisodeList { episodes: list.items.read().clone(), source: Source::Tracks, show_name: true }
        LoadMore { list }
    }
}

fn to_cards<T: Clone + Into<CardData>>(p: Page<T>) -> Page<CardData> {
    Page { items: cards(&p.items), fetched: p.fetched, total: p.total, more: p.more }
}

#[component]
fn SearchCards(q: String, kind: &'static str) -> Element {
    let app = use_app();
    let list = use_paged(move |o| {
        let (c, q) = (app.api(), q.clone());
        async move {
            let r = c.search(&q, &[kind], o).await?;
            Ok(match kind {
                "artist" => to_cards(r.artists),
                "album" => to_cards(r.albums),
                "playlist" => to_cards(r.playlists),
                _ => to_cards(r.shows),
            })
        }
    });
    rsx! {
        Grid { cards: list.items.read().clone() }
        LoadMore { list }
    }
}

// ── Sammlung ───────────────────────────────────────────────────────────────

#[component]
pub fn Library(tab: Tab) -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let tabs = [
        (Tab::Playlists, "Playlists"),
        (Tab::Albums, "Alben"),
        (Tab::Artists, "Künstler"),
        (Tab::Podcasts, "Podcasts"),
    ];
    rsx! {
        div { class: "sec-head",
            h1 { "Sammlung" }
            button { class: "pill", onclick: move |_| overlay.set(Overlay::NewPlaylist(None)), Ic { icon: Icon::Plus, size: 16 } "Neue Playlist" }
        }
        div { class: "chips",
            for (t, label) in tabs {
                button { class: if t == tab { "chip on" } else { "chip" }, "aria-pressed": "{t == tab}",
                    onclick: move |_| app.open(Route::Library(t)), "{label}" }
            }
        }
        match tab {
            Tab::Playlists => rsx! {
                div { class: "tiles",
                    button { class: "tile glass liked", onclick: move |_| app.open(Route::Liked), Ic { icon: Icon::Heart, size: 22, fill: true } b { "Lieblingssongs" } }
                    button { class: "tile glass", onclick: move |_| app.open(Route::SavedEpisodes), Ic { icon: Icon::Mic, size: 22 } b { "Gemerkte Folgen" } }
                    button { class: "tile glass", onclick: move |_| app.open(Route::Moments), Ic { icon: Icon::Bookmark, size: 22 } b { "Gemerkte Stellen" } }
                    button { class: "tile glass", onclick: move |_| app.open(Route::Stats), Ic { icon: Icon::ChartColumn, size: 22 } b { "Dein Rückblick" } }
                }
                Grid { cards: cards(&app.playlists.read()) }
            },
            Tab::Albums => rsx! { LibraryCards { key: "{tab:?}", tab } },
            Tab::Artists => rsx! { LibraryCards { key: "{tab:?}", tab } },
            Tab::Podcasts => rsx! { LibraryCards { key: "{tab:?}", tab } },
        }
    }
}

#[component]
fn LibraryCards(tab: Tab) -> Element {
    let app = use_app();
    let list = use_paged(move |o| {
        let c = app.api();
        async move {
            Ok(match tab {
                Tab::Albums => to_cards(c.my_albums(o).await?),
                Tab::Artists => to_cards(c.my_artists().await?),
                _ => to_cards(c.my_shows(o).await?),
            })
        }
    });
    let done = !*list.busy.read() && !*list.more.read() && list.items.read().is_empty();
    rsx! {
        Grid { cards: list.items.read().clone() }
        if done {
            Empty { icon: Icon::Heart, title: "Hier ist noch Platz", text: "Tippe irgendwo auf das Herz, dann taucht es hier auf.",
                button { class: "pill accent", onclick: move |_| app.open(Route::Search), "Etwas suchen" }
            }
        }
        LoadMore { list }
    }
}

#[component]
pub fn Liked() -> Element {
    let app = use_app();
    let list = use_paged(move |o| {
        let c = app.api();
        async move { c.liked_tracks(o).await }
    });
    let total = *list.total.read();
    let has = !list.items.read().is_empty();
    rsx! {
        div { class: "hero",
            div { class: "hero-cover liked", Ic { icon: Icon::Heart, size: 84, fill: true } }
            div { class: "hero-text",
                span { class: "dim", "Sammlung" }
                h1 { "Lieblingssongs" }
                p { class: "dim", {plural(total, "Song", "Songs")} }
                div { class: "row",
                    button { class: "pill accent big", disabled: !has,
                        onclick: move |_| app.play(Source::Tracks, &list.items.peek(), 0),
                        Ic { icon: Icon::Play, size: 16 } "Abspielen" }
                }
            }
        }
        TrackList { tracks: list.items.read().clone(), source: Source::Tracks }
        LoadMore { list }
    }
}

#[component]
pub fn SavedEpisodes() -> Element {
    let app = use_app();
    let list = use_paged(move |o| {
        let c = app.api();
        async move { c.my_episodes(o).await }
    });
    let done = !*list.busy.read() && list.items.read().is_empty() && list.error.read().is_none();
    rsx! {
        h1 { "Gemerkte Folgen" }
        EpisodeList { episodes: list.items.read().clone(), source: Source::Tracks, show_name: true }
        if done {
            Empty { icon: Icon::Mic, title: "Noch nichts gemerkt", text: "Tippe bei einer Podcast-Folge auf das Herz, um sie für später aufzuheben." }
        }
        LoadMore { list }
    }
}

// ── Detailseiten ───────────────────────────────────────────────────────────

#[component]
fn Hero(
    kind: String,
    title: String,
    images: Vec<Image>,
    uri: String,
    #[props(default)] round: bool,
    #[props(default)] can_save: bool,
    #[props(default = Icon::Disc3)] icon: Icon,
    children: Element,
) -> Element {
    let app = use_app();
    let check = uri.clone();
    use_hook(move || {
        if can_save {
            spawn(app.check_saved(vec![check]));
        }
    });
    let on = app.context_uri.read().as_ref() == Some(&uri) && *app.playing.read();
    let long = title.chars().count() > 26;
    rsx! {
        div { class: "hero",
            div { class: "hero-cover", Cover { images, size: 232, round, icon, playlist: playlist_id(&uri) } }
            div { class: "hero-text",
                span { class: "dim", "{kind}" }
                h1 { class: if long { "long" }, "{title}" }
                {children}
                div { class: "row",
                    button { class: "pill accent big", onclick: { let uri = uri.clone(); move |_| app.play_context(uri.clone()) },
                        Ic { icon: if on { Icon::Pause } else { Icon::Play }, size: 16 }
                        if on { "Pause" } else { "Abspielen" }
                    }
                    if can_save { Heart { uri: uri.clone(), size: 24 } }
                }
            }
        }
    }
}

#[component]
pub fn PlaylistPage(id: String) -> Element {
    let edits = use_app().edits;
    // Nach dem Entfernen eines Titels wird die Seite komplett neu aufgebaut.
    rsx! {
        for id in [id] {
            PlaylistBody { key: "{id}-{edits}", id: id.clone() }
        }
    }
}

#[component]
fn PlaylistBody(id: String) -> Element {
    let app = use_app();
    let pid = use_signal(|| id.clone());
    let mut head = use_fetch(move |c| async move { c.playlist(&pid.peek().clone()).await });
    let list = use_paged(move |o| {
        let c = app.api();
        async move { c.playlist_items(&pid.peek().clone(), o).await }
    });
    let read = head.read();
    let p = match read.as_ref() {
        None => return rsx! { Loading {} },
        Some(Err(e)) => return rsx! { Problem { text: "{e}", onretry: move |_| head.restart() } },
        Some(Ok(p)) => p.clone(),
    };
    let own = app.owns(&p);
    // Bei fremden Playlists gibt Spotify den Inhalt nicht an Apps heraus, Abspielen geht trotzdem.
    let refused = matches!(*list.error.read(), Some(ApiError::Forbidden(_) | ApiError::NotFound));
    let empty = !*list.busy.read() && list.error.read().is_none() && list.items.read().is_empty();
    let count = p.total().or(Some(*list.total.read()).filter(|n| *n > 0));
    rsx! {
        Hero { kind: "Playlist", title: p.name.clone(), images: p.images.clone(), uri: p.uri.clone(), can_save: !own, icon: Icon::ListMusic,
            if !p.description.is_empty() { p { "{plain_text(&p.description)}" } }
            p { class: "dim",
                "{p.owner.name()}"
                if let Some(n) = count { " · {n} Titel" }
            }
        }
        if refused || (empty && !own) {
            Empty { icon: Icon::Info, title: "Titelliste nicht verfügbar",
                text: "Spotify gibt die Titel fremder Playlists nicht an andere Apps weiter. Abspielen kannst du sie trotzdem." }
        } else if empty {
            Empty { icon: Icon::ListMusic, title: "Noch leer", text: "Suche einen Song und füge ihn über das Menü mit den drei Punkten hinzu.",
                button { class: "pill accent", onclick: move |_| app.open(Route::Search), "Songs suchen" }
            }
        } else {
            TrackList { tracks: list.items.read().clone(), source: Source::Context(p.uri.clone()), playlist: own.then(|| id.clone()) }
            LoadMore { list }
        }
    }
}

/// Playlist-Beschreibungen enthalten HTML-Links und -Entitäten.
fn plain_text(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    [("&#x27;", "'"), ("&#39;", "'"), ("&#x2F;", "/"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")]
        .iter()
        .fold(out, |s, (a, b)| s.replace(a, b))
}

#[component]
pub fn AlbumPage(id: String) -> Element {
    let app = use_app();
    let aid = use_signal(|| id);
    let mut head = use_fetch(move |c| async move { c.album(&aid.peek().clone()).await });
    let list = use_paged(move |o| {
        let c = app.api();
        async move { c.album_tracks(&aid.peek().clone(), o).await }
    });
    let read = head.read();
    let a = match read.as_ref() {
        None => return rsx! { Loading {} },
        Some(Err(e)) => return rsx! { Problem { text: "{e}", onretry: move |_| head.restart() } },
        Some(Ok(a)) => a.clone(),
    };
    // Album-Titel kommen ohne Album-Angabe, für Player und Menü ergänzen wir sie.
    let tracks: Vec<Track> =
        list.items.read().iter().cloned().map(|t| Track { album: Some(a.clone()), ..t }).collect();
    rsx! {
        Hero { kind: a.kind(), title: a.name.clone(), images: a.images.clone(), uri: a.uri.clone(), can_save: true,
            p { ArtistLinks { artists: a.artists.clone() } }
            p { class: "dim", {format!("{} · {}", german_date(&a.release_date), plural(a.total_tracks, "Titel", "Titel"))} }
        }
        TrackList { tracks, source: Source::Context(a.uri.clone()), numbered: true, hide_album: true }
        LoadMore { list }
    }
}

#[component]
pub fn ArtistPage(id: String) -> Element {
    let app = use_app();
    let aid = use_signal(|| id);
    let mut data = use_fetch(move |c| async move {
        let a = c.artist(&aid.peek().clone()).await?;
        // Die Songs kommen aus der Suche; klappt das nicht, bleibt der Abschnitt weg.
        let songs = c.artist_tracks(&a).await.unwrap_or_default();
        Ok((a, songs))
    });
    let albums = use_paged(move |o| {
        let c = app.api();
        async move { Ok(to_cards(c.artist_albums(&aid.peek().clone(), o).await?)) }
    });
    let read = data.read();
    let (a, songs) = match read.as_ref() {
        None => return rsx! { Loading {} },
        Some(Err(e)) => return rsx! { Problem { text: "{e}", onretry: move |_| data.restart() } },
        Some(Ok(d)) => d.clone(),
    };
    rsx! {
        Hero { kind: "Künstler", title: a.name.clone(), images: a.images.clone(), uri: a.uri.clone(), round: true, can_save: true, icon: Icon::User,
            if !a.genres.is_empty() { p { class: "dim", {a.genres.iter().take(3).cloned().collect::<Vec<_>>().join(" · ")} } }
        }
        if !songs.is_empty() {
            section {
                h2 { "Songs" }
                TrackList { tracks: songs, source: Source::Tracks, numbered: false }
            }
        }
        section {
            h2 { "Alben und Singles" }
            Grid { cards: albums.items.read().clone() }
            LoadMore { list: albums }
        }
    }
}

#[component]
pub fn ShowPage(id: String) -> Element {
    let app = use_app();
    let sid = use_signal(|| id);
    let mut head = use_fetch(move |c| async move { c.show(&sid.peek().clone()).await });
    let list = use_paged(move |o| {
        let c = app.api();
        async move { c.show_episodes(&sid.peek().clone(), o).await }
    });
    let read = head.read();
    let s = match read.as_ref() {
        None => return rsx! { Loading {} },
        Some(Err(e)) => return rsx! { Problem { text: "{e}", onretry: move |_| head.restart() } },
        Some(Ok(s)) => s.clone(),
    };
    // Wie bei Alben: Folgen kommen ohne Podcast-Angabe.
    let episodes: Vec<Track> =
        list.items.read().iter().cloned().map(|t| Track { show: Some(s.clone()), ..t }).collect();
    rsx! {
        Hero { kind: "Podcast", title: s.name.clone(), images: s.images.clone(), uri: s.uri.clone(), can_save: true, icon: Icon::Podcast,
            p { "{s.publisher}" }
            p { class: "dim clamp", "{s.description}" }
        }
        section {
            h2 { {plural(s.total_episodes, "Folge", "Folgen")} }
            EpisodeList { episodes, source: Source::Context(s.uri.clone()) }
            LoadMore { list }
        }
    }
}

// ── Einstellungen ──────────────────────────────────────────────────────────

#[component]
pub fn SettingsPage() -> Element {
    let app = use_app();
    let s = app.settings.read().clone();
    let demo = app.api().is_demo();
    let engine_on = app.engine.read().is_some();
    let busy = *app.engine_busy.read();
    rsx! {
        h1 { "Einstellungen" }
        div { class: "settings",
            section { class: "glass",
                h2 { "Aussehen" }
                div { class: "set",
                    div { b { "Farbe" } p { "Bestimmt Akzente und die Lichter im Hintergrund." } }
                    div { class: "swatches",
                        for a in Accent::ALL {
                            button { class: if a == s.accent { "swatch on" } else { "swatch" },
                                style: "--x:{a.colors().0};--y:{a.colors().1}",
                                "aria-label": a.name(), "aria-pressed": "{a == s.accent}", title: a.name(),
                                onclick: move |_| app.update_settings(|s| s.accent = a) }
                        }
                    }
                }
                label { class: "set",
                    div { b { "Cover-Licht" } p { "Der Hintergrund nimmt die Farben des laufenden Covers an." } }
                    input { r#type: "checkbox", class: "switch", role: "switch", checked: s.ambient,
                        onchange: move |e| app.update_settings(|s| s.ambient = e.checked()) }
                }
            }
            if !Player::AVAILABLE.is_empty() {
                section { class: "glass",
                    h2 { "Wiedergabe auf diesem Gerät" }
                    label { class: "set",
                        div {
                            b { "Direkt in Rustify abspielen" }
                            p { "Die Musik kommt aus Rustify selbst, ohne die Spotify-App. Braucht Premium." }
                            if demo { p { class: "dim", "In der Demo nicht verfügbar." } }
                            if busy && s.player == Player::Librespot { p { class: "hint", "Warte auf die Freigabe im Browser …" } }
                            else if busy { p { class: "hint", "Wird verbunden …" } }
                            else if engine_on { p { class: "hint", "Bereit" } }
                        }
                        input { r#type: "checkbox", class: "switch", role: "switch", disabled: demo || busy, checked: engine_on || busy,
                            onchange: move |e| if e.checked() { app.enable_engine() } else { app.disable_engine() } }
                    }
                    if Player::AVAILABLE.len() > 1 {
                        div { class: "set",
                            div { b { "Technik" }
                                p {
                                    match s.player {
                                        Player::Web => "Spotify Web-Player: der offizielle Weg. Funktioniert er auf deinem Handy nicht, nimm librespot.",
                                        Player::Librespot => "librespot: frei, aber inoffiziell und von Spotify nicht unterstützt. Fragt einmal im Browser nach.",
                                    }
                                }
                            }
                            div { class: "chips",
                                for (p, label) in [(Player::Web, "Web-Player"), (Player::Librespot, "librespot")] {
                                    button { class: if p == s.player { "chip on" } else { "chip" }, "aria-pressed": "{p == s.player}", disabled: busy,
                                        onclick: move |_| app.choose_player(p), "{label}" }
                                }
                            }
                        }
                    } else if s.player == Player::Librespot {
                        div { class: "set",
                            p { "Dafür nutzt Rustify die freie, inoffizielle Bibliothek librespot. Beim ersten Mal fragt Spotify im Browser noch einmal nach." }
                        }
                    }
                    if s.player == Player::Librespot {
                        div { class: "set",
                            div { b { "Klangqualität" } p { "Gilt ab dem nächsten Einschalten." } }
                            div { class: "chips",
                                for q in [96u16, 160, 320] {
                                    button { class: if q == s.bitrate { "chip on" } else { "chip" }, "aria-pressed": "{q == s.bitrate}",
                                        onclick: move |_| app.update_settings(|s| s.bitrate = q), "{q} kbit/s" }
                                }
                            }
                        }
                    }
                }
            }
            section { class: "glass",
                h2 { "Konto" }
                div { class: "set",
                    div {
                        b { {app.user.read().as_ref().map(|u| u.name().to_string()).unwrap_or_else(|| "Angemeldet".into())} }
                        p { if demo { "Du siehst erfundene Beispielinhalte ohne Ton." } else { "Abmelden löscht alle Anmeldedaten von diesem Gerät." } }
                    }
                    button { class: "pill", onclick: move |_| app.logout(), Ic { icon: Icon::LogOut, size: 16 } if demo { "Demo beenden" } else { "Abmelden" } }
                }
            }
            section { class: "glass",
                h2 { "Tastenkürzel" }
                dl { class: "keys",
                    dt { "Strg + Leertaste" } dd { "Abspielen oder pausieren" }
                    dt { "Strg + Pfeil rechts / links" } dd { "Nächster oder vorheriger Titel" }
                    dt { "Strg + K" } dd { "Suchen" }
                    dt { "Strg + L" } dd { "Songtext" }
                    dt { "Alt + Pfeil links" } dd { "Eine Seite zurück" }
                    dt { "Esc" } dd { "Fenster schließen" }
                }
            }
        }
        Attribution {}
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn strips_html() {
        assert_eq!(super::plain_text("Mit <a href=x>Mira</a> &amp; Co. it&#x27;s"), "Mit Mira & Co. it's");
    }
}
