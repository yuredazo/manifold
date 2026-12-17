package dev.mkzk.manifold.hub.live

import androidx.compose.ui.unit.IntSize
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PictureShapeTest {
    private val upright = IntSize(1080, 1920)
    private val phone = IntSize(1080, 2400)

    @Test
    fun aFeedThatTurnedStartsAgain() {
        assertTrue(needsNewSurface(upright, IntSize(1080, 608), remote = true))
        assertTrue(needsNewSurface(upright, IntSize(1080, 608), remote = false))
    }

    @Test
    fun aRemotePictureScalesWithoutStartingAgain() {
        val filled = IntSize(1215, 2160)
        assertFalse(needsNewSurface(upright, filled, remote = true))
        assertTrue(needsNewSurface(upright, filled, remote = false))
    }

    @Test
    fun roundingIsNotATurn() {
        assertFalse(needsNewSurface(upright, IntSize(1079, 1920), remote = true))
        assertFalse(needsNewSurface(upright, upright, remote = false))
    }

    @Test
    fun theStreamIsTheSameSizeHoweverThePhoneIsHeld() {
        val feed = IntSize(1920, 1080)
        assertEquals(feed, streamSize(feed, phone))
        assertEquals(feed, streamSize(feed, IntSize(phone.height, phone.width)))
    }

    @Test
    fun aFeedLargerThanTheScreenIsMadeToFitItAndASmallOneIsNot() {
        assertEquals(IntSize(1920, 1080), streamSize(IntSize(3840, 2160), phone))
        assertEquals(IntSize(640, 360), streamSize(IntSize(640, 360), phone))
    }
}
