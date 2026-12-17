package dev.mkzk.manifold.hub.live

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Test

class PictureZoomTest {
    private val screen = Size(1000f, 2000f)
    private val picture = Size(1000f, 500f)
    private val zoom = PictureZoom(CoroutineScope(Dispatchers.Unconfined)).apply { fit(picture, screen) }

    @Test
    fun aPictureThatFitsStaysCentred() {
        zoom.pinch(Offset.Zero, Offset(300f, 300f), 1f)
        assertEquals(Offset.Zero, zoom.offset)
    }

    @Test
    fun whatIsUnderTheFingersStaysThere() {
        zoom.pinch(Offset(200f, 0f), Offset.Zero, 2f)
        assertEquals(2f, zoom.scale, 0f)
        assertEquals(Offset(-200f, 0f), zoom.offset)
    }

    @Test
    fun noGapOpensBesideTheZoomedPicture() {
        zoom.pinch(Offset.Zero, Offset(5000f, 5000f), 2f)
        assertEquals(Offset(500f, 0f), zoom.offset)
    }

    @Test
    fun zoomStaysBetweenTheWholePictureAndItsLimit() {
        zoom.pinch(Offset.Zero, Offset.Zero, 100f)
        assertEquals(6f, zoom.scale, 0f)
        zoom.pinch(Offset.Zero, Offset.Zero, 0.001f)
        assertEquals(1f, zoom.scale, 0f)
        assertEquals(Offset.Zero, zoom.offset)
    }

    @Test
    fun aTurnedScreenPullsThePictureBackIn() {
        zoom.pinch(Offset.Zero, Offset(500f, 0f), 2f)
        zoom.fit(Size(1000f, 500f), Size(2000f, 1000f))
        assertEquals(Offset.Zero, zoom.offset)
    }
}
