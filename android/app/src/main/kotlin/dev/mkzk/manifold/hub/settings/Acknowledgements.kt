package dev.mkzk.manifold.hub.settings

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowLeft
import com.composables.icons.lucide.Lucide
import com.mikepenz.aboutlibraries.Libs
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.ui.Edge
import dev.mkzk.manifold.hub.ui.Gutter
import dev.mkzk.manifold.hub.ui.PanelShape
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc900
import dev.mkzk.manifold.hub.ui.Zinc950
import dev.mkzk.manifold.hub.ui.outfit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

private class Credit(val name: String, val use: Int, val license: String, val text: String)

private class Notice(val name: String, val version: String?, val license: String, val text: String)

private fun apache(holder: String) = """
Copyright $holder

Licensed under the Apache License, Version 2.0 (the "License"); you may not use this software except in compliance with the License. You may obtain a copy of the License at

https://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the specific language governing permissions and limitations under the License.
""".trim()

private fun mit(holder: String) = """
Copyright (c) $holder

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
""".trim()

private val credits = listOf(
    Credit("snow", R.string.ack_snow, "MIT", mit("2021 Jake McGinty")),
    Credit("RustCrypto", R.string.ack_rustcrypto, "MIT", mit("2019-2026 The RustCrypto Project Developers")),
    Credit("Jetpack Compose", R.string.ack_compose, "Apache 2.0", apache("The Android Open Source Project")),
    Credit("Outfit", R.string.ack_outfit, "OFL 1.1", OUTFIT_OFL),
    Credit("Lucide", R.string.ack_lucide, "ISC", LUCIDE_ISC),
    Credit("Reorderable", R.string.ack_reorderable, "Apache 2.0", apache("Calvin Liang")),
    Credit("Kotlin", R.string.ack_kotlin, "Apache 2.0", apache("JetBrains s.r.o. and Kotlin Programming Language contributors")),
    Credit("Rust", R.string.ack_rust, "Apache 2.0", apache("The Rust Project Developers")),
    Credit("kotlinx.coroutines", R.string.ack_coroutines, "Apache 2.0", apache("JetBrains s.r.o. and contributors")),
)

private fun libraries(context: Context): List<Notice> {
    val json = context.resources.openRawResource(R.raw.aboutlibraries).bufferedReader().use { it.readText() }
    val java = Libs.Builder().withJson(json).build().libraries
        .filterNot { it.uniqueId.startsWith("dev.mkzk") }
        .map { library ->
            Notice(
                library.name,
                library.artifactVersion,
                library.licenses.joinToString(" or ") { it.spdxId ?: it.name },
                library.licenses.joinToString("\n\n") { it.licenseContent ?: it.url.orEmpty() }.ifEmpty { library.website.orEmpty() },
            )
        }
    return (java + rustCrates(context)).sortedBy { it.name.lowercase() }
}

private fun rustCrates(context: Context): List<Notice> {
    val root = JSONObject(context.assets.open("rust_crates.json").bufferedReader().use { it.readText() })
    val texts = root.getJSONArray("texts")
    val crates = root.getJSONArray("crates")
    return (0 until crates.length()).map { i ->
        val crate = crates.getJSONObject(i)
        val ids = crate.getJSONArray("texts")
        Notice(
            crate.getString("name"),
            crate.getString("version"),
            crate.getString("license"),
            (0 until ids.length()).joinToString("\n\n") { texts.getString(ids.getInt(it)) },
        )
    }
}

@Composable
internal fun AcknowledgementsPage(onBack: () -> Unit) {
    val context = LocalContext.current
    val found by produceState<List<Notice>?>(null) {
        value = withContext(Dispatchers.IO) { runCatching { libraries(context) }.getOrDefault(emptyList()) }
    }
    var openName by rememberSaveable { mutableStateOf<String?>(null) }
    val creditNotices = credits.map { Notice(it.name, null, it.license, it.text) }
    val open = (creditNotices + found.orEmpty()).firstOrNull { it.name == openName }
    BackHandler { if (openName != null) openName = null else onBack() }
    Column(Modifier.fillMaxSize().background(Zinc950).statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton({ if (openName != null) openName = null else onBack() }) {
                Icon(Lucide.ArrowLeft, stringResource(R.string.common_back), Modifier.size(20.dp), tint = Zinc50)
            }
            Text(
                open?.name ?: stringResource(R.string.ack_title),
                style = outfit(18, FontWeight.SemiBold),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(end = Gutter),
            )
        }
        if (open != null) {
            SelectionContainer {
                Text(
                    remember(open) { reflow(open.text) },
                    style = outfit(13, color = TextSecondary),
                    modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(horizontal = Gutter, vertical = 12.dp),
                )
            }
        } else {
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(start = Gutter, end = Gutter, top = 8.dp, bottom = Gutter),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                item {
                    Text(stringResource(R.string.ack_intro), style = outfit(13, color = TextSecondary, balanced = true), modifier = Modifier.padding(bottom = 8.dp))
                }
                items(credits, key = { "credit:${it.name}" }) { credit -> CreditCard(credit) { openName = credit.name } }
                found?.let { libraries ->
                    item { SectionTitle(stringResource(R.string.ack_all), libraries.size) }
                    items(libraries, key = { "library:${it.name}:${it.version}" }) { NoticeRow(it) { openName = it.name } }
                }
                item { Spacer(Modifier.navigationBarsPadding()) }
            }
        }
    }
}

@Composable
private fun CreditCard(credit: Credit, onClick: () -> Unit) {
    Surface(
        Modifier.fillMaxWidth().clip(PanelShape).clickable(role = Role.Button, onClick = onClick),
        shape = PanelShape,
        color = Zinc900,
        border = BorderStroke(1.dp, Edge),
    ) {
        Column(Modifier.padding(horizontal = Gutter, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(credit.name, Modifier.weight(1f), style = outfit(15, FontWeight.Medium))
                Text(credit.license, style = outfit(12, color = TextSecondary))
            }
            Text(stringResource(credit.use), style = outfit(13, color = TextSecondary, balanced = true))
        }
    }
}

@Composable
private fun SectionTitle(title: String, count: Int) {
    Row(Modifier.fillMaxWidth().padding(top = 24.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = outfit(14, FontWeight.Medium))
        Text("$count", style = outfit(13, color = TextSecondary))
    }
}

@Composable
private fun NoticeRow(notice: Notice, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clip(PanelShape).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(notice.name, style = outfit(14), maxLines = 1, overflow = TextOverflow.Ellipsis)
            notice.version?.let { Text(it, style = outfit(12, color = TextSecondary), maxLines = 1) }
        }
        Text(notice.license, Modifier.widthIn(max = 144.dp), style = outfit(12, color = TextSecondary), textAlign = TextAlign.End, maxLines = 2)
    }
}

private val ListItem = Regex("""^([-*\u2022]|\(?[0-9a-zA-Z]{1,3}[.)])\s""")

private fun reflow(text: String): String = text.replace("\r\n", "\n").split(Regex("""\n\s*\n""")).joinToString("\n\n") { paragraph ->
    paragraph.lines().map { it.trim() }.filter { it.isNotEmpty() }.fold("") { joined, line ->
        when {
            joined.isEmpty() -> line
            ListItem.containsMatchIn(line) -> "$joined\n$line"
            else -> "$joined $line"
        }
    }
}
