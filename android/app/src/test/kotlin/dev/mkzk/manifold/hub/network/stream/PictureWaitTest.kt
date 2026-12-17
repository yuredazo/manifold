package dev.mkzk.manifold.hub.network.stream

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PictureWaitTest {
    private val ms = 1_000_000L

    @Test
    fun itReachesTheTargetWithoutAVisibleStep() {
        val wait = PictureWait()
        var before = 0L
        for (frame in 1..600) {
            val current = wait.towards(150 * ms, frame * 16 * ms)
            assertTrue(current - before <= ms)
            before = current
        }
        assertEquals(150 * ms, wait.current)
    }

    @Test
    fun itGoesBackWhenNothingHasToBeWaitedFor() {
        val wait = PictureWait()
        for (frame in 1..600) wait.towards(150 * ms, frame * 16 * ms)
        for (frame in 601..1_200) wait.towards(0, frame * 16 * ms)
        assertEquals(0L, wait.current)
    }
}
