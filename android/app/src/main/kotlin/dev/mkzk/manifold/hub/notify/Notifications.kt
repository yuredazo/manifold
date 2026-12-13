package dev.mkzk.manifold.hub.notify

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context

internal fun ensureChannel(context: Context, id: String, name: String, importance: Int) {
    context.getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(id, name, importance))
}
