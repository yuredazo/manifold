package dev.mkzk.manifold.hub.live

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BellOff
import com.composables.icons.lucide.Hourglass
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Play
import com.composables.icons.lucide.Tv
import com.composables.icons.lucide.Video
import com.composables.icons.lucide.Volume2
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.broker.Access
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.broker.SenderRow
import dev.mkzk.manifold.hub.broker.Snapshot
import dev.mkzk.manifold.hub.broker.SubscriptionRow
import dev.mkzk.manifold.hub.broker.ui.PendingBanner
import dev.mkzk.manifold.hub.network.CopiedText
import dev.mkzk.manifold.hub.network.PadRumble
import dev.mkzk.manifold.hub.network.REMOTE_PREFIX
import dev.mkzk.manifold.hub.network.RemoteAction
import dev.mkzk.manifold.hub.ui.Banner
import dev.mkzk.manifold.hub.ui.EmptyNotice
import dev.mkzk.manifold.hub.ui.Gutter
import dev.mkzk.manifold.hub.ui.IconBadge
import dev.mkzk.manifold.hub.ui.ListRow
import dev.mkzk.manifold.hub.ui.Panel
import dev.mkzk.manifold.hub.ui.SmallButton
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.outfit
import kotlinx.coroutines.flow.Flow

internal class SourceStatus(val online: Boolean, val latencyMs: Int?)

private data class Tile(val name: String, val feed: SenderRow?, val watchers: List<SubscriptionRow>)

private fun tilesOf(snapshot: Snapshot): List<Tile> {
    // A name somebody watches stays on screen even while nobody sends it.
    val names = (snapshot.senders.map { it.name } + snapshot.subscriptions.map { it.senderName }).distinct()
    return names.map { name ->
        Tile(name, snapshot.senders.firstOrNull { it.name == name }, snapshot.subscriptions.filter { it.senderName == name })
    }
}

private const val LOCAL = ""
private const val WAITING = "?"

// Remote feeds are registered under the other device's key, so that key is the source.
private fun Tile.sourceKey() = when {
    feed == null -> WAITING
    feed.packageName.startsWith(REMOTE_PREFIX) -> feed.packageName
    else -> LOCAL
}

@Composable
internal fun LiveScreen(
    registry: Registry,
    snapshot: Snapshot,
    titles: Map<String, String>,
    stats: Map<String, PreviewStats>,
    sources: Map<String, SourceStatus>,
    controllable: Set<String>,
    captured: Set<String>,
    sendInput: (String, RemoteAction) -> Unit,
    rumbles: Flow<PadRumble>,
    copied: Flow<CopiedText>,
    notificationsOn: Boolean,
    openNotificationSettings: () -> Unit,
    contentPadding: PaddingValues,
    thisPhone: @Composable () -> Unit,
) {
    val ownPackage = LocalContext.current.packageName
    // The hub's own screen and camera are the share rows above, so they are not listed again.
    val bySource = tilesOf(snapshot).filter { it.feed?.packageName != ownPackage }.groupBy { it.sourceKey() }
    // Saved, so turning the phone does not close the preview.
    var previewed by rememberSaveable { mutableStateOf<String?>(null) }
    // A feed that stops being sent leaves the preview waiting, since its sender usually comes back.
    var lastSeen by remember { mutableStateOf<SenderRow?>(null) }
    val current = snapshot.senders.firstOrNull { it.name == previewed }
    SideEffect { if (current != null) lastSeen = current }
    previewed?.let { name ->
        val known = current ?: lastSeen?.takeIf { it.name == name } ?: SenderRow(name, "", "", 0, 0, 0, false, 0)
        FeedPreview(registry, known, title = titles[name] ?: name, stats = stats[name], live = current != null, canControl = name in controllable, captured = captured, sendInput = sendInput, rumbles = rumbles, copied = copied) {
            previewed = null
        }
    }
    val onPreview = { name: String -> previewed = name }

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
        if (!notificationsOn) {
            item(key = "notifications") { NotificationsOff(openNotificationSettings) }
        }
        items(snapshot.pending, key = { "pending-${it.packageName}" }) { PendingBanner(it, registry) }
        item(key = "source-local") {
            Panel(title = stringResource(R.string.devices_this_phone)) {
                thisPhone()
                bySource[LOCAL]?.forEach { FeedRow(it, titles[it.name], previewable = true, onPreview = { onPreview(it.name) }) }
            }
        }
        items(bySource.keys.filter { it.startsWith(REMOTE_PREFIX) }, key = { "source-$it" }) { key ->
            val tiles = bySource.getValue(key)
            SourcePanel(tiles.first().feed?.app.orEmpty(), statusText(sources[key]), tiles, titles, onPreview)
        }
        bySource[WAITING]?.let { tiles ->
            item(key = "source-waiting") {
                SourcePanel(stringResource(R.string.live_waiting_sender), meta = null, tiles = tiles, titles = titles, onPreview = onPreview)
            }
        }
        if (bySource.isEmpty()) {
            item(key = "empty") {
                EmptyNotice(Lucide.Tv, stringResource(R.string.live_empty_title), stringResource(R.string.live_empty_body), Modifier.padding(top = 24.dp))
            }
        }
    }
}

@Composable
private fun statusText(status: SourceStatus?): String? {
    if (status == null) return null
    if (!status.online) return stringResource(R.string.device_offline).replaceFirstChar { it.titlecase() }
    return listOfNotNull(stringResource(R.string.device_online), status.latencyMs?.let { stringResource(R.string.device_latency, it) })
        .joinToString(" · ")
        .replaceFirstChar { it.titlecase() }
}

@Composable
private fun SourcePanel(title: String, meta: String?, tiles: List<Tile>, titles: Map<String, String>, onPreview: (String) -> Unit) {
    Panel(title = title, meta = meta) {
        tiles.forEach { tile ->
            FeedRow(tile, titles[tile.name], previewable = tile.feed != null, onPreview = { onPreview(tile.name) })
        }
    }
}

@Composable
private fun NotificationsOff(openSettings: () -> Unit) {
    Banner(Lucide.BellOff) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(R.string.notifications_off), style = outfit(13, color = TextSecondary), modifier = Modifier.weight(1f))
            SmallButton(stringResource(R.string.notifications_turn_on), onClick = openSettings)
        }
    }
}

private const val MAX_WATCHERS = 3

@Composable
private fun FeedRow(tile: Tile, announcedTitle: String?, previewable: Boolean, onPreview: () -> Unit) {
    val feed = tile.feed
    val remote = feed?.packageName?.startsWith(REMOTE_PREFIX) == true
    // A feed from another device is named "window (device)", and the device is the title of its panel.
    val title = announcedTitle ?: feed?.let { tile.name.removeSuffix(" (${it.app})") } ?: tile.name
    val watchers = if (tile.watchers.isEmpty()) {
        null
    } else {
        val names = tile.watchers.take(MAX_WATCHERS).map { watcherLabel(it) }
        val more = tile.watchers.size - MAX_WATCHERS
        stringResource(R.string.feed_watched_by, (names + listOfNotNull(if (more > 0) stringResource(R.string.feed_more_watchers, more) else null)).joinToString(", "))
    }
    val meta = if (feed == null) {
        listOfNotNull(stringResource(R.string.feed_not_announced), watchers)
    } else {
        buildList {
            if (!remote) add(feed.app)
            if (feed.soundOnly) {
                add(stringResource(R.string.feed_sound_only))
            } else {
                if (feed.width > 0 && feed.height > 0) add("${feed.width}x${feed.height}")
                if (feed.fps > 0) add("${feed.fps} fps")
            }
            if (watchers != null) add(watchers)
        }
    }.joinToString(" · ")
    val icon = when {
        feed == null -> Lucide.Hourglass
        feed.soundOnly -> Lucide.Volume2
        else -> Lucide.Video
    }
    ListRow(
        title = title,
        titleMaxLines = 1,
        subtitle = meta,
        subtitleMaxLines = 1,
        leading = { IconBadge(icon, active = tile.watchers.isNotEmpty()) },
        trailing = if (previewable) {
            { Icon(Lucide.Play, contentDescription = stringResource(R.string.feed_tap_preview), tint = Zinc50, modifier = Modifier.padding(horizontal = 12.dp).size(20.dp)) }
        } else {
            null
        },
        onClick = if (previewable) onPreview else null,
    )
}

@Composable
private fun watcherLabel(row: SubscriptionRow): String {
    val status = when {
        row.access == Access.BLOCKED -> R.string.watch_short_blocked
        row.access == Access.ASK -> R.string.watch_short_pending
        row.live -> null
        else -> R.string.watch_short_waiting
    }
    return if (status == null) row.receiverApp else "${row.receiverApp} (${stringResource(status)})"
}
