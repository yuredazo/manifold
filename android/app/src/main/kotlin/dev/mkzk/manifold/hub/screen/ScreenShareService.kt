package dev.mkzk.manifold.hub.screen

import android.app.Activity
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.projection.MediaProjectionManager
import android.os.IBinder
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.app.hubGraph
import dev.mkzk.manifold.hub.notify.ACTION_STOP
import dev.mkzk.manifold.hub.notify.startOngoing

private const val CHANNEL = "screen"
private const val ID = 3
private const val EXTRA_CONSENT = "consent"
private const val EXTRA_SOUND = "sound"

// Android only lets an app keep capturing the screen from a foreground service, and shows its notification.
class ScreenShareService : Service() {

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null || intent.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        // Android crashes a service that stops before it has gone foreground, so every check comes after this.
        val started = startOngoing(
            CHANNEL, R.string.channel_screen, ID, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
            R.string.screen_notice_title, R.string.screen_notice_text, stopLabel = R.string.screen_stop,
        )
        // The consent is single use, so a restart by the system could not capture again.
        val consent = IntentCompat.getParcelableExtra(intent, EXTRA_CONSENT, Intent::class.java)
        if (!started || consent == null) {
            stopSelf()
            return START_NOT_STICKY
        }

        val projection = try {
            getSystemService(MediaProjectionManager::class.java).getMediaProjection(Activity.RESULT_OK, consent)
        } catch (e: SecurityException) {
            null
        }
        if (projection == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        hubGraph.screenShare.start(this, projection, intent.getBooleanExtra(EXTRA_SOUND, false), onStopped = ::stopSelf)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        hubGraph.screenShare.stop()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        fun start(context: Context, consent: Intent, sound: Boolean) {
            ContextCompat.startForegroundService(
                context,
                Intent(context, ScreenShareService::class.java).putExtra(EXTRA_CONSENT, consent).putExtra(EXTRA_SOUND, sound),
            )
        }
    }
}
