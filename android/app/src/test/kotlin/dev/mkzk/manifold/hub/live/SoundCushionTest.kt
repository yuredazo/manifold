package dev.mkzk.manifold.hub.live

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundCushionTest {
    private val cushion = SoundCushion(6_000)

    private fun hear(waiting: Int, silent: Boolean = false, ranDry: Boolean = false) = cushion.correction(waiting, 1_000, ranDry, silent)

    private fun settle() = repeat(200) { assertEquals(0, hear(2_000)) }

    @Test
    fun aThinCushionIsFilledOnlyInSilence() {
        settle()
        repeat(100) { assertEquals(0, hear(300)) }

        assertEquals(700, hear(300, silent = true))
        assertEquals("not twice for the same shortage", 0, hear(1_000, silent = true))
    }

    @Test
    fun aThickCushionIsTrimmedOnlyInSilence() {
        settle()
        repeat(100) { assertEquals(0, hear(5_000)) }

        repeat(3) { assertEquals(SoundCushion.LEAVE_OUT, hear(5_000, silent = true)) }
        assertEquals(0, hear(2_000, silent = true))
    }

    @Test
    fun whatPilesUpWhileAPlayerStartsIsLeftOutAtOnce() {
        val leftOut = (1..30).count { hear(if (it <= 12) 5_000 else 2_000) == SoundCushion.LEAVE_OUT }

        assertEquals(3, leftOut)
    }

    @Test
    fun aHealthyCushionIsLeftAlone() {
        settle()
        repeat(200) { assertEquals(0, hear(if (it % 2 == 0) 1_100 else 3_100, silent = true)) }
    }

    @Test
    fun aPlayerThatRanDryIsFilledAtOnce() {
        settle()
        assertTrue(hear(0, ranDry = true) > 0)
    }
}
