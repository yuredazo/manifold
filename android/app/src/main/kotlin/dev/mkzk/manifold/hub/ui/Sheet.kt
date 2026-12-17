package dev.mkzk.manifold.hub.ui

import android.view.Window
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider

private val ModalControlHeight = 48.dp
private val ModalPadding = 12.dp
private val FieldShape = RoundedCornerShape(ModalControlHeight / 2)

private val ModalShape = RoundedCornerShape(ModalControlHeight / 2 + ModalPadding)
private val ModalMargin = 8.dp
private val ModalShadow = 6.dp
private val ModalMaxWidth = 640.dp
private val TextInset = 12.dp
private val ListRowShape = RoundedCornerShape(ModalControlHeight / 2)
private const val MODAL_OUT_MS = 160
private const val MODAL_DAMPING = 0.82f
private const val MODAL_STIFFNESS = 340f
private const val DISABLED_ALPHA = 0.38f

internal class ModalScope(private val closing: (() -> Unit) -> Unit) {
    // then runs once the modal has slid away, so removing it from the screen never cuts the animation.
    fun close(then: () -> Unit) = closing(then)
}

internal enum class ButtonKind { Main, Quiet, Danger }

internal class ModalAction(val label: String, val kind: ButtonKind = ButtonKind.Main, val enabled: Boolean = true, val onClick: () -> Unit)

@Composable
internal fun BottomModal(
    onDismiss: () -> Unit,
    dismissible: Boolean = true,
    contentPadding: Dp = ModalPadding,
    content: @Composable ColumnScope.(ModalScope) -> Unit,
) {
    val visible = remember { MutableTransitionState(false).apply { targetState = true } }
    var after by remember { mutableStateOf<(() -> Unit)?>(null) }
    val scope = remember {
        ModalScope { then ->
            if (visible.targetState) {
                after = then
                visible.targetState = false
            }
        }
    }
    LaunchedEffect(visible.isIdle, visible.currentState) {
        if (visible.isIdle && !visible.currentState && !visible.targetState) (after ?: onDismiss)()
    }
    val dismiss = { if (dismissible) scope.close(onDismiss) }
    Dialog(
        dismiss,
        DialogProperties(dismissOnBackPress = dismissible, dismissOnClickOutside = dismissible, usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        DialogPrefersFastestMode()
        Box(
            Modifier.fillMaxSize().clickable(interactionSource = null, indication = null, onClick = dismiss)
                .statusBarsPadding().imePadding().navigationBarsPadding(),
            contentAlignment = Alignment.BottomCenter,
        ) {
            AnimatedVisibility(
                visible,
                enter = slideInVertically(spring(dampingRatio = MODAL_DAMPING, stiffness = MODAL_STIFFNESS)) { it } + fadeIn(),
                exit = slideOutVertically(tween(MODAL_OUT_MS)) { it } + fadeOut(tween(MODAL_OUT_MS)),
            ) {
                Surface(
                    // A tap that nothing inside takes would otherwise reach the scrim behind and dismiss the sheet.
                    Modifier.padding(ModalMargin).widthIn(max = ModalMaxWidth).fillMaxWidth().pointerInput(Unit) { detectTapGestures { } },
                    shape = ModalShape,
                    color = Zinc900,
                    contentColor = Zinc50,
                    border = BorderStroke(1.dp, Zinc800),
                    shadowElevation = ModalShadow,
                ) {
                    Column(Modifier.animateContentSize().padding(contentPadding)) { content(scope) }
                }
            }
        }
    }
}

@Composable
internal fun Sheet(onDismiss: () -> Unit, content: @Composable ColumnScope.(ModalScope) -> Unit) {
    BottomModal(onDismiss, contentPadding = 0.dp) { modal ->
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(start = ModalPadding, end = ModalPadding, top = 20.dp, bottom = ModalPadding),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) { content(modal) }
    }
}

@Composable
internal fun ChoiceModal(
    title: String,
    message: String?,
    actions: List<ModalAction>,
    onDismiss: () -> Unit,
    dismissible: Boolean = true,
    icon: (@Composable () -> Unit)? = null,
    body: (@Composable ColumnScope.() -> Unit)? = null,
) {
    BottomModal(onDismiss, dismissible) { modal ->
        Column(
            Modifier.fillMaxWidth().padding(start = TextInset, end = TextInset, top = TextInset, bottom = 4.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (icon != null) Box(Modifier.padding(bottom = 8.dp)) { icon() }
            Text(title, style = outfit(18, FontWeight.SemiBold, balanced = true), textAlign = TextAlign.Center)
            if (message != null) Text(message, style = outfit(13, color = TextSecondary, balanced = true), textAlign = TextAlign.Center)
        }
        if (body != null) {
            Spacer(Modifier.height(12.dp))
            body()
        }
        if (actions.isNotEmpty()) {
            Spacer(Modifier.height(16.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                actions.forEach { action -> ModalButton(action.label, action.kind, Modifier.weight(1f), enabled = action.enabled) { modal.close(action.onClick) } }
            }
        }
    }
}

@Composable
internal fun ConfirmModal(title: String, message: String, action: String, cancel: String, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    ChoiceModal(title, message, listOf(ModalAction(cancel, ButtonKind.Quiet, onClick = onDismiss), ModalAction(action, ButtonKind.Danger, onClick = onConfirm)), onDismiss)
}

@Composable
internal fun TextModal(
    title: String,
    message: String?,
    placeholder: String,
    action: String,
    onDismiss: () -> Unit,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    onDone: (String) -> Unit,
) {
    var text by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    BottomModal(onDismiss) { modal ->
        val keyboard = LocalSoftwareKeyboardController.current
        LaunchedEffect(Unit) {
            withFrameNanos {}
            focus.requestFocus()
            keyboard?.show()
        }
        val ready = text.isNotBlank()
        fun finish() {
            if (ready) modal.close { onDone(text.trim()) }
        }
        Column(
            Modifier.fillMaxWidth().padding(start = TextInset, end = TextInset, top = 8.dp, bottom = 12.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(title, style = outfit(18, FontWeight.SemiBold, balanced = true), textAlign = TextAlign.Center)
            if (message != null) Text(message, style = outfit(13, color = TextSecondary, balanced = true), textAlign = TextAlign.Center)
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ModalField(
                text,
                { text = it },
                placeholder,
                Modifier.weight(1f).focusRequester(focus),
                keyboardOptions = keyboardOptions,
                keyboardActions = KeyboardActions(onDone = { finish() }, onGo = { finish() }),
            )
            ModalButton(action, ButtonKind.Main, Modifier, enabled = ready) { finish() }
        }
    }
}

@Composable
internal fun ModalField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    leading: ImageVector? = null,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
) {
    BasicTextField(
        value,
        onValueChange,
        modifier.fillMaxWidth(),
        singleLine = true,
        textStyle = outfit(16),
        cursorBrush = SolidColor(Zinc50),
        keyboardOptions = keyboardOptions,
        keyboardActions = keyboardActions,
        decorationBox = { field ->
            Row(
                Modifier.heightIn(min = ModalControlHeight).clip(FieldShape).background(Zinc800).padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (leading != null) {
                    Icon(leading, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(10.dp))
                }
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) Text(placeholder, style = outfit(16, color = TextSecondary), maxLines = 1)
                    field()
                }
            }
        },
    )
}

@Composable
internal fun ModalButton(label: String, kind: ButtonKind, modifier: Modifier, enabled: Boolean = true, busy: Boolean = false, onClick: () -> Unit) {
    val (fill, ink) = when (kind) {
        ButtonKind.Main -> Zinc50 to Zinc950
        ButtonKind.Quiet -> Zinc800 to Zinc50
        ButtonKind.Danger -> DangerTile to DangerInk
    }
    Box(
        modifier.height(ModalControlHeight).alpha(if (enabled || busy) 1f else DISABLED_ALPHA).clip(CircleShape).background(fill)
            .clickable(enabled = enabled && !busy, role = Role.Button, onClick = onClick)
            .padding(horizontal = 20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (busy) CircularProgressIndicator(modifier = Modifier.size(16.dp), color = ink, strokeWidth = 2.dp)
            Text(label, style = outfit(15, FontWeight.Medium, ink), maxLines = 1)
        }
    }
}

@Composable
internal fun SheetTitle(text: String, modifier: Modifier = Modifier, subtitle: String? = null) {
    Column(modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text, style = outfit(18, FontWeight.SemiBold), textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (subtitle != null) {
            Text(subtitle, style = outfit(13, color = TextSecondary), textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
internal fun SheetHeader(title: String, subtitle: String? = null, leading: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        leading?.invoke()
        Column(Modifier.weight(1f)) {
            Text(title, style = outfit(18, FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) Text(subtitle, style = outfit(13, color = TextSecondary), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
internal fun SheetNote(text: String, modifier: Modifier = Modifier) {
    Text(text, style = outfit(13, color = TextSecondary, balanced = true), textAlign = TextAlign.Center, modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp))
}

@Composable
internal fun SheetList(modifier: Modifier = Modifier, label: String? = null, meta: String? = null, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (label != null) {
            Row(Modifier.padding(start = 12.dp, end = 12.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(label, style = outfit(13, FontWeight.Medium, TextSecondary), modifier = Modifier.weight(1f))
                if (meta != null) Text(meta, style = outfit(13, color = TextSecondary))
            }
        }
        content()
    }
}

@Composable
internal fun SheetListRow(
    title: String,
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    subtitleLines: Int = 2,
    titleColor: Color = Color.Unspecified,
    selected: Boolean = false,
    enabled: Boolean = true,
    role: Role = Role.Button,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val ink = if (selected) Zinc950 else Zinc50
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = 52.dp)
            .alpha(if (enabled) 1f else DISABLED_ALPHA)
            .clip(ListRowShape)
            .background(if (selected) Zinc200 else Zinc800)
            .then(if (onClick != null) Modifier.clickable(enabled = enabled, role = role, onClick = onClick) else Modifier)
            .padding(start = 16.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides ink) {
            if (leading != null) {
                leading()
                Spacer(Modifier.width(12.dp))
            }
            Column(Modifier.weight(1f)) {
                Text(
                    title,
                    style = outfit(15, if (selected) FontWeight.Medium else FontWeight.Normal, if (titleColor == Color.Unspecified) ink else titleColor),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (subtitle != null) {
                    Text(subtitle, style = outfit(13, color = ink.copy(alpha = 0.72f)), maxLines = subtitleLines, overflow = TextOverflow.Ellipsis)
                }
            }
            if (trailing != null) {
                Spacer(Modifier.width(8.dp))
                Box(Modifier.defaultMinSize(minWidth = 36.dp, minHeight = 36.dp), contentAlignment = Alignment.Center) { trailing() }
            }
        }
    }
}

@Composable
internal fun SquareIcon(icon: ImageVector, active: Boolean = false, tint: Color? = null) {
    Icon(icon, contentDescription = null, tint = tint ?: if (active) LocalContentColor.current else LocalContentColor.current.copy(alpha = 0.72f), modifier = Modifier.size(20.dp))
}

// Each dialog is a window of its own, and the display runs at the rate the window in front asks for.
internal fun Window.preferFastestMode() {
    val display = windowManager.defaultDisplay
    val current = display.mode
    val fastest = display.supportedModes
        .filter { it.physicalWidth == current.physicalWidth && it.physicalHeight == current.physicalHeight }
        .maxByOrNull { it.refreshRate } ?: return
    attributes = attributes.apply { preferredDisplayModeId = fastest.modeId }
}

@Composable
internal fun DialogPrefersFastestMode() {
    val view = LocalView.current
    DisposableEffect(view) {
        (view.parent as? DialogWindowProvider)?.window?.preferFastestMode()
        onDispose {}
    }
}
