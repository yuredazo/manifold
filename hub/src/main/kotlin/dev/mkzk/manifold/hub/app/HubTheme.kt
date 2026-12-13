package dev.mkzk.manifold.hub.app

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.TextStyle
import dev.mkzk.manifold.hub.ui.Danger
import dev.mkzk.manifold.hub.ui.Outfit
import dev.mkzk.manifold.hub.ui.TextSecondary
import dev.mkzk.manifold.hub.ui.Zinc200
import dev.mkzk.manifold.hub.ui.Zinc50
import dev.mkzk.manifold.hub.ui.Zinc700
import dev.mkzk.manifold.hub.ui.Zinc800
import dev.mkzk.manifold.hub.ui.Zinc900
import dev.mkzk.manifold.hub.ui.Zinc950

private val Colors = darkColorScheme(
    primary = Zinc200,
    onPrimary = Zinc950,
    primaryContainer = Zinc700,
    onPrimaryContainer = Zinc50,
    secondary = Zinc200,
    onSecondary = Zinc950,
    secondaryContainer = Zinc700,
    onSecondaryContainer = Zinc50,
    tertiary = Zinc200,
    error = Danger,
    onError = Zinc50,
    background = Zinc950,
    onBackground = Zinc50,
    surface = Zinc950,
    onSurface = Zinc50,
    surfaceVariant = Zinc800,
    onSurfaceVariant = TextSecondary,
    surfaceContainerLowest = Zinc950,
    surfaceContainerLow = Zinc900,
    surfaceContainer = Zinc900,
    surfaceContainerHigh = Zinc800,
    surfaceContainerHighest = Zinc800,
    outline = Zinc700,
    outlineVariant = Zinc800,
)

private val Type = Typography().let { base ->
    fun TextStyle.outfit() = copy(fontFamily = Outfit)
    base.copy(
        displayLarge = base.displayLarge.outfit(),
        displayMedium = base.displayMedium.outfit(),
        displaySmall = base.displaySmall.outfit(),
        headlineLarge = base.headlineLarge.outfit(),
        headlineMedium = base.headlineMedium.outfit(),
        headlineSmall = base.headlineSmall.outfit(),
        titleLarge = base.titleLarge.outfit(),
        titleMedium = base.titleMedium.outfit(),
        titleSmall = base.titleSmall.outfit(),
        bodyLarge = base.bodyLarge.outfit(),
        bodyMedium = base.bodyMedium.outfit(),
        bodySmall = base.bodySmall.outfit(),
        labelLarge = base.labelLarge.outfit(),
        labelMedium = base.labelMedium.outfit(),
        labelSmall = base.labelSmall.outfit(),
    )
}

@Composable
internal fun HubTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = Colors, typography = Type, content = content)
}
