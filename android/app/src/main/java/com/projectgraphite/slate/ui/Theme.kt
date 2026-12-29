package com.projectgraphite.slate.ui

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.Dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Edges
import com.projectgraphite.slate.board.Theme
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
private val light = Palette(
    Color(0xFFF1F1F4), Color.White, Color(0xFFE6E6EB), Color(0xFFD2D2DA),
    ink = Color(0xFF17171A), muted = Color(0xFF5B5B66), faint = Color(0xFF9B9BA6), onInk = Color.White,
    positive = Color(0xFF1F7A48), warning = Color(0xFF8A5F0A), danger = Color(0xFFB3261E),
)
private val contrast = Palette(
    Color.Black, Color.Black, Color(0xFF1A1A1A), Color(0xFF9A9A9A),
    ink = Color.White, muted = Color(0xFFD6D6D6), faint = Color(0xFFA8A8A8), onInk = Color.Black, danger = Color(0xFFFFB4AB),
)
private val eink = Palette(
    Color.White, Color.White, Color(0xFFEAEAEA), Color.Black,
    ink = Color.Black, muted = Color(0xFF222222), faint = Color(0xFF555555), onInk = Color.White,
    positive = Color.Black, warning = Color.Black, danger = Color.Black,
)

private val glass = Palette(Color(0xFF0C0C0E), Color(0x14FFFFFF), Color(0x24FFFFFF), Color(0x33FFFFFF))
private val terminal = Palette(
    Color.Black, Color(0xFF031007), Color(0xFF0A1F10), Color(0xFF1F6B34),
    ink = Color(0xFF7CFF9B), muted = Color(0xFF4FBF6E), faint = Color(0xFF2F7A45), onInk = Color.Black,
)
private val soft = Palette(Color(0xFF2B2E33), Color(0xFF2B2E33), Color(0xFF34383E), Color(0xFF3B4047), muted = Color(0xFFA3A8B0), faint = Color(0xFF6C727B))
private val deep = Palette(Color(0xFF101015), Color(0xFF1B1B23), Color(0xFF272732), Color(0xFF333341))

data class Style(val edges: Edges = Edges.NONE, val inner: Dp = 16.dp, val opacity: Float = 1f)

val LocalPalette = staticCompositionLocalOf { graphite }
val LocalCorners = staticCompositionLocalOf { 16.dp }
val LocalGap = staticCompositionLocalOf { 10.dp }
val LocalUnits = staticCompositionLocalOf { Units() }
val LocalStyle = staticCompositionLocalOf { Style() }
val LocalFont = staticCompositionLocalOf<FontFamily> { FontFamily.Default }
private val LocalSystemDensity = staticCompositionLocalOf<Density?> { null }

fun ownColour(text: String): Color? = text.trim().removePrefix("#").takeIf { it.length == 6 }?.toLongOrNull(16)?.let { Color(0xFF000000 or it) }

fun contrastOf(one: Color, other: Color): Float {
    val (high, low) = listOf(one.luminance(), other.luminance()).sortedDescending()
    return (high + 0.05f) / (low + 0.05f)
}

fun readable(colour: Color, on: Color, towards: Color): Color =
    generateSequence(0f) { it + 0.1f }.map { lerp(colour, towards, it.coerceAtMost(1f)) }.first { contrastOf(it, on) >= 4.5f || lerp(colour, towards, 1f) == it }

private fun Preferences.accentOn(palette: Palette): Color {
    val chosen = when (accent) {
        Accent.INK -> return palette.ink
        Accent.BLUE -> Color(0xFF8FB8F6)
        Accent.GREEN -> Color(0xFF82D1A4)
        Accent.AMBER -> Color(0xFFE5BC71)
        Accent.ROSE -> Color(0xFFF0A5B8)
        Accent.VIOLET -> Color(0xFFBBA9F4)
        Accent.OWN -> ownColour(ownAccent) ?: return palette.ink
    }
    return if (theme == Theme.EINK) palette.ink else readable(chosen, palette.onInk, palette.ink)
}

fun paletteFor(preferences: Preferences): Palette = when (preferences.theme) {
    Theme.DARK -> if (preferences.black) black else graphite
    Theme.LIGHT -> light
    Theme.CONTRAST -> contrast
    Theme.EINK -> eink
    Theme.GLASS -> glass
    Theme.TERMINAL -> terminal
    Theme.SOFT -> soft
    Theme.DEEP -> deep
}.run { copy(accent = preferences.accentOn(this)) }

object Type {
    private const val FIGURES = "tnum"
    private val large = TextStyle(fontWeight = FontWeight.Light, fontFeatureSettings = FIGURES, letterSpacing = (-0.03).em)
    private val heading = TextStyle(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.2).sp)
    private val lead = TextStyle(fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold)
    private val text = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, fontFeatureSettings = FIGURES)
    private val fine = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontFeatureSettings = FIGURES)

    private val TextStyle.faced: TextStyle @Composable @ReadOnlyComposable get() = copy(fontFamily = LocalFont.current)

    val figure: TextStyle @Composable @ReadOnlyComposable get() = large.faced
    val title: TextStyle @Composable @ReadOnlyComposable get() = heading.faced
    val headline: TextStyle @Composable @ReadOnlyComposable get() = lead.faced
    val body: TextStyle @Composable @ReadOnlyComposable get() = text.faced
    val strong: TextStyle @Composable @ReadOnlyComposable get() = body.copy(fontWeight = FontWeight.Medium)
    val label: TextStyle @Composable @ReadOnlyComposable get() = small.copy(fontWeight = FontWeight.Medium)
    val small: TextStyle @Composable @ReadOnlyComposable get() = fine.faced
}

val Preferences.worn get() = when (theme) {
    Theme.CONTRAST, Theme.EINK, Theme.GLASS, Theme.TERMINAL -> Edges.BORDER
    Theme.SOFT, Theme.DEEP -> Edges.SHADOW
    else -> edges
}

@Composable
fun Looked(preferences: Preferences, content: @Composable () -> Unit) {
    val palette = remember(preferences) { paletteFor(preferences) }
    val system = LocalSystemDensity.current ?: LocalDensity.current
    val faces = LocalSlate.current.pictures
    CompositionLocalProvider(
        LocalSystemDensity provides system,
        LocalPalette provides palette,
        LocalCorners provides preferences.corners.dp,
        LocalGap provides preferences.gap.dp,
        LocalStyle provides Style(
            preferences.worn,
            preferences.inner.dp,
            if (preferences.theme == Theme.EINK) 1f else preferences.opacity / 100f * if (preferences.wallpaper.isEmpty() && !preferences.wallpaperPhotos) 1f else 0.9f,
        ),
        LocalFont provides remember(preferences.font, preferences.theme) { if (preferences.theme == Theme.TERMINAL) FontFamily.Monospace else faces.family(preferences.font) },
        LocalDensity provides Density(system.density, system.fontScale * preferences.textSize / 100),
        LocalContentColor provides palette.ink,
    ) {
        CompositionLocalProvider(LocalTextStyle provides Type.body, content = content)
    }
}

@Composable
fun Scaled(share: Float, preferences: Preferences, content: @Composable () -> Unit) {
    val system = LocalSystemDensity.current ?: LocalDensity.current
    CompositionLocalProvider(LocalSystemDensity provides Density(system.density * share, system.fontScale)) { Looked(preferences, content) }
}

@Composable
fun SlateTheme(preferences: Preferences, content: @Composable () -> Unit) {
    val palette = remember(preferences) { paletteFor(preferences) }
    val scheme = remember(palette, preferences.theme) {
        (if (preferences.theme == Theme.LIGHT || preferences.theme == Theme.EINK) lightColorScheme() else darkColorScheme()).copy(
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
        )
    }
    MaterialTheme(scheme) {
        CompositionLocalProvider(
            LocalUnits provides preferences.units,
            LocalIndication provides ripple(color = palette.ink),
            LocalTextSelectionColors provides TextSelectionColors(palette.ink, palette.ink.copy(alpha = 0.25f)),
        ) { Looked(preferences, content) }
    }
}
