package dev.mkzk.manifold

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class ConfigTest {

    private fun rejected(block: () -> Unit) {
        try {
            block()
            fail("expected IllegalArgumentException")
        } catch (_: IllegalArgumentException) {
        }
    }

    @Test
    fun aMinimalConfigOnlyNeedsAName() {
        val config = ManifoldSender.Config("avatar")
        assertEquals(0, config.width)
        assertEquals(0, config.height)
        assertEquals(0, config.fps)
        assertEquals(Sound.NONE, config.sound)
    }

    @Test
    fun aSoundOnlyFeedKeepsItsSoundAndCannotBeTransparent() {
        val config = ManifoldSender.Config("radio", sound = Sound.ONLY)

        assertNotEquals(config, config.copy(sound = Sound.WITH_PICTURE))
        assertEquals(Sound.ONLY, config.copy(name = "other").sound)
        rejected { ManifoldSender.Config("radio", sound = Sound.ONLY, hasAlpha = true) }
        rejected { ManifoldSender.Config("avatar", hasAlpha = true).copy(sound = Sound.ONLY) }
    }

    @Test
    fun soundTravelsAsItsOwnNumberAndUnknownNumbersMeanNone() {
        Sound.entries.forEach { assertEquals(it, Sound.of(it.wire)) }
        assertEquals(listOf(0, 1, 2), listOf(Sound.NONE, Sound.WITH_PICTURE, Sound.ONLY).map { it.wire })
        listOf(-1, 3, Int.MAX_VALUE).forEach { assertEquals(Sound.NONE, Sound.of(it)) }
    }

    @Test
    fun badNamesAreRejectedBeforeAnythingIsSent() {
        rejected { ManifoldSender.Config("") }
        rejected { ManifoldSender.Config("   ") }
        rejected { ManifoldSender.Config("two\nlines") }
        rejected { ManifoldSender.Config("x".repeat(Manifold.MAX_NAME_LENGTH + 1)) }
    }

    @Test
    fun aNameAtTheLimitIsFine() {
        ManifoldSender.Config("x".repeat(Manifold.MAX_NAME_LENGTH))
    }

    @Test
    fun outOfRangeNumbersAreRejected() {
        rejected { ManifoldSender.Config("a", width = -1) }
        rejected { ManifoldSender.Config("a", height = Manifold.MAX_DIMENSION + 1) }
        rejected { ManifoldSender.Config("a", fps = Manifold.MAX_FPS + 1) }
    }

    @Test
    fun copyChangesOnlyWhatIsAsked() {
        val original = ManifoldSender.Config("avatar", width = 640, height = 480, fps = 30, sound = Sound.WITH_PICTURE)

        val bigger = original.copy(width = 1280, height = 720)

        assertEquals(ManifoldSender.Config("avatar", 1280, 720, 30, Sound.WITH_PICTURE), bigger)
        assertNotEquals(original, bigger)
    }

    @Test
    fun aFeedWithAlphaIsNotTheDefault() {
        assertFalse(ManifoldSender.Config("avatar").hasAlpha)

        val config = ManifoldSender.Config("avatar", hasAlpha = true)

        assertTrue(config.hasAlpha)
        assertNotEquals(config, config.copy(hasAlpha = false))
        assertTrue(config.copy(name = "other").hasAlpha)
    }

    @Test
    fun equalConfigsHaveEqualHashCodesAndReadableText() {
        val a = ManifoldSender.Config("avatar", 1, 2, 3, Sound.WITH_PICTURE)
        val b = ManifoldSender.Config("avatar", 1, 2, 3, Sound.WITH_PICTURE)

        assertEquals(a, b)
        assertEquals(a.hashCode(), b.hashCode())
        assertEquals("Config(name=avatar, width=1, height=2, fps=3, sound=WITH_PICTURE, hasAlpha=false)", a.toString())
    }

    @Test
    fun nameValidationIgnoresSurroundingSpaces() {
        assertTrue(Manifold.isValidName("  avatar  "))
        assertFalse(Manifold.isValidName("\t"))
    }
}
