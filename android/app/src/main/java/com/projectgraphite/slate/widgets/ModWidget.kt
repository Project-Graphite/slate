package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.link.Fix
import com.projectgraphite.slate.ui.Mend
import androidx.compose.foundation.layout.BoxWithConstraints
import com.projectgraphite.slate.ui.matches
import com.projectgraphite.slate.link.Mods
import com.projectgraphite.slate.link.ModWidgetKind
import com.projectgraphite.slate.board.Group
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.MOD_FILTERS
import com.projectgraphite.slate.board.MOD_WIDGET
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.BarsRow
import com.projectgraphite.slate.link.ChooseRow
import com.projectgraphite.slate.link.HeadRow
import com.projectgraphite.slate.link.LineRow
import com.projectgraphite.slate.link.ModButton
import com.projectgraphite.slate.link.ModChoose
import com.projectgraphite.slate.link.ModListed
import com.projectgraphite.slate.link.ModRow
import com.projectgraphite.slate.link.ModView
import com.projectgraphite.slate.link.ModWrite
import com.projectgraphite.slate.link.NumbersRow
import com.projectgraphite.slate.link.TextRow
import com.projectgraphite.slate.link.WriteRow
import com.projectgraphite.slate.link.filtersOf
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ConfirmSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Markdown
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TextBox
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.ViewSheet
import com.projectgraphite.slate.ui.press
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.spokenIcon
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement

private const val LONGEST_TEXT = 20_000
private const val LONGEST_LINE = 300
private const val NAMED_BARS = 8
private const val MOST_BARS = 62

class ViewDraft {
    val written = mutableStateMapOf<ModWrite, String>()
    val chosen = mutableStateMapOf<String, List<String>>()
    val own = mutableStateMapOf<String, String>()
    var busy by mutableStateOf(false)

    fun picks(rows: List<ModRow>) = rows.filterIsInstance<ChooseRow>().associate { row ->
        row.choose.id to chosen[row.choose.id].orEmpty().filter { picked -> row.choose.from.any { it.id == picked } } + listOfNotNull(own[row.choose.id]?.trim()?.takeIf(String::isNotEmpty))
    }.filterValues { it.isNotEmpty() }

    fun clear() {
        written.clear()
        chosen.clear()
        own.clear()
    }
}

private class Hand(val open: (JsonElement, String) -> Unit, val press: (JsonElement, String?, () -> Unit) -> Unit)

private fun modName(id: String) = id.replace('-', ' ').replaceFirstChar(Char::uppercase)

fun Mods?.found(query: String) = this?.mods.orEmpty().flatMap { mod -> mod.widgets.map { mod to it } }
    .filter { (mod, widget) -> matches(query, widget.name, widget.about, mod.name, Group.MODS.title) }

fun modTile(mod: String, widget: ModWidgetKind) = Tile(
    kind = Kind.MOD, x = 0, y = 0, w = widget.width.coerceAtLeast(Kind.MOD.minWidth), h = widget.height.coerceAtLeast(Kind.MOD.minHeight),
    options = mapOf(MOD_WIDGET.key to "$mod/${widget.id}"),
)

@Composable
fun Tile.modKind() = if (kind != Kind.MOD) null else {
    val mods by LocalSlate.current.link.topics.mods.value.collectAsStateWithLifecycle()
    mods?.of(this[MOD_WIDGET].substringBefore('/'))?.widgets?.firstOrNull { it.id == this[MOD_WIDGET].substringAfter('/') }
}

@Composable
fun Tile.title() = modKind()?.name ?: kind.title

@Composable
fun ModWidget(tile: Tile) {
    val topics = LocalSlate.current.link.topics
    val mods by topics.mods.value.collectAsStateWithLifecycle()
    val view by remember(tile[MOD_WIDGET]) { topics.view(tile[MOD_WIDGET]) }.value.collectAsStateWithLifecycle()
    val id = tile[MOD_WIDGET].substringBefore('/')
    val mod = mods?.of(id)
    val kind = tile.modKind()
    val palette = LocalPalette.current
    val note = view?.note?.takeIf { tile[MOD_FILTERS].isEmpty() }.orEmpty()
    Card(title = view?.title?.ifEmpty { null } ?: kind?.name ?: mod?.name ?: modName(id), corner = if (note.isEmpty()) null else ({ Line(note.take(LONGEST_LINE), style = Type.small, color = palette.muted) })) {
        val shown = view
        when {
            id.isEmpty() -> Hint("No widget of a mod is chosen")
            mods == null -> Hint("Waiting for the PC")
            mod == null -> {
                val all = kept("mods", 30_000) { offered<ModListed>("mods.list") }
                val listed = all.firstOrNull { it.id == id }
                if (all.isEmpty()) Hint("Waiting for the PC")
                else if (listed == null) Mend("${modName(id)} is not on the PC", Fix("Look for it on the PC", "mods.show"))
                else Mend("${listed.name} is off", Fix("Switch on", "mods.on", id))
            }
            kind == null -> Hint("${mod.name} no longer has this widget")
            shown == null -> Hint("Waiting for the PC")
            else -> Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                val sheets = LocalSheets.current
                ViewContent(id, shown, filtersOf(tile[MOD_FILTERS]), remember(tile[MOD_WIDGET]) { ViewDraft() }, { sheets.open(ViewSheet(id, null, shown.title ?: kind.name, it)) })
            }
        }
    }
}

@Composable
fun ColumnScope.ViewContent(mod: String, view: ModView, filters: Map<String, String>, draft: ViewDraft, replace: (ModView) -> Unit, close: () -> Unit = {}, done: () -> Unit = {}) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val rows = remember(view, filters) { view.shown(filters) }
    val hand = Hand(
        { open, name -> sheets.open(ViewSheet(mod, open, name)) },
        { with, text, sent ->
            if (!draft.busy) {
                draft.busy = true
                slate.scope.launch {
                    slate.press(mod, with, text, draft.picks(rows))?.let { reply ->
                        sent()
                        reply.view?.let {
                            draft.clear()
                            replace(it)
                        }
                        if (reply.close) close() else if (reply.view == null) done()
                    }
                    draft.busy = false
                }
            }
        },
    )
    val problem = view.problem
    if (problem != null || rows.isEmpty()) Box(Modifier.weight(1f).fillMaxWidth()) { Hint((problem ?: view.empty.ifEmpty { "Nothing to show" }).take(LONGEST_LINE)) }
    else LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        items(rows) { RowContent(it, draft, hand) }
    }
    if (view.buttons.isNotEmpty()) ModButtons(
        view.buttons,
        hand.open,
        Modifier.fillMaxWidth().layout { measurable, room ->
            val placed = measurable.measure(room.copy(maxHeight = maxOf(room.maxHeight / 2, minOf(room.maxHeight, 48.dp.roundToPx()))))
            layout(placed.width, placed.height) { placed.place(0, 0) }
        }.verticalScroll(rememberScrollState()),
        !draft.busy,
    ) { hand.press(it, null) {} }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ModButtons(buttons: List<ModButton>, open: (JsonElement, String) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, press: (JsonElement) -> Unit) =
    FlowRow(modifier, Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
        val slate = LocalSlate.current
        val sheets = slate.sheets
        buttons.forEach { button ->
            key(button) {
                val run = { button.press?.let(press) ?: button.open?.let { open(it, button.title) } ?: Unit }
                val asked = { button.confirm?.let { sheets.open(ConfirmSheet(it, button.title, button.danger, run)) } ?: run() }
                val icon = button.icon.ifEmpty { null }
                val named = if (button.title.isEmpty()) Modifier.semantics { contentDescription = spokenIcon(button.icon) } else Modifier
                if (button.hold) HoldButton(
                    button.title, named, icon, button.strong, button.danger, enabled,
                    onTapped = { slate.notify("Hold it a little longer") },
                    onHeld = asked,
                )
                else TextButton(button.title, named, icon, button.strong, enabled, button.danger, asked)
            }
        }
    }

@Composable
private fun toned(tone: String) = LocalPalette.current.let { palette ->
    when (tone) {
        "good" -> palette.positive
        "accent" -> palette.accent
        "danger" -> palette.danger
        "muted" -> palette.muted
        else -> palette.ink
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun RowContent(row: ModRow, draft: ViewDraft, hand: Hand) {
    val palette = LocalPalette.current
    when (row) {
        is HeadRow -> BoxWithConstraints(Modifier.fillMaxWidth().padding(top = 4.dp)) {
            val end = maxWidth * 0.45f
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                Line(row.head.take(LONGEST_LINE), Modifier.weight(1f), Type.label, palette.muted)
                if (row.note.isNotEmpty()) Line(row.note.take(LONGEST_LINE), Modifier.widthIn(max = end), Type.small, palette.muted)
            }
        }
        is LineRow -> LineContent(row, hand, !draft.busy)
        is TextRow -> TextContent(row)
        is NumbersRow -> FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(20.dp), Arrangement.spacedBy(8.dp)) {
            row.numbers.forEach { number ->
                Column(Modifier.widthIn(max = 200.dp)) {
                    Line(number.value?.content.orEmpty().take(LONGEST_LINE), style = Type.headline)
                    Line(number.name.take(LONGEST_LINE), style = Type.small, color = palette.muted)
                }
            }
        }
        is BarsRow -> BarsContent(row, hand)
        is WriteRow -> Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            val text = draft.written[row.write].orEmpty()
            TextBox(text, row.write.hint, lines = row.write.lines.coerceIn(1, 12)) { draft.written[row.write] = it }
            row.write.press?.let { press ->
                TextButton(row.write.send, Modifier.fillMaxWidth(), "send", enabled = text.isNotBlank() && !draft.busy) {
                    hand.press(press, text.trim()) { draft.written.remove(row.write) }
                }
            }
        }
        is ChooseRow -> ChooseContent(row.choose, draft)
    }
}

@Composable
private fun LineContent(row: LineRow, hand: Hand, enabled: Boolean) {
    val palette = LocalPalette.current
    val tint = toned(row.tone)
    val press = row.press
    val open = row.open
    val tap = if (press != null) ({ hand.press(press, null) {} }) else if (open != null) ({ hand.open(open, row.title.take(LONGEST_LINE)) }) else null
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val end = maxWidth * 0.45f
        val wide = maxWidth >= 420.dp
        val beside = wide && row.buttons.size == 1 && row.value.isEmpty() && row.note.isEmpty()
        val note = @Composable { if (row.note.isNotEmpty()) Line(row.note.take(LONGEST_LINE), style = Type.small, color = if (row.tone.isEmpty()) palette.muted else tint) }
        val buttons = @Composable { room: Modifier -> ModButtons(row.buttons, hand.open, room, enabled) { hand.press(it, null) {} } }
        Column(
            Modifier.fillMaxWidth()
                .then(if (tap == null) Modifier else Modifier.clip(ControlShape).clickable(enabled = enabled, role = Role.Button, onClick = rememberPress(tap)).defaultMinSize(minHeight = 48.dp))
                .padding(vertical = 2.dp),
            Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                if (row.icon.isNotEmpty()) Glyph(row.icon, tint = tint, size = 20.dp)
                Column(Modifier.weight(1f)) {
                    Line(row.title.take(LONGEST_LINE), style = Type.strong, color = if (row.tone == "muted") palette.muted else palette.ink)
                    if (row.sub.isNotEmpty()) Text(AnnotatedString(row.sub.take(LONGEST_LINE)), color = palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (!wide) note()
                }
                if (row.value.isNotEmpty() || wide && row.note.isNotEmpty()) Column(Modifier.widthIn(max = end), horizontalAlignment = Alignment.End) {
                    if (row.value.isNotEmpty()) Line(row.value.take(LONGEST_LINE), style = Type.strong, color = tint)
                    if (wide) note()
                }
                if (beside) buttons(Modifier.widthIn(max = end))
            }
            if (row.bar != null) Bar(
                row.bar,
                Modifier.fillMaxWidth().height(4.dp).semantics { progressBarRangeInfo = ProgressBarRangeInfo(row.bar.coerceIn(0f, 1f), 0f..1f) }.drawWithContent {
                    drawContent()
                    row.mark?.let { drawRect(palette.accent, Offset((size.width - 2.dp.toPx()) * it.coerceIn(0f, 1f), -2.dp.toPx()), Size(2.dp.toPx(), size.height + 4.dp.toPx())) }
                },
                if (row.tone.isEmpty()) palette.accent else tint,
            )
            if (row.buttons.isNotEmpty() && !beside) buttons(Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun TextContent(row: TextRow) {
    val palette = LocalPalette.current
    val text = remember(row.text) { row.text.take(LONGEST_TEXT) }
    when (row.look) {
        "markdown" -> Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) { Markdown(text) }
        "code", "diff" -> Text(
            buildAnnotatedString {
                if (row.look == "code") append(text)
                else text.lines().forEachIndexed { at, line ->
                    if (at > 0) append("\n")
                    withStyle(SpanStyle(color = if (line.startsWith("+")) palette.ink else if (line.startsWith("-")) palette.danger else palette.muted)) { append(line) }
                }
            },
            Modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).padding(12.dp),
            style = Type.small.copy(fontFamily = FontFamily.Monospace),
        )
        "quiet" -> Text(text, color = palette.muted, style = Type.small)
        else -> Text(text, style = Type.body)
    }
}

@Composable
private fun BarsContent(row: BarsRow, hand: Hand) {
    val palette = LocalPalette.current
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val bars = row.bars.takeLast((maxWidth / 6.dp).toInt().coerceIn(1, MOST_BARS))
        val most = bars.maxOfOrNull { it.value }?.takeIf { it > 0 } ?: 1.0
        val named = bars.size <= NAMED_BARS && maxWidth >= 40.dp * bars.size
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(if (named) 8.dp else 2.dp), Alignment.Bottom) {
            bars.forEach { bar ->
                val open = bar.open
                Column(
                    Modifier.weight(1f).clip(ControlShape)
                        .then(if (open == null) Modifier else Modifier.clickable(role = Role.Button, onClick = rememberPress { hand.open(open, bar.name) }))
                        .semantics(mergeDescendants = true) { contentDescription = "${bar.name} ${bar.said}".take(LONGEST_LINE) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    if (named) Line(bar.said.take(LONGEST_LINE), style = Type.small)
                    Box(Modifier.fillMaxWidth().height(72.dp), Alignment.BottomCenter) {
                        Box(Modifier.fillMaxWidth().fillMaxHeight((bar.value / most).toFloat().coerceIn(0.02f, 1f)).background(palette.accent, ControlShape))
                    }
                    if (named) Line(bar.name.take(LONGEST_LINE), style = Type.small, color = palette.muted)
                }
            }
        }
    }
}

@Composable
private fun ChooseContent(choose: ModChoose, draft: ViewDraft) {
    val palette = LocalPalette.current
    val picked = draft.chosen[choose.id].orEmpty()
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        choose.from.forEach { option ->
            val on = option.id in picked
            Row(
                Modifier.fillMaxWidth().defaultMinSize(minHeight = 52.dp).clip(ControlShape).background(if (on) palette.accent else palette.raised)
                    .selectable(
                        on,
                        role = if (choose.many) Role.Checkbox else Role.RadioButton,
                        onClick = rememberPress {
                            draft.chosen[choose.id] = if (!choose.many) listOf(option.id) else if (on) picked - option.id else picked + option.id
                            if (!choose.many) draft.own.remove(choose.id)
                        },
                    )
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                Arrangement.spacedBy(12.dp),
                Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(AnnotatedString(option.title.take(LONGEST_LINE)), color = if (on) palette.onInk else palette.ink, style = Type.strong)
                    if (option.sub.isNotEmpty()) Text(AnnotatedString(option.sub.take(LONGEST_LINE)), color = if (on) palette.onInk else palette.muted, style = Type.small)
                }
                if (on) Glyph("check", tint = palette.onInk)
            }
        }
        if (choose.own) TextBox(draft.own[choose.id].orEmpty(), "Or type your own answer", lines = 3) {
            draft.own[choose.id] = it
            if (!choose.many && it.isNotBlank()) draft.chosen.remove(choose.id)
        }
    }
}
