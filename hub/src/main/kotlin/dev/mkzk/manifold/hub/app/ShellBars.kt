package dev.mkzk.manifold.hub.app

import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Settings
import dev.mkzk.manifold.hub.R
import dev.mkzk.manifold.hub.ui.Gutter
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc200
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.Zinc900
import dev.mkzk.manifold.hub.ui.Zinc950
import dev.mkzk.manifold.hub.ui.outfit
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.sin

internal val TopBarHeight = 56.dp
internal val TabBarHeight = 56.dp
private val TitleSlide = 16.dp
private const val PILL_STRETCH = 0.16f
private const val PILL_DAMPING = 0.82f
private const val PILL_STIFFNESS = 340f

internal fun <T> pillSpring() = spring<T>(dampingRatio = PILL_DAMPING, stiffness = PILL_STIFFNESS)

private fun PagerState.position() = currentPage + currentPageOffsetFraction

@Composable
internal fun TopBar(titles: List<String>, pager: PagerState, onSettings: () -> Unit) {
    Box(Modifier.statusBarsPadding().fillMaxWidth().height(TopBarHeight).padding(start = Gutter, end = 4.dp)) {
        titles.forEachIndexed { index, title ->
            Text(
                title,
                Modifier.align(Alignment.CenterStart).graphicsLayer {
                    val away = pager.position() - index
                    alpha = (1f - 2f * abs(away)).coerceIn(0f, 1f)
                    translationX = -TitleSlide.toPx() * away
                },
                style = outfit(24, FontWeight.SemiBold),
            )
        }
        IconButton(onSettings, Modifier.align(Alignment.CenterEnd)) {
            Icon(Lucide.Settings, stringResource(R.string.tab_settings), Modifier.size(20.dp), tint = Zinc50)
        }
    }
}

// The pill and the label colours read the pager while drawing, so a swipe never recomposes or lays out this bar.
@Composable
internal fun TabBar(titles: List<String>, pager: PagerState, modifier: Modifier = Modifier, onSelect: (Int) -> Unit) {
    Surface(modifier.fillMaxWidth().height(TabBarHeight), shape = CircleShape, color = Zinc900, border = BorderStroke(1.dp, Zinc800), shadowElevation = 6.dp) {
        Row(
            Modifier.fillMaxSize().selectableGroup().padding(8.dp).drawBehind {
                val at = pager.position()
                val cell = size.width / titles.size
                val width = cell * (1f + PILL_STRETCH * sin(PI.toFloat() * (at - floor(at))))
                drawRoundRect(Zinc200, Offset(at * cell - (width - cell) / 2, 0f), Size(width, size.height), CornerRadius(size.height / 2))
            },
        ) {
            titles.forEachIndexed { index, title ->
                Box(
                    Modifier.weight(1f).fillMaxHeight()
                        .semantics { selected = pager.currentPage == index }
                        .clickable(interactionSource = null, indication = null, role = Role.Tab) { onSelect(index) },
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        title,
                        style = outfit(14, FontWeight.Medium),
                        color = { lerp(TextSecondary, Zinc950, (1f - abs(pager.position() - index)).coerceIn(0f, 1f)) },
                        maxLines = 1,
                    )
                }
            }
        }
    }
}
