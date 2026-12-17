package dev.mkzk.manifold.hub.network.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.SystemClock
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.CircleAlert
import com.composables.icons.lucide.Copy
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.FingerprintPattern
import com.composables.icons.lucide.Globe
import com.composables.icons.lucide.Keyboard
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Monitor
import com.composables.icons.lucide.Plus
import com.composables.icons.lucide.Search
import com.composables.icons.lucide.Upload
import com.composables.icons.lucide.Wifi
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.network.Network
import dev.mkzk.manifold.hub.network.NetworkService
import dev.mkzk.manifold.hub.network.NetworkState
import dev.mkzk.manifold.hub.network.PairingUi
import dev.mkzk.manifold.hub.network.StreamPreference
import dev.mkzk.manifold.hub.network.fetchPublicAddress
import dev.mkzk.manifold.hub.network.protocol.Control
import dev.mkzk.manifold.hub.network.protocol.Device
import dev.mkzk.manifold.hub.network.protocol.readableFingerprint
import dev.mkzk.manifold.hub.network.stream.StreamSnapshot
import dev.mkzk.manifold.hub.network.stream.details
import dev.mkzk.manifold.hub.network.stream.headline
import dev.mkzk.manifold.hub.ui.Banner
import dev.mkzk.manifold.hub.ui.ButtonKind
import dev.mkzk.manifold.hub.ui.ChoiceModal
import dev.mkzk.manifold.hub.ui.ConfirmModal
import dev.mkzk.manifold.hub.ui.EmptyNotice
import dev.mkzk.manifold.hub.ui.Gutter
import dev.mkzk.manifold.hub.ui.IconBadge
import dev.mkzk.manifold.hub.ui.ListRow
import dev.mkzk.manifold.hub.ui.ModalAction
import dev.mkzk.manifold.hub.ui.ModalButton
import dev.mkzk.manifold.hub.ui.Outfit
import dev.mkzk.manifold.hub.ui.Panel
import dev.mkzk.manifold.hub.ui.Sheet
import dev.mkzk.manifold.hub.ui.SheetHeader
import dev.mkzk.manifold.hub.ui.SheetList
import dev.mkzk.manifold.hub.ui.SheetListRow
import dev.mkzk.manifold.hub.ui.SheetNote
import dev.mkzk.manifold.hub.ui.SmallButton
import dev.mkzk.manifold.hub.ui.SquareIcon
import dev.mkzk.manifold.hub.ui.SwitchRow
import dev.mkzk.manifold.hub.ui.TextModal
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.Zinc950
import dev.mkzk.manifold.hub.ui.outfit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private val PairButtonHeight = 48.dp
private val PairButtonGap = 12.dp
private val ReadoutShape = RoundedCornerShape(16.dp)
private val CodeStyle = TextStyle(fontFamily = Outfit, fontWeight = FontWeight.SemiBold, fontSize = 36.sp, letterSpacing = 6.sp, color = Zinc50, fontFeatureSettings = "tnum")

@Composable
internal fun DevicesScreen(network: Network, streaming: StreamPreference, state: NetworkState, devices: List<Device>, contentPadding: PaddingValues) {
    val context = LocalContext.current
    var typingAddress by remember { mutableStateOf(false) }
    var pairSheet by remember { mutableStateOf(false) }
    var detailsSheet by remember { mutableStateOf(false) }
    var openDevice by rememberSaveable { mutableStateOf<String?>(null) }
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(1000)
            now = SystemClock.elapsedRealtime()
        }
    }

    val bottom = contentPadding.calculateBottomPadding()
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = Gutter,
                end = Gutter,
                top = contentPadding.calculateTopPadding() + 16.dp,
                bottom = bottom + PairButtonHeight + PairButtonGap + 24.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(24.dp),
        ) {
            item {
                Panel(title = stringResource(R.string.devices_this_phone)) {
                    SwitchRow(
                        title = stringResource(R.string.devices_accept),
                        checked = state.listening,
                        onChange = { on -> if (on) NetworkService.start(context) else NetworkService.stop(context) },
                        icon = Lucide.Wifi,
                        subtitle = when {
                            !state.listening -> stringResource(R.string.devices_off)
                            state.addresses.isEmpty() -> stringResource(R.string.devices_no_address)
                            else -> stringResource(R.string.devices_reachable_at, state.addresses.first())
                        },
                    )
                    ListRow(
                        title = stringResource(R.string.devices_details),
                        subtitle = readableFingerprint(network.identity.fingerprint),
                        leading = { IconBadge(Lucide.FingerprintPattern) },
                        trailing = { Chevron() },
                        onClick = { detailsSheet = true },
                    )
                    DelayRow(streaming)
                }
            }
            item {
                Panel(title = stringResource(R.string.devices_paired_header)) {
                    if (devices.isEmpty()) {
                        EmptyNotice(Lucide.Monitor, stringResource(R.string.devices_none_title), stringResource(R.string.devices_none_body))
                    }
                    devices.forEachIndexed { index, device ->
                        DeviceRow(device, online = device.publicKey in state.online, latency = state.latencyMs[device.publicKey], onClick = { openDevice = device.publicKey })
                    }
                }
            }
        }
        Row(
            Modifier
                .align(Alignment.BottomCenter)
                .padding(start = Gutter, end = Gutter, bottom = bottom + PairButtonGap)
                .fillMaxWidth()
                .height(PairButtonHeight)
                .shadow(6.dp, CircleShape)
                .clip(CircleShape)
                .background(Zinc50)
                .clickable(role = Role.Button) { pairSheet = true },
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Lucide.Plus, contentDescription = null, tint = Zinc950, modifier = Modifier.size(20.dp))
            Text(stringResource(R.string.devices_pair), style = outfit(16, FontWeight.Medium, Zinc950))
        }
    }

    if (pairSheet) {
        Sheet(onDismiss = { pairSheet = false }) { modal ->
            DisposableEffect(Unit) {
                network.listenForNearby()
                onDispose { network.stopListeningForNearby() }
            }
            val nearby by network.nearby.collectAsStateWithLifecycle()
            SheetHeader(stringResource(R.string.devices_pair))
            SheetList(label = stringResource(R.string.pair_nearby_title)) {
                if (nearby.isEmpty()) {
                    SheetListRow(
                        title = stringResource(R.string.pair_nearby_looking),
                        subtitle = stringResource(R.string.pair_nearby_hint),
                        onClick = null,
                        leading = { SquareIcon(Lucide.Search) },
                        trailing = { CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp) },
                    )
                }
                nearby.forEachIndexed { index, found ->
                    SheetListRow(
                        title = found.name,
                        subtitle = "${found.host} · ${readableFingerprint(found.id)}",
                        leading = { SquareIcon(Lucide.Monitor) },
                        trailing = { Chevron() },
                        onClick = {
                            modal.close {
                                pairSheet = false
                                NetworkService.start(context)
                                network.pair("${found.host}:${found.port}")
                            }
                        },
                    )
                }
            }
            SheetList {
                SheetListRow(
                    title = stringResource(R.string.pair_enter_title),
                    subtitle = stringResource(R.string.pair_enter_body),
                    leading = { SquareIcon(Lucide.Keyboard) },
                    trailing = { Chevron() },
                    onClick = {
                        modal.close {
                            pairSheet = false
                            typingAddress = true
                        }
                    },
                )
                val openFor = state.pairingOpenUntil - now
                if (openFor > 0) {
                    SheetListRow(
                        title = stringResource(R.string.devices_pairing_open, "%d:%02d".format(openFor / 60_000, openFor / 1000 % 60)),
                        subtitle = stringResource(R.string.pair_open_hint),
                        onClick = null,
                        leading = { SquareIcon(Lucide.Wifi, active = true) },
                        trailing = { SmallButton(stringResource(R.string.common_close), onClick = network::closePairing) },
                    )
                } else {
                    SheetListRow(
                        title = stringResource(R.string.pair_show_title),
                        subtitle = stringResource(R.string.pair_show_body),
                        leading = { SquareIcon(Lucide.Wifi) },
                        onClick = {
                            NetworkService.start(context)
                            network.openPairing()
                        },
                    )
                }
            }
        }
    }

    if (detailsSheet) {
        Sheet(onDismiss = { detailsSheet = false }) {
            SheetHeader(stringResource(R.string.devices_details))
            SheetList {
                SheetListRow(
                    title = stringResource(R.string.device_fingerprint),
                    subtitle = readableFingerprint(network.identity.fingerprint),
                    onClick = null,
                    leading = { SquareIcon(Lucide.FingerprintPattern) },
                )
                if (state.listening) {
                    state.addresses.forEach {
                        AddressRow(stringResource(R.string.address_local), it)
                    }
                    PublicAddress(state.port)
                }
            }
            if (!state.listening) SheetNote(stringResource(R.string.devices_details_off))
        }
    }

    val shown = devices.firstOrNull { it.publicKey == openDevice }
    if (openDevice != null && shown == null) openDevice = null
    if (shown != null) {
        DeviceSheet(
            network,
            shown,
            online = shown.publicKey in state.online,
            latency = state.latencyMs[shown.publicKey],
            offered = state.remoteFeeds[shown.publicKey].orEmpty().map { it.name },
            streams = state.streams.filter { it.deviceKey == shown.publicKey },
            refused = state.refused[shown.publicKey].orEmpty(),
            onDismiss = { openDevice = null },
        )
    }

    if (typingAddress) {
        AddressDialog(
            onDismiss = { typingAddress = false },
            onPair = {
                typingAddress = false
                NetworkService.start(context)
                network.pair(it)
            },
        )
    }
}

@Composable
private fun DeviceRow(device: Device, online: Boolean, latency: Int?, onClick: () -> Unit) {
    val summary = buildList {
        add(stringResource(if (online) R.string.device_online else R.string.device_offline))
        if (online && latency != null) add(stringResource(R.string.device_latency, latency))
        if (device.receive) add(stringResource(R.string.device_receiving))
        if (device.send) add(stringResource(R.string.device_sharing))
    }.joinToString(" · ").replaceFirstChar { it.uppercase() }
    ListRow(
        title = device.name,
        subtitle = summary,
        leading = { IconBadge(Lucide.Monitor, active = online) },
        trailing = { Chevron() },
        onClick = onClick,
    )
}

@Composable
private fun DeviceSheet(
    network: Network,
    device: Device,
    online: Boolean,
    latency: Int?,
    offered: List<String>,
    streams: List<StreamSnapshot>,
    refused: Map<String, Control.Refusal>,
    onDismiss: () -> Unit,
) {
    var confirming by remember { mutableStateOf(false) }
    Sheet(onDismiss) {
        val status = listOfNotNull(
            stringResource(if (online) R.string.device_online else R.string.device_offline),
            latency?.takeIf { online }?.let { stringResource(R.string.device_latency, it) },
        ).joinToString(" · ").replaceFirstChar { it.uppercase() }
        SheetHeader(device.name, status) { IconBadge(Lucide.Monitor, active = online) }
        SheetList {
            SheetListRow(
                title = stringResource(R.string.device_receive),
                subtitle = if (online && device.receive) offersText(offered) else stringResource(R.string.device_receive_hint),
                role = Role.Switch,
                leading = { SquareIcon(Lucide.Download, active = device.receive) },
                trailing = { Switch(checked = device.receive, onCheckedChange = null) },
                onClick = { network.setReceive(device.publicKey, !device.receive) },
            )
            SheetListRow(
                title = stringResource(R.string.device_send),
                subtitle = stringResource(R.string.device_send_hint),
                role = Role.Switch,
                leading = { SquareIcon(Lucide.Upload, active = device.send) },
                trailing = { Switch(checked = device.send, onCheckedChange = null) },
                onClick = { network.setSend(device.publicKey, !device.send) },
            )
        }
        if (streams.isNotEmpty()) {
            SheetList(label = stringResource(R.string.device_streams)) {
                Column(
                    Modifier.fillMaxWidth().background(Zinc800, ReadoutShape).padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    streams.forEach { StreamReadout(it) }
                }
            }
        }
        refused.forEach { (feed, reason) ->
            Banner(Lucide.CircleAlert, error = true) {
                Text(stringResource(refusalText(reason), feed), style = outfit(13))
            }
        }
        SheetList(label = stringResource(R.string.device_details)) {
            SheetListRow(
                title = stringResource(R.string.device_fingerprint),
                subtitle = readableFingerprint(device.fingerprint),
                onClick = null,
                leading = { SquareIcon(Lucide.FingerprintPattern) },
            )
            device.address?.let {
                SheetListRow(title = stringResource(R.string.device_address), subtitle = it, onClick = null, leading = { SquareIcon(Lucide.Wifi) })
            }
        }
        ModalButton(stringResource(R.string.device_unpair), ButtonKind.Danger, Modifier.fillMaxWidth()) { confirming = true }
    }
    if (confirming) {
        ConfirmModal(
            title = stringResource(R.string.device_unpair_title, device.name),
            message = stringResource(R.string.device_unpair_body),
            action = stringResource(R.string.device_unpair),
            cancel = stringResource(R.string.common_cancel),
            onDismiss = { confirming = false },
            onConfirm = {
                confirming = false
                onDismiss()
                network.unpair(device.publicKey)
            },
        )
    }
}

@Composable
private fun AddressRow(label: String, address: String) {
    val context = LocalContext.current
    val copied = stringResource(R.string.address_copied)
    SheetListRow(
        title = label,
        subtitle = address,
        leading = { SquareIcon(Lucide.Wifi) },
        trailing = { Icon(Lucide.Copy, contentDescription = stringResource(R.string.address_copy), modifier = Modifier.size(18.dp)) },
        onClick = {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            clipboard.setPrimaryClip(ClipData.newPlainText(label, address))
            Toast.makeText(context, copied, Toast.LENGTH_SHORT).show()
        },
    )
}

// Looked up only when asked, since it tells an outside service this phone's address.
@Composable
private fun PublicAddress(port: Int) {
    var address by remember { mutableStateOf<String?>(null) }
    var looking by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val known = address
    if (known != null) {
        AddressRow(stringResource(R.string.address_public), "$known:$port")
        return
    }
    SheetListRow(
        title = stringResource(R.string.address_public),
        subtitle = if (failed) stringResource(R.string.address_failed) else stringResource(if (looking) R.string.address_looking else R.string.address_lookup),
        leading = { SquareIcon(Lucide.Globe) },
        onClick = if (looking) {
            null
        } else {
            {
                looking = true
                failed = false
                scope.launch {
                    address = withContext(Dispatchers.IO) { fetchPublicAddress() }
                    failed = address == null
                    looking = false
                }
            }
        },
    )
}

@Composable
private fun offersText(offered: List<String>) =
    if (offered.isEmpty()) stringResource(R.string.device_offers_nothing) else stringResource(R.string.device_offers, offered.size)

private fun refusalText(reason: Control.Refusal) = when (reason) {
    Control.Refusal.NOT_SHARED -> R.string.device_refused_not_shared
    Control.Refusal.NOT_FOUND -> R.string.device_refused_not_found
    Control.Refusal.BUSY -> R.string.device_refused_busy
    Control.Refusal.FAILED -> R.string.device_refused_failed
}

@Composable
private fun StreamReadout(stream: StreamSnapshot) {
    Column {
        Text(stream.headline(), style = outfit(13).copy(fontFamily = FontFamily.Monospace))
        Text(stream.details(), style = outfit(12, color = TextSecondary).copy(fontFamily = FontFamily.Monospace))
    }
}

@Composable
private fun AddressDialog(onDismiss: () -> Unit, onPair: (String) -> Unit) {
    TextModal(
        title = stringResource(R.string.pair_address_title),
        message = stringResource(R.string.pair_address_help),
        placeholder = stringResource(R.string.pair_address_hint),
        action = stringResource(R.string.pair_start),
        onDismiss = onDismiss,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
        onDone = onPair,
    )
}

@Composable
internal fun PairingDialog(pairing: PairingUi, network: Network) {
    // A new state gets a new modal, so one closed by its button never lingers until the next state arrives.
    key(pairing) {
        when (pairing) {
            PairingUi.None -> Unit
            is PairingUi.Connecting -> ChoiceModal(
                title = stringResource(R.string.pair_address_title),
                message = stringResource(R.string.pair_connecting, pairing.address),
                actions = listOf(ModalAction(stringResource(R.string.common_cancel), ButtonKind.Quiet, onClick = network::cancelPairing)),
                onDismiss = {},
                dismissible = false,
                body = { Spinner() },
            )
            is PairingUi.Code -> ChoiceModal(
                title = stringResource(R.string.pair_code_title, pairing.remoteName),
                message = if (pairing.confirmed) stringResource(R.string.pair_waiting, pairing.remoteName) else stringResource(R.string.pair_code_body),
                actions = if (pairing.confirmed) {
                    listOf(ModalAction(stringResource(R.string.common_cancel), ButtonKind.Quiet, onClick = network::cancelPairing))
                } else {
                    listOf(
                        ModalAction(stringResource(R.string.pair_nomatch), ButtonKind.Quiet) { network.confirmPairing(false) },
                        ModalAction(stringResource(R.string.pair_match)) { network.confirmPairing(true) },
                    )
                },
                onDismiss = {},
                dismissible = false,
                body = {
                    Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally)) {
                        pairing.code.chunked(3).forEach { Text(it, style = CodeStyle) }
                    }
                },
            )
            is PairingUi.Failed -> ChoiceModal(
                title = stringResource(R.string.pair_failed_title),
                message = stringResource(R.string.pair_failed_body, pairing.reason),
                actions = listOf(ModalAction(stringResource(R.string.common_ok), onClick = network::dismissPairing)),
                onDismiss = network::dismissPairing,
            )
        }
    }
}

@Composable
private fun Spinner() {
    Box(Modifier.fillMaxWidth().padding(vertical = 8.dp), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(modifier = Modifier.size(28.dp), strokeWidth = 3.dp)
    }
}

@Composable
private fun Chevron() {
    Icon(Lucide.ChevronRight, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(18.dp))
}
