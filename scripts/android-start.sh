#!/usr/bin/env bash
# Starttest auf einem Emulator mit root: App öffnen, Demo ansehen, Wiedergabe-Dienst prüfen.
# Bilder und Protokoll landen in dist/start.
set -uo pipefail
cd "$(dirname "$0")/.."
app=app.rustify.client
out=dist/start
mkdir -p "$out"
shot() { adb exec-out screencap -p > "$out/$1.png"; }
alive() { adb shell pidof $app > /dev/null || { echo "Abgestürzt: $1"; finish 1; }; }
finish() {
  adb logcat -d > "$out/logcat.txt"
  [ "$1" = 0 ] || grep -E "panicked|Fatal signal|FATAL EXCEPTION|Abort message|AndroidRuntime: |rustify.*has died" "$out/logcat.txt" | tail -30
  exit "$1"
}
# Wartet, bis Android ein Element mit diesem Text meldet, und legt die Mitte in $at ab.
# Der Emulator rechnet Grafik in Software, ein Bild kann mehrere Sekunden dauern.
find_text() {
  for _ in $(seq 20); do
    adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1
    adb pull /sdcard/ui.xml "$out/ui.xml" > /dev/null 2>&1
    at=$(python3 - "$out/ui.xml" "$1" <<'PY'
import re, sys
hits = []
for n in re.findall(r"<node [^>]*>", open(sys.argv[1], encoding="utf-8").read()):
    if re.search(r'(text|content-desc)="[^"]*' + re.escape(sys.argv[2]), n):
        a, b, c, d = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', n).groups())
        if c > a and d > b:
            hits.append(((c - a) * (d - b), (a + c) // 2, (b + d) // 2))
# Umschließende Elemente enthalten denselben Text, gemeint ist das kleinste.
if hits:
    print(*min(hits)[1:])
PY
)
    [ -n "$at" ] && { echo "Gefunden nach ${SECONDS}s: $1"; return 0; }
    sleep 2
  done
  echo "Nicht gefunden: $1"
  shot fehlt
  grep -oE ' (text|content-desc)="[^"]+"' "$out/ui.xml" | head -20
  return 1
}
tap() { find_text "$1" && adb shell input tap $at; }

adb root && adb wait-for-device
# Auf dem langsamen Emulator hängt oft Googles Launcher, seine Meldung würde die App verdecken.
adb shell settings put global hide_error_dialogs 1
adb logcat -c
adb install -r dist/Rustify.apk || exit 1
adb shell am start -W -n $app/dev.dioxus.main.MainActivity
sleep 12
alive Start
find_text "Ohne Konto ansehen" || finish 1
shot 1-start

# Design, Schrift und Navigationsleiste ändern sich im laufenden Betrieb.
echo "Prozess vorher: $(adb shell pidof $app)"
adb shell cmd uimode night yes
adb shell settings put system font_scale 1.15
sleep 6
alive Dunkelmodus
echo "Nach Design und Schrift: $(adb shell pidof $app)"
adb shell settings put system font_scale 1.0
adb shell cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.threebutton
sleep 15
alive Systemdesign
echo "Nach Navigationsleiste: $(adb shell pidof $app)"
find_text "Ohne Konto ansehen" || finish 1
shot 1b-nach-wechsel
# Anmeldung: Der Browser liegt eine Minute lang über der App, dann kommt die Antwort von
# Spotify. Der Code ist erfunden, Spotify lehnt ihn also ab. Hier zählt, dass Rustify
# antwortet und wieder nach vorne kommt.
adb shell am set-debug-app --persistent com.android.chrome
adb shell "echo 'chrome --disable-fre --no-default-browser-check --no-first-run' > /data/local/tmp/chrome-command-line"
adb forward tcp:8898 tcp:8898 > /dev/null
adb forward tcp:9222 localabstract:chrome_devtools_remote > /dev/null
front() { adb shell dumpsys activity activities | grep -m1 -E "topResumedActivity|ResumedActivity" | grep -oE "[a-z0-9.]+/[A-Za-z0-9_.]+"; }
login_state() { curl -s -m 5 localhost:9222/json | grep -oE "state(=|%3D|%253D)[A-Za-z0-9]{24}" | head -1 | grep -oE "[A-Za-z0-9]{24}$"; }
tap "Mit Spotify anmelden" || finish 1
sleep 60
shot 1c-browser
echo "Vorne während der Anmeldung: $(front)"
state=$(login_state)
echo "Kennung gefunden: ${#state} Zeichen"
curl -s -m 10 "http://127.0.0.1:8898/callback?code=erfunden&state=$state" -o "$out/antwort.html" -w "Antwort nach 60s: %{http_code} in %{time_total}s\n" || finish 1
sleep 12
echo "Vorne nach der Anmeldung: $(front)"
shot 1d-danach
front | grep -q "$app" || { echo "Rustify kam nicht nach vorne"; [ -n "$state" ] && finish 1; }
alive Anmeldung

tap "Ohne Konto ansehen" || finish 1
find_text "Zuletzt geh" || finish 1
shot 2-demo
alive Demo

# Suche mit Bildschirmtastatur: Das Feld muss sichtbar bleiben, die Leiste macht Platz.
adb shell settings put secure show_ime_with_hard_keyboard 1
if tap "Suche"; then
  sleep 4
  adb shell input tap 540 420
  sleep 6
  shot 2b-tastatur
  # Das X muss auch das Suchwort entfernen.
  adb shell input text Nacht
  sleep 5
  shot 2c-suche
  tap "Suche leeren" && sleep 4 && shot 2d-geleert
  find_text "Der ganze Katalog" || finish 1
  grep -q 'text="Nacht"' "$out/ui.xml" && { echo "Suchwort steht noch im Feld"; finish 1; }
  adb shell dumpsys input_method | grep -m1 -o "mInputShown=[a-z]*"
  adb shell dumpsys input_method | grep -q "mInputShown=true" && adb shell input keyevent 4
  sleep 3
  tap "Start" || finish 1
fi
alive Tastatur
# Oben liegt jetzt ein zweites „Zurück“, das beim Player stören würde. Neu starten räumt auf.
adb shell am force-stop $app
adb shell am start -W -n $app/dev.dioxus.main.MainActivity > /dev/null
tap "Ohne Konto ansehen" || finish 1
find_text "Zuletzt geh" || finish 1

# Songtext öffnen. Während der Wiedergabe ändert sich die Anzeige ständig, dann kann
# uiautomator sie nicht auslesen. Deshalb die Stellen vorher suchen, solange nichts läuft.
find_text "Player öffnen" || finish 1
player=$at
# Wischen auf dem kleinen Player: nach links weiter, nach rechts zurück.
y=${at#* }
adb shell input swipe 700 "$y" 250 "$y" 250
sleep 3
shot 2e-gewischt
find_text "Player öffnen: Langsam zur" || finish 1
adb shell input swipe 250 "$y" 700 "$y" 250
sleep 3
adb shell input tap $player
find_text "Songtext mitlesen" || finish 1
lyrics=$at
# Der große Abspielknopf liegt mittig auf Höhe von „Zurück“. Nach „Abspielen“ zu suchen
# fände den verdeckten kleinen Player darunter. 540 ist die Bildmitte beim pixel_6.
find_text 'Zurück"' || finish 1
adb shell input tap 540 "${at#* }"
sleep 8
shot 4-player
adb shell input tap $lyrics
sleep 12
shot 5-songtext
alive Songtext

# In der Demo spielt nichts wirklich, deshalb den Dienst direkt ansprechen.
adb shell am start-foreground-service -n $app/.PlaybackService \
  --es title Nachtfaehre --es artist Demo --el duration 253000 --el position 5000 --ez playing true
sleep 3
adb shell dumpsys media_session > "$out/media_session.txt"
adb shell cmd statusbar expand-notifications
sleep 2
shot 3-benachrichtigung
adb shell cmd statusbar collapse
grep -A12 "package=$app" "$out/media_session.txt" | grep "PLAYING(3), position=5000" || { echo "Keine Mediensitzung"; finish 1; }

# Taste der Benachrichtigung: ruft über JNI in Rust hinein.
adb shell am start-foreground-service -n $app/.PlaybackService --ei button 2
sleep 2
alive Taste
adb logcat -d | grep -E "UnsatisfiedLinkError|FATAL EXCEPTION" && finish 1
echo "Starttest bestanden"
finish 0
