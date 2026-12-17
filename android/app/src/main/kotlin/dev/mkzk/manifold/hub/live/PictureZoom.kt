package dev.mkzk.manifold.hub.live

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.splineBasedDecay
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateCentroidSize
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.center
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.util.lerp
import dev.mkzk.manifold.hub.ui.pillSpring
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

private const val MAX_ZOOM = 6f
private const val DOUBLE_TAP_ZOOM = 2.5f

// The furthest the picture's centre may move from the screen's: no gap opens beside it, and a side that fits stays centred.
internal fun panLimit(picture: Size, screen: Size, scale: Float) = Offset(
    ((picture.width * scale - screen.width) / 2).coerceAtLeast(0f),
    ((picture.height * scale - screen.height) / 2).coerceAtLeast(0f),
)

@Stable
internal class PictureZoom(private val scope: CoroutineScope) {
    var scale by mutableFloatStateOf(1f)
        private set

    // From the middle of the screen to the middle of the picture.
    var offset by mutableStateOf(Offset.Zero)
        private set

    private var picture = Size.Zero
    private var screen = Size.Zero
    private var motion: Job? = null

    fun fit(picture: Size, screen: Size) {
        if (picture == this.picture && screen == this.screen) return
        this.picture = picture
        this.screen = screen
        offset = within(offset, scale)
    }

    fun hold() {
        motion?.cancel()
    }

    // What was under the fingers stays under them.
    fun pinch(at: Offset, pan: Offset, by: Float) {
        val next = (scale * by).coerceIn(1f, MAX_ZOOM)
        offset = within(around(at, next) + pan, next)
        scale = next
    }

    fun toggle(at: Offset) {
        if (scale > 1f) reset() else glide(DOUBLE_TAP_ZOOM, around(at, DOUBLE_TAP_ZOOM))
    }

    fun reset() {
        if (scale != 1f || offset != Offset.Zero) glide(1f, Offset.Zero)
    }

    fun fling(velocity: Velocity, density: Density) {
        val limit = panLimit(picture, screen, scale)
        if (limit == Offset.Zero) return
        hold()
        motion = scope.launch {
            val flown = Animatable(offset, Offset.VectorConverter).apply { updateBounds(-limit, limit) }
            flown.animateDecay(Offset(velocity.x, velocity.y), splineBasedDecay(density)) { offset = value }
        }
    }

    private fun glide(toScale: Float, toOffset: Offset) {
        hold()
        val (fromScale, fromOffset) = scale to offset
        val target = within(toOffset, toScale)
        motion = scope.launch {
            animate(0f, 1f, animationSpec = pillSpring()) { share, _ ->
                scale = lerp(fromScale, toScale, share).coerceAtLeast(1f)
                offset = lerp(fromOffset, target, share)
            }
        }
    }

    private fun around(at: Offset, next: Float) = (offset - at) * (next / scale) + at

    private fun within(wanted: Offset, scale: Float): Offset {
        val limit = panLimit(picture, screen, scale)
        return Offset(wanted.x.coerceIn(-limit.x, limit.x), wanted.y.coerceIn(-limit.y, limit.y))
    }
}

@Composable
internal fun rememberPictureZoom(key: Any?): PictureZoom {
    val scope = rememberCoroutineScope()
    return remember(key) { PictureZoom(scope) }
}

internal fun Modifier.pinchToZoom(zoom: PictureZoom): Modifier = pointerInput(zoom) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false)
        zoom.hold()
        val speed = VelocityTracker()
        var moving = false
        var travelled = Offset.Zero
        var opened = 1f
        do {
            val event = awaitPointerEvent()
            if (event.changes.any { it.isConsumed }) return@awaitEachGesture
            val pan = event.calculatePan()
            val by = event.calculateZoom()
            travelled += pan
            opened *= by
            if (!moving) {
                val spread = abs(1 - opened) * event.calculateCentroidSize(useCurrent = false)
                moving = spread > viewConfiguration.touchSlop || travelled.getDistance() > viewConfiguration.touchSlop
            }
            if (moving) {
                val centroid = event.calculateCentroid(useCurrent = false)
                if (centroid != Offset.Unspecified) zoom.pinch(centroid - size.toSize().center, pan, by)
                event.changes.forEach { if (it.positionChanged()) it.consume() }
            }
            speed.addPosition(event.changes.first().uptimeMillis, travelled)
        } while (event.changes.any { it.pressed })
        if (moving) zoom.fling(speed.calculateVelocity(), this)
    }
}
