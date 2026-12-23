# Rustify

Ein moderner Client für Spotify im Glas-Design, komplett in Rust geschrieben, für PC und Handy.

![Startseite](docs/start.png)

<img src="docs/handy.png" alt="Rustify auf dem Handy" width="640">

Du meldest dich mit deinem Spotify-Konto an und hast den ganzen Katalog an Songs und Podcasts sowie deine
Bibliothek. Rustify ist unabhängig, gehört nicht zu Spotify und hat ein eigenes Design.

## Was drin ist

- Suche in Songs, Künstlern, Alben, Playlists, Podcasts und Folgen
- Sammlung mit Lieblingssongs, Playlists, Alben, Künstlern, Podcasts und gemerkten Folgen
- Playlists anlegen, füllen und leeren
- Player mit Warteschlange, Zufall, Wiederholung, Lautstärke und Gerätewahl
- Hintergrund, der die Farben des laufenden Covers annimmt, und vier Akzentfarben
- Demo-Modus mit erfundenen Inhalten, ohne Konto und ohne Ton

## Einmal einrichten

Spotify verlangt für jede App eine Client-ID. Du brauchst dafür ein Konto mit Premium.

1. Öffne das [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) und wähle „Create app“.
2. Trage als Redirect URI genau `http://127.0.0.1:8898/callback` ein und setze den Haken bei „Web API“.
3. Kopiere die Client ID und füge sie in Rustify unter „Client-ID einrichten“ ein.

Sollen andere deine App mitbenutzen, trägst du sie im Dashboard unter „User Management“ ein.
Wer die ID fest einbauen will, setzt beim Bauen die Umgebungsvariable `RUSTIFY_CLIENT_ID`.

## Wo die Musik spielt

| | PC | Handy |
|---|---|---|
| Auf einem anderen Gerät (Spotify-App, Lautsprecher, Fernseher) | ja | ja |
| Direkt in Rustify | ja, optional | nein, die Spotify-App muss installiert sein |

Die Wiedergabe direkt in Rustify schaltest du in den Einstellungen ein. Sie nutzt
[librespot](https://github.com/librespot-org/librespot), eine freie, aber **inoffizielle** Bibliothek. Spotify
unterstützt sie nicht, die Nutzung geschieht auf eigenes Risiko und braucht Premium. Wer sie gar nicht
einbauen will, baut mit `--no-default-features --features desktop`.

## Bauen

Fertige Dateien für Windows, macOS, Linux und Android erzeugt der Workflow **Build** unter „Actions“.

**PC**

```sh
# nur Linux: sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libasound2-dev libxdo-dev
cargo run --release
```

**Android** (Android SDK und NDK nötig)

```sh
cargo install dioxus-cli@0.7.10 --locked
rustup target add aarch64-linux-android
dx build --platform android --target aarch64-linux-android --no-default-features --features mobile
```

**iPhone** (nur auf einem Mac mit Xcode): dasselbe mit `--platform ios`. Für ein echtes Gerät braucht es ein
Apple-Entwicklerkonto zum Signieren.

**Demo und Tests**

```sh
RUSTIFY_DEMO=1 cargo run
cargo test
```

## Grenzen, die Spotify setzt

Seit Februar 2026 bekommen neue, private Apps nur einen Teil der Schnittstelle:

- Die Titelliste fremder Playlists bleibt verborgen, abspielen lassen sie sich trotzdem.
- Es gibt keine Songtexte, Neuerscheinungen, Charts oder redaktionellen Empfehlungen.
- Downloads zum Offline-Hören sind nicht möglich.
- Eine App ist auf wenige eingetragene Nutzer beschränkt. Für eine Veröffentlichung brauchst du eine Freigabe
  von Spotify, und die Namensregeln verbieten Namen, die Spotify zu ähnlich klingen. „Rustify“ könnte darunter fallen.

## Aufbau

| Datei | Aufgabe |
|---|---|
| `src/auth.rs` | Anmeldung (OAuth mit PKCE, ohne Client-Secret) |
| `src/api.rs`, `src/model.rs` | Spotify Web API und Datentypen |
| `src/state.rs` | Zustand und Aktionen der App |
| `src/engine.rs` | Wiedergabe direkt in Rustify |
| `src/demo.rs` | Demo-Modus |
| `src/ui/` | Oberfläche mit [Dioxus](https://dioxuslabs.com) |

Schriften: Bricolage Grotesque und Instrument Sans (OFL). Icons: Lucide (ISC). Lizenztexte in `assets/licenses`.
