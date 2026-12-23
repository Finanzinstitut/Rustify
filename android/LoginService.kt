package app.rustify.client

import android.app.*
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.*

/**
 * Läuft nur, während die Anmeldung im Browser offen ist. Ohne sichtbare App friert Android
 * Rustify sonst nach kurzer Zeit ein, dann nimmt niemand die Antwort von Spotify entgegen.
 */
class LoginService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val channel = NotificationChannel("login", "Anmeldung", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val icon = resources.getIdentifier("ic_stat_rustify", "drawable", packageName)
        val open = packageManager.getLaunchIntentForPackage(packageName)
        val note = Notification.Builder(this, "login")
            .setSmallIcon(icon)
            .setContentTitle("Rustify wartet auf deine Anmeldung")
            .setContentIntent(open?.let { PendingIntent.getActivity(this, 8, it, PendingIntent.FLAG_IMMUTABLE) })
            .build()
        runCatching {
            if (Build.VERSION.SDK_INT >= 34) startForeground(2, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            else startForeground(2, note)
        }.onFailure { android.util.Log.w("Rustify", "Anmeldung läuft ohne Schutz vor dem Einfrieren", it) }
        // Etwas länger als LOGIN_TIME in src/auth.rs, falls niemand den Dienst beendet.
        Handler(Looper.getMainLooper()).postDelayed({ stopSelf() }, 11 * 60 * 1000L)
        return START_NOT_STICKY
    }
}
