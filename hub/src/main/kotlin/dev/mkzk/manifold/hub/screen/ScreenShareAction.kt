package dev.mkzk.manifold.hub.screen

import android.widget.Toast
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ScreenShare
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.ui.ShareRow

@Composable
internal fun ScreenShareRow(screenShare: ScreenShare, watchersOf: (feed: String?) -> Int, start: (withSound: Boolean) -> Unit) {
    val state by screenShare.state.collectAsStateWithLifecycle()
    val watchers = watchersOf(state.feed)
    var sheetOpen by rememberSaveable { mutableStateOf(false) }
    val context = LocalContext.current
    val failed = stringResource(R.string.screen_failed)
    LaunchedEffect(state.failed) {
        if (state.failed) {
            Toast.makeText(context, failed, Toast.LENGTH_LONG).show()
            screenShare.clearFailure()
        }
    }

    ShareRow(
        icon = Lucide.ScreenShare,
        title = stringResource(R.string.screen_row),
        status = when {
            !state.sharing -> stringResource(R.string.share_not_shared)
            watchers > 0 -> stringResource(R.string.screen_watching, watchers)
            else -> stringResource(R.string.screen_nobody_watching)
        },
        sharing = state.sharing,
        action = stringResource(if (state.sharing) R.string.screen_stop else R.string.share_action),
        onAction = { if (state.sharing) screenShare.stop() else sheetOpen = true },
        onOpen = { sheetOpen = true },
    )

    if (sheetOpen) {
        ScreenShareSheet(
            screenShare = screenShare,
            state = state,
            watchers = watchers,
            onDismiss = { sheetOpen = false },
            start = { sound ->
                sheetOpen = false
                start(sound)
            },
        )
    }
}
