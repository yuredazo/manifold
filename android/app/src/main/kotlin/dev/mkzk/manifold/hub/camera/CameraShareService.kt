package dev.mkzk.manifold.hub.camera

import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import androidx.core.content.ContextCompat
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.app.hubGraph
import dev.mkzk.manifold.hub.notify.ACTION_STOP
import dev.mkzk.manifold.hub.notify.startOngoing

private const val CHANNEL = "camera"
private const val ID = 4

// Android lets an app use the camera in the background only from a foreground service started while the app was in view.
class CameraShareService : Service() {

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // A restart by the system would come from the background, where the camera cannot be opened.
        if (intent == null || intent.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }

        val started = startOngoing(
            CHANNEL, R.string.channel_camera, ID, ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA,
            R.string.camera_notice_title, R.string.camera_notice_text, stopLabel = R.string.camera_stop,
        )
        if (!started) {
            stopSelf()
            return START_NOT_STICKY
        }
        hubGraph.cameraShare.start(this, onStopped = ::stopSelf)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        hubGraph.cameraShare.stop()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    companion object {
        fun start(context: Context) {
            ContextCompat.startForegroundService(context, Intent(context, CameraShareService::class.java))
        }
    }
}
