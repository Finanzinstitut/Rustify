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
finish() { adb logcat -d > "$out/logcat.txt"; exit "$1"; }
# Tippt auf den Text, den Android im Webview als Bedienelement meldet.
tap() {
  for _ in 1 2 3 4 5 6; do
    adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1
    adb pull /sdcard/ui.xml "$out/ui.xml" > /dev/null 2>&1
    at=$(python3 - "$out/ui.xml" "$1" <<'PY'
import re, sys
for n in re.findall(r"<node [^>]*>", open(sys.argv[1], encoding="utf-8").read()):
    if f'text="{sys.argv[2]}"' in n or f'content-desc="{sys.argv[2]}"' in n:
        a, b, c, d = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', n).groups())
        if c > a and d > b:
            print((a + c) // 2, (b + d) // 2)
            break
PY
)
    [ -n "$at" ] && { adb shell input tap $at; return 0; }
    sleep 2
  done
  echo "Nicht gefunden: $1"
  shot fehlt
  return 1
}

adb root && adb wait-for-device
adb logcat -c
adb install -r dist/Rustify.apk || exit 1
adb shell monkey -p $app -c android.intent.category.LAUNCHER 1 > /dev/null
sleep 12
alive Start
shot 1-start
tap "Ohne Konto ansehen" || finish 1
sleep 5
shot 2-demo
alive Demo

# In der Demo spielt nichts wirklich, deshalb den Dienst direkt ansprechen.
adb shell am start-foreground-service -n $app/.PlaybackService \
  --es title Nachtfaehre --es artist Demo --es cover "" --el duration 253000 --el position 5000 --ez playing true
sleep 3
adb shell dumpsys media_session > "$out/media_session.txt"
adb shell cmd statusbar expand-notifications
sleep 2
shot 3-benachrichtigung
adb shell cmd statusbar collapse
grep -q "Nachtfaehre" "$out/media_session.txt" || { echo "Keine Mediensitzung"; finish 1; }

# Taste der Benachrichtigung: ruft über JNI in Rust hinein.
adb shell am start-foreground-service -n $app/.PlaybackService --ei button 2
sleep 2
alive Taste
adb logcat -d | grep -E "UnsatisfiedLinkError|FATAL EXCEPTION" && finish 1
echo "Starttest bestanden"
finish 0
