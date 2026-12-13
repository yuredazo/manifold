package dev.mkzk.manifold.hub.broker.ui

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.broker.Access
import dev.mkzk.manifold.hub.broker.PendingRow
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.ui.ButtonKind
import dev.mkzk.manifold.hub.ui.ChoiceModal
import dev.mkzk.manifold.hub.ui.DangerInk
import dev.mkzk.manifold.hub.ui.ModalAction
import dev.mkzk.manifold.hub.ui.outfit

// Only an answer closes it, so a request is never waved away unseen.
@Composable
internal fun RequestModal(row: PendingRow, registry: Registry) {
    ChoiceModal(
        title = stringResource(R.string.request_title, row.app),
        message = row.packageName,
        actions = listOf(
            ModalAction(stringResource(R.string.action_block), ButtonKind.Quiet) { registry.setAccess(row.packageName, Access.BLOCKED) },
            ModalAction(stringResource(R.string.action_allow), ButtonKind.Main) { registry.setAccess(row.packageName, Access.ALLOWED) },
        ),
        onDismiss = {},
        dismissible = false,
        icon = { AppIcon(row.packageName, 56.dp) },
        body = if (row.certificateChanged) {
            { Text(stringResource(R.string.cert_changed_pending), style = outfit(13, color = DangerInk, balanced = true), textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth()) }
        } else {
            null
        },
    )
}
