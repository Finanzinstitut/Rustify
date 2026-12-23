// Bindet Spotifys offizielles „Web Playback SDK“ ein. Einziges Stück JavaScript in
// Rustify, weil Spotify das SDK nur so anbietet. Alles Weitere passiert in Rust.
const old = window.rustifyPlayer;
if (old) { old.disconnect(); window.rustifyPlayer = null; }
const send = (kind, data = {}) => dioxus.send({ kind, ...data });
// Für den Sleep-Timer: leiser werden, mit 1 zurück zur eingestellten Lautstärke.
window.rustifyFade = async (gain) => {
  const p = window.rustifyPlayer;
  if (!p) return;
  window.rustifyVolume ??= await p.getVolume();
  await p.setVolume(window.rustifyVolume * gain);
  if (gain === 1) window.rustifyVolume = null;
};
const waiting = [];
const launch = () => {
  const p = new Spotify.Player({
    name: "Rustify",
    volume: 1,
    getOAuthToken: (cb) => { waiting.push(cb); send("token"); },
  });
  window.rustifyPlayer = p;
  p.addListener("ready", (e) => send("ready", { id: e.device_id }));
  p.addListener("not_ready", () => send("offline"));
  p.addListener("autoplay_failed", () => send("error", { code: "autoplay", text: "" }));
  for (const code of ["initialization_error", "authentication_error", "account_error", "playback_error"])
    p.addListener(code, (e) => send("error", { code, text: e.message }));
  p.addListener("player_state_changed", (s) => {
    if (!s) return send("inactive");
    send("state", {
      paused: s.paused, position: s.position, shuffle: s.shuffle, repeat: s.repeat_mode,
      context: s.context && s.context.uri, track: s.track_window.current_track,
    });
  });
  p.connect().then((ok) => ok || send("error", { code: "connect", text: "" }));
};
if (window.Spotify) launch();
else {
  window.onSpotifyWebPlaybackSDKReady = launch;
  const s = document.createElement("script");
  s.src = "https://sdk.scdn.co/spotify-player.js";
  s.onerror = () => { s.remove(); send("error", { code: "load", text: "" }); };
  document.head.appendChild(s);
}
for (;;) {
  const token = await dioxus.recv();
  if (token === null) break;
  waiting.splice(0).forEach((cb) => cb(token));
}
if (window.rustifyPlayer) { window.rustifyPlayer.disconnect(); window.rustifyPlayer = null; }
