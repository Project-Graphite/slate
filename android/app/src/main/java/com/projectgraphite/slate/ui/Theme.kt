package com.projectgraphite.slate.ui

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.Accent
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Units
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

@Immutable
data class Palette(
    val background: Color,
    val surface: Color,
    val raised: Color,
    val outline: Color,
    val ink: Color = Color(0xFFE8E8EA),
    val muted: Color = Color(0xFF8B8B95),
    val faint: Color = Color(0xFF55555E),
    val onInk: Color = Color(0xFF0C0C0E),
    val positive: Color = Color(0xFF46B97A),
    val warning: Color = Color(0xFFD7A54A),
    val danger: Color = Color(0xFFF2A09A),
    val accent: Color = ink,
)

private val graphite = Palette(Color(0xFF0C0C0E), Color(0xFF131316), Color(0xFF1C1C21), Color(0xFF26262C))
private val black = Palette(Color.Black, Color(0xFF0C0C0E), Color(0xFF18181C), Color(0xFF222227))

val LocalPalette = staticCompositionLocalOf { graphite }
val LocalCorners = staticCompositionLocalOf { 16.dp }
val LocalGap = staticCompositionLocalOf { 10.dp }
val LocalUnits = staticCompositionLocalOf { Units() }

private fun Accent.on(palette: Palette) = when (this) {
    Accent.INK -> palette.ink
    Accent.BLUE -> Color(0xFF8FB8F6)
    Accent.GREEN -> Color(0xFF82D1A4)
    Accent.AMBER -> Color(0xFFE5BC71)
    Accent.ROSE -> Color(0xFFF0A5B8)
    Accent.VIOLET -> Color(0xFFBBA9F4)
}

object Type {
    private const val FIGURES = "tnum"
    val figure = TextStyle(fontWeight = FontWeight.Light, fontFeatureSettings = FIGURES, letterSpacing = (-0.03).em)
    val title = TextStyle(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.2).sp)
    val headline = TextStyle(fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold)
    val body = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, fontFeatureSettings = FIGURES)
    val strong = body.copy(fontWeight = FontWeight.Medium)
    val label = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium, fontFeatureSettings = FIGURES)
    val small = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontFeatureSettings = FIGURES)
}

@Composable
fun SlateTheme(preferences: Preferences, content: @Composable () -> Unit) {
    val palette = (if (preferences.black) black else graphite).run { copy(accent = preferences.accent.on(this)) }
    val density = LocalDensity.current
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = palette.ink,
            onPrimary = palette.onInk,
            primaryContainer = palette.raised,
            onPrimaryContainer = palette.ink,
            secondaryContainer = palette.raised,
            onSecondaryContainer = palette.ink,
            background = palette.background,
            onBackground = palette.ink,
            surface = palette.surface,
            onSurface = palette.ink,
            surfaceVariant = palette.raised,
            onSurfaceVariant = palette.muted,
            surfaceContainerLowest = palette.background,
            surfaceContainerLow = palette.surface,
            surfaceContainer = palette.surface,
            surfaceContainerHigh = palette.raised,
            surfaceContainerHighest = palette.raised,
            outline = palette.outline,
            outlineVariant = palette.outline,
            error = palette.danger,
            onError = palette.onInk,
        ),
    ) {
        CompositionLocalProvider(
            LocalPalette provides palette,
            LocalCorners provides preferences.corners.dp,
            LocalGap provides preferences.gap.dp,
            LocalUnits provides preferences.units,
            LocalDensity provides Density(density.density, density.fontScale * preferences.textSize / 100),
            LocalContentColor provides palette.ink,
            LocalTextStyle provides Type.body,
            LocalIndication provides ripple(color = palette.ink),
            LocalTextSelectionColors provides TextSelectionColors(palette.ink, palette.ink.copy(alpha = 0.25f)),
            content = content,
        )
    }
}
