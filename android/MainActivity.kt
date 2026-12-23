package dev.dioxus.main

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Process
import app.rustify.client.LoginService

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

    /** Aus src/android.rs: Spotify-Anmeldung als Browser-Tab über Rustify öffnen. */
    @Suppress("unused")
    fun openLogin(url: String) {
        startService(Intent(this, LoginService::class.java))
        val tab = Intent(Intent.ACTION_VIEW, Uri.parse(url))
        // Macht daraus einen „Custom Tab“. Browser ohne diese Funktion öffnen die Seite normal.
        tab.putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        startActivity(tab)
    }

    /** Beendet die Anmeldung. Mit [back] schließt sich der Tab und Rustify ist wieder vorne. */
    @Suppress("unused")
    fun closeLogin(back: Boolean) {
        if (back) {
            val flags = Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP
            startActivity(Intent(this, MainActivity::class.java).addFlags(flags))
        }
        stopService(Intent(this, LoginService::class.java))
    }

    /** Zurück legt die App in den Hintergrund. Beenden würde auch die Musik anhalten. */
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        moveTaskToBack(true)
    }
}
