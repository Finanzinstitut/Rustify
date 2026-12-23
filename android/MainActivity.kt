package dev.dioxus.main

import android.content.Intent
import android.os.Process

typealias BuildConfig = app.rustify.client.BuildConfig

/** Ersetzt die leere Fassung von dx. */
class MainActivity : WryActivity() {
    /**
     * Android baut die Oberfläche bei manchen Systemänderungen neu auf, obwohl das Manifest
     * die üblichen Fälle abfängt. Dioxus stürzt dabei ab, deshalb startet Rustify dann sauber
     * neu, bevor der Rust-Teil etwas davon mitbekommt.
     */
    override fun onDestroy() {
        if (isChangingConfigurations) {
            startActivity(Intent.makeRestartActivityTask(componentName))
            Process.killProcess(Process.myPid())
        }
        super.onDestroy()
    }

    /** Zurück legt die App in den Hintergrund. Beenden würde auch die Musik anhalten. */
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        moveTaskToBack(true)
    }
}
