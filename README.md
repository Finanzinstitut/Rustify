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
- Suchverlauf mit dem, was zuletzt angetippt wurde
- Sleep-Timer, der die Musik langsam ausblendet, nach Zeit oder am Ende des Titels
- Stellen in Songs und Folgen merken und direkt dorthin springen, Abschnitte als Schleife wiederholen
- Rückblick auf die eigenen Hörzeiten, jederzeit und nur auf dem Gerät gespeichert
- Hintergrund, der die Farben des laufenden Covers annimmt, und vier Akzentfarben
- Demo-Modus mit erfundenen Inhalten, ohne Konto und ohne Ton

## Client-ID

Spotify verlangt für jede App eine Client-ID. Nur wer Rustify **weitergibt**, legt sie einmal an, mit einem Premium-Konto:

1. Öffne das [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) und wähle „Create app“.
2. Trage als Redirect URI genau `http://127.0.0.1:8898/callback` ein, setze die Haken bei „Web API“ und „Web Playback SDK“.
3. Kopiere die Client ID und baue sie fest ein, in `.cargo/config.toml`:

   ```toml
   [env]
   RUSTIFY_CLIENT_ID = "deine-client-id"
   ```

Alle anderen melden sich dann einfach mit ihrem Spotify-Konto an. Die ID ist nicht geheim, das Client Secret wird
nicht gebraucht. Ohne eingebaute ID fragt Rustify beim ersten Start danach.

Spotify lässt bei privaten Apps **höchstens 5 Nutzer** zu. Jeden trägst du vorher im Dashboard unter
„User Management“ mit Name und E-Mail seines Spotify-Kontos ein.

## Wo die Musik spielt

| | PC | Handy |
|---|---|---|
| Direkt in Rustify | optional, mit librespot | ja, mit Spotifys Web-Player (Alternative: librespot) |
| Auf einem anderen Gerät (Spotify-App, Lautsprecher, Fernseher) | ja | ja |

Alles braucht Premium. Umschalten kannst du in den Einstellungen unter „Wiedergabe auf diesem Gerät“.

- **Web-Player**: Spotifys offizielles [Web Playback SDK](https://developer.spotify.com/documentation/web-playback-sdk),
  läuft im Webview von Android. Spotify sagt Webviews keine Unterstützung zu, auf manchen Geräten kann es also haken.
- **[librespot](https://github.com/librespot-org/librespot)**: eine freie, aber **inoffizielle** Bibliothek. Spotify
  unterstützt sie nicht, die Nutzung geschieht auf eigenes Risiko. Wer sie gar nicht einbauen will, baut mit
  `--no-default-features --features desktop`.

Auf Android zeigt Rustify beim Abspielen Cover, Titel und Tasten in der Benachrichtigung und auf dem Sperrbildschirm.

## Songtexte

„Songtext mitlesen“ (am PC auch Strg + L) zeigt den Text zum laufenden Lied, jeder Buchstabe leuchtet auf, wenn er
gesungen wird. Ein Klick auf eine Zeile springt dorthin. Die Texte kommen vom freien Dienst
[LRCLIB](https://lrclib.net), Hörer tragen sie dort bei. Rustify schickt dafür Titel, Künstler, Album und Länge an lrclib.net.

LRCLIB kennt meist nur die Zeit jeder Zeile, manchmal die jedes Wortes. Die Buchstaben dazwischen verteilt Rustify
geschätzt, sie können also etwas vor- oder nachlaufen. Für Podcasts gibt es keine Texte.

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
scripts/android.sh   # Ergebnis: dist/Rustify.apk
```

**iPhone** (nur auf einem Mac mit Xcode): `dx build --platform ios --no-default-features --features mobile`. Für ein echtes Gerät braucht es ein
Apple-Entwicklerkonto zum Signieren.

**Demo und Tests**

```sh
RUSTIFY_DEMO=1 cargo run
cargo test
```

## Grenzen, die Spotify setzt

Seit Februar 2026 bekommen neue, private Apps nur einen Teil der Schnittstelle:

- Die Titelliste fremder Playlists bleibt verborgen, abspielen lassen sie sich trotzdem.
- Es gibt keine Neuerscheinungen, Charts oder redaktionellen Empfehlungen.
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
| `src/lyrics.rs`, `src/ui/lyrics.rs` | Songtexte laden und mitlaufen lassen |
| `src/android.rs`, `android/` | Benachrichtigung und Sperrbildschirm auf Android |
| `src/demo.rs` | Demo-Modus |
| `src/ui/` | Oberfläche mit [Dioxus](https://dioxuslabs.com) |

Schriften: Bricolage Grotesque und Instrument Sans (OFL). Icons: Lucide (ISC). Lizenztexte in `assets/licenses`.
