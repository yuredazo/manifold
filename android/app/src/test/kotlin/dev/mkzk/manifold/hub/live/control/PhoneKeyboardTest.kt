package dev.mkzk.manifold.hub.live.control

import org.junit.Assert.assertEquals
import org.junit.Test

class PhoneKeyboardTest {
    private fun check(before: String, after: String, backspaces: Int, text: String) {
        val typed = typedBetween(before, after)
        assertEquals(backspaces, typed.backspaces)
        assertEquals(text, typed.text)
    }

    @Test
    fun aLetterIsTypedAsItIs() = check(" hell", " hello", 0, "o")

    @Test
    fun aCorrectionReplacesOnlyTheEndThatChanged() = check(" teh", " the ", 2, "he ")

    @Test
    fun backspaceWorksInAnEmptyField() = check(FIELD_START, "", 1, "")

    @Test
    fun anEmojiIsOneBackspace() = check(" a😀", " a", 1, "")

    @Test
    fun emojisThatShareTheirFirstHalfAreNotSplit() = check(" 😀", " 😁", 1, "😁")

    @Test
    fun enterGoesAsANewLine() = check(" dir", " dir\n", 0, "\n")
}
