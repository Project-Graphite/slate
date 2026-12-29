package com.projectgraphite.slate.ui

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Accent
import com.projectgraphite.slate.board.COMMON
import com.projectgraphite.slate.board.KEY_NAMES
import com.projectgraphite.slate.board.LOOK
import com.projectgraphite.slate.board.MINUTES
import com.projectgraphite.slate.board.MOD_FILTERS
import com.projectgraphite.slate.board.MOD_WIDGET
import com.projectgraphite.slate.board.Option
import com.projectgraphite.slate.board.PAGE_ADDRESS
import com.projectgraphite.slate.board.PAGE_LABELS
import com.projectgraphite.slate.board.PAGE_ONLY
import com.projectgraphite.slate.board.PHOTO_FIT
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.STACK_ORDER
import com.projectgraphite.slate.board.STAT_LOOK
import com.projectgraphite.slate.board.STAT_MORE
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WIDGET_LOOKS
import com.projectgraphite.slate.board.Way
import com.projectgraphite.slate.board.coverSize
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.keysNamed
import com.projectgraphite.slate.board.keysPictured
import com.projectgraphite.slate.board.pagesOf
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.board.uses
import com.projectgraphite.slate.board.with
import kotlinx.serialization.json.put

private const val SHOWS = "Shows"

private fun Slate.choose(tile: Tile, option: Option, value: String) {
    store.changeTile(tile.id) { it.with(option, value) }
    if (option == MINUTES && link.topics.pad.timers.value.value?.timers?.any { it.id == tile.id } == true) pad("timer.save") {
        put("id", tile.id)
        put("millis", value.toInt() * 60_000L)
    }
}

@Composable
fun OwnOptions(tile: Tile, look: Preferences) {
    val slate = LocalSlate.current
    val options = tile.kind.options.filter { it != MOD_WIDGET && it != MOD_FILTERS && tile.uses(it) }
    val chips = options.filter { it.way == Way.CHIP }
    val what = options.firstOrNull { it.title == SHOWS }
    if (what != null || chips.size > 1) Titled(SHOWS) {
        if (what != null) Picks(what.choices.toList(), tile[what]) { slate.choose(tile, what, it) }
        if (what == STACK_ORDER && tile[STACK_ORDER] == "important") Text("Priority turns to calls, music, timers, events and low batteries", color = LocalPalette.current.muted, style = Type.small)
        if (chips.size > 1) Chips { chips.forEach { option -> Choice(option.title, tile.shows(option)) { slate.choose(tile, option, option.turned(!tile.shows(option))) } } }
    }
    options.filter { it != what && (it !in chips || chips.size == 1) && it !in STAT_MORE }.forEach { option ->
        if (option == PAGE_ONLY) PagesShown(tile) else OptionView(option, tile, look) { slate.choose(tile, option, it) }
    }
    if (options.any(STAT_MORE::contains)) MoreReadings(tile)
}

@Composable
fun Appearance(tile: Tile, look: Preferences) {
    val slate = LocalSlate.current
    var open by rememberSaveable(tile.id) { mutableStateOf(false) }
    Column(Modifier.animateContentSize(), Arrangement.spacedBy(18.dp)) {
        Fold("Appearance", open) { open = !open }
        if (open) COMMON.forEach { option -> OptionView(option, tile, look) { slate.choose(tile, option, it) } }
    }
}

@Composable
fun Fold(title: String, open: Boolean, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clip(ControlShape).clickable(role = Role.Button, onClick = rememberPress(onClick)).heightIn(min = 48.dp),
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Text(title, Modifier.weight(1f), style = Type.headline)
    Glyph(if (open) "arrowUp" else "arrowDown", tint = LocalPalette.current.muted, size = 18.dp)
}

@Composable
private fun OptionView(option: Option, tile: Tile, look: Preferences, choose: (String) -> Unit) {
    val value = tile[option]
    val choices = option.choices.toList()
    val words = if (option.way == Way.ACCENT || option.way == Way.FONT) choices.first { it.first == value }.second else ""
    if (option.way == Way.SWITCH || option.way == Way.CHIP) Switched(option.title, tile.shows(option)) { choose(option.turned(it)) }
    else if (option.way == Way.STEPS) Stepped(option.title, choices.sortedBy { it.first.toInt() }, value, choose = choose)
    else Titled(option.title, words) {
        when {
            option == PAGE_ADDRESS -> SavedText(value, option.typed.orEmpty(), keyboard = KeyboardType.Uri, save = choose)
            option.typed != null -> TextBox(value, option.typed, draft = false, onChange = choose)
            option.way == Way.FONT -> Fonts(choices, value, choose)
            option.way == Way.ACCENT -> Swatches(choices, value, Accent.OWN.name, { id -> if (id.isEmpty() || Accent.entries.any { it.name == id }) paletteFor(look.over(mapOf(option.key to id))).accent else ownColour("#$id") ?: LocalPalette.current.raised }, choose)
            option.way == Way.STYLE -> Tiles(choices, 64.dp) { (id, name), modifier -> Pictured(name, id == value, 50.dp, modifier, onClick = { choose(id) }) { Drawn(option, id, look) } }
            else -> Picks(choices, value, choose)
        }
    }
}

@Composable
private fun PagesShown(tile: Tile) {
    val slate = LocalSlate.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val shown = tile.pagesOf(board)
    Titled("Pages") {
        Chips {
            board.pages.forEach { page ->
                Choice(page.name, page in shown) {
                    val next = board.pages.filter { if (it == page) page !in shown else it in shown }
                    if (next.isNotEmpty()) slate.choose(tile, PAGE_ONLY, if (next == board.pages) "" else next.joinToString { it.name })
                }
            }
        }
    }
}

@Composable
private fun MoreReadings(tile: Tile) {
    val slate = LocalSlate.current
    val chosen = STAT_MORE.map { tile[it] }.filter(String::isNotEmpty)
    Titled("Also shows", if (chosen.isEmpty()) "" else "${chosen.size} of ${STAT_MORE.size}") {
        Chips {
            Reading.entries.filter { it != tile.reading }.forEach { reading ->
                Choice(reading.title, reading.name in chosen) {
                    val next = if (reading.name in chosen) chosen - reading.name else (chosen + reading.name).takeLast(STAT_MORE.size)
                    slate.store.changeTile(tile.id) { STAT_MORE.foldIndexed(it) { at, known, option -> known.with(option, next.getOrElse(at) { "" }) } }
                }
            }
        }
    }
}

@Composable
private fun Drawn(option: Option, id: String, look: Preferences) {
    if (option in WIDGET_LOOKS) return Sketch(look.over(mapOf(option.key to id)))
    val palette = LocalPalette.current
    Canvas(Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 9.dp)) {
        when (option) {
            LOOK -> cardOf(id, palette)
            STAT_LOOK -> readingAs(id, palette)
            coverSize -> coverAs(id, palette)
            PHOTO_FIT -> photoAs(id, palette)
            KEY_NAMES -> named(keysNamed(id), keysPictured(id), palette)
            PAGE_LABELS -> named(id != "icons", id != "names", palette)
            else -> alignedTo(id, palette)
        }
    }
}

private fun DrawScope.line(colour: Color, x: Float, y: Float, long: Float, thick: Float = 4.dp.toPx()) = drawRoundRect(colour, Offset(x, y - thick / 2), Size(long, thick), CornerRadius(thick / 2))

private fun DrawScope.cardOf(id: String, palette: Palette) {
    val round = CornerRadius(5.dp.toPx())
    if (id == "card") drawRoundRect(palette.surface, cornerRadius = round)
    if (id == "outline") drawRoundRect(palette.muted, cornerRadius = round, style = Stroke(1.5.dp.toPx()))
    line(palette.ink, size.width * 0.2f, size.height * 0.38f, size.width * 0.6f)
    line(palette.faint, size.width * 0.2f, size.height * 0.68f, size.width * 0.36f)
}

private fun DrawScope.alignedTo(id: String, palette: Palette) = listOf(0.8f, 0.5f, 0.66f).forEachIndexed { index, share ->
    val long = size.width * share
    line(if (index == 0) palette.ink else palette.faint, if (id == "start") 0f else if (id == "end") size.width - long else (size.width - long) / 2, size.height * (0.2f + 0.3f * index), long)
}

private fun DrawScope.readingAs(id: String, palette: Palette) {
    val thick = Stroke(4.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round)
    val ring = Size(size.height, size.height)
    when (id) {
        "ring" -> {
            drawArc(palette.faint, 135f, 270f, false, Offset(center.x - ring.width / 2, 0f), ring, style = thick)
            drawArc(palette.accent, 135f, 170f, false, Offset(center.x - ring.width / 2, 0f), ring, style = thick)
        }
        "line" -> drawPath(
            Path().apply {
                listOf(0.7f, 0.5f, 0.75f, 0.3f, 0.45f, 0.15f).forEachIndexed { index, y -> if (index == 0) moveTo(0f, size.height * y) else lineTo(size.width * index / 5, size.height * y) }
            },
            palette.accent, style = Stroke(2.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
        "graphics" -> listOf(0.8f, 0.45f, 0.62f).forEachIndexed { index, share ->
            line(palette.faint, 0f, size.height * (0.2f + 0.3f * index), size.width)
            line(palette.accent, 0f, size.height * (0.2f + 0.3f * index), size.width * share)
        }
        else -> {
            line(palette.ink, size.width * 0.12f, size.height * 0.36f, size.width * 0.5f, size.height * 0.42f)
            line(palette.faint, 0f, size.height * 0.88f, size.width)
            line(palette.accent, 0f, size.height * 0.88f, size.width * 0.5f)
        }
    }
}

private fun DrawScope.coverAs(id: String, palette: Palette) {
    val side = when (id) {
        "fit" -> size.height * 0.8f
        "large" -> size.height + 18.dp.toPx()
        "small" -> size.height * 0.42f
        else -> 0f
    }
    clipRect(-10.dp.toPx(), -9.dp.toPx(), size.width + 10.dp.toPx(), size.height + 9.dp.toPx()) {
        if (side > 0) drawRoundRect(palette.muted, Offset(if (id == "large") -10.dp.toPx() else 0f, (size.height - side) / 2), Size(side, side), CornerRadius(if (id == "large") 0f else 4.dp.toPx()))
    }
    val left = if (side > 0) side + (if (id == "large") -2 else 8).dp.toPx() else 0f
    line(palette.ink, left, size.height * 0.36f, size.width - left)
    line(palette.faint, left, size.height * 0.66f, (size.width - left) * 0.6f)
}

private fun DrawScope.photoAs(id: String, palette: Palette) {
    val frame = if (id == "fill") Rect(Offset(-10.dp.toPx(), -9.dp.toPx()), Size(size.width + 20.dp.toPx(), size.height + 18.dp.toPx())) else Rect(Offset(size.width * 0.22f, 0f), Size(size.width * 0.56f, size.height))
    drawRect(palette.faint, frame.topLeft, frame.size)
    clipRect(frame.left, frame.top, frame.right, frame.bottom) {
        drawPath(
            Path().apply {
                moveTo(frame.left, frame.bottom)
                lineTo(frame.left + frame.width * 0.38f, frame.top + frame.height * 0.42f)
                lineTo(frame.left + frame.width * 0.62f, frame.top + frame.height * 0.72f)
                lineTo(frame.left + frame.width * 0.78f, frame.top + frame.height * 0.56f)
                lineTo(frame.right, frame.bottom)
                close()
            },
            palette.ink,
        )
    }
}

private fun DrawScope.named(words: Boolean, icon: Boolean, palette: Palette) {
    if (icon) drawCircle(palette.ink, size.height * if (words) 0.24f else 0.34f, Offset(center.x, size.height * if (words) 0.3f else 0.5f))
    if (words) line(if (icon) palette.muted else palette.ink, size.width * 0.18f, size.height * if (icon) 0.84f else 0.5f, size.width * 0.64f, (if (icon) 4 else 6).dp.toPx())
}
