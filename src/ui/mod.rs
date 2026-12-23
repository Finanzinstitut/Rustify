//! Oberfläche.

mod extras;
pub mod icons;
mod login;
mod lyrics;
mod overlays;
mod pages;
mod parts;
mod player;

use crate::state::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use dioxus::prelude::*;
use icons::{Ic, Icon};
use parts::*;
use std::sync::LazyLock;

/// Stylesheet mit eingebetteten Schriften, damit die App ohne Zusatzdateien läuft.
static CSS: LazyLock<String> = LazyLock::new(|| {
    let mut css = String::new();
    let latin = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+2000-206F,U+20AC,U+2122";
    let ext = "U+0100-02BA,U+1E00-1E9F,U+1EF2-1EFF,U+20A0-20AB,U+20AD-20C0";
    macro_rules! font {
        ($name:literal, $file:literal, $range:expr, $w:literal) => {
            css += &format!(
                "@font-face{{font-family:'{}';font-weight:{};font-display:block;unicode-range:{};src:url(data:font/woff2;base64,{}) format('woff2')}}",
                $name, $w, $range,
                STANDARD.encode(include_bytes!(concat!("../../assets/fonts/", $file)))
            )
        };
    }
    font!("Bricolage", "bricolage-grotesque-latin-wght-normal.woff2", latin, "200 800");
    font!("Bricolage", "bricolage-grotesque-latin-ext-wght-normal.woff2", ext, "200 800");
    font!("Instrument", "instrument-sans-latin-wght-normal.woff2", latin, "400 700");
    font!("Instrument", "instrument-sans-latin-ext-wght-normal.woff2", ext, "400 700");
    css + include_str!("../../assets/style.css")
});

#[component]
pub fn Root() -> Element {
    let app = use_app_provider();
    let (a, b) = app.settings.read().accent.colors();
    let logged_in = use_memo(move || app.client.read().is_some());

    // Verschwindet das fokussierte Element, landet der Fokus im Nichts und die
    // Tastenkürzel wären tot. Deshalb holen wir ihn nach jedem Wechsel zurück.
    let mut root = use_signal(|| None::<std::rc::Rc<MountedData>>);
    use_effect(move || {
        let search = *app.nav.read().current() == Route::Search;
        if *app.overlay.read() == Overlay::None
            && !search
            && let Some(el) = root.read().clone()
        {
            spawn(async move {
                let _ = el.set_focus(true).await;
            });
        }
    });

    let onkeydown = move |e: KeyboardEvent| {
        let ctrl = e.modifiers().ctrl() || e.modifiers().meta();
        let mut nav = app.nav;
        let mut overlay = app.overlay;
        if !*logged_in.peek() {
            return;
        }
        match e.key() {
            Key::Escape => overlay.set(Overlay::None),
            Key::Character(c) if ctrl && c == " " => app.toggle(),
            Key::Character(c) if ctrl && c == "l" => overlay.set(Overlay::Lyrics),
            Key::Character(c) if ctrl && c == "k" => app.open(Route::Search),
            Key::ArrowRight if ctrl => app.next(),
            Key::ArrowLeft if ctrl => app.previous(),
            Key::ArrowLeft if e.modifiers().alt() => nav.write().back(),
            Key::ArrowRight if e.modifiers().alt() => nav.write().forward(),
            _ => return,
        }
        e.prevent_default();
    };

    rsx! {
        style { dangerous_inner_html: "{CSS.as_str()}" }
        div {
            class: "root",
            style: "--a:{a};--b:{b}",
            tabindex: "-1",
            onkeydown,
            onmounted: move |e| root.set(Some(e.data())),
            Ambient {}
            if logged_in() {
                Shell {}
            } else {
                login::LoginPage {}
            }
            if let Some(t) = app.toast.read().as_ref() {
                div { class: if t.error { "toast glass err" } else { "toast glass" }, role: "status",
                    Ic { icon: if t.error { Icon::CircleAlert } else { Icon::Check }, size: 18 }
                    span { "{t.text}" }
                }
            }
        }
    }
}

/// Lichtstimmung hinter dem Glas, gefärbt vom laufenden Cover.
#[component]
fn Ambient() -> Element {
    let app = use_app();
    let cover = use_memo(move || {
        let on = app.settings.read().ambient;
        app.player.read().as_ref()?.item.as_ref()?.cover(60).filter(|_| on)
    });
    rsx! {
        div { class: "ambient", "aria-hidden": "true",
            i { class: "blob b1" }
            i { class: "blob b2" }
            i { class: "blob b3" }
            for url in cover() {
                img { key: "{url}", src: "{url}", alt: "" }
            }
        }
    }
}

#[component]
fn Shell() -> Element {
    let app = use_app();
    let route = use_memo(move || app.nav.read().current().clone());
    let r = route();
    let from = match app.nav.peek().dir() {
        1 => "from-right",
        -1 => "from-left",
        _ => "from-below",
    };
    rsx! {
        div { class: "shell",
            Rail {}
            // Der Schlüssel sorgt dafür, dass jede Seite frisch startet und oben beginnt.
            // Dioxus beachtet ihn nur in Listen, daher die Schleife mit einem Eintrag.
            for r in [r] {
            main { key: "{r:?}", class: "page {from}",
                TopBar {}
                match r.clone() {
                    Route::Home => rsx! { pages::Home {} },
                    Route::Search => rsx! { pages::Search {} },
                    Route::Library(tab) => rsx! { pages::Library { tab } },
                    Route::Liked => rsx! { pages::Liked {} },
                    Route::SavedEpisodes => rsx! { pages::SavedEpisodes {} },
                    Route::Playlist(id) => rsx! { pages::PlaylistPage { id } },
                    Route::Album(id) => rsx! { pages::AlbumPage { id } },
                    Route::Artist(id) => rsx! { pages::ArtistPage { id } },
                    Route::Show(id) => rsx! { pages::ShowPage { id } },
                    Route::Settings => rsx! { pages::SettingsPage {} },
                    Route::Moments => rsx! { extras::Moments {} },
                    Route::Stats => rsx! { extras::Stats {} },
                }
            }
            }
            aside { class: "side glass", "aria-label": "Aktuelle Wiedergabe", player::NowPanel {} }
            div { class: "dock",
                player::MiniPlayer {}
                TabBar {}
            }
        }
        overlays::Overlays {}
    }
}

fn is_library(r: &Route) -> bool {
    matches!(r, Route::Library(_) | Route::Liked | Route::SavedEpisodes | Route::Moments | Route::Stats)
}

/// Seitenleiste auf großen Bildschirmen.
#[component]
fn Rail() -> Element {
    let app = use_app();
    let nav = app.nav.read();
    let r = nav.current();
    let item = |icon: Icon, label: &'static str, to: Route, on: bool| {
        rsx! {
            button {
                class: if on { "rail-btn on" } else { "rail-btn" },
                "aria-current": if on { "page" } else { "false" },
                onclick: move |_| app.open(to.clone()),
                Ic { icon, size: 22 }
                span { "{label}" }
            }
        }
    };
    rsx! {
        nav { class: "rail glass", "aria-label": "Hauptnavigation",
            div { class: "logo", Logo { size: 38 } }
            {item(Icon::House, "Start", Route::Home, *r == Route::Home)}
            {item(Icon::Search, "Suche", Route::Search, *r == Route::Search)}
            {item(Icon::Library, "Sammlung", Route::Library(Tab::Playlists), is_library(r))}
            div { class: "rail-pins",
                for p in app.playlists.read().iter().take(30).cloned() {
                    button {
                        key: "{p.id}",
                        class: if *r == Route::Playlist(p.id.clone()) { "pin on" } else { "pin" },
                        title: "{p.name}",
                        "aria-label": "Playlist {p.name}",
                        onclick: {
                            let id = p.id.clone();
                            move |_| app.open(Route::Playlist(id.clone()))
                        },
                        Cover { images: p.images.clone(), size: 48, icon: Icon::ListMusic, playlist: p.id.clone() }
                    }
                }
            }
            {item(Icon::Settings, "Mehr", Route::Settings, *r == Route::Settings)}
        }
    }
}

/// Tab-Leiste auf dem Handy.
#[component]
fn TabBar() -> Element {
    let app = use_app();
    let nav = app.nav.read();
    let at = nav.tab();
    let tabs = [
        (Icon::House, "Start", Route::Home, at == 0),
        (Icon::Search, "Suche", Route::Search, at == 1),
        (Icon::Library, "Sammlung", Route::Library(Tab::Playlists), at == 2),
        (Icon::Settings, "Mehr", Route::Settings, at == 3),
    ];
    rsx! {
        nav { class: "tabbar glass", "aria-label": "Hauptnavigation", style: "--tab:{at}",
            // Gleitet zum gewählten Bereich.
            i { class: "tab-light", "aria-hidden": "true" }
            for (icon, label, to, on) in tabs {
                button {
                    class: if on { "on" } else { "" },
                    "aria-current": if on { "page" } else { "false" },
                    onclick: move |_| app.open(to.clone()),
                    Ic { icon, size: 22 }
                    span { "{label}" }
                }
            }
        }
    }
}

#[component]
fn TopBar() -> Element {
    let app = use_app();
    let mut nav = app.nav;
    let (back, fwd) = (nav.read().can_back(), nav.read().can_forward());
    rsx! {
        header { class: if back { "topbar" } else { "topbar root-level" },
            button { class: "round glass", disabled: !back, "aria-label": "Zurück", onclick: move |_| nav.write().back(),
                Ic { icon: Icon::ChevronLeft }
            }
            button { class: "round glass fwd", disabled: !fwd, "aria-label": "Vorwärts", onclick: move |_| nav.write().forward(),
                Ic { icon: Icon::ChevronRight }
            }
            span { class: "grow" }
            if app.api().is_demo() {
                button { class: "chip glass", onclick: move |_| app.logout(), "Demo beenden" }
            } else if let Some(u) = app.user.read().as_ref() {
                button { class: "chip glass", onclick: move |_| app.open(Route::Settings),
                    Ic { icon: Icon::User, size: 16 }
                    "{u.name()}"
                }
            }
        }
    }
}
