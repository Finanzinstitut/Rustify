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
tap "Ohne Konto ansehen" || finish 1
find_text "Zuletzt geh" || finish 1
shot 2-demo
alive Demo

# Songtext öffnen. Während der Wiedergabe ändert sich die Anzeige ständig, dann kann
# uiautomator sie nicht auslesen. Deshalb die Stellen vorher suchen, solange nichts läuft.
tap "Player öffnen" || finish 1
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
