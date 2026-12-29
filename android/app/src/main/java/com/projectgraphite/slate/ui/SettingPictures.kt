package com.projectgraphite.slate.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.Dock
import com.projectgraphite.slate.board.Edges
import com.projectgraphite.slate.board.Motion
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.now
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.with
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.headline
import com.projectgraphite.slate.widgets.icon
import com.projectgraphite.slate.widgets.left
import com.projectgraphite.slate.widgets.modKind
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.flow.first

val PictureShape = RoundedCornerShape(10.dp)
val PAGE_WIDE = 620.dp
private val DRAWN_WIDE = 260.dp
private const val TURNS = 420
private const val THUMB = 320

@Composable
fun <T> Tiles(all: List<T>, least: Dp, modifier: Modifier = Modifier, content: @Composable (T, Modifier) -> Unit) = BoxWithConstraints(modifier.fillMaxWidth()) {
    val fitting = ((maxWidth + 8.dp) / (least + 8.dp)).toInt().coerceIn(1, all.size)
    val rows = (all.size + fitting - 1) / fitting
    val columns = (all.size + rows - 1) / rows
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        all.chunked(columns).forEach { row ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                row.forEach { content(it, Modifier.weight(1f)) }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
fun Pictured(name: String, on: Boolean, high: Dp, modifier: Modifier = Modifier, back: Color = LocalPalette.current.raised, onClick: () -> Unit, named: Boolean = true, picture: @Composable BoxScope.() -> Unit) {
    val palette = LocalPalette.current
    val said = tr(name)
    Column(
        modifier.clip(PictureShape).then(if (named) Modifier else Modifier.semantics { contentDescription = said }).selectable(on, role = Role.RadioButton, onClick = rememberPress(onClick)).padding(bottom = if (named) 4.dp else 0.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally,
    ) {
        Box(Modifier.fillMaxWidth().height(high).clip(PictureShape).background(back).border(if (on) 2.dp else 1.dp, if (on) palette.accent else palette.outline, PictureShape), Alignment.Center, content = picture)
        if (named) Text(name, color = if (on) palette.ink else palette.muted, style = Type.small.copy(textAlign = TextAlign.Center), maxLines = 2)
    }
}

@Composable
fun Sketch(preferences: Preferences) {
    val look = paletteFor(preferences)
    val edges = preferences.worn
    Canvas(Modifier.fillMaxSize().background(look.background)) {
        val unit = size.width / DRAWN_WIDE.toPx() * density
        val margin = preferences.margin * unit
        val gap = preferences.gap * unit
        val left = (size.width - 2 * margin - gap) * 0.46f
        val high = (size.height - 2 * margin - gap) / 2
        if (preferences.opacity < 100) listOf(0.2f, 0.75f).forEach { drawLine(look.outline, Offset(size.width * it, size.height * 1.2f), Offset(size.width * (it + 0.25f), -size.height * 0.2f), size.width * 0.12f) }
        val first = Rect(margin, margin, margin + left, size.height - margin)
        val second = Rect(margin + left + gap, margin, size.width - margin, margin + high)
        val third = Rect(second.left, second.bottom + gap, second.right, size.height - margin)
        listOf(first, second, third).forEach { card(it, look, edges, preferences.corners * unit, preferences.opacity / 100f) }
        val thick = minOf(9 * unit, first.height * 0.1f)
        val inner = (preferences.inner * unit).coerceIn(first.height * 0.12f, first.height * 0.2f)
        val dot = minOf(17 * unit, (first.height - 2 * inner - thick * 3.6f) / 2)
        val line = { colour: Color, x: Float, y: Float, length: Float -> drawRoundRect(colour, Offset(x, y), Size(length, thick), CornerRadius(thick / 2)) }
        drawCircle(look.accent, dot, Offset(first.left + inner + dot, first.top + inner + dot))
        line(look.ink, first.left + inner, first.bottom - inner - thick * 2.6f, first.width - 2 * inner)
        line(look.muted, first.left + inner, first.bottom - inner - thick, (first.width - 2 * inner) * 0.6f)
        line(look.muted, second.left + inner, second.center.y - thick / 2, (second.width - 2 * inner) * 0.7f)
        line(look.outline, third.left + inner, third.center.y - thick / 2, third.width - 2 * inner)
        line(look.accent, third.left + inner, third.center.y - thick / 2, (third.width - 2 * inner) * 0.6f)
    }
}

private fun DrawScope.card(area: Rect, look: Palette, edges: Edges, corner: Float, opacity: Float) {
    val round = CornerRadius(minOf(corner, area.minDimension / 2))
    if (edges == Edges.SHADOW && opacity > 0) repeat(3) { ring ->
        val by = (ring + 1) * 1.dp.toPx()
        drawRoundRect(Color.Black.copy(alpha = 0.16f), area.topLeft + Offset(-by, 0f), Size(area.width + 2 * by, area.height + 2 * by), CornerRadius(round.x + by))
    }
    drawRoundRect(look.surface.copy(alpha = look.surface.alpha * opacity), area.topLeft, area.size, round)
    if (edges == Edges.BORDER) drawRoundRect(look.outline, area.topLeft, area.size, round, Stroke(1.dp.toPx()))
}

@Composable
fun PagePicture(page: Page, preferences: Preferences, modifier: Modifier = Modifier) {
    val room = LocalRoom.current()
    val own = remember(preferences, page.look) { preferences.over(page.look) }
    val look = paletteFor(own)
    val print = page.footprint(room, own)
    val tiles = remember(page, print.columns) { page.arrange(print.columns).tiles }
    val icons = tiles.map { rememberVectorPainter(Icons[it.tile.modKind()?.icon?.ifEmpty { null } ?: it.tile.kind.icon]) }
    val wall = if (own.wallpaper.isEmpty()) null else rememberPicture(own.wallpaper, own.wallpaperBlur, THUMB)
    Canvas(modifier.aspectRatio(room.width / room.height).clip(PictureShape).background(look.background).border(1.dp, LocalPalette.current.outline, PictureShape)) {
        val unit = size.width / room.width.value
        wall?.let {
            val share = maxOf(size.width / it.width, size.height / it.height)
            drawImage(it, IntOffset(((size.width - it.width * share) / 2).toInt(), ((size.height - it.height * share) / 2).toInt()), IntSize((it.width * share).toInt(), (it.height * share).toInt()))
            drawRect(look.background.copy(alpha = own.wallpaperDim / 100f))
        }
        tiles.zip(icons).forEach { (placed, icon) ->
            val area = Rect(Offset(own.margin + print.cellWidth * placed.x, own.margin + print.cellHeight * placed.y) * unit, Size(print.wide(placed.w), print.high(placed.h)) * unit)
            card(area, look, own.worn, own.corners * unit, own.opacity / 100f)
            val side = minOf(area.minDimension * 0.6f, 20.dp.toPx())
            translate(area.center.x - side / 2, area.center.y - side / 2) { with(icon) { draw(Size(side, side), colorFilter = ColorFilter.tint(look.muted)) } }
        }
    }
}

@Composable
fun Miniature(preferences: Preferences, modifier: Modifier = Modifier, wide: Dp = PAGE_WIDE, live: Boolean = false, content: @Composable BoxScope.() -> Unit) = BoxWithConstraints(
    modifier.clip(PictureShape).border(1.dp, LocalPalette.current.outline, PictureShape).clearAndSetSemantics {},
) {
    val share = maxWidth / wide
    Looked(preferences) {
        val whole = LocalDensity.current
        CompositionLocalProvider(LocalDensity provides Density(whole.density * share, whole.fontScale)) { Box(Modifier.fillMaxSize().background(LocalPalette.current.background), content = content) }
    }
    if (!live) Box(Modifier.matchParentSize().pointerInput(Unit) {})
}

private fun turnOf(preferences: Preferences, onwards: Int): ContentTransform = when (preferences.motion) {
    Motion.SLIDE -> slideInHorizontally(tween(TURNS)) { it * onwards } togetherWith slideOutHorizontally(tween(TURNS)) { -it * onwards }
    Motion.FADE -> fadeIn(tween(TURNS)) togetherWith fadeOut(tween(TURNS))
    Motion.ZOOM -> fadeIn(tween(TURNS)) + scaleIn(tween(TURNS), 0.8f) togetherWith fadeOut(tween(TURNS)) + scaleOut(tween(TURNS), 1.2f)
    Motion.NONE -> EnterTransition.None togetherWith ExitTransition.None
}

@Composable
fun SamplePage(preferences: Preferences, page: Int = 0, onArtwork: (() -> Unit)? = null) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val side = preferences.side
    val upright = side == Side.LEFT || side == Side.RIGHT
    val away by animateFloatAsState(if (preferences.dockAway > 0) 1f else 0f, tween(TURNS))
    val dock = @Composable { SampleDock(preferences.dock, Math.floorMod(page, sampled.size), upright, side == Side.FLOATING) }
    if (preferences.artTint && preferences.wallpaper.isEmpty() && !preferences.wallpaperPhotos) Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(COVER.first().copy(alpha = 0.38f), COVER.first().copy(alpha = 0.08f)))))
    else Backdrop(preferences)
    val room = if (side == Side.FLOATING || side == Side.HIDDEN) 0.dp else 74.dp * (1 - away)
    AnimatedContent(
        page,
        Modifier.fillMaxSize().padding(
            start = if (side == Side.LEFT) room else 0.dp, end = if (side == Side.RIGHT) room else 0.dp,
            top = if (side == Side.TOP) room else 0.dp, bottom = if (side == Side.BOTTOM) room else 0.dp,
        ),
        { turnOf(preferences, if (targetState > initialState) 1 else -1) },
    ) { SampleCards(Math.floorMod(it, 2), preferences, this@BoxWithConstraints.maxHeight > this@BoxWithConstraints.maxWidth, onArtwork) }
    if (side == Side.HIDDEN) return@BoxWithConstraints Glyph("more", Modifier.align(Alignment.BottomEnd).padding(18.dp))
    Box(
        Modifier.align(
            when (side) {
                Side.LEFT -> Alignment.CenterStart
                Side.RIGHT -> Alignment.CenterEnd
                Side.TOP -> Alignment.TopCenter
                else -> Alignment.BottomCenter
            },
        ).offset(
            74.dp * away * if (side == Side.LEFT) -1 else if (side == Side.RIGHT) 1 else 0,
            74.dp * away * if (upright) 0 else if (side == Side.TOP) -1 else 1,
        ).then(if (upright) Modifier.width(74.dp).fillMaxHeight() else if (side == Side.FLOATING) Modifier.padding(bottom = 8.dp) else Modifier.height(74.dp).fillMaxWidth()),
        Alignment.Center,
    ) {
        dock()
        Box(Modifier.matchParentSize().pointerInput(Unit) {})
    }
}

private val sampled = listOf("Home" to "home", "Music" to "music", "Games" to "game", "Work" to "windows")

@Composable
fun SampleDock(dock: Dock, page: Int = 0, upright: Boolean = false, small: Boolean = false) = Capsule(upright = upright) {
    sampled.forEachIndexed { index, (name, icon) ->
        Bubble(name, icon.takeIf { upright || small || dock != Dock.NAMES }, named = !upright && !small && (dock == Dock.NAMES || dock == Dock.BUBBLES && index == page), active = index == page, small = small) {}
    }
}

private val COVER = listOf(Color(0xFFD97B5C), Color(0xFF6F58C9))
private val APPS = listOf(Color(0xFF4C8DF6), Color(0xFF3DBE7B), Color(0xFFE0A13C), Color(0xFFD9607F))

private fun Color.plain(coloured: Boolean) = if (coloured) this else (red * 0.3f + green * 0.59f + blue * 0.11f).let { Color(it, it, it) }

@Composable
private fun SampleCards(page: Int, preferences: Preferences, tall: Boolean, onArtwork: (() -> Unit)?) {
    val gap = LocalGap.current
    val artwork = if (onArtwork == null) Modifier else Modifier.clickable(onClick = rememberPress(onArtwork))
    val first = @Composable { modifier: Modifier ->
        if (page == 0) Column(modifier, Arrangement.spacedBy(gap)) {
            Card(Modifier.weight(1.2f)) {
                Column(Modifier.fillMaxSize()) {
                    Figure(clockFormat().format(LocalTime.now()), Modifier.weight(1f).fillMaxWidth())
                    Line(DateTimeFormatter.ofPattern("EEEE d MMMM").format(LocalDate.now()), color = LocalPalette.current.muted)
                }
            }
            Card(Modifier.weight(1f)) {
                Row(Modifier.fillMaxSize(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Glyph("speaker")
                    Bar(0.62f, Modifier.weight(1f).height(26.dp))
                }
            }
        }
        else Card(modifier, "Today") {
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(14.dp)) {
                listOf("09:30" to "Planning", "13:00" to "Lunch", "18:45" to "Football").forEach { (time, what) ->
                    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        Line(time, style = Type.strong, color = LocalPalette.current.muted)
                        Line(what, style = Type.strong)
                    }
                }
            }
        }
    }
    val second = @Composable { modifier: Modifier ->
        Column(modifier, Arrangement.spacedBy(gap)) {
            if (page == 0) Card(Modifier.weight(1.6f)) {
                Row(Modifier.fillMaxSize(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                    Box(Modifier.size(96.dp).clip(ControlShape).then(artwork).background(Brush.linearGradient(COVER.map { it.plain(preferences.colour) })))
                    Column(Modifier.weight(1f), Arrangement.spacedBy(10.dp)) {
                        Line("Evening song", style = Type.headline)
                        Line("Two of us", color = LocalPalette.current.muted)
                        Bar(0.4f, Modifier.fillMaxWidth().height(5.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) { listOf("previous", "pause", "next").forEach { Glyph(it) } }
                    }
                }
            }
            else Card(Modifier.weight(1.6f), "CPU") { Figure("34", Modifier.fillMaxSize(), "%") }
            Card(Modifier.weight(1f)) {
                Row(Modifier.fillMaxSize(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                    APPS.forEach { Box(Modifier.size(38.dp).clip(RoundedCornerShape(10.dp)).then(artwork).background(it.plain(preferences.colour))) }
                }
            }
        }
    }
    val room = Modifier.fillMaxSize().padding(preferences.margin.dp)
    if (tall) Column(room, Arrangement.spacedBy(gap)) {
        first(Modifier.weight(1f).fillMaxWidth())
        second(Modifier.weight(1.2f).fillMaxWidth())
    } else Row(room, Arrangement.spacedBy(gap)) {
        first(Modifier.weight(1f).fillMaxHeight())
        second(Modifier.weight(1.2f).fillMaxHeight())
    }
}

@Composable
fun SampleNight() = BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black), Alignment.Center) { SampleClock(LocalTime.of(2, 47), maxWidth * 0.28f, NIGHT_INK) }

@Composable
private fun SampleClock(time: LocalTime, high: Dp, ink: Color) {
    val size = with(LocalDensity.current) { high.toSp() }
    Text(clockFormat().format(time), color = ink, style = Type.figure.copy(fontSize = size, lineHeight = size), maxLines = 1, softWrap = false)
}

@Composable
fun DrawnSide(side: Side) {
    val palette = LocalPalette.current
    Canvas(Modifier.fillMaxSize().padding(8.dp)) {
        val thick = 5.dp.toPx()
        val long = (if (side == Side.LEFT || side == Side.RIGHT) size.height else size.width) * if (side == Side.FLOATING) 0.36f else 0.62f
        drawRoundRect(palette.surface, cornerRadius = CornerRadius(4.dp.toPx()))
        val bar = when (side) {
            Side.LEFT -> Rect(Offset(thick, (size.height - long) / 2), Size(thick, long))
            Side.RIGHT -> Rect(Offset(size.width - 2 * thick, (size.height - long) / 2), Size(thick, long))
            Side.TOP -> Rect(Offset((size.width - long) / 2, thick), Size(long, thick))
            else -> Rect(Offset((size.width - long) / 2, size.height - 2 * thick), Size(long, thick))
        }
        if (side == Side.HIDDEN) drawCircle(palette.faint, 2.5.dp.toPx(), Offset(size.width - 2 * thick, size.height - 2 * thick))
        else drawRoundRect(palette.accent, bar.topLeft, bar.size, CornerRadius(thick / 2))
    }
}

@Composable
fun DrawnTurn(id: String) {
    val palette = LocalPalette.current
    Canvas(Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 9.dp)) {
        val page = Size(size.width * 0.56f, size.height)
        val round = CornerRadius(4.dp.toPx())
        val left = (size.width - page.width) / 2
        val sheet = { x: Float, colour: Color, share: Float -> drawRoundRect(colour, Offset(x + page.width * (1 - share) / 2, page.height * (1 - share) / 2), page * share, round) }
        when (id) {
            "slide" -> {
                sheet(0f, palette.outline, 1f)
                sheet(size.width - page.width, palette.faint, 1f)
            }
            "fade" -> {
                sheet(left - 5.dp.toPx(), palette.outline, 1f)
                sheet(left + 5.dp.toPx(), palette.faint.copy(alpha = 0.55f), 1f)
            }
            "zoom" -> {
                sheet(left, palette.outline, 1f)
                sheet(left, palette.faint, 0.6f)
            }
            "none" -> sheet(left, palette.faint, 1f)
            else -> {
                sheet(left, palette.outline, 1f)
                drawRoundRect(palette.accent, Offset(size.width * 0.32f, size.height - 8.dp.toPx()), Size(size.width * 0.36f, 4.dp.toPx()), CornerRadius(2.dp.toPx()))
            }
        }
    }
}

@Composable
fun DrawnHold(id: String) {
    val palette = LocalPalette.current
    Canvas(Modifier.fillMaxSize()) {
        val long = 34.dp.toPx()
        val short = 21.dp.toPx()
        val device = { wide: Boolean, colour: Color ->
            val shape = if (wide) Size(long, short) else Size(short, long)
            drawRoundRect(colour, center - Offset(shape.width, shape.height) / 2f, shape, CornerRadius(4.dp.toPx()), Stroke(2.dp.toPx()))
        }
        if (id != "LANDSCAPE") device(false, if (id == "AUTO") palette.faint else palette.ink)
        if (id != "PORTRAIT") device(true, palette.ink)
    }
}

@Composable
fun SampleMoments() = Column(Modifier.fillMaxSize().padding(10.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
    val palette = LocalPalette.current
    val small = @Composable { icons: List<String>, active: Int ->
        Row(Modifier.clip(CircleShape).background(palette.surface).border(1.dp, palette.outline, CircleShape).padding(3.dp), Arrangement.spacedBy(2.dp)) {
            icons.forEachIndexed { index, icon ->
                Box(Modifier.size(16.dp).clip(CircleShape).background(if (index == active) palette.accent else palette.surface), Alignment.Center) { Glyph(icon, tint = if (index == active) palette.onInk else palette.ink, size = 10.dp) }
            }
        }
    }
    Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(6.dp)) {
        listOf(1.3f, 1f).forEach { Box(Modifier.weight(it).fillMaxHeight().clip(RoundedCornerShape(5.dp)).background(palette.surface)) }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        small(listOf("mic", "callEnd"), 0)
        small(listOf("home", "music", "game"), -1)
    }
}

@Composable
fun SampleGame() = Row(Modifier.fillMaxSize().padding(10.dp), Arrangement.spacedBy(6.dp)) {
    val palette = LocalPalette.current
    Box(Modifier.weight(1.2f).fillMaxHeight().clip(RoundedCornerShape(5.dp)).background(palette.surface), Alignment.Center) { Glyph("game", tint = palette.accent, size = 30.dp) }
    Column(Modifier.weight(1f).fillMaxHeight(), Arrangement.spacedBy(6.dp)) {
        listOf("record", "camera", "speaker").forEach { Box(Modifier.weight(1f).fillMaxWidth().clip(RoundedCornerShape(5.dp)).background(palette.surface), Alignment.Center) { Glyph(it, tint = palette.muted, size = 13.dp) } }
    }
}
