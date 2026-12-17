package dev.mkzk.manifold.hub.app

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.mkzk.manifold.Manifold
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.broker.ui.AppsScreen
import dev.mkzk.manifold.hub.broker.ui.RequestModal
import dev.mkzk.manifold.hub.camera.CameraShareRow
import dev.mkzk.manifold.hub.live.LiveScreen
import dev.mkzk.manifold.hub.live.PreviewStats
import dev.mkzk.manifold.hub.live.SourceStatus
import dev.mkzk.manifold.hub.network.REMOTE_PREFIX
import dev.mkzk.manifold.hub.network.stream.delayMs
import dev.mkzk.manifold.hub.network.ui.DevicesScreen
import dev.mkzk.manifold.hub.network.ui.PairingDialog
import dev.mkzk.manifold.hub.screen.ScreenShareRow
import dev.mkzk.manifold.hub.settings.AcknowledgementsPage
import dev.mkzk.manifold.hub.settings.ChangelogPage
import dev.mkzk.manifold.hub.settings.PrivacyPage
import dev.mkzk.manifold.hub.settings.SettingsPage
import dev.mkzk.manifold.hub.ui.Gutter
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc950
import dev.mkzk.manifold.hub.ui.pillSpring
import kotlinx.coroutines.launch

private const val PAGE_FADE_MS = 180
private val TabBarGap = 12.dp

private enum class Tab(val title: Int) { Live(R.string.tab_live), Apps(R.string.tab_apps), Devices(R.string.tab_devices) }

// In order of depth, so the slide direction follows from the order.
private enum class Page { Main, Settings, Acknowledgements, Privacy, Changelog }

@Composable
internal fun HubShell(
    graph: HubGraph,
    notificationsOn: Boolean,
    openNotificationSettings: () -> Unit,
    startScreenShare: (Boolean) -> Unit,
    startCameraShare: () -> Unit,
) {
    val snapshot by graph.registry.state.collectAsStateWithLifecycle()
    val network = graph.network
    val networkState by network.state.collectAsStateWithLifecycle()
    // A feed from another device is registered as "feed (device)", which is what the preview looks it up by.
    val previewStats = remember(networkState.streams) {
        networkState.streams.associate {
            "${it.feed} (${it.device})".take(Manifold.MAX_NAME_LENGTH) to PreviewStats(it.window.fps, it.delayMs())
        }
    }
    val devices by network.devices.collectAsStateWithLifecycle()
    val sources = remember(devices, networkState.online, networkState.latencyMs) {
        devices.associate { REMOTE_PREFIX + it.fingerprint to SourceStatus(it.publicKey in networkState.online, networkState.latencyMs[it.publicKey]) }
    }
    val pager = rememberPagerState { Tab.entries.size }
    val scope = rememberCoroutineScope()
    var page by rememberSaveable { mutableStateOf(Page.Main) }
    val titles = Tab.entries.map { stringResource(it.title) }
    val ownPackage = LocalContext.current.packageName
    val watchersOf = { feed: String? -> snapshot.senders.firstOrNull { it.packageName == ownPackage && it.name == feed }?.watchers ?: 0 }

    AnimatedContent(
        page,
        transitionSpec = {
            if (targetState > initialState) {
                (slideInHorizontally(pillSpring()) { it / 4 } + fadeIn(tween(PAGE_FADE_MS))) togetherWith (slideOutHorizontally(pillSpring()) { -it / 8 } + fadeOut(tween(PAGE_FADE_MS)))
            } else {
                (slideInHorizontally(pillSpring()) { -it / 8 } + fadeIn(tween(PAGE_FADE_MS))) togetherWith (slideOutHorizontally(pillSpring()) { it / 4 } + fadeOut(tween(PAGE_FADE_MS)))
            }
        },
        label = "page",
    ) { shown ->
        when (shown) {
            Page.Settings -> SettingsPage(
                openNotificationSettings,
                openAcknowledgements = { page = Page.Acknowledgements },
                openPrivacy = { page = Page.Privacy },
                openChangelog = { page = Page.Changelog },
                onBack = { page = Page.Main },
            )
            Page.Acknowledgements -> AcknowledgementsPage(onBack = { page = Page.Settings })
            Page.Privacy -> PrivacyPage(onBack = { page = Page.Settings })
            Page.Changelog -> ChangelogPage(onBack = { page = Page.Settings })
            Page.Main -> Surface(Modifier.fillMaxSize(), color = Zinc950, contentColor = Zinc50) {
                Column {
                    TopBar(titles, pager, onSettings = { page = Page.Settings })
                    Box(Modifier.weight(1f)) {
                        val belowBar = PaddingValues(bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + TabBarHeight + TabBarGap)
                        HorizontalPager(pager, Modifier.fillMaxSize(), beyondViewportPageCount = 1, key = { it }) { index ->
                            when (Tab.entries[index]) {
                                Tab.Live -> LiveScreen(
                                    graph.registry, snapshot, networkState.feedTitles, previewStats, sources, networkState.controllable, networkState.captured, graph.network::sendInput, graph.network::setSoundLag, graph.network.rumbles, graph.network.clipboard,
                                    notificationsOn, openNotificationSettings, belowBar,
                                ) {
                                    ScreenShareRow(graph.screenShare, watchersOf, startScreenShare)
                                    CameraShareRow(graph.cameraShare, watchersOf, startCameraShare)
                                }
                                Tab.Apps -> AppsScreen(graph.registry, snapshot.apps, snapshot.pending, belowBar)
                                Tab.Devices -> DevicesScreen(network, graph.streamPreference, networkState, devices, belowBar)
                            }
                        }
                        TabBar(
                            titles,
                            pager,
                            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(start = Gutter, end = Gutter, bottom = TabBarGap),
                        ) { index -> scope.launch { pager.animateScrollToPage(index, animationSpec = pillSpring()) } }
                    }
                }
            }
        }
    }
    snapshot.pending.firstOrNull()?.let { request -> key(request.packageName) { RequestModal(request, graph.registry) } }
    PairingDialog(networkState.pairing, network)
}
