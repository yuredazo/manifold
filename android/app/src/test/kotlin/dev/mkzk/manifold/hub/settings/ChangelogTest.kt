package dev.mkzk.manifold.hub.settings

import dev.mkzk.manifold.hub.BuildConfig
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ChangelogTest {

    @Test
    fun theNewestEntryIsThisVersion() {
        val versions = parseChangelog(File("../CHANGELOG.md").readText())

        assertEquals(BuildConfig.VERSION_NAME, versions.first().first)
        assertTrue(versions.all { (_, lines) -> lines.isNotEmpty() })
    }

    @Test
    fun linesBelongToTheVersionAboveThem() {
        val parsed = parseChangelog("# Changelog\n\n## 0.2.0\n\n- Two\n- Three\n\n## 0.1.0\n\n- One\n")

        assertEquals(listOf("0.2.0" to listOf("Two", "Three"), "0.1.0" to listOf("One")), parsed)
    }
}
