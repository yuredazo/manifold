package dev.mkzk.manifold.hub.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

private val ControlShape = RoundedCornerShape(8.dp)

@Composable
internal fun secondaryText() = TextSecondary

@Composable
internal fun Panel(
    modifier: Modifier = Modifier,
    title: String? = null,
    meta: String? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(modifier.fillMaxWidth()) {
        if (title != null) {
            Row(Modifier.padding(bottom = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(title, style = outfit(16, FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (meta != null) Text(meta, style = outfit(13, color = TextSecondary), maxLines = 1)
            }
        }
        content()
    }
}

@Composable
internal fun Banner(icon: ImageVector, modifier: Modifier = Modifier, error: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    Row(modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.size(40.dp).background(if (error) DangerTile else Zinc800, TileShape), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = if (error) DangerInk else TextSecondary, modifier = Modifier.size(20.dp))
        }
        Column(modifier = Modifier.weight(1f), content = content)
    }
}

@Composable
internal fun EmptyNotice(icon: ImageVector, title: String, message: String, modifier: Modifier = Modifier, action: (@Composable () -> Unit)? = null) {
    Column(modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
        Box(Modifier.size(48.dp).background(Zinc800, CircleShape), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(22.dp))
        }
        Text(title, style = outfit(16, FontWeight.SemiBold, balanced = true), textAlign = TextAlign.Center, modifier = Modifier.padding(top = 12.dp))
        Text(message, style = outfit(13, color = TextSecondary, balanced = true), textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
        if (action != null) Box(Modifier.padding(top = 16.dp)) { action() }
    }
}

@Composable
internal fun IconBadge(icon: ImageVector, active: Boolean = false) {
    Box(Modifier.size(40.dp).background(if (active) Zinc200 else Zinc800, TileShape), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, tint = if (active) Zinc950 else TextSecondary, modifier = Modifier.size(20.dp))
    }
}

@Composable
internal fun ListRow(
    title: String,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    subtitleMaxLines: Int = Int.MAX_VALUE,
    titleMaxLines: Int = Int.MAX_VALUE,
    titleColor: Color = Zinc50,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    below: (@Composable ColumnScope.() -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 72.dp)
            .clip(PanelShape)
            .then(modifier)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        leading?.invoke()
        Column(modifier = Modifier.weight(1f)) {
            Text(title, style = outfit(16, FontWeight.Medium, titleColor), maxLines = titleMaxLines, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) {
                Text(subtitle, style = outfit(13, color = TextSecondary), maxLines = subtitleMaxLines, overflow = TextOverflow.Ellipsis)
            }
            below?.invoke(this)
        }
        trailing?.invoke()
    }
}

// The whole row toggles, so the target is large without the row being tall.
@Composable
internal fun SwitchRow(
    title: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    subtitle: String? = null,
    icon: ImageVector? = null,
) {
    ListRow(
        title = title,
        subtitle = subtitle,
        modifier = Modifier.toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        leading = icon?.let { { IconBadge(it) } },
        trailing = { Switch(checked = checked, onCheckedChange = null) },
    )
}

@Composable
internal fun LiveShareButton(icon: ImageVector, watchers: Int, label: String, open: () -> Unit) {
    // As wide as the icon button it replaces, so starting a share moves nothing in the bar.
    Box(
        Modifier
            .minimumInteractiveComponentSize()
            .clearAndSetSemantics {
                contentDescription = label
                role = Role.Button
                onClick { open(); true }
            },
        contentAlignment = Alignment.Center,
    ) {
        BadgedBox(badge = { if (watchers > 0) Badge { Text(watchers.toString()) } }) {
            Box(
                Modifier.size(40.dp).clip(ControlShape).border(1.dp, DangerInk.copy(alpha = 0.6f), ControlShape).clickable(onClick = open),
                contentAlignment = Alignment.Center,
            ) {
                Icon(icon, contentDescription = null, tint = DangerInk, modifier = Modifier.size(20.dp))
            }
        }
    }
}
