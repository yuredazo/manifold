package dev.mkzk.manifold.hub.settings

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Bell
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.Bug
import com.composables.icons.lucide.Code
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.History
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Scale
import com.composables.icons.lucide.Shield
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.ui.BackPage
import dev.mkzk.manifold.hub.ui.PageCard
import dev.mkzk.manifold.hub.ui.PageDivider
import dev.mkzk.manifold.hub.ui.PageRow
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.outfit

private const val REPO = "https://github.com/yuredazo/manifold"

// Undoes the 46% shrink in ic_launcher_foreground, so the glyph fills its own 128 grid again.
private const val MARK_SCALE = 1f / 0.46f

@Composable
internal fun SettingsPage(
    openNotificationSettings: () -> Unit,
    openAcknowledgements: () -> Unit,
    openPrivacy: () -> Unit,
    openChangelog: () -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val uri = LocalUriHandler.current
    val open = { url: String -> runCatching { uri.openUri(url) } }
    val version = remember(context) {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull() ?: ""
    }

    BackPage(stringResource(R.string.tab_settings), onBack) {
        Column(Modifier.fillMaxWidth().padding(bottom = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Image(painterResource(R.drawable.ic_launcher_foreground), contentDescription = null, modifier = Modifier.size(64.dp).scale(MARK_SCALE))
            Text(stringResource(R.string.app_name_plain), style = outfit(22, FontWeight.SemiBold), modifier = Modifier.padding(top = 16.dp))
            Text(
                stringResource(R.string.about_tile_note, version),
                style = outfit(13),
                modifier = Modifier.padding(top = 10.dp).clip(CircleShape).background(Zinc800).height(28.dp).padding(horizontal = 10.dp, vertical = 5.dp),
            )
        }
        PageCard(label = stringResource(R.string.settings_group_app)) {
            PageRow(stringResource(R.string.settings_notifications), Lucide.Bell, onClick = openNotificationSettings)
        }
        PageCard(label = stringResource(R.string.settings_group_project)) {
            PageRow(stringResource(R.string.about_source), Lucide.Code, onClick = { open(REPO) }, external = true)
            PageDivider()
            PageRow(stringResource(R.string.about_how), Lucide.BookOpen, onClick = { open("$REPO/blob/main/docs/PROTOCOL.md") }, external = true)
            PageDivider()
            PageRow(stringResource(R.string.about_report), Lucide.Bug, onClick = { open("$REPO/blob/main/SECURITY.md") }, external = true)
            PageDivider()
            PageRow(stringResource(R.string.changelog_title), Lucide.History, onClick = openChangelog)
        }
        PageCard(label = stringResource(R.string.settings_group_legal)) {
            PageRow(stringResource(R.string.privacy_title), Lucide.Shield, onClick = openPrivacy)
            PageDivider()
            PageRow(stringResource(R.string.ack_title), Lucide.FileText, onClick = openAcknowledgements)
            PageDivider()
            PageRow(stringResource(R.string.about_license), Lucide.Scale, onClick = { open("$REPO/blob/main/LICENSE") }, value = "Apache 2.0", external = true)
        }
    }
}
