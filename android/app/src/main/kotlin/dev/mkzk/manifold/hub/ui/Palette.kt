package dev.mkzk.manifold.hub.ui

import androidx.compose.animation.core.spring
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.mkzk.manifold.hub.R

internal val Zinc950 = Color(0xFF09090B)
internal val Zinc900 = Color(0xFF18181B)
internal val Zinc800 = Color(0xFF27272A)
internal val Zinc700 = Color(0xFF3F3F46)
internal val Zinc200 = Color(0xFFE4E4E7)
internal val Zinc50 = Color(0xFFFAFAFA)
internal val TextSecondary = Color(0xB8FAFAFA)
internal val Edge = Color(0x14FAFAFA)
internal val Danger = Color(0xFFEF4444)
internal val DangerTile = Color(0xFF3B0D0D)
internal val DangerInk = Color(0xFFFCA5A5)

internal val Outfit = FontFamily(
    Font(R.font.outfit_regular, FontWeight.Normal),
    Font(R.font.outfit_medium, FontWeight.Medium),
    Font(R.font.outfit_semibold, FontWeight.SemiBold),
)

internal val Gutter = 16.dp
internal val TileShape = RoundedCornerShape(10.dp)
internal val PanelShape = RoundedCornerShape(12.dp)

private val BalancedLines = LineBreak(LineBreak.Strategy.Balanced, LineBreak.Strictness.Normal, LineBreak.WordBreak.Default)

internal fun outfit(size: Int, weight: FontWeight = FontWeight.Normal, color: Color = Zinc50, balanced: Boolean = false) = TextStyle(
    fontFamily = Outfit,
    fontSize = size.sp,
    fontWeight = weight,
    color = color,
    lineHeight = (size * 1.4f).sp,
    lineBreak = if (balanced) BalancedLines else LineBreak.Paragraph,
)

private const val PILL_DAMPING = 0.82f
private const val PILL_STIFFNESS = 340f

internal fun <T> pillSpring() = spring<T>(dampingRatio = PILL_DAMPING, stiffness = PILL_STIFFNESS)
