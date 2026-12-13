package dev.mkzk.manifold.hub.network.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Gauge
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Scale
import com.composables.icons.lucide.Waves
import com.composables.icons.lucide.Zap
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.network.StreamPreference
import dev.mkzk.manifold.hub.network.stream.StreamProfile
import dev.mkzk.manifold.hub.ui.IconBadge
import dev.mkzk.manifold.hub.ui.ListRow
import dev.mkzk.manifold.hub.ui.Sheet
import dev.mkzk.manifold.hub.ui.SheetHeader
import dev.mkzk.manifold.hub.ui.SheetList
import dev.mkzk.manifold.hub.ui.SheetListRow
import dev.mkzk.manifold.hub.ui.SquareIcon
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.outfit

@Composable
internal fun DelayRow(preference: StreamPreference) {
    val chosen by preference.profile.collectAsState()
    var open by remember { mutableStateOf(false) }
    ListRow(
        title = stringResource(R.string.devices_delay),
        subtitle = stringResource(shortOf(chosen)),
        subtitleMaxLines = 1,
        leading = { IconBadge(Lucide.Gauge) },
        trailing = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(stringResource(titleOf(chosen)), style = outfit(14, color = TextSecondary), maxLines = 1)
                Icon(Lucide.ChevronRight, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(18.dp))
            }
        },
        onClick = { open = true },
    )
    if (open) {
        Sheet(onDismiss = { open = false }) { modal ->
            SheetHeader(stringResource(R.string.devices_delay))
            SheetList {
                StreamProfile.entries.forEach { profile ->
                    SheetListRow(
                        title = stringResource(titleOf(profile)),
                        subtitle = stringResource(bodyOf(profile)),
                        selected = profile == chosen,
                        role = Role.RadioButton,
                        leading = { SquareIcon(iconOf(profile), active = profile == chosen) },
                        onClick = {
                            preference.choose(profile)
                            modal.close { open = false }
                        },
                    )
                }
            }
        }
    }
}

private fun iconOf(profile: StreamProfile) = when (profile) {
    StreamProfile.LowLatency -> Lucide.Zap
    StreamProfile.Balanced -> Lucide.Scale
    StreamProfile.Smooth -> Lucide.Waves
}

private fun titleOf(profile: StreamProfile) = when (profile) {
    StreamProfile.LowLatency -> R.string.stream_low_title
    StreamProfile.Balanced -> R.string.stream_balanced_title
    StreamProfile.Smooth -> R.string.stream_smooth_title
}

private fun bodyOf(profile: StreamProfile) = when (profile) {
    StreamProfile.LowLatency -> R.string.stream_low_body
    StreamProfile.Balanced -> R.string.stream_balanced_body
    StreamProfile.Smooth -> R.string.stream_smooth_body
}

private fun shortOf(profile: StreamProfile) = when (profile) {
    StreamProfile.LowLatency -> R.string.stream_low_short
    StreamProfile.Balanced -> R.string.stream_balanced_short
    StreamProfile.Smooth -> R.string.stream_smooth_short
}
