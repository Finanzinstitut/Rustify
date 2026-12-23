package dev.dioxus.main

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.view.WindowManager.LayoutParams
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.rustify.client.LoginService

typealias BuildConfig = app.rustify.client.BuildConfig

/** Ersetzt die leere Fassung von dx. */
class MainActivity : WryActivity() {
    /** Oben, rechts, unten, links, Tastatur in CSS-Pixeln, siehe src/insets.js. */
    @Volatile
    private var insets = ""

    /** Randlos: Rustify zeichnet auch hinter Status- und Navigationsleiste. */
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = false
            isAppearanceLightNavigationBars = false
        }
        if (Build.VERSION.SDK_INT >= 29) {
            // Sonst legt Android einen Schleier hinter die Navigationsleiste.
            window.isNavigationBarContrastEnforced = false
            window.isStatusBarContrastEnforced = false
        }
        if (Build.VERSION.SDK_INT >= 28) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }

    override fun onWebViewCreate(webView: WebView) {
        webView.addJavascriptInterface(
            object {
                @JavascriptInterface
                fun get() = insets
            },
            "rustifyInsets",
        )
        ViewCompat.setOnApplyWindowInsetsListener(webView) { view, dispatched ->
            // Umgebende Ansichten können Teile schon verbraucht haben, gebraucht wird alles.
            val all = ViewCompat.getRootWindowInsets(view) ?: dispatched
            val bars = all.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            val keyboard = all.getInsets(WindowInsetsCompat.Type.ime()).bottom
            val density = resources.displayMetrics.density
            insets = listOf(bars.top, bars.right, bars.bottom, bars.left, keyboard).joinToString(",") { "${it / density}" }
            webView.evaluateJavascript("window.rustifyInsetsChanged && rustifyInsetsChanged()", null)
            WindowInsetsCompat.CONSUMED
        }
    }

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
