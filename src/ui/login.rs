//! Anmeldung und Einrichtung der Client-ID.

use super::{icons::*, parts::Logo};
use crate::{
    api::{Client, http_client},
    auth::{self, Login, REDIRECT_URI},
    config,
    state::*,
};
use dioxus::{core::Task, prelude::*};
use std::rc::Rc;

const DASHBOARD: &str = "https://developer.spotify.com/dashboard";

#[component]
pub fn LoginPage() -> Element {
    let app = use_app();
    let mut setup = use_signal(|| false);
    let mut login = use_signal(|| None::<Rc<Login>>);
    let mut task = use_signal(|| None::<Task>);
    let mut pasted = use_signal(String::new);

    // Beide Wege (Rückruf und eingefügte Adresse) enden hier.
    let finish = move |l: Rc<Login>, code: String| async move {
        match l.finish(&http_client(), &code).await {
            Ok(token) => {
                config::save_token(&token);
                app.login_with(Client::new(token));
            }
            Err(e) => {
                app.error(e);
                login.set(None);
            }
        }
    };
    let start = move |_| {
        let id = app.settings.peek().client_id().to_string();
        if !auth::valid_client_id(&id) {
            setup.set(true);
            return;
        }
        let t = spawn(async move {
            match Login::start(&id, "/callback", auth::SCOPES).await {
                Ok(l) => {
                    let l = Rc::new(l);
                    app.open_login(&l.url);
                    login.set(Some(l.clone()));
                    let code = l.wait().await;
                    app.close_login(code.is_ok());
                    match code {
                        Ok(code) => finish(l, code).await,
                        Err(e) => {
                            app.error(e);
                            login.set(None);
                        }
                    }
                }
                Err(e) => app.error(e),
            }
        });
        task.set(Some(t));
    };
    let mut cancel = move || {
        if let Some(t) = task.write().take() {
            t.cancel();
        }
        app.close_login(false);
        login.set(None);
        pasted.set(String::new());
    };

    rsx! {
        div { class: "login",
            div { class: "login-card glass",
                Logo { size: 76 }
                if let Some(l) = login() {
                    h1 { "Weiter im Browser" }
                    p { "Melde dich dort bei Spotify an und bestätige den Zugriff. Rustify macht danach von selbst weiter." }
                    div { class: "row",
                        button { class: "pill", onclick: { let l = l.clone(); move |_| app.open_login(&l.url) }, Ic { icon: Icon::ExternalLink, size: 16 } "Browser erneut öffnen" }
                        button { class: "pill", onclick: move |_| cancel(), "Abbrechen" }
                    }
                    details {
                        summary { "Der Browser kommt nicht zurück?" }
                        p { "Kopiere die Adresse der Seite, auf der du gelandet bist (sie beginnt mit 127.0.0.1), und füge sie hier ein." }
                        form { class: "row",
                            onsubmit: move |e| {
                                e.prevent_default();
                                match l.code_from_url(&pasted.peek()) {
                                    Ok(code) => {
                                        if let Some(t) = task.write().take() {
                                            t.cancel();
                                        }
                                        app.close_login(false);
                                        spawn(finish(l.clone(), code));
                                    }
                                    Err(e) => app.error(e),
                                }
                            },
                            input { class: "field", r#type: "text", "aria-label": "Adresse aus dem Browser", placeholder: "http://127.0.0.1…", oninput: move |e| pasted.set(e.value()) }
                            button { class: "pill accent", r#type: "submit", "Übernehmen" }
                        }
                    }
                } else if setup() {
                    Setup { ondone: move |_| setup.set(false) }
                } else {
                    h1 { "Rustify" }
                    p { "Deine Musik und Podcasts von Spotify, in klarem Glas." }
                    button { class: "pill accent big", onclick: start, "Mit Spotify anmelden" }
                    div { class: "row center",
                        button { class: "link", onclick: move |_| app.login_with(Client::demo()), "Ohne Konto ansehen" }
                        if config::BUILT_IN_CLIENT_ID.is_none() {
                            button { class: "link", onclick: move |_| setup.set(true), "Client-ID einrichten" }
                        }
                    }
                    p { class: "dim fine", "Dein Passwort gibst du nur bei Spotify ein. Rustify ist unabhängig und gehört nicht zu Spotify." }
                }
            }
        }
    }
}

#[component]
fn Setup(ondone: EventHandler<()>) -> Element {
    let app = use_app();
    let mut id = use_signal(|| app.settings.peek().client_id.clone());
    let valid = auth::valid_client_id(id.read().trim());
    rsx! {
        h1 { "Einmal einrichten" }
        p { "Spotify verlangt für jede App eine Kennung. Du legst sie kostenlos in deinem Konto an (Premium nötig):" }
        ol { class: "steps",
            li {
                "Öffne das "
                button { class: "link", onclick: move |_| app.open_browser(DASHBOARD), "Spotify Developer Dashboard" }
                " und wähle „Create app“."
            }
            li {
                "Trage bei „Redirect URI“ genau das ein:"
                code { "{REDIRECT_URI}" }
            }
            li { "Setze den Haken bei „Web API“, speichere und kopiere die „Client ID“ hierher." }
        }
        form { class: "stack",
            onsubmit: move |e| {
                e.prevent_default();
                let v = id.peek().trim().to_string();
                if auth::valid_client_id(&v) {
                    app.update_settings(|s| s.client_id = v);
                    ondone.call(());
                }
            },
            input { class: "field", r#type: "text", "aria-label": "Client ID", placeholder: "Client ID (32 Zeichen)", autocomplete: "off", spellcheck: "false",
                initial_value: id.peek().clone(), oninput: move |e| id.set(e.value()) }
            if !id.read().trim().is_empty() && !valid {
                p { class: "hint", "Eine Client ID hat genau 32 Zeichen aus 0–9 und a–f." }
            }
            div { class: "row",
                button { class: "pill accent", r#type: "submit", disabled: !valid, "Speichern" }
                button { class: "pill", r#type: "button", onclick: move |_| ondone.call(()), "Zurück" }
            }
        }
    }
}
