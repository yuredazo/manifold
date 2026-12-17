package dev.mkzk.manifold.hub.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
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

@Composable
internal fun PrivacyPage(onBack: () -> Unit) {
    val context = LocalContext.current
    val paragraphs = remember(context) {
        context.assets.open("PRIVACY.md").bufferedReader().use { it.readLines() }.map(String::trim).filter(String::isNotEmpty)
    }
    val body = outfit(14, color = TextSecondary)
    BackPage(stringResource(R.string.privacy_title), onBack) {
        SelectionContainer {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                paragraphs.forEach { words ->
                    when {
                        words.startsWith("## ") -> Text(
                            words.removePrefix("## "),
                            style = outfit(16, FontWeight.SemiBold),
                            modifier = Modifier.padding(top = 12.dp).semantics { heading() },
                        )
                        else -> Text(words.removePrefix("- "), style = body)
                    }
                }
            }
        }
    }
}
