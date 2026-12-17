package dev.mkzk.manifold.hub.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.ui.BackPage
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.outfit

internal fun parseChangelog(markdown: String): List<Pair<String, List<String>>> {
    val versions = mutableListOf<Pair<String, MutableList<String>>>()
    markdown.lineSequence().forEach { line ->
        when {
            line.startsWith("## ") -> versions += line.removePrefix("## ").trim() to mutableListOf()
            line.startsWith("- ") -> versions.lastOrNull()?.second?.add(line.removePrefix("- ").trim())
        }
    }
    return versions
}

@Composable
internal fun ChangelogPage(onBack: () -> Unit) {
    val context = LocalContext.current
    val versions = remember(context) { parseChangelog(context.assets.open("CHANGELOG.md").bufferedReader().use { it.readText() }) }
    BackPage(stringResource(R.string.changelog_title), onBack) {
        SelectionContainer {
            Column(verticalArrangement = Arrangement.spacedBy(24.dp)) {
                versions.forEach { (version, lines) ->
                    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(version, style = outfit(16, FontWeight.SemiBold), modifier = Modifier.semantics { heading() })
                        lines.forEach { Text(it, style = outfit(14, color = TextSecondary)) }
                    }
                }
            }
        }
    }
}
