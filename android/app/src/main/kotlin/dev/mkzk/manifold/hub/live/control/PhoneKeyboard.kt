package dev.mkzk.manifold.hub.live.control

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import dev.mkzk.manifold.hub.network.RemoteAction
import kotlinx.coroutines.delay

private const val BACKSPACE = 0x2A
private const val CLOSED_AFTER_MS = 400L

// Keeps the field from ever being empty, because an empty one gives a keyboard nothing to delete and Backspace would be lost.
internal const val FIELD_START = " "

internal class Typed(val backspaces: Int, val text: String)

// Phone keyboards rewrite words as they correct and swipe, so what they changed is sent as Backspaces and the new ending.
internal fun typedBetween(before: String, after: String): Typed {
    var same = before.commonPrefixWith(after).length
    if (same > 0 && before[same - 1].isHighSurrogate()) same--
    return Typed(before.codePointCount(same, before.length), after.substring(same))
}

// An unseen field that brings up the phone's own keyboard and passes on what it types.
@Composable
internal fun PhoneKeyboard(aim: Offset, send: (RemoteAction) -> Unit, onClosed: () -> Unit) {
    val start = remember { TextFieldValue(FIELD_START, TextRange(FIELD_START.length)) }
    var field by remember { mutableStateOf(start) }
    // A click can move the PC's cursor, and a correction must not delete what it stands in now.
    LaunchedEffect(aim) { field = start }

    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val orientation = LocalConfiguration.current.orientation
    LaunchedEffect(orientation) {
        focus.requestFocus()
        keyboard?.show()
    }

    val open = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    val latestOnClosed by rememberUpdatedState(onClosed)
    var wasOpen by remember(orientation) { mutableStateOf(false) }
    // Android closes the keyboard while the phone turns, and it is back before this runs out.
    LaunchedEffect(open, orientation) {
        if (open) {
            wasOpen = true
        } else if (wasOpen) {
            delay(CLOSED_AFTER_MS)
            latestOnClosed()
        }
    }

    BasicTextField(
        value = field,
        onValueChange = { next ->
            val typed = typedBetween(field.text, next.text)
            repeat(typed.backspaces) {
                send(RemoteAction.Key(BACKSPACE, true))
                send(RemoteAction.Key(BACKSPACE, false))
            }
            if (typed.text.isNotEmpty()) send(RemoteAction.Text(typed.text))
            field = when {
                !next.text.startsWith(FIELD_START) || '\n' in next.text -> start
                next.selection.min < FIELD_START.length -> next.copy(selection = TextRange(next.text.length))
                else -> next
            }
        },
        modifier = Modifier.size(1.dp).alpha(0f).focusRequester(focus),
    )
}
