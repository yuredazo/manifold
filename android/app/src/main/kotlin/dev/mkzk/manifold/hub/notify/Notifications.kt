package dev.mkzk.manifold.hub.notify

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.app.HubActivity

internal const val ACTION_STOP = "dev.mkzk.manifold.hub.STOP"

internal fun ensureChannel(context: Context, id: String, name: String, importance: Int) {
    context.getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(id, name, importance))
}

// False when Android refuses the foreground service, as it does when the app is not in view.
internal fun Service.startOngoing(channel: String, channelName: Int, id: Int, type: Int, title: Int, text: Int, stopLabel: Int? = null): Boolean {
    ensureChannel(this, channel, getString(channelName), NotificationManager.IMPORTANCE_LOW)
    val open = PendingIntent.getActivity(this, 0, Intent(this, HubActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
    val notice = NotificationCompat.Builder(this, channel)
        .setSmallIcon(R.drawable.ic_logo)
        .setContentTitle(getString(title))
        .setContentText(getString(text))
        .setContentIntent(open)
        .setOngoing(true)
    if (stopLabel != null) {
        val stop = PendingIntent.getService(this, 1, Intent(this, javaClass).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE)
        notice.addAction(0, getString(stopLabel), stop)
    }
    return try {
        ServiceCompat.startForeground(this, id, notice.build(), type)
        true
    } catch (_: RuntimeException) {
        false
    }
}
