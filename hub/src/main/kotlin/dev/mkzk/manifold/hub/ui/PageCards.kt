package dev.mkzk.manifold.hub.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowLeft
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.Lucide
import dev.mkzk.manifold.hub.R

@Composable
internal fun PageCard(modifier: Modifier = Modifier, label: String? = null, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth()) {
        if (label != null) Text(label, style = outfit(13, FontWeight.Medium, TextSecondary), modifier = Modifier.padding(start = 4.dp, bottom = 8.dp))
        Surface(shape = PanelShape, color = Zinc900, contentColor = Zinc50, border = BorderStroke(1.dp, Edge), modifier = Modifier.fillMaxWidth()) {
            Column(content = content)
        }
    }
}

@Composable
internal fun PageDivider() {
    HorizontalDivider(color = Edge)
}

@Composable
internal fun PageRow(
    label: String,
    icon: ImageVector,
    onClick: () -> Unit,
    note: String? = null,
    value: String? = null,
    valueColor: Color? = null,
    external: Boolean = false,
    role: Role = Role.Button,
    trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clickable(role = role, onClick = onClick)
            .padding(horizontal = Gutter, vertical = if (note != null) 10.dp else 0.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(icon, contentDescription = null, tint = Zinc50, modifier = Modifier.size(20.dp))
        Column(Modifier.weight(1f)) {
            Text(label, style = outfit(15), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (note != null) Text(note, style = outfit(13, color = TextSecondary), maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        if (value != null) {
            Text(value, style = outfit(14, color = valueColor ?: TextSecondary), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 140.dp))
        }
        when {
            trailing != null -> trailing()
            external -> Icon(Lucide.ExternalLink, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(18.dp))
            else -> Icon(Lucide.ChevronRight, contentDescription = null, tint = TextSecondary, modifier = Modifier.size(18.dp))
        }
    }
}

@Composable
internal fun PageSwitch(label: String, icon: ImageVector, checked: Boolean, onChange: (Boolean) -> Unit) {
    PageRow(label, icon, onClick = { onChange(!checked) }, role = Role.Switch) {
        Switch(checked = checked, onCheckedChange = null)
    }
}

@Composable
internal fun BackPage(title: String, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    BackHandler(onBack = onBack)
    Surface(Modifier.fillMaxSize(), color = Zinc950, contentColor = Zinc50) {
        Column {
            Row(Modifier.statusBarsPadding().fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onBack) { Icon(Lucide.ArrowLeft, stringResource(R.string.common_back), Modifier.size(20.dp), tint = Zinc50) }
                Text(title, style = outfit(18, FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Column(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(start = Gutter, end = Gutter, top = 8.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(24.dp),
                content = content,
            )
        }
    }
}
