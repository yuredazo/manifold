package dev.mkzk.manifold.hub.screen

import android.content.Context
import android.content.pm.PackageManager
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.projection.MediaProjection
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.Process
import android.util.DisplayMetrics
import android.util.Log
import android.view.Display
import android.view.Surface
import dev.mkzk.manifold.SenderInfo
import dev.mkzk.manifold.Sound
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.broker.Owner
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.broker.SenderLink
import dev.mkzk.manifold.hub.gl.SurfaceFanout
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update

private const val TAG = "ScreenShare"
private const val FEED_NAME = "Screen"
private const val FEED_FPS = 30
private const val LONG_EDGE_LIMIT = 1920

internal class CaptureSize(val width: Int, val height: Int, val dpi: Int)

// Capped so a large screen does not become a 4K stream, and even because encoders require it.
internal fun scaledCapture(widthPixels: Int, heightPixels: Int, dpi: Int): CaptureSize {
    val scale = min(1f, LONG_EDGE_LIMIT.toFloat() / max(widthPixels, heightPixels))
    fun fit(pixels: Int) = max(2, (pixels * scale).toInt() and 1.inv())
    return CaptureSize(fit(widthPixels), fit(heightPixels), dpi)
}

// The whole screen as a feed, drawn only while somebody watches.
internal class ScreenShare(private val registry: Registry, savedMuted: Set<String>, private val saveMuted: (Set<String>) -> Unit) {
    data class State(val sharing: Boolean = false, val sound: Boolean = false, val failed: Boolean = false, val feed: String? = null)

    private val current = MutableStateFlow(State())
    val state: StateFlow<State> = current

    private val mutedPackages = MutableStateFlow(savedMuted)
    val muted: StateFlow<Set<String>> = mutedPackages

    private var session: Session? = null
    private var onStopped: () -> Unit = {}

    // onStopped runs when the share ends for any reason, including a failure to start.
    @Synchronized
    fun start(context: Context, projection: MediaProjection, sound: Boolean, onStopped: () -> Unit) {
        // A second start would stop the first, whose callback ends the very service that is starting.
        if (session != null) {
            runCatching { projection.stop() }
            return
        }
        this.onStopped = onStopped
        try {
            val started = Session(context.applicationContext, projection, sound, ::stop)
            session = started
            current.value = State(sharing = true, sound = started.hasSound, feed = started.feed)
        } catch (e: RuntimeException) {
            Log.w(TAG, "cannot share the screen", e)
            runCatching { projection.stop() }
            current.value = State(failed = true)
            finish()
        }
    }

    @Synchronized
    fun stop() {
        val ended = session ?: return
        session = null
        ended.close()
        current.value = State()
        finish()
    }

    fun clearFailure() {
        current.update { it.copy(failed = false) }
    }

    @Synchronized
    fun setMuted(packages: Set<String>) {
        mutedPackages.value = packages
        saveMuted(packages)
        session?.mute(packages)
    }

    private fun finish() {
        val callback = onStopped
        onStopped = {}
        callback()
    }

    private inner class Session(
        context: Context,
        private val projection: MediaProjection,
        sound: Boolean,
        private val onEnded: () -> Unit,
    ) : SenderLink {
        override val key = Any()

        private val ownUid = Process.myUid()
        private val packages = context.packageManager
        private val displays = context.getSystemService(DisplayManager::class.java)
        private val main = Handler(Looper.getMainLooper())
        private val watching = HashSet<String>()
        private var size = measure()
        private val frames = SurfaceFanout(size.width, size.height, FEED_FPS)
        private val voice: SoundCapture? = if (sound) openSound(projection, excludedUids(mutedPackages.value), ::soundLost) else null
        private var screen: VirtualDisplay? = null

        val hasSound get() = voice != null

        lateinit var feed: String
            private set

        // Once Android reports the size of what is captured, which for a single app is the app's window and not the display, it is
        // the only size to follow.
        private var contentKnown = false

        private val projectionCallback = object : MediaProjection.Callback() {
            override fun onStop() = onEnded()

            override fun onCapturedContentResize(width: Int, height: Int) {
                contentKnown = true
                resize(scaledCapture(width, height, size.dpi))
            }
        }

        private val displayListener = object : DisplayManager.DisplayListener {
            override fun onDisplayChanged(displayId: Int) {
                if (displayId == Display.DEFAULT_DISPLAY && !contentKnown) resize(measure())
            }

            override fun onDisplayAdded(displayId: Int) {}
            override fun onDisplayRemoved(displayId: Int) {}
        }

        init {
            try {
                // Android 14 refuses a virtual display on a projection nobody is listening to.
                projection.registerCallback(projectionCallback, main)
                screen = projection.createVirtualDisplay(
                    "manifold-screen", size.width, size.height, size.dpi,
                    DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, null, null, main,
                )
                displays.registerDisplayListener(displayListener, main)
                val owner = Owner(ownUid, context.packageName, context.getString(R.string.app_name))
                feed = checkNotNull(registry.addSender(this, info(), owner)) { "the hub refused the feed" }
            } catch (e: RuntimeException) {
                close()
                throw e
            }
        }

        override fun deliver(subscriptionId: String, surface: Surface?, width: Int, height: Int, audioSink: ParcelFileDescriptor?) {
            if (surface == null) return
            synchronized(watching) {
                // Nothing is composed for a display with no surface, so an unwatched screen costs nothing.
                if (watching.isEmpty()) screen?.surface = frames.surface
                watching.add(subscriptionId)
            }
            frames.add(subscriptionId, surface, width, height)
            if (audioSink != null) voice?.add(subscriptionId, audioSink)
        }

        override fun revoke(subscriptionId: String) {
            frames.remove(subscriptionId)
            voice?.remove(subscriptionId)
            synchronized(watching) {
                if (watching.remove(subscriptionId) && watching.isEmpty()) screen?.surface = null
            }
        }

        fun mute(packageNames: Set<String>) {
            voice?.exclude(excludedUids(packageNames))
        }

        // The hub's own preview of a feed would otherwise play back into the share.
        private fun excludedUids(packageNames: Set<String>): Set<Int> = packageNames.mapNotNullTo(mutableSetOf(ownUid)) {
            try {
                packages.getApplicationInfo(it, 0).uid
            } catch (_: PackageManager.NameNotFoundException) {
                null
            }
        }

        private fun soundLost() {
            current.update { it.copy(sound = false) }
        }

        fun close() {
            runCatching { displays.unregisterDisplayListener(displayListener) }
            registry.removeSender(key, ownUid)
            voice?.close()
            screen?.release()
            frames.release()
            runCatching { projection.unregisterCallback(projectionCallback) }
            runCatching { projection.stop() }
        }

        private fun resize(now: CaptureSize) {
            if (now.width == size.width && now.height == size.height) return
            size = now
            screen?.resize(now.width, now.height, now.dpi)
            frames.resize(now.width, now.height)
            registry.updateSender(key, info(), ownUid)
        }

        private fun measure(): CaptureSize {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            displays.getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(metrics)
            return scaledCapture(metrics.widthPixels, metrics.heightPixels, metrics.densityDpi)
        }

        private fun info() = SenderInfo().also {
            it.name = FEED_NAME
            it.width = size.width
            it.height = size.height
            it.fps = FEED_FPS
            it.sound = (if (hasSound) Sound.WITH_PICTURE else Sound.NONE).wire
        }
    }
}
