package dev.mkzk.manifold.hub.broker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.graphics.drawable.toBitmap
import com.composables.icons.lucide.Ban
import com.composables.icons.lucide.Box
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.CircleQuestionMark
import com.composables.icons.lucide.Lucide
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.broker.Access
import dev.mkzk.manifold.hub.broker.AppRow
import dev.mkzk.manifold.hub.broker.PendingRow
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.ui.DangerInk
import dev.mkzk.manifold.hub.ui.EmptyNotice
import dev.mkzk.manifold.hub.ui.Gutter
import dev.mkzk.manifold.hub.ui.ListRow
import dev.mkzk.manifold.hub.ui.Panel
import dev.mkzk.manifold.hub.ui.Sheet
import dev.mkzk.manifold.hub.ui.SheetList
import dev.mkzk.manifold.hub.ui.SheetListRow
import dev.mkzk.manifold.hub.ui.SquareIcon
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.outfit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun AppsScreen(registry: Registry, apps: List<AppRow>, pending: List<PendingRow>, contentPadding: PaddingValues) {
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    // An app waiting for an answer is in the request modal, so it is not listed twice.
    val asking = pending.map { it.packageName }.toSet()
    val groups = listOf(R.string.access_allowed to Access.ALLOWED, R.string.menu_ask to Access.ASK, R.string.access_blocked to Access.BLOCKED)
        .map { (title, access) -> title to apps.filter { it.access == access && it.packageName !in asking } }
        .filter { it.second.isNotEmpty() }
    if (groups.isEmpty()) {
        Box(Modifier.fillMaxSize().padding(contentPadding), contentAlignment = Alignment.Center) {
            EmptyNotice(Lucide.Box, stringResource(R.string.apps_empty_title), stringResource(R.string.apps_empty_body))
        }
    } else {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = Gutter,
                end = Gutter,
                top = contentPadding.calculateTopPadding() + 16.dp,
                bottom = contentPadding.calculateBottomPadding() + 24.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            groups.forEach { (title, group) ->
                item(key = "apps-$title") {
                    Panel(title = stringResource(title)) {
                        group.forEach { app -> AppItem(app, onClick = { chosen = app.packageName }) }
                    }
                }
            }
        }
    }
    apps.firstOrNull { it.packageName == chosen }?.let { app ->
        AccessSheet(app, onPick = { registry.setAccess(app.packageName, it) }, onDismiss = { chosen = null })
    }
}

@Composable
internal fun AppIcon(packageName: String, size: Dp) {
    val context = LocalContext.current
    val px = with(LocalDensity.current) { size.roundToPx() }
    val icon by produceState<ImageBitmap?>(null, packageName, px) {
        value = withContext(Dispatchers.IO) {
            runCatching { context.packageManager.getApplicationIcon(packageName).toBitmap(px, px).asImageBitmap() }.getOrNull()
        }
    }
    val shape = RoundedCornerShape(size / 4)
    val bitmap = icon
    if (bitmap != null) {
        Image(bitmap, contentDescription = null, modifier = Modifier.size(size).clip(shape))
    } else {
        Box(Modifier.size(size).background(Zinc800, shape), contentAlignment = Alignment.Center) {
            Icon(Lucide.Box, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(size / 2))
        }
    }
}

@Composable
private fun AppItem(app: AppRow, onClick: () -> Unit) {
    ListRow(
        title = app.app,
        titleMaxLines = 1,
        subtitle = when {
            app.access == Access.BLOCKED -> stringResource(R.string.apps_no_feeds)
            app.connected -> stringResource(R.string.app_connected)
            else -> app.packageName
        },
        subtitleMaxLines = 1,
        leading = { AppIcon(app.packageName, 40.dp) },
        trailing = { Icon(Lucide.ChevronRight, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(18.dp)) },
        onClick = onClick,
        below = {
            if (app.certificateChanged) {
                Text(stringResource(R.string.cert_changed), style = outfit(13, color = DangerInk), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        },
    )
}

private class AccessLook(val icon: ImageVector, val hint: Int, val menu: Int)

private fun look(access: Access) = when (access) {
    Access.ALLOWED -> AccessLook(Lucide.Check, R.string.menu_allow_hint, R.string.menu_allow)
    Access.ASK -> AccessLook(Lucide.CircleQuestionMark, R.string.menu_ask_hint, R.string.menu_ask)
    Access.BLOCKED -> AccessLook(Lucide.Ban, R.string.menu_block_hint, R.string.menu_block)
}

@Composable
private fun AccessSheet(app: AppRow, onPick: (Access) -> Unit, onDismiss: () -> Unit) {
    Sheet(onDismiss) { modal ->
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            AppIcon(app.packageName, 48.dp)
            Column(Modifier.padding(start = 12.dp).weight(1f)) {
                Text(app.app, style = outfit(18, FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(app.packageName, style = outfit(13, color = TextSecondary), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        SheetList {
            listOf(Access.ALLOWED, Access.ASK, Access.BLOCKED).forEach { option ->
                val shown = look(option)
                val picked = app.access == option
                SheetListRow(
                    title = stringResource(shown.menu),
                    subtitle = stringResource(shown.hint),
                    selected = picked,
                    role = Role.RadioButton,
                    leading = { SquareIcon(shown.icon, active = picked) },
                    onClick = { modal.close { onPick(option); onDismiss() } },
                )
            }
        }
    }
}
