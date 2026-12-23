#!/usr/bin/env bash
# Baut dist/Rustify.apk. Aufruf: scripts/android.sh [aarch64-linux-android|x86_64-linux-android]
# Nötig: ANDROID_HOME, ANDROID_NDK_HOME, Java 17+, dioxus-cli 0.7.10.
set -euo pipefail
cd "$(dirname "$0")/.."
target=${1:-aarch64-linux-android}
export NDK_HOME="$ANDROID_NDK_HOME"

# dx baut nur die nativen Bibliotheken ein, die gerade gebraucht werden, deshalb frisch starten.
rm -rf target/dx/rustify/debug/android
dx build --platform android --target "$target" --no-default-features --features mobile,local-playback

gradle_dir=$(dirname "$(find target/dx/rustify -name gradlew | head -1)")
main="$gradle_dir/app/src/main"

# Was dx noch nicht selbst einrichten kann: App-Symbol, Wiedergabe-Dienst und Neustart.
cp -r assets/android/res/. "$main/res/"
mkdir -p "$main/kotlin/app/rustify/client"
cp android/PlaybackService.kt android/LoginService.kt "$main/kotlin/app/rustify/client/"
cp android/MainActivity.kt "$main/kotlin/dev/dioxus/main/"
python3 - "$main/AndroidManifest.xml" <<'PY'
import re, sys
path = sys.argv[1]
s = open(path, encoding="utf-8").read()
perms = "".join(
    f'<uses-permission android:name="android.permission.{p}" />\n    '
    for p in ("FOREGROUND_SERVICE", "FOREGROUND_SERVICE_MEDIA_PLAYBACK", "FOREGROUND_SERVICE_SPECIAL_USE", "WAKE_LOCK")
)
service = (
    '<service android:name="app.rustify.client.PlaybackService" android:exported="false" '
    'android:foregroundServiceType="mediaPlayback" />\n    '
    '<service android:name="app.rustify.client.LoginService" android:exported="false" '
    'android:foregroundServiceType="specialUse">\n        '
    '<property android:name="android.app.PROPERTY_SPECIAL_USE_FGS_SUBTYPE" '
    'android:value="Wartet auf die Antwort der Spotify-Anmeldung im Browser" />\n    </service>\n    '
)
# Für den Link „Zurück zu Rustify“ auf der Seite nach der Anmeldung, siehe src/auth.rs.
back = (
    '<intent-filter>\n                <action android:name="android.intent.action.VIEW" />\n'
    '                <category android:name="android.intent.category.DEFAULT" />\n'
    '                <category android:name="android.intent.category.BROWSABLE" />\n'
    '                <data android:scheme="rustify" android:host="open" />\n            </intent-filter>\n        '
)
assert s.count("</activity>") == 1
s = s.replace("</activity>", back + "</activity>")
assert s.count("<application") == 1 and s.count("</application>") == 1
s = s.replace("<application", perms + "<application").replace("</application>", service + "</application>")
# Diese Änderungen soll der Webview selbst verarbeiten, statt dass die App neu aufgebaut wird.
changes = (
    "mcc|mnc|locale|touchscreen|keyboard|keyboardHidden|navigation|screenLayout|fontScale|uiMode|"
    "orientation|density|screenSize|smallestScreenSize|layoutDirection|colorMode|fontWeightAdjustment"
)
s, n = re.subn(r'android:configChanges="[^"]*"', f'android:configChanges="{changes}" android:stateNotNeeded="true" android:launchMode="singleTop"', s)
assert n == 1
open(path, "w", encoding="utf-8").write(s)
PY
(cd "$gradle_dir" && ./gradlew --no-daemon -q assembleDebug)
mkdir -p dist
cp "$gradle_dir/app/build/outputs/apk/debug/app-debug.apk" dist/Rustify.apk
ls -l dist/Rustify.apk
