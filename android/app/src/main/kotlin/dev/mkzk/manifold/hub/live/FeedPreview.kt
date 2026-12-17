package dev.mkzk.manifold.hub.live

import android.app.PictureInPictureParams
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.ActivityInfo
import android.graphics.SurfaceTexture
import android.hardware.input.InputManager
import android.os.Build
import android.os.Process
import android.util.Rational
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.TextureView
import android.view.View
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.center
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toComposeRect
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.app.PictureInPictureModeChangedInfo
import androidx.core.util.Consumer
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.composables.icons.lucide.ArrowLeft
import com.composables.icons.lucide.Gamepad2
import com.composables.icons.lucide.Keyboard
import com.composables.icons.lucide.LayoutGrid
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Maximize
import com.composables.icons.lucide.Minimize
import com.composables.icons.lucide.Monitor
import com.composables.icons.lucide.MousePointer2
import com.composables.icons.lucide.PictureInPicture2
import com.composables.icons.lucide.Pointer
import com.composables.icons.lucide.RotateCwSquare
import com.composables.icons.lucide.Smartphone
import com.composables.icons.lucide.Volume2
import com.composables.icons.lucide.VolumeX
import com.composables.icons.lucide.X
import com.composables.icons.lucide.ZoomIn
import dev.mkzk.manifold.Sound
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.broker.Owner
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.broker.SenderRow
import dev.mkzk.manifold.hub.live.control.ButtonEditor
import dev.mkzk.manifold.hub.live.control.ButtonLayouts
import dev.mkzk.manifold.hub.live.control.DirectionPad
import dev.mkzk.manifold.hub.live.control.GameButtons
import dev.mkzk.manifold.hub.live.control.PAD_REPEAT_MS
import dev.mkzk.manifold.hub.live.control.PadReader
import dev.mkzk.manifold.hub.live.control.PhoneKeyboard
import dev.mkzk.manifold.hub.live.control.RemoteKeyboard
import dev.mkzk.manifold.hub.live.control.Stick
import dev.mkzk.manifold.hub.live.control.ZoomStrip
import dev.mkzk.manifold.hub.live.control.forwardKey
import dev.mkzk.manifold.hub.live.control.rememberLoupe
import dev.mkzk.manifold.hub.live.control.remoteMouse
import dev.mkzk.manifold.hub.network.CopiedText
import dev.mkzk.manifold.hub.network.PadRumble
import dev.mkzk.manifold.hub.network.REMOTE_PREFIX
import dev.mkzk.manifold.hub.network.RemoteAction
import dev.mkzk.manifold.hub.ui.DangerInk
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc200
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.Zinc900
import dev.mkzk.manifold.hub.ui.Zinc950
import dev.mkzk.manifold.hub.ui.outfit
import dev.mkzk.manifold.hub.ui.pillSpring
import dev.mkzk.manifold.hub.ui.preferFastestMode
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow

private const val CONTROLS_SHOWN_MS = 3_000L
private const val RESHAPE_AFTER_MS = 250L
private const val CONTROL_PREFS = "remote_control"
private const val MAGNIFY_KEY = "magnify"
private const val PHONE_KEYBOARD_KEY = "phone_keyboard"

// A swipe across the picture turns as far as the mouse crossing the shared window twice; once felt slow in a game.
private const val LOOK_SPEED = 2f
private val SoundIconSize = 72.dp
private val RailCell = 48.dp
private val RailGap = 4.dp
private val RailPad = 6.dp

// Whether the stream has to start again in a new surface. A decoded picture from another device scales with its view, so it only
// does when the feed turned. An app on this phone draws into the size it was given.
internal fun needsNewSurface(built: IntSize, wanted: IntSize, remote: Boolean): Boolean {
    val one = built.width.toLong() * wanted.height
    val other = built.height.toLong() * wanted.width
    if (abs(one - other) * 50 > maxOf(one, other)) return true
    return !remote && built != wanted
}

// The feed at the largest this screen can show it either way up, so it stays sharp when zoomed and when the phone turns.
internal fun streamSize(feed: IntSize, screen: IntSize): IntSize {
    val scale = minOf(
        1f,
        maxOf(screen.width, screen.height).toFloat() / maxOf(feed.width, feed.height),
        minOf(screen.width, screen.height).toFloat() / minOf(feed.width, feed.height),
    )
    fun even(length: Int) = maxOf(2, (length * scale).roundToInt() and 1.inv())
    return IntSize(even(feed.width), even(feed.height))
}

internal class PreviewStats(val fps: Float, val delayMs: Int?)

@Composable
internal fun FeedPreview(
    registry: Registry,
    feed: SenderRow,
    title: String,
    stats: PreviewStats?,
    live: Boolean,
    canControl: Boolean,
    captured: Set<String>,
    sendInput: (String, RemoteAction) -> Unit,
    onSoundLag: (String, Long) -> Unit,
    rumbles: Flow<PadRumble>,
    copied: Flow<CopiedText>,
    onClose: () -> Unit,
) {
    val context = LocalContext.current
    val owner = remember { Owner(Process.myUid(), context.packageName, context.getString(R.string.preview_watcher)) }
    val session = remember(feed.name) {
        PreviewSession(registry, owner, feed.name, newSound = if (feed.sound != Sound.NONE) ::PreviewSound else null, onSoundLag = onSoundLag)
    }
    var refused by remember(feed.name) { mutableStateOf(false) }
    var muted by remember(feed.name) { mutableStateOf(false) }
    var controls by remember { mutableStateOf(true) }
    var fill by remember { mutableStateOf(false) }
    var landscape by remember { mutableStateOf(false) }
    var inPictureInPicture by remember { mutableStateOf(false) }
    DisposableEffect(session) { onDispose { session.stop() } }
    var editingButtons by rememberSaveable(feed.name) { mutableStateOf(false) }
    var steering by rememberSaveable(feed.name) { mutableStateOf(false) }
    val steer: (RemoteAction) -> Unit = { action -> session.subscription?.let { sendInput(it, action) } }
    if (!canControl && !editingButtons) steering = false
    var typing by remember(feed.name) { mutableStateOf(false) }
    var pointer by remember(feed.name) { mutableStateOf(Offset(0.5f, 0.5f)) }
    if (!steering) typing = false
    val zoom = rememberPictureZoom(feed.name)
    LaunchedEffect(steering, inPictureInPicture, fill) { zoom.reset() }
    val keys = remember { FocusRequester() }
    LaunchedEffect(steering, typing) { if (steering && !typing) runCatching { keys.requestFocus() } }
    var shownView by remember(feed.name) { mutableStateOf<View?>(null) }
    var pictureSurface by remember(feed.name) { mutableStateOf<Surface?>(null) }
    val loupe = rememberLoupe(shownView)
    val controlPrefs = remember { context.getSharedPreferences(CONTROL_PREFS, Context.MODE_PRIVATE) }
    var magnify by remember { mutableStateOf(controlPrefs.getBoolean(MAGNIFY_KEY, true)) }
    var phoneKeyboard by remember { mutableStateOf(controlPrefs.getBoolean(PHONE_KEYBOARD_KEY, false)) }
    val buttonLayouts = remember { ButtonLayouts(context, context.getString(R.string.layout_default, 1), context.getString(R.string.layout_controller)) }
    val haptics = LocalHapticFeedback.current
    val gameOnPc = session.subscription?.let { it in captured } ?: false
    // A mode picked by hand holds until the PC reports the next change.
    var forced by remember(feed.name, gameOnPc) { mutableStateOf<Boolean?>(null) }
    val game = editingButtons || (forced ?: gameOnPc)
    LaunchedEffect(game) { if (steering) steer(RemoteAction.Release) }
    // Declared after the session's, so it is disposed first and lets go of the other device's buttons while the stream still exists.
    DisposableEffect(session, steering) { onDispose { if (steering) steer(RemoteAction.Release) } }
    LaunchedEffect(controls) {
        if (controls) {
            delay(CONTROLS_SHOWN_MS)
            controls = false
        }
    }
    KeepOrientation(landscape)

    Dialog(
        onDismissRequest = onClose,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        FullScreenWindow()
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black)
                .pointerInput(steering, zoom) {
                    if (!steering) detectTapGestures(onTap = { controls = !controls }, onDoubleTap = { if (feed.sound != Sound.ONLY) zoom.toggle(it - size.toSize().center) })
                }
                .then(if (steering || feed.sound == Sound.ONLY) Modifier else Modifier.pinchToZoom(zoom)),
            contentAlignment = Alignment.Center,
        ) {
            // A feed without a size fills the screen, since its sender draws for that shape.
            val ratio = if (feed.width > 0 && feed.height > 0) feed.width.toFloat() / feed.height else maxWidth / maxHeight
            val screenIsWider = maxWidth / maxHeight > ratio
            val pictureWidth = if (screenIsWider != fill) maxHeight * ratio else maxWidth
            val picture = with(LocalDensity.current) {
                val size = Size(pictureWidth.toPx(), (pictureWidth / ratio).toPx())
                Rect(Offset((maxWidth.toPx() - size.width) / 2, (maxHeight.toPx() - size.height) / 2), size)
            }
            val beside = with(LocalDensity.current) { (maxWidth.toPx() - picture.right).coerceAtLeast(0f).toDp() }
            val enterPictureInPicture = rememberPictureInPicture(ratio, enabled = feed.sound != Sound.ONLY) { inPictureInPicture = it }

            val screen = IntSize(constraints.maxWidth, constraints.maxHeight)
            SideEffect { zoom.fit(picture.size, screen.toSize()) }
            val remote = feed.packageName.startsWith(REMOTE_PREFIX)
            val wanted = IntSize(picture.width.roundToInt(), picture.height.roundToInt())
            var built by remember(session) { mutableStateOf(wanted) }
            LaunchedEffect(wanted, inPictureInPicture) {
                if (inPictureInPicture) return@LaunchedEffect
                delay(RESHAPE_AFTER_MS)
                if (needsNewSurface(built, wanted, remote)) built = wanted
            }

            if (feed.sound == Sound.ONLY) {
                LaunchedEffect(session) { refused = !session.start(null, 1, 1) }
                Icon(Lucide.Volume2, contentDescription = null, modifier = Modifier.size(SoundIconSize), tint = Color.White.copy(alpha = 0.6f))
            } else {
                Box(modifier = Modifier.requiredSize(pictureWidth, pictureWidth / ratio)) {
                    if (feed.hasAlpha) {
                        Box(
                            Modifier.graphicsLayer {
                                scaleX = zoom.scale
                                scaleY = zoom.scale
                                translationX = zoom.offset.x
                                translationY = zoom.offset.y
                            },
                        ) { Checkerboard() }
                    }
                    key(built) {
                        AndroidView(
                            modifier = Modifier.fillMaxSize(),
                            factory = { viewContext ->
                                pictureView(
                                    viewContext,
                                    texture = feed.hasAlpha || canControl,
                                    transparent = feed.hasAlpha,
                                    onReady = { surface, width, height ->
                                        pictureSurface = surface
                                        val known = remote && !feed.hasAlpha && feed.width > 0 && feed.height > 0
                                        val size = if (known) streamSize(IntSize(feed.width, feed.height), screen) else IntSize(width, height)
                                        refused = !session.start(surface, size.width, size.height)
                                    },
                                    onGone = {
                                        pictureSurface = null
                                        session.stop()
                                    },
                                )
                                    .also { shownView = it }
                            },
                            // Set on the view itself: a layer around it would move a TextureView but leave a SurfaceView's picture behind.
                            update = { view ->
                                view.scaleX = zoom.scale
                                view.scaleY = zoom.scale
                                view.translationX = zoom.offset.x
                                view.translationY = zoom.offset.y
                            },
                        )
                    }
                }
            }
            if (steering && feed.sound != Sound.ONLY) {
                val speed = LOOK_SPEED * if (feed.width > 0) feed.width / picture.width else 1f
                val view = LocalView.current
                val pads = remember(session) { PadReader(view.context, steer) }
                DisposableEffect(view, pads) {
                    view.setOnGenericMotionListener { _, event -> pads.onMotion(event) }
                    val inputs = view.context.getSystemService(InputManager::class.java)
                    val unplugged = object : InputManager.InputDeviceListener {
                        override fun onInputDeviceAdded(deviceId: Int) {}

                        override fun onInputDeviceChanged(deviceId: Int) {}

                        override fun onInputDeviceRemoved(deviceId: Int) = pads.forget(deviceId)
                    }
                    inputs.registerInputDeviceListener(unplugged, null)
                    onDispose {
                        view.setOnGenericMotionListener(null)
                        inputs.unregisterInputDeviceListener(unplugged)
                        pads.stopRumble()
                    }
                }
                LaunchedEffect(pads) {
                    while (true) {
                        delay(PAD_REPEAT_MS)
                        pads.repeat()
                    }
                }
                LaunchedEffect(copied) {
                    val clipboard = view.context.getSystemService(ClipboardManager::class.java)
                    copied.collect { text ->
                        if (text.subscriptionId == session.subscription) clipboard?.setPrimaryClip(ClipData.newPlainText(title, text.text))
                    }
                }
                val clipboard = remember(view) { view.context.getSystemService(ClipboardManager::class.java) }
                val controlSince = remember(session) { System.currentTimeMillis() }
                // What was copied before control began stays on the phone.
                fun sendCopy() {
                    val clip = clipboard?.primaryClip?.takeIf { it.itemCount > 0 && it.description.timestamp >= controlSince } ?: return
                    val text = clip.getItemAt(0).coerceToText(view.context)?.toString()
                    if (!text.isNullOrEmpty()) steer(RemoteAction.Clipboard(text))
                }
                DisposableEffect(clipboard, steer) {
                    val copied = ClipboardManager.OnPrimaryClipChangedListener { sendCopy() }
                    clipboard?.addPrimaryClipChangedListener(copied)
                    onDispose { clipboard?.removePrimaryClipChangedListener(copied) }
                }
                // Android lets only the app in front read the clipboard, so a copy made in another app is picked up on return.
                val focused = LocalWindowInfo.current.isWindowFocused
                LaunchedEffect(focused) { if (focused) sendCopy() }
                LaunchedEffect(pads, rumbles) {
                    rumbles.collect { rumble -> if (rumble.subscriptionId == session.subscription) pads.rumble(rumble.pad, rumble.large, rumble.small) }
                }
                Box(
                    Modifier
                        .fillMaxSize()
                        .systemGestureExclusion()
                        .remoteMouse(picture, game, magnify, speed, haptics, loupe) { action ->
                            when (action) {
                                is RemoteAction.Move -> pointer = Offset(action.x, action.y)
                                is RemoteAction.Press -> if (action.x != null && action.y != null) pointer = Offset(action.x, action.y)
                                else -> Unit
                            }
                            steer(action)
                        }
                        .focusRequester(keys)
                        .onKeyEvent { pads.onKey(it.nativeKeyEvent) || forwardKey(it.nativeKeyEvent, steer) }
                        .focusable(),
                )
                if (typing) {
                    Column(
                        Modifier.align(Alignment.BottomCenter).padding(horizontal = if (beside >= RailCell) beside else 0.dp).safeDrawingPadding().imePadding().padding(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        ZoomStrip(pictureSurface, feed.width, feed.height, picture, pointer, Modifier.fillMaxWidth())
                        if (phoneKeyboard) PhoneKeyboard(pointer, steer, onClosed = { typing = false }) else RemoteKeyboard(steer)
                    }
                } else if (game && !editingButtons) {
                    if (buttonLayouts.current.buttons.none { it.stick == Stick.LEFT }) {
                        DirectionPad(steer, Modifier.align(Alignment.BottomStart).fillMaxWidth(0.5f).fillMaxHeight(0.5f))
                    }
                    GameButtons(buttonLayouts.current, pads, speed, steer)
                }
            }
            if (editingButtons) ButtonEditor(buttonLayouts, onDone = { editingButtons = false })
            if (steering && !inPictureInPicture && !editingButtons) {
                val tools = buildList {
                    if (game) {
                        add(
                            RailItem(Lucide.LayoutGrid, stringResource(R.string.buttons_edit), active = false) {
                                typing = false
                                editingButtons = true
                            },
                        )
                    } else {
                        add(
                            RailItem(
                                if (magnify) Lucide.ZoomIn else Lucide.Pointer,
                                stringResource(if (magnify) R.string.preview_touch_magnifier else R.string.preview_touch_direct),
                                active = false,
                            ) {
                                magnify = !magnify
                                controlPrefs.edit().putBoolean(MAGNIFY_KEY, magnify).apply()
                            },
                        )
                    }
                    add(RailItem(Lucide.Keyboard, stringResource(if (typing) R.string.preview_keyboard_close else R.string.preview_keyboard), active = typing) { typing = !typing })
                    if (typing) {
                        add(
                            RailItem(
                                if (phoneKeyboard) Lucide.Monitor else Lucide.Smartphone,
                                stringResource(if (phoneKeyboard) R.string.preview_keyboard_pc else R.string.preview_keyboard_phone),
                                active = false,
                            ) {
                                phoneKeyboard = !phoneKeyboard
                                controlPrefs.edit().putBoolean(PHONE_KEYBOARD_KEY, phoneKeyboard).apply()
                            },
                        )
                    }
                    add(RailItem(Lucide.X, stringResource(R.string.preview_control_stop), active = false) { steering = false })
                }
                val onGame = { pick: Boolean -> forced = pick }
                if (maxWidth > maxHeight) {
                    SideRails(tools, game, onGame, picture, cameraHole())
                } else {
                    val top = typing || game
                    val edge = Modifier.safeDrawingPadding().padding(16.dp)
                    ToolsPill(tools, vertical = false, modifier = Modifier.align(if (top) Alignment.TopStart else Alignment.BottomStart).then(edge))
                    ModePill(game, vertical = false, onGame = onGame, modifier = Modifier.align(if (top) Alignment.TopEnd else Alignment.BottomEnd).then(edge))
                }
            }
            if (refused || !live) {
                Text(
                    stringResource(if (refused) R.string.preview_refused else R.string.preview_waiting),
                    style = outfit(14, color = if (refused) DangerInk else TextSecondary),
                    modifier = Modifier.padding(32.dp).offset(y = if (feed.sound == Sound.ONLY) SoundIconSize else 0.dp),
                )
            }
            AnimatedVisibility(
                visible = controls && !inPictureInPicture && !steering,
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier.fillMaxSize(),
            ) {
                Box(modifier = Modifier.fillMaxSize()) {
                    TopBar(feed, title, onClose, enterPictureInPicture, Modifier.align(Alignment.TopCenter))
                    BottomBar(
                        feed = feed,
                        live = live,
                        stats = stats,
                        muted = muted,
                        fill = fill,
                        onToggleSound = {
                            muted = !muted
                            session.muted = muted
                        },
                        onToggleFill = { fill = !fill },
                        onRotate = { landscape = !landscape },
                        onControl = if (canControl) ({ steering = true }) else null,
                        modifier = Modifier.align(Alignment.BottomCenter),
                    )
                }
            }
        }
    }
}

@Composable
private fun RailPill(vertical: Boolean, modifier: Modifier, content: @Composable () -> Unit) {
    val pill = modifier.railShell().padding(RailPad)
    if (vertical) {
        Column(pill, verticalArrangement = Arrangement.spacedBy(RailGap)) { content() }
    } else {
        Row(pill, horizontalArrangement = Arrangement.spacedBy(RailGap)) { content() }
    }
}

private class RailItem(val icon: ImageVector, val description: String, val active: Boolean, val onClick: () -> Unit)

private fun pillLength(count: Int) = RailPad * 2 + RailCell * count + RailGap * (count - 1)

@Composable
private fun cameraHole(): Rect? {
    // Read only so this runs again when the cutout moves to another edge as the phone turns.
    WindowInsets.displayCutout.getLeft(LocalDensity.current, LayoutDirection.Ltr)
    return LocalView.current.rootWindowInsets?.displayCutout?.boundingRects?.firstOrNull { !it.isEmpty }?.toComposeRect()
}

@Composable
private fun SideRails(tools: List<RailItem>, game: Boolean, onGame: (Boolean) -> Unit, picture: Rect, hole: Rect?) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val width = constraints.maxWidth.toFloat()
        val height = (constraints.maxHeight - WindowInsets.ime.getBottom(density)).toFloat()
        with(density) {
            val pillWidth = pillLength(1).toPx()
            val inset = { band: Float -> ((band - pillWidth) / 2).coerceAtLeast(RailPad.toPx()) }
            val leftX = inset(picture.left)
            val rightX = width - inset(width - picture.right) - pillWidth
            val holeOnLeft = hole != null && hole.center.x < width / 2
            val modeX = if (holeOnLeft) leftX else rightX
            val toolsX = if (holeOnLeft) rightX else leftX
            val plainMode = pillLength(2).toPx()
            val around = hole != null && hole.right > modeX && hole.left < modeX + pillWidth &&
                hole.bottom > (height - plainMode) / 2 && hole.top < (height + plainMode) / 2
            val split = if (around) hole.height.coerceAtLeast(RailGap.toPx()) else RailGap.toPx()
            val modeTop = if (around) hole.center.y - (RailPad + RailCell).toPx() - split / 2 else (height - plainMode) / 2
            val toolsTop = ((height - pillLength(tools.size).toPx()) / 2).coerceAtLeast(0f)
            ToolsPill(tools, vertical = true, modifier = Modifier.offset { IntOffset(toolsX.roundToInt(), toolsTop.roundToInt()) })
            ModePill(game, vertical = true, onGame = onGame, split = split.toDp(), modifier = Modifier.offset { IntOffset(modeX.roundToInt(), modeTop.roundToInt()) })
        }
    }
}

@Composable
private fun ToolsPill(items: List<RailItem>, vertical: Boolean, modifier: Modifier) {
    RailPill(vertical, modifier) {
        items.forEach { RailButton(it.icon, it.description, it.active, it.onClick) }
    }
}

@Composable
private fun RailButton(icon: ImageVector, description: String, active: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(RailCell).clip(CircleShape).background(if (active) Zinc200 else Color.Transparent).clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = if (active) Zinc950 else Zinc50, modifier = Modifier.size(20.dp))
    }
}

@Composable
private fun ModePill(game: Boolean, vertical: Boolean, onGame: (Boolean) -> Unit, modifier: Modifier, split: Dp = RailGap) {
    val shift by animateDpAsState(if (game) RailCell + split else 0.dp, pillSpring(), label = "mode")
    val cells = @Composable {
        Box {
            Box(Modifier.offset(x = if (vertical) 0.dp else shift, y = if (vertical) shift else 0.dp).size(RailCell).background(Zinc200, CircleShape))
            val both = @Composable {
                ModeCell(Lucide.MousePointer2, stringResource(R.string.preview_mode_pointer), selected = !game) { onGame(false) }
                ModeCell(Lucide.Gamepad2, stringResource(R.string.preview_mode_game), selected = game) { onGame(true) }
            }
            if (vertical) {
                Column(verticalArrangement = Arrangement.spacedBy(split)) { both() }
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(split)) { both() }
            }
        }
    }
    if (split <= RailGap) {
        RailPill(vertical, modifier) { cells() }
        return
    }
    Box(modifier) {
        listOf(0.dp, RailCell + split).forEach { at ->
            Box(Modifier.offset(x = if (vertical) 0.dp else at, y = if (vertical) at else 0.dp).size(pillLength(1)).railShell())
        }
        Box(Modifier.padding(RailPad)) { cells() }
    }
}

private fun Modifier.railShell() = shadow(6.dp, CircleShape).clip(CircleShape).background(Zinc900).border(1.dp, Zinc800, CircleShape)

@Composable
private fun ModeCell(icon: ImageVector, description: String, selected: Boolean, onClick: () -> Unit) {
    val tint by animateColorAsState(if (selected) Zinc950 else Zinc50, label = "mode tint")
    Box(
        Modifier.size(RailCell).clip(CircleShape).selectable(selected = selected, role = Role.RadioButton, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(20.dp))
    }
}

@Composable
private fun TopBar(feed: SenderRow, title: String, onClose: () -> Unit, enterPictureInPicture: (() -> Unit)?, modifier: Modifier = Modifier) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.75f), Color.Transparent)))
            .safeDrawingPadding()
            .padding(start = 4.dp, end = 4.dp, top = 4.dp, bottom = 28.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onClose) {
            Icon(Lucide.ArrowLeft, contentDescription = stringResource(R.string.preview_close), tint = Zinc50)
        }
        Column(modifier = Modifier.weight(1f).padding(end = 8.dp)) {
            // A feed from another device is named "window (device)", and the device is already on the line below.
            Text(title.removeSuffix(" (${feed.app})"), style = outfit(16, FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis)
            val shape = if (feed.width > 0 && feed.height > 0) "${feed.width}x${feed.height}" else null
            Text(listOfNotNull(feed.app, shape).joinToString(" · "), style = outfit(13, color = TextSecondary), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (enterPictureInPicture != null) {
            IconButton(onClick = enterPictureInPicture) {
                Icon(Lucide.PictureInPicture2, contentDescription = stringResource(R.string.preview_pip), tint = Zinc50)
            }
        }
    }
}

@Composable
private fun BottomBar(
    feed: SenderRow,
    live: Boolean,
    stats: PreviewStats?,
    muted: Boolean,
    fill: Boolean,
    onToggleSound: () -> Unit,
    onToggleFill: () -> Unit,
    onRotate: () -> Unit,
    onControl: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.75f))))
            .safeDrawingPadding()
            .padding(start = 16.dp, end = 4.dp, top = 28.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(if (live) R.string.preview_live else R.string.preview_offline), style = outfit(14, FontWeight.Medium))
        val readout = listOfNotNull(stats?.delayMs?.let { "$it ms" }, stats?.fps?.takeIf { it > 0f }?.let { "${it.toInt()} fps" })
        Text(
            readout.joinToString("") { " · $it" },
            style = outfit(14, color = TextSecondary),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (feed.sound != Sound.NONE) {
            IconButton(onClick = onToggleSound) {
                Icon(
                    if (muted) Lucide.VolumeX else Lucide.Volume2,
                    contentDescription = stringResource(if (muted) R.string.preview_unmute else R.string.preview_mute),
                    tint = Zinc50,
                )
            }
        }
        if (onControl != null) {
            IconButton(onClick = onControl) {
                Icon(Lucide.MousePointer2, contentDescription = stringResource(R.string.preview_control), tint = Zinc50)
            }
        }
        if (feed.sound != Sound.ONLY) {
            IconButton(onClick = onToggleFill) {
                Icon(
                    if (fill) Lucide.Minimize else Lucide.Maximize,
                    contentDescription = stringResource(if (fill) R.string.preview_fit else R.string.preview_fill),
                    tint = Zinc50,
                )
            }
            IconButton(onClick = onRotate) {
                Icon(Lucide.RotateCwSquare, contentDescription = stringResource(R.string.preview_rotate), tint = Zinc50)
            }
        }
    }
}

@Composable
private fun KeepOrientation(landscape: Boolean) {
    val activity = LocalContext.current.componentActivity() ?: return
    DisposableEffect(activity, landscape) {
        activity.requestedOrientation =
            if (landscape) ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        onDispose { activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    }
}

// A transparent feed needs a view that is composited with what is behind it, which a SurfaceView is not. A controlled feed
// needs one too: the magnifier copies the app's window, and a SurfaceView's own surface came out blank between frames.
private fun pictureView(context: Context, texture: Boolean, transparent: Boolean, onReady: (Surface, Int, Int) -> Unit, onGone: () -> Unit): View {
    if (texture) {
        return TextureView(context).apply {
            isOpaque = !transparent
            var own: Surface? = null
            surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
                    own = Surface(texture).also { onReady(it, width, height) }
                }

                override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {}

                override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
                    onGone()
                    own?.release()
                    own = null
                    return true
                }

                override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {}
            }
        }
    }
    return SurfaceView(context).apply {
        holder.addCallback(object : SurfaceHolder.Callback {
            private var started = false

            override fun surfaceCreated(holder: SurfaceHolder) {}

            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                if (started) return
                started = true
                onReady(holder.surface, width, height)
            }

            override fun surfaceDestroyed(holder: SurfaceHolder) {
                started = false
                onGone()
            }
        })
    }
}

@Composable
private fun Checkerboard() {
    Canvas(modifier = Modifier.fillMaxSize().clipToBounds()) {
        val square = 12.dp.toPx()
        drawRect(Color(0xFF3A3A3A))
        for (row in 0..(size.height / square).toInt()) {
            for (column in row % 2..(size.width / square).toInt() step 2) {
                drawRect(Color(0xFF5A5A5A), Offset(column * square, row * square), Size(square, square))
            }
        }
    }
}

// Null where the phone has no picture-in-picture or the feed has no picture.
@Composable
private fun rememberPictureInPicture(ratio: Float, enabled: Boolean, onModeChanged: (Boolean) -> Unit): (() -> Unit)? {
    val activity = LocalContext.current.componentActivity()
    val supported = activity != null && enabled
    val latestModeChanged by rememberUpdatedState(onModeChanged)
    // Android refuses shapes wider than about 2.39 to 1 or taller than 1 to 2.39.
    val shape = Rational((ratio.coerceIn(0.42f, 2.39f) * 1000).toInt(), 1000)
    DisposableEffect(activity, shape, supported) {
        if (!supported) return@DisposableEffect onDispose {}
        val builder = PictureInPictureParams.Builder().setAspectRatio(shape)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) builder.setAutoEnterEnabled(true)
        val params = builder.build()
        activity.setPictureInPictureParams(params)
        // From Android 12 the system enters it by itself, which also covers the gesture to go home.
        val leaving = Runnable { if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) activity.enterPictureInPictureMode(params) }
        val changed = Consumer<PictureInPictureModeChangedInfo> { latestModeChanged(it.isInPictureInPictureMode) }
        activity.addOnUserLeaveHintListener(leaving)
        activity.addOnPictureInPictureModeChangedListener(changed)
        onDispose {
            activity.removeOnUserLeaveHintListener(leaving)
            activity.removeOnPictureInPictureModeChangedListener(changed)
            val off = PictureInPictureParams.Builder()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) off.setAutoEnterEnabled(false)
            activity.setPictureInPictureParams(off.build())
        }
    }
    if (!supported) return null
    return { activity.enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(shape).build()) }
}

private tailrec fun Context.componentActivity(): ComponentActivity? = when (this) {
    is ComponentActivity -> this
    is ContextWrapper -> baseContext.componentActivity()
    else -> null
}

@Composable
private fun FullScreenWindow() {
    val view = LocalView.current
    DisposableEffect(view) {
        val window = ((view.parent as? DialogWindowProvider) ?: (view as? DialogWindowProvider))?.window
        if (window != null) {
            window.preferFastestMode()
            window.setDimAmount(0f)
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            window.attributes = window.attributes.also {
                it.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
            WindowCompat.setDecorFitsSystemWindows(window, false)
            WindowCompat.getInsetsController(window, view).apply {
                systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsetsCompat.Type.systemBars())
            }
        }
        onDispose {}
    }
}
