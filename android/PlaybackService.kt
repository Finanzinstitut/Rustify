package app.rustify.client

import android.app.*
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.*
import java.net.URL
import kotlin.concurrent.thread

/**
 * Hält die Wiedergabe bei ausgeschaltetem Display am Leben und zeigt Cover, Titel und
 * Tasten in der Benachrichtigung und auf dem Sperrbildschirm. Android verlangt dafür
 * eine Java- oder Kotlin-Klasse; die Logik liegt in src/android.rs.
 */
class PlaybackService : Service() {
    private external fun command(code: Int, arg: Long)

    private lateinit var session: MediaSession
    private lateinit var wake: PowerManager.WakeLock
    private val main = Handler(Looper.getMainLooper())
    private var coverUrl = ""
    private var cover: Bitmap? = null
    private var last: Intent? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(CHANNEL, "Wiedergabe", NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        wake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rustify:playback")
            .apply { setReferenceCounted(false) }
        session = MediaSession(this, "Rustify").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = command(0, 0)
                override fun onPause() = command(1, 0)
                override fun onSkipToNext() = command(2, 0)
                override fun onSkipToPrevious() = command(3, 0)
                override fun onSeekTo(pos: Long) = command(4, pos)
            })
            isActive = true
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val button = intent?.getIntExtra("button", -1) ?: -1
        if (button >= 0) command(button, 0) else if (intent != null) last = intent
        val now = last
        if (now == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        show(now)
        loadCover(now.getStringExtra("cover") ?: "")
        return START_NOT_STICKY
    }

    private fun show(now: Intent) {
        val title = now.getStringExtra("title")
        val artist = now.getStringExtra("artist")
        val playing = now.getBooleanExtra("playing", false)
        if (playing) wake.acquire(6 * 60 * 60 * 1000L) else if (wake.isHeld) wake.release()

        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, now.getLongExtra("duration", 0))
                .apply { cover?.let { putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) } }
                .build()
        )
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(
                    PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                        PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or
                        PlaybackState.ACTION_SEEK_TO
                )
                .setState(
                    if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    now.getLongExtra("position", 0),
                    if (playing) 1f else 0f
                )
                .build()
        )
        val open = packageManager.getLaunchIntentForPackage(packageName)
        promote(
            Notification.Builder(this, CHANNEL)
                .setSmallIcon(icon())
                .setContentTitle(title)
                .setContentText(artist)
                .setLargeIcon(cover)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOngoing(playing)
                .setContentIntent(open?.let { PendingIntent.getActivity(this, 9, it, PendingIntent.FLAG_IMMUTABLE) })
                .addAction(button(3, android.R.drawable.ic_media_previous, "Zurück"))
                .addAction(
                    if (playing) button(1, android.R.drawable.ic_media_pause, "Pause")
                    else button(0, android.R.drawable.ic_media_play, "Abspielen")
                )
                .addAction(button(2, android.R.drawable.ic_media_next, "Weiter"))
                .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1, 2))
                .build()
        )
    }

    private fun promote(n: Notification) {
        // Android lehnt das ab, wenn die App gerade nicht sichtbar ist. Kein Grund abzustürzen.
        runCatching {
            if (Build.VERSION.SDK_INT >= 29) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
            else startForeground(1, n)
        }.onFailure { android.util.Log.w("Rustify", "Benachrichtigung nicht möglich", it) }
    }

    private fun button(code: Int, icon: Int, label: String): Notification.Action {
        val intent = Intent(this, PlaybackService::class.java).putExtra("button", code)
        val pending = PendingIntent.getService(this, code, intent, PendingIntent.FLAG_IMMUTABLE)
        return Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, icon), label, pending).build()
    }

    private fun icon() = resources.getIdentifier("ic_stat_rustify", "drawable", packageName)

    private fun loadCover(url: String) {
        if (url == coverUrl) return
        coverUrl = url
        cover = null
        if (!url.startsWith("https://")) return
        thread {
            val image = runCatching { URL(url).openStream().use(BitmapFactory::decodeStream) }.getOrNull()
            main.post {
                if (url == coverUrl && image != null) {
                    cover = image
                    last?.let(::show)
                }
            }
        }
    }

    override fun onTaskRemoved(rootIntent: Intent?) = stopSelf()

    override fun onDestroy() {
        if (wake.isHeld) wake.release()
        session.release()
        super.onDestroy()
    }

    private companion object {
        const val CHANNEL = "playback"
    }
}
