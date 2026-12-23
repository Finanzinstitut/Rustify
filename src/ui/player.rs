//! Player: großes Panel (rechts bzw. im Vollbild) und die Kapsel für kleine Bildschirme.

use super::{icons::*, parts::*};
use crate::{model::*, state::*};
use dioxus::prelude::*;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Swipe {
    Left,
    Right,
    Up,
}

/// Erkennt Wischgesten. Das Mitlaufen unter dem Finger übernimmt src/motion.js.
#[derive(Clone, Copy)]
pub struct Swiping(Signal<Option<(f64, f64)>>);

pub fn use_swipe() -> Swiping {
    Swiping(use_signal(|| None))
}

impl Swiping {
    pub fn start(&mut self, e: &TouchEvent) {
        let one = e.touches().first().map(|t| t.client_coordinates()).filter(|_| e.touches().len() == 1);
        self.0.set(one.map(|c| (c.x, c.y)));
    }
    pub fn end(&mut self, e: &TouchEvent) -> Option<Swipe> {
        let (x, y) = self.0.take()?;
        let c = e.touches_changed().first()?.client_coordinates();
        swipe_of(c.x - x, c.y - y)
    }
}

fn swipe_of(dx: f64, dy: f64) -> Option<Swipe> {
    match () {
        _ if dx.abs() > 60.0 && dx.abs() > dy.abs() * 1.5 => Some(if dx < 0.0 { Swipe::Left } else { Swipe::Right }),
        _ if dy < -40.0 && -dy > dx.abs() => Some(Swipe::Up),
        _ => None,
    }
}

/// Position des laufenden Titels, zweimal pro Sekunde aufgefrischt.
pub fn use_position() -> Signal<u64> {
    let app = use_app();
    let mut pos = use_signal(|| app.position());
    use_effect(move || {
        app.player.read();
        pos.set(app.position());
    });
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if *app.playing.peek() {
                pos.set(app.position());
            }
        }
    });
    pos
}

#[component]
pub fn Seek(duration: u64) -> Element {
    let app = use_app();
    let pos = use_position();
    let mut drag = use_signal(|| None::<u64>);
    let shown = drag().unwrap_or(pos()).min(duration);
    let pct = if duration > 0 { shown as f64 * 100.0 / duration as f64 } else { 0.0 };
    rsx! {
        div { class: "seek",
            super::extras::CutMark { duration }
            input {
                r#type: "range",
                min: "0",
                max: "{duration}",
                step: "1000",
                value: "{shown}",
                style: "--p:{pct:.2}%",
                "aria-label": "Position",
                "aria-valuetext": "{fmt_ms(shown)} von {fmt_ms(duration)}",
                onkeydown: move |e| e.stop_propagation(),
                oninput: move |e| drag.set(e.value().parse().ok()),
                onchange: move |e| {
                    if let Ok(ms) = e.value().parse() {
                        app.seek(ms);
                    }
                    drag.set(None);
                },
            }
            time { "{fmt_ms(shown)}" }
            time { "−{fmt_ms(duration - shown)}" }
        }
    }
}

#[component]
pub fn Transport() -> Element {
    let app = use_app();
    let playing = *app.playing.read();
    let (shuffle, repeat) =
        app.player.read().as_ref().map(|p| (p.shuffle_state, p.repeat_state)).unwrap_or_default();
    let repeat_label = match repeat {
        Repeat::Off => "Wiederholen: aus",
        Repeat::Context => "Wiederholen: alles",
        Repeat::Track => "Wiederholen: dieser Titel",
    };
    rsx! {
        div { class: "transport",
            button { class: if shuffle { "icon on" } else { "icon" }, "aria-label": "Zufallswiedergabe", "aria-pressed": "{shuffle}",
                onclick: move |_| app.toggle_shuffle(), Ic { icon: Icon::Shuffle } }
            button { class: "icon", "aria-label": "Zurück", onclick: move |_| app.previous(), Ic { icon: Icon::SkipBack, size: 24 } }
            button { class: if playing { "big-play on" } else { "big-play" }, "aria-label": if playing { "Pause" } else { "Abspielen" }, onclick: move |_| app.toggle(),
                PlayIcon { playing, size: 26 } }
            button { class: "icon", "aria-label": "Weiter", onclick: move |_| app.next(), Ic { icon: Icon::SkipForward, size: 24 } }
            button { class: if repeat != Repeat::Off { "icon on" } else { "icon" }, "aria-label": repeat_label, title: repeat_label,
                onclick: move |_| app.cycle_repeat(),
                Ic { icon: if repeat == Repeat::Track { Icon::Repeat1 } else { Icon::Repeat } } }
        }
    }
}

/// Der Schlüssel lässt das neue Zeichen beim Umschalten hereinspringen.
#[component]
fn PlayIcon(playing: bool, size: u32) -> Element {
    rsx! {
        for icon in [if playing { Icon::Pause } else { Icon::Play }] {
            span { key: "{icon:?}", class: "swap", Ic { icon, size } }
        }
    }
}

pub fn device_icon(kind: &str) -> Icon {
    match kind.to_lowercase().as_str() {
        "smartphone" | "tablet" => Icon::Smartphone,
        "computer" => Icon::Laptop,
        "tv" | "castvideo" => Icon::Tv,
        _ => Icon::Speaker,
    }
}

#[component]
fn Output() -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let device = app.player.read().as_ref().and_then(|p| p.device.clone());
    let mut drag = use_signal(|| None::<u8>);
    let mut before_mute = use_signal(|| 50u8);
    let name = device.as_ref().map_or("Gerät wählen".to_string(), |d| d.name.clone());
    let volume = device.as_ref().filter(|d| d.supports_volume != Some(false)).and_then(|d| d.volume_percent);
    rsx! {
        div { class: "output",
            if let Some(v) = volume {
                {
                    let v = drag().unwrap_or(v);
                    rsx! {
                        button {
                            class: "icon",
                            "aria-label": if v == 0 { "Ton an" } else { "Stumm" },
                            onclick: move |_| {
                                if v == 0 {
                                    app.volume(*before_mute.peek())
                                } else {
                                    before_mute.set(v);
                                    app.volume(0)
                                }
                            },
                            Ic { icon: if v == 0 { Icon::VolumeX } else { Icon::Volume2 }, size: 18 }
                        }
                        input {
                            r#type: "range", min: "0", max: "100", value: "{v}", style: "--p:{v}%",
                            "aria-label": "Lautstärke",
                            onkeydown: move |e| e.stop_propagation(),
                            oninput: move |e| drag.set(e.value().parse().ok()),
                            onchange: move |e| {
                                if let Ok(v) = e.value().parse() {
                                    app.volume(v);
                                }
                                drag.set(None);
                            },
                        }
                    }
                }
            }
            button { class: "chip device", onclick: move |_| overlay.set(Overlay::Devices),
                Ic { icon: device.as_ref().map_or(Icon::MonitorSpeaker, |d| device_icon(&d.kind)), size: 15 }
                span { "{name}" }
            }
        }
    }
}

#[component]
pub fn NowPanel() -> Element {
    let app = use_app();
    let item = use_memo(move || app.player.read().as_ref()?.item.clone());
    use_effect(move || {
        if let Some(t) = item.read().as_ref() {
            spawn(app.check_saved(vec![t.uri.clone()]));
        }
    });
    let mut overlay = app.overlay;
    let mut swipe = use_swipe();
    let Some(t) = item() else {
        return rsx! {
            div { class: "now-empty",
                Logo { size: 72 }
                h2 { "Noch ist es still" }
                p { "Such dir etwas aus. Hier siehst du dann, was läuft und was als Nächstes kommt." }
                button { class: "pill", onclick: move |_| overlay.set(Overlay::Devices),
                    Ic { icon: Icon::MonitorSpeaker, size: 16 }
                    "Gerät wählen"
                }
            }
        };
    };
    let to = t.album.as_ref().map(|a| Route::Album(a.id.clone())).or(t.show.as_ref().map(|s| Route::Show(s.id.clone())));
    let menu = t.clone();
    rsx! {
        div { class: "now-panel",
            button {
                class: if *app.playing.read() { "now-cover swipe on" } else { "now-cover swipe" },
                ontouchstart: move |e| swipe.start(&e),
                ontouchend: move |e| match swipe.end(&e) {
                    Some(Swipe::Left) => app.next(),
                    Some(Swipe::Right) => app.previous(),
                    _ => {}
                },
                "aria-label": "Album oder Podcast öffnen",
                onclick: move |_| {
                    if let Some(r) = to.clone() {
                        app.open(r)
                    }
                },
                CoverUrl { urls: t.covers(640), size: 320 }
            }
            div { class: "now-title",
                for t in [t.clone()] {
                    div { key: "{t.uri}", class: "arrive",
                        h2 { "{t.name}" }
                        p {
                            if t.artists.is_empty() {
                                "{t.byline()}"
                            } else {
                                ArtistLinks { artists: t.artists.clone() }
                            }
                        }
                    }
                }
                Heart { uri: t.uri.clone(), size: 22 }
                button { class: "icon", "aria-label": "Weitere Aktionen",
                    onclick: move |_| overlay.set(Overlay::TrackMenu(menu.clone(), None)),
                    Ic { icon: Icon::Ellipsis }
                }
            }
            Seek { duration: t.duration_ms }
            Transport {}
            Output {}
            if !t.is_episode() {
                button { class: "pill lyrics-btn", onclick: move |_| overlay.set(Overlay::Lyrics),
                    Ic { icon: Icon::Mic, size: 16 }
                    "Songtext mitlesen"
                }
            }
            super::extras::Tools { track: t.clone() }
            Queue {}
        }
    }
}

#[component]
fn Queue() -> Element {
    let app = use_app();
    // Neu laden bei Titelwechsel und bei jeder Player-Abfrage mit anderem Kontext oder Mix.
    let trigger = use_memo(move || {
        let p = app.player.read();
        p.as_ref().map(|p| (p.item.as_ref().map(|i| i.uri.clone()), p.shuffle_state, p.context.clone()))
    });
    let mut queue = use_signal(Vec::<Track>::new);
    use_resource(move || {
        trigger.read();
        async move {
            tokio::time::sleep(Duration::from_millis(900)).await;
            if let Ok(q) = app.api().queue().await {
                queue.set(q);
            }
        }
    });
    if queue.read().is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "queue",
            h3 { "Als Nächstes" }
            ol {
                for (i, t) in queue.read().iter().take(12).cloned().enumerate() {
                    li { key: "{i}{t.uri}",
                        CoverUrl { urls: t.covers(80), size: 40 }
                        div { class: "t-text",
                            b { "{t.name}" }
                            span { "{t.byline()}" }
                        }
                        time { "{fmt_ms(t.duration_ms)}" }
                    }
                }
            }
        }
    }
}

#[component]
pub fn MiniPlayer() -> Element {
    let app = use_app();
    let mut overlay = app.overlay;
    let item = use_memo(move || app.player.read().as_ref()?.item.clone());
    let pos = use_position();
    let playing = *app.playing.read();
    let mut swipe = use_swipe();
    let Some(t) = item() else { return rsx! {} };
    let pct = pos() as f64 * 100.0 / t.duration_ms.max(1) as f64;
    rsx! {
        div { class: "mini glass swipe",
            ontouchstart: move |e| swipe.start(&e),
            ontouchend: move |e| match swipe.end(&e) {
                Some(Swipe::Left) => app.next(),
                Some(Swipe::Right) => app.previous(),
                Some(Swipe::Up) => overlay.set(Overlay::NowPlaying),
                None => {}
            },
            button { class: "mini-main", "aria-label": "Player öffnen: {t.name}", onclick: move |_| overlay.set(Overlay::NowPlaying),
                CoverUrl { urls: t.covers(88), size: 44 }
                for t in [t.clone()] {
                    div { key: "{t.uri}", class: "t-text arrive",
                        b { "{t.name}" }
                        span { "{t.byline()}" }
                    }
                }
            }
            if playing { Bars {} }
            button { class: "icon", "aria-label": if playing { "Pause" } else { "Abspielen" }, onclick: move |_| app.toggle(),
                PlayIcon { playing, size: 24 } }
            button { class: "icon", "aria-label": "Weiter", onclick: move |_| app.next(), Ic { icon: Icon::SkipForward, size: 22 } }
            i { class: "mini-bar", style: "transform:scaleX({pct / 100.0:.4})" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipes_need_a_clear_direction() {
        assert_eq!(swipe_of(-90.0, 10.0), Some(Swipe::Left));
        assert_eq!(swipe_of(90.0, -20.0), Some(Swipe::Right));
        assert_eq!(swipe_of(5.0, -70.0), Some(Swipe::Up));
        assert_eq!(swipe_of(20.0, 5.0), None);
        assert_eq!(swipe_of(70.0, 68.0), None);
    }
}
