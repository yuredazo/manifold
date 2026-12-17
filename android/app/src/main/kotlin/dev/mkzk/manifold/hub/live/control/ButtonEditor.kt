package dev.mkzk.manifold.hub.live.control

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Circle
import com.composables.icons.lucide.CircleDot
import com.composables.icons.lucide.Copy
import com.composables.icons.lucide.Droplet
import com.composables.icons.lucide.Gamepad
import com.composables.icons.lucide.Keyboard
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Pencil
import com.composables.icons.lucide.Plus
import com.composables.icons.lucide.Trash2
import com.composables.icons.lucide.X
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.network.RemoteAction
import dev.mkzk.manifold.hub.network.protocol.MouseButton
import dev.mkzk.manifold.hub.ui.ButtonKind
import dev.mkzk.manifold.hub.ui.ConfirmModal
import dev.mkzk.manifold.hub.ui.DangerInk
import dev.mkzk.manifold.hub.ui.ModalButton
import dev.mkzk.manifold.hub.ui.ModalField
import dev.mkzk.manifold.hub.ui.Sheet
import dev.mkzk.manifold.hub.ui.SheetHeader
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc200
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.Zinc900
import dev.mkzk.manifold.hub.ui.Zinc950
import dev.mkzk.manifold.hub.ui.outfit
import kotlin.math.roundToInt
import sh.calvin.reorderable.ReorderableItem
import sh.calvin.reorderable.rememberReorderableLazyGridState

// Five percent apart from 10 to 100.
private const val OPACITY_STEPS = 17
private val ControlHeight = 40.dp
private val FieldHeight = 48.dp
private val StripHeight = 56.dp
private val StripShape = RoundedCornerShape(28.dp)
private val KeyShape = RoundedCornerShape(12.dp)
private val MiniPanelWidth = 236.dp
// Tiles sit concentric inside the small panels: 22 dp corners less 10 dp padding.
private val MiniPanelShape = RoundedCornerShape(22.dp)
private val TileShape = RoundedCornerShape(12.dp)

// Keys most games bind, offered first so a button rarely needs the full keyboard.
private val CommonKeys = listOf(
    0x29, 0x2B, 0x14, 0x08, 0x15, 0x09, 0x17, 0x1D, 0x1B, 0x06, 0x19, 0x0B,
    0x1E, 0x1F, 0x20, 0x21, 0x22, 0xE1, 0xE0, 0xE2, 0x2C, 0x28,
)

private fun List<Int>.toggled(usage: Int) = if (usage in this) this - usage else this + usage

private enum class Naming { NewLayout, RenameLayout, DuplicateLayout, RenameButton }

@Composable
internal fun ButtonEditor(store: ButtonLayouts, onDone: () -> Unit, modifier: Modifier = Modifier) {
    val haptics = LocalHapticFeedback.current
    // Ids are handed out again when the layouts are loaded, so a selection is saved as the button's place in the layout.
    val selection = remember(store) {
        Saver<Long?, Int>(
            save = { id -> store.current.buttons.indexOfFirst { it.id == id } },
            restore = { place -> store.current.buttons.getOrNull(place)?.id },
        )
    }
    var selected by rememberSaveable(stateSaver = selection) { mutableStateOf<Long?>(null) }
    var allKeys by rememberSaveable { mutableStateOf(false) }
    var layoutsOpen by rememberSaveable { mutableStateOf(false) }
    var naming by rememberSaveable { mutableStateOf<Naming?>(null) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    var moving by remember { mutableStateOf(false) }
    var layoutOpacity by rememberSaveable { mutableStateOf(false) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var buttonOpacity by rememberSaveable { mutableStateOf(false) }
    BackHandler(onBack = onDone)
    val layout = store.current
    val chosen = layout.buttons.firstOrNull { it.id == selected }
    if (chosen == null) {
        allKeys = false
        buttonOpacity = false
    }

    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                // Two fingers anywhere resize the selected button; the drag under the first finger pauses meanwhile.
                awaitPointerEventScope {
                    var span = 0f
                    var resized = false
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        val fingers = event.changes.filter { it.pressed }
                        val id = selected
                        if (fingers.size >= 2 && id != null) {
                            moving = true
                            val now = (fingers[0].position - fingers[1].position).getDistance()
                            if (span > 0f && now > 0f) {
                                val ratio = now / span
                                store.changeButton(id, save = false) { it.copy(diameter = (it.diameter * ratio).coerceIn(MIN_DIAMETER, MAX_DIAMETER)) }
                                resized = true
                            }
                            span = now
                            event.changes.forEach { it.consume() }
                        } else {
                            span = 0f
                            if (fingers.isEmpty()) moving = false
                            if (resized && fingers.isEmpty()) {
                                store.save()
                                resized = false
                            }
                        }
                    }
                }
            },
    ) {
        val width = maxWidth
        val height = maxHeight
        val wide = maxWidth > maxHeight
        Box(
            Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.55f))
                .pointerInput(width, height) {
                    // Like a touchpad: a drag on empty space moves the chosen button, so the finger never covers it.
                    awaitEachGesture {
                        val first = awaitFirstDown()
                        var dragged = false
                        var pinched = false
                        while (true) {
                            val change = awaitPointerEvent().changes.firstOrNull { it.id == first.id } ?: break
                            if (!change.pressed) break
                            if (change.isConsumed) {
                                pinched = true
                                continue
                            }
                            if (!dragged && (change.position - first.position).getDistance() <= viewConfiguration.touchSlop) continue
                            val id = selected ?: continue
                            val step = if (dragged) change.position - change.previousPosition else change.position - first.position
                            dragged = true
                            moving = true
                            change.consume()
                            store.changeButton(id, save = false) {
                                it.copy(
                                    x = (it.x + step.x / width.toPx()).coerceIn(0f, 1f),
                                    y = (it.y + step.y / height.toPx()).coerceIn(0f, 1f),
                                )
                            }
                        }
                        moving = false
                        if (dragged) store.save() else if (!pinched) selected = null
                    }
                },
        )
        if (layout.buttons.isEmpty()) {
            Text(
                stringResource(R.string.buttons_empty),
                style = outfit(14, color = TextSecondary, balanced = true),
                textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.Center).padding(32.dp),
            )
        }
        layout.buttons.forEach { button ->
            key(button.id) {
                val on = button.id == selected
                ButtonFace(
                    button,
                    Modifier
                        .placed(button, width, height)
                        .graphicsLayer { alpha = button.opacity ?: layout.opacity }
                        .pointerInput(button.id, width, height) {
                            awaitEachGesture {
                                val first = awaitFirstDown()
                                first.consume()
                                selected = button.id
                                var target = button.id
                                var moved = false
                                var settled = false
                                var copied = false
                                val deadline = first.uptimeMillis + viewConfiguration.longPressTimeoutMillis
                                var last = first.uptimeMillis
                                while (true) {
                                    val event = if (settled) {
                                        awaitPointerEvent()
                                    } else {
                                        withTimeoutOrNull((deadline - last).coerceAtLeast(1)) { awaitPointerEvent() }
                                    }
                                    if (event == null) {
                                        settled = true
                                        val source = store.current.buttons.firstOrNull { it.id == target } ?: continue
                                        val copy = store.newId()
                                        val nudge = 12.dp.toPx()
                                        store.change(save = false) {
                                            it.copy(
                                                buttons = it.buttons + source.copy(
                                                    id = copy,
                                                    x = (source.x + nudge / width.toPx()).coerceIn(0f, 1f),
                                                    y = (source.y + nudge / height.toPx()).coerceIn(0f, 1f),
                                                ),
                                            )
                                        }
                                        target = copy
                                        selected = copy
                                        copied = true
                                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                        continue
                                    }
                                    val change = event.changes.firstOrNull { it.id == first.id } ?: break
                                    if (!change.pressed) break
                                    if (change.isConsumed) {
                                        settled = true
                                        continue
                                    }
                                    change.consume()
                                    last = change.uptimeMillis
                                    val step = if (moved) {
                                        change.position - change.previousPosition
                                    } else {
                                        val total = change.position - first.position
                                        if (total.getDistance() <= viewConfiguration.touchSlop) continue
                                        moved = true
                                        settled = true
                                        moving = true
                                        total
                                    }
                                    store.changeButton(target, save = false) {
                                        it.copy(
                                            x = (it.x + step.x / width.toPx()).coerceIn(0f, 1f),
                                            y = (it.y + step.y / height.toPx()).coerceIn(0f, 1f),
                                        )
                                    }
                                }
                                moving = false
                                if (moved || copied) store.save()
                            }
                        },
                    fill = Zinc950.copy(alpha = 0.2f),
                    border = if (on) BorderStroke(2.dp, Zinc200) else BorderStroke(1.5.dp, Zinc50.copy(alpha = 0.4f)),
                    text = Zinc50.copy(alpha = if (button.showLabel) 1f else 0.4f),
                )
            }
        }

        if (moving) return@BoxWithConstraints
        naming?.let { mode ->
            val forButton = mode == Naming.RenameButton
            NameBar(
                icon = when (mode) {
                    Naming.NewLayout -> Lucide.Plus
                    Naming.DuplicateLayout -> Lucide.Copy
                    else -> Lucide.Pencil
                },
                initial = when (mode) {
                    Naming.NewLayout -> stringResource(R.string.layout_default, store.layouts.size + 1)
                    Naming.RenameLayout -> layout.name
                    Naming.DuplicateLayout -> stringResource(R.string.layout_copy, layout.name)
                    Naming.RenameButton -> chosen?.name.orEmpty()
                },
                placeholder = if (forButton) chosen?.copy(name = "")?.label().orEmpty() else stringResource(R.string.layout_name_hint),
                action = stringResource(if (mode == Naming.NewLayout || mode == Naming.DuplicateLayout) R.string.layout_create else R.string.layout_save),
                limit = if (forButton) 12 else 24,
                allowEmpty = forButton,
                onCancel = { naming = null },
                modifier = Modifier.align(Alignment.TopCenter).safeDrawingPadding().padding(12.dp).widthIn(max = 560.dp).fillMaxWidth(),
            ) { name ->
                when (mode) {
                    Naming.NewLayout -> store.add(name)
                    Naming.RenameLayout -> store.rename(name)
                    Naming.DuplicateLayout -> store.add(name, layout.buttons)
                    Naming.RenameButton -> chosen?.let { button -> store.changeButton(button.id) { it.copy(name = name) } }
                }
                if (!forButton) selected = null
                naming = null
            }
            return@BoxWithConstraints
        }
        val edge = Modifier.safeDrawingPadding().padding(12.dp)
        if (chosen == null && layout.buttons.isNotEmpty() && !adding && !layoutOpacity) {
            Text(
                stringResource(R.string.buttons_hint),
                style = outfit(13, color = TextSecondary, balanced = true),
                textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.Center).padding(32.dp).widthIn(max = 360.dp),
            )
        }
        if (!(chosen != null && allKeys)) {
            Toolbar(
                layoutName = layout.name,
                opacity = layout.opacity,
                onLayouts = { layoutsOpen = true },
                onOpacity = {
                    layoutOpacity = !layoutOpacity
                    adding = false
                    selected = null
                },
                onAdd = {
                    adding = !adding
                    layoutOpacity = false
                    selected = null
                },
                onDone = onDone,
                modifier = Modifier.align(Alignment.BottomEnd).then(edge),
            )
        }

        if (adding && chosen == null) {
            fun add(stick: Stick?) {
                val id = store.newId()
                val diameter = when (stick) {
                    null -> 60f
                    Stick.DPAD -> 100f
                    else -> 120f
                }
                store.change { it.copy(buttons = it.buttons + GameButton(id, 0.5f, 0.5f, diameter, stick = stick)) }
                selected = id
                adding = false
            }
            ToolbarPanel {
                PanelTitle(stringResource(R.string.buttons_add_title))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    ChoiceTile(stringResource(R.string.buttons_add), Lucide.Circle, Modifier.weight(1f)) { add(null) }
                    ChoiceTile(stringResource(R.string.buttons_add_dpad), Lucide.Gamepad, Modifier.weight(1f)) { add(Stick.DPAD) }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    ChoiceTile(stringResource(R.string.buttons_add_left_stick), Lucide.CircleDot, Modifier.weight(1f)) { add(Stick.LEFT) }
                    ChoiceTile(stringResource(R.string.buttons_add_right_stick), Lucide.CircleDot, Modifier.weight(1f)) { add(Stick.RIGHT) }
                }
            }
        }

        if (layoutOpacity && chosen == null) {
            ToolbarPanel {
                PanelTitle(stringResource(R.string.buttons_opacity_layout))
                PillFader(layout.opacity, onChange = { value -> store.change(save = false) { it.copy(opacity = value) } }, onFinished = { store.save() })
                Text(
                    stringResource(R.string.buttons_opacity_layout_hint),
                    style = outfit(13, color = TextSecondary, balanced = true),
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }

        if (chosen != null && allKeys) {
            Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                Floating(shape = CircleShape) {
                    Row(Modifier.padding(6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            chosen.keys.joinToString(" + ", transform = ::keyName).ifEmpty { stringResource(R.string.buttons_keys_none) },
                            style = outfit(15, FontWeight.Medium),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(horizontal = 14.dp).weight(1f, fill = false),
                        )
                        Pill(stringResource(R.string.buttons_done), Lucide.Check, strong = true) { allKeys = false }
                    }
                }
                Spacer(Modifier.height(8.dp))
                RemoteKeyboard(
                    send = { action ->
                        if (action is RemoteAction.Key && action.down) store.changeButton(chosen.id) { it.copy(keys = it.keys.toggled(action.usage)) }
                    },
                    modifier = Modifier.safeDrawingPadding().padding(8.dp),
                )
            }
        } else if (chosen != null) {
            ButtonStrip(
                button = chosen,
                opacityOpen = buttonOpacity,
                onKey = { usage -> store.changeButton(chosen.id) { it.copy(keys = it.keys.toggled(usage)) } },
                onMouse = { mouse -> store.changeButton(chosen.id) { it.copy(mouse = mouse) } },
                onShowLabel = { show -> store.changeButton(chosen.id) { it.copy(showLabel = show) } },
                onPad = { bit -> store.changeButton(chosen.id) { it.copy(pad = it.pad xor bit) } },
                onStick = { stick -> store.changeButton(chosen.id) { it.copy(stick = stick) } },
                onAllKeys = { allKeys = true },
                onOpacity = { buttonOpacity = !buttonOpacity },
                onRename = { naming = Naming.RenameButton },
                onDelete = {
                    store.change { it.copy(buttons = it.buttons.filter { other -> other.id != chosen.id }) }
                    selected = null
                },
                onClose = { selected = null },
                modifier = Modifier.align(Alignment.TopCenter).then(edge).fillMaxWidth(),
            )
            if (buttonOpacity) {
                Floating(
                    shape = MiniPanelShape,
                    modifier = Modifier.align(Alignment.TopEnd).safeDrawingPadding().padding(top = 12.dp + StripHeight + 8.dp, end = 12.dp).width(MiniPanelWidth),
                ) {
                    Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        PanelTitle(stringResource(R.string.buttons_opacity))
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            KeyCap(stringResource(R.string.buttons_opacity_follow), on = chosen.opacity == null) {
                                store.changeButton(chosen.id) { it.copy(opacity = if (it.opacity == null) layout.opacity else null) }
                            }
                            PillFader(
                                chosen.opacity ?: layout.opacity,
                                onChange = { value -> store.changeButton(chosen.id, save = false) { it.copy(opacity = value) } },
                                onFinished = { store.save() },
                                height = 36.dp,
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }
    }

    if (layoutsOpen) {
        LayoutsSheet(
            store = store,
            onDismiss = { layoutsOpen = false },
            onPick = { index ->
                store.select(index)
                selected = null
                layoutsOpen = false
            },
            onAction = { action ->
                layoutsOpen = false
                if (action == null) deleting = true else naming = action
            },
        )
    }
    if (deleting) {
        ConfirmModal(
            title = stringResource(R.string.layout_delete_title, layout.name),
            message = stringResource(R.string.layout_delete_text),
            action = stringResource(R.string.layout_delete),
            cancel = stringResource(R.string.common_cancel),
            onDismiss = { deleting = false },
        ) {
            store.remove()
            selected = null
            deleting = false
        }
    }
}

// Naming happens at the top of the screen, so the keyboard below never hides the text, even with the phone turned sideways.
@Composable
private fun NameBar(
    icon: ImageVector,
    initial: String,
    placeholder: String,
    action: String,
    limit: Int,
    allowEmpty: Boolean,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
    onDone: (String) -> Unit,
) {
    var text by rememberSaveable { mutableStateOf(initial) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) {
        withFrameNanos {}
        focus.requestFocus()
        keyboard?.show()
    }
    BackHandler(onBack = onCancel)
    val ready = allowEmpty || text.isNotBlank()
    fun finish() {
        if (ready) onDone(text.trim())
    }
    Floating(shape = CircleShape, modifier = modifier) {
        Row(Modifier.padding(4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            RoundIcon(Lucide.X, stringResource(R.string.common_cancel), size = FieldHeight, onClick = onCancel)
            ModalField(
                text,
                { text = it.take(limit) },
                placeholder,
                Modifier.weight(1f).focusRequester(focus),
                leading = icon,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { finish() }),
            )
            ModalButton(action, ButtonKind.Main, Modifier, enabled = ready) { finish() }
        }
    }
}

@Composable
private fun Floating(shape: Shape, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(modifier, shape = shape, color = Zinc900, contentColor = Zinc50, border = BorderStroke(1.dp, Zinc800), shadowElevation = 6.dp, content = content)
}

@Composable
private fun Toolbar(
    layoutName: String,
    opacity: Float,
    onLayouts: () -> Unit,
    onOpacity: () -> Unit,
    onAdd: () -> Unit,
    onDone: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Floating(shape = CircleShape, modifier = modifier) {
        Row(Modifier.height(StripHeight).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            Pill(layoutName, Lucide.ChevronDown, iconAfter = true, onClick = onLayouts)
            ToolbarDivider()
            Pill(percent(opacity), Lucide.Droplet, widest = percent(1f), onClick = onOpacity)
            ToolbarDivider()
            Pill(stringResource(R.string.buttons_add), Lucide.Plus, onClick = onAdd)
            Pill(stringResource(R.string.buttons_done), Lucide.Check, strong = true, onClick = onDone)
        }
    }
}

@Composable
private fun ToolbarDivider() {
    Box(Modifier.padding(horizontal = 4.dp).width(1.dp).height(24.dp).background(Zinc800))
}

@Composable
// widest reserves room for the longest label the pill can show, so a changing number does not move its neighbours.
private fun Pill(label: String, icon: ImageVector, iconAfter: Boolean = false, strong: Boolean = false, widest: String? = null, onClick: () -> Unit) {
    val ink = if (strong) Zinc950 else Zinc50
    Row(
        Modifier
            .height(ControlHeight)
            .clip(CircleShape)
            .then(if (strong) Modifier.background(Zinc50) else Modifier)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(start = if (iconAfter) 16.dp else 12.dp, end = if (iconAfter) 12.dp else 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (!iconAfter) Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(18.dp))
        Box(contentAlignment = Alignment.Center) {
            val style = outfit(15, FontWeight.Medium, ink).copy(fontFeatureSettings = "tnum")
            if (widest != null) Text(widest, style = style, maxLines = 1, modifier = Modifier.alpha(0f))
            Text(label, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (iconAfter) Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(18.dp))
    }
}

@Composable
private fun RoundIcon(icon: ImageVector, description: String, size: Dp = ControlHeight, tint: Color = Zinc50, active: Boolean = false, onClick: () -> Unit) {
    Box(
        Modifier
            .size(size)
            .clip(CircleShape)
            .background(if (active) Zinc200 else Zinc800)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = if (active) Zinc950 else tint, modifier = Modifier.size(18.dp))
    }
}

@Composable
private fun ButtonStrip(
    button: GameButton,
    opacityOpen: Boolean,
    onKey: (Int) -> Unit,
    onMouse: (MouseButton?) -> Unit,
    onShowLabel: (Boolean) -> Unit,
    onPad: (Int) -> Unit,
    onStick: (Stick) -> Unit,
    onAllKeys: () -> Unit,
    onOpacity: () -> Unit,
    onRename: () -> Unit,
    onDelete: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val kind = stringResource(
        when (button.stick) {
            null -> R.string.buttons_add
            Stick.LEFT -> R.string.buttons_add_left_stick
            Stick.RIGHT -> R.string.buttons_add_right_stick
            Stick.DPAD -> R.string.buttons_add_dpad
        },
    )
    val title = if (button.stick != null) button.name.ifBlank { kind } else button.label().ifEmpty { stringResource(R.string.buttons_untitled) }
    Floating(shape = StripShape, modifier = modifier) {
        Row(Modifier.height(StripHeight).padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Column(Modifier.padding(horizontal = 8.dp).widthIn(max = 120.dp)) {
                Text(title, style = outfit(16, FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (title != kind) Text(kind, style = outfit(13, color = TextSecondary), maxLines = 1)
            }
            Row(
                Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                val stick = button.stick
                if (stick != null) {
                    KeyCap(stringResource(R.string.buttons_add_left_stick), stick == Stick.LEFT) { onStick(Stick.LEFT) }
                    KeyCap(stringResource(R.string.buttons_add_right_stick), stick == Stick.RIGHT) { onStick(Stick.RIGHT) }
                    KeyCap(stringResource(R.string.buttons_add_dpad), stick == Stick.DPAD) { onStick(Stick.DPAD) }
                } else {
                    PadButtons.forEach { (bit, name) -> KeyCap(name, button.pad and bit != 0) { onPad(bit) } }
                    StripDivider()
                    (CommonKeys + button.keys.filter { it !in CommonKeys }).forEach { usage -> KeyCap(keyName(usage), usage in button.keys) { onKey(usage) } }
                    StripDivider()
                    listOf(
                        MouseButton.LEFT to R.string.buttons_mouse_left,
                        MouseButton.MIDDLE to R.string.buttons_mouse_middle,
                        MouseButton.RIGHT to R.string.buttons_mouse_right,
                    ).forEach { (part, label) -> KeyCap(stringResource(label), button.mouse == part) { onMouse(if (button.mouse == part) null else part) } }
                    StripDivider()
                    KeyCap(stringResource(R.string.buttons_show_label), button.showLabel) { onShowLabel(!button.showLabel) }
                }
            }
            if (button.stick == null) RoundIcon(Lucide.Keyboard, stringResource(R.string.buttons_more_keys), onClick = onAllKeys)
            RoundIcon(Lucide.Droplet, stringResource(R.string.buttons_opacity), active = opacityOpen, onClick = onOpacity)
            RoundIcon(Lucide.Pencil, stringResource(R.string.buttons_rename), onClick = onRename)
            RoundIcon(Lucide.Trash2, stringResource(R.string.buttons_delete), tint = DangerInk, onClick = onDelete)
            RoundIcon(Lucide.X, stringResource(R.string.buttons_close), onClick = onClose)
        }
    }
}

@Composable
private fun StripDivider() {
    Box(Modifier.padding(horizontal = 4.dp).width(1.dp).height(24.dp).background(Zinc800))
}

// The number keeps a fixed place, so dragging never moves anything beside it.
@Composable
private fun PillFader(value: Float, onChange: (Float) -> Unit, onFinished: () -> Unit, modifier: Modifier = Modifier, height: Dp = ControlHeight) {
    val change by rememberUpdatedState(onChange)
    val finish by rememberUpdatedState(onFinished)
    val label = percent(value)
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .height(height)
            .clip(CircleShape)
            .background(Zinc800)
            .semantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo(value, MIN_OPACITY..1f, OPACITY_STEPS)
                setProgress { target ->
                    change(snapped(target))
                    finish()
                    true
                }
            }
            .pointerInput(Unit) {
                fun at(x: Float) = snapped(MIN_OPACITY + (x / size.width).coerceIn(0f, 1f) * (1f - MIN_OPACITY))
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    change(at(down.position.x))
                    while (true) {
                        val moved = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!moved.pressed) break
                        moved.consume()
                        change(at(moved.position.x))
                    }
                    finish()
                }
            },
    ) {
        val fill = height + (maxWidth - height) * ((value - MIN_OPACITY) / (1f - MIN_OPACITY))
        val numberWidth = 52.dp
        Box(Modifier.fillMaxHeight().width(fill).clip(CircleShape).background(Zinc200))
        Icon(
            Lucide.Droplet,
            contentDescription = null,
            tint = Zinc950,
            modifier = Modifier.align(Alignment.CenterStart).padding(start = (height - 18.dp) / 2).size(18.dp),
        )
        Text(
            label,
            style = outfit(14, FontWeight.Medium, if (fill >= maxWidth - numberWidth / 2) Zinc950 else Zinc50).copy(fontFeatureSettings = "tnum"),
            textAlign = TextAlign.End,
            modifier = Modifier.align(Alignment.CenterEnd).width(numberWidth).padding(end = 14.dp),
        )
    }
}

private fun snapped(value: Float) = ((value * 20).roundToInt() / 20f).coerceIn(MIN_OPACITY, 1f)

private fun percent(value: Float) = "${(value * 100).roundToInt()}%"

@Composable
private fun ChoiceTile(label: String, icon: ImageVector, modifier: Modifier, color: Color = Zinc50, onClick: () -> Unit) {
    Column(
        modifier
            .height(58.dp)
            .clip(TileShape)
            .background(Zinc800)
            .clickable(role = Role.Button, onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
    ) {
        Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(20.dp))
        Text(label, style = outfit(13, FontWeight.Medium, color), textAlign = TextAlign.Center, maxLines = 1)
    }
}

@Composable
private fun BoxScope.ToolbarPanel(content: @Composable ColumnScope.() -> Unit) {
    Floating(
        shape = MiniPanelShape,
        modifier = Modifier
            .align(Alignment.BottomEnd)
            .safeDrawingPadding()
            .padding(bottom = 12.dp + StripHeight + 8.dp, end = 12.dp)
            .width(MiniPanelWidth),
    ) {
        Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = content)
    }
}

@Composable
private fun PanelTitle(text: String) {
    Text(text, style = outfit(15, FontWeight.SemiBold), textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(top = 2.dp))
}

@Composable
private fun KeyCap(label: String, on: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(
        modifier
            .defaultMinSize(minWidth = 36.dp)
            .height(36.dp)
            .clip(KeyShape)
            .background(if (on) Zinc200 else Zinc800)
            .clickable(role = Role.Checkbox, onClick = onClick)
            .padding(horizontal = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, style = outfit(14, FontWeight.Medium, if (on) Zinc950 else Zinc50), maxLines = 1)
    }
}

@Composable
private fun LayoutTile(layout: ButtonLayout, on: Boolean, dragging: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val ink = if (on) Zinc950 else Zinc50
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = TileShape,
        color = if (on) Zinc200 else Zinc800,
        shadowElevation = if (dragging) 8.dp else 0.dp,
        onClick = onClick,
    ) {
        Row(Modifier.heightIn(min = 64.dp).padding(start = 14.dp, end = 10.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(layout.name, style = outfit(15, FontWeight.Medium, ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    pluralStringResource(R.plurals.buttons_count, layout.buttons.size, layout.buttons.size),
                    style = outfit(13, color = if (on) Zinc950.copy(alpha = 0.72f) else TextSecondary),
                )
            }
            if (on) Icon(Lucide.Check, contentDescription = null, tint = ink, modifier = Modifier.size(18.dp))
        }
    }
}

// null as the action asks to delete the layout, which needs its own confirmation.
@Composable
private fun LayoutsSheet(store: ButtonLayouts, onDismiss: () -> Unit, onPick: (Int) -> Unit, onAction: (Naming?) -> Unit) {
    val haptics = LocalHapticFeedback.current
    Sheet(onDismiss) { modal ->
        SheetHeader(stringResource(R.string.buttons_layouts), stringResource(R.string.layout_reorder_hint))
        val grid = rememberLazyGridState()
        val reorder = rememberReorderableLazyGridState(grid) { from, to ->
            store.move(from.index, to.index)
            haptics.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
        }
        LazyVerticalGrid(
            columns = GridCells.Adaptive(minSize = 140.dp),
            state = grid,
            modifier = Modifier.fillMaxWidth().heightIn(max = 420.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            itemsIndexed(store.layouts, key = { _, layout -> layout.id }) { index, layout ->
                ReorderableItem(reorder, key = layout.id) { dragging ->
                    LayoutTile(
                        layout = layout,
                        on = index == store.active,
                        dragging = dragging,
                        modifier = Modifier.longPressDraggableHandle(
                            onDragStarted = { haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate) },
                        ),
                        onClick = { modal.close { onPick(index) } },
                    )
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ChoiceTile(stringResource(R.string.layout_new), Lucide.Plus, Modifier.weight(1f)) { modal.close { onAction(Naming.NewLayout) } }
            ChoiceTile(stringResource(R.string.layout_rename), Lucide.Pencil, Modifier.weight(1f)) { modal.close { onAction(Naming.RenameLayout) } }
            ChoiceTile(stringResource(R.string.layout_duplicate), Lucide.Copy, Modifier.weight(1f)) { modal.close { onAction(Naming.DuplicateLayout) } }
            if (store.layouts.size > 1) {
                ChoiceTile(stringResource(R.string.layout_delete), Lucide.Trash2, Modifier.weight(1f), color = DangerInk) {
                    modal.close { onAction(null) }
                }
            }
        }
    }
}
