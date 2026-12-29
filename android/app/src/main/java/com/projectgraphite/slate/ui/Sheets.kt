package com.projectgraphite.slate.ui

import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.link.ActionFailed

abstract class Sheet(open val title: String, val wide: Boolean = false, val scrolls: Boolean = true) {
    open val widest: Dp get() = if (wide) 760.dp else 480.dp
    open val topics: List<String> = emptyList()
    open val tiles: List<Tile> get() = emptyList()
    open val kind: Kind? get() = null
    var from: String? = null
    var typed = false
    open val unsaved: Boolean get() = typed

    @Composable
    abstract fun ColumnScope.Content()

    @Composable
    open fun RowScope.Actions() {}

    open fun begin() {}
}

class Sheets private constructor(private val held: Held, private val from: String?) {
    private class Held {
        var stack by mutableStateOf(emptyList<Sheet>())
        var leaving by mutableStateOf<Sheet?>(null)
        var edge by mutableFloatStateOf(0f)
    }

    constructor() : this(Held(), null)

    val stack get() = held.stack
    var leaving by held::leaving
    var edge by held::edge

    fun of(tile: String) = Sheets(held, tile)

    fun open(sheet: Sheet) {
        sheet.typed = false
        sheet.begin()
        sheet.from = from
        leaving = null
        held.stack = stack + sheet
    }

    fun back() {
        leaving = stack.lastOrNull()
        held.stack = stack.dropLast(1)
    }

    fun close() {
        leaving = stack.lastOrNull()
        held.stack = emptyList()
    }
}

@Composable
fun Sheet.Gone() {
    val sheets = LocalSheets.current
    LaunchedEffect(Unit) { if (sheets.stack.lastOrNull() === this@Gone) sheets.back() }
}

val LocalSheets = staticCompositionLocalOf<Sheets> { error("Sheets are not provided") }
val LocalGoTo = staticCompositionLocalOf<(String) -> Unit> { {} }
val LocalPage = compositionLocalOf { "" }
private val LocalSheet = compositionLocalOf<Sheet?> { null }

@Composable
fun SheetStack(hidden: Boolean) {
    val sheets = LocalSheets.current
    val stack = sheets.stack
    if (stack.isEmpty() && sheets.leaving == null) return
    val open = stack.isNotEmpty() && !hidden
    BackHandler(open, sheets::back)
    val focus = LocalFocusManager.current
    LaunchedEffect(stack.size) { focus.clearFocus() }
    val dim by animateFloatAsState(if (open) 0.6f else 0f, tween(120))
    Box(Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = dim) }) {
        if (open) Box(Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, null) { if (!stack.last().unsaved) sheets.back() })
        (stack + listOfNotNull(sheets.leaving)).forEachIndexed { index, sheet -> key(sheet) { Pane(sheet, index == stack.lastIndex && !hidden, index > 0) } }
    }
}

@Composable
private fun Gear(sheet: Sheet) {
    val sheets = LocalSheets.current
    val setUp = LocalSetUp.current
    val guarded = rememberGuard()
    val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
    val kind = sheet.kind
    when (val tile = sheet.from?.let(board::tileOf)) {
        null -> if (kind != null) GlyphButton("settings", "${kind.title} settings") { guarded { sheets.open(SharedSheet(kind)) } }
        else -> if (setUp != null) GlyphButton("settings", "Widget settings") { setUp(tile, null) }
    }
}

@Composable
private fun BoxScope.Pane(sheet: Sheet, top: Boolean, deeper: Boolean) {
    var ready by remember { mutableStateOf(deeper) }
    if (!ready) {
        LaunchedEffect(Unit) { withFrameNanos { ready = true } }
        return
    }
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val narrow = LocalConfiguration.current.screenWidthDp < 600
    val appear = remember { Animatable(0f) }
    var covered by remember { mutableStateOf(false) }
    LaunchedEffect(top) {
        if (top) appear.animateTo(1f, tween(180))
        else {
            covered = sheet in sheets.stack
            appear.animateTo(0f, tween(120))
            if (!covered) sheets.leaving = null
        }
    }
    CompositionLocalProvider(LocalSheet provides sheet, LocalShown provides top) {
        Column(
            Modifier.align(Alignment.CenterEnd)
                .layout { measurable, constraints -> measurable.measure(constraints).let { laid -> layout(laid.width, laid.height) { if (top || appear.value > 0f) laid.place(0, 0) } } }
                .graphicsLayer {
                    compositingStrategy = CompositingStrategy.ModulateAlpha
                    alpha = appear.value
                    translationX = (1f - appear.value) * size.width / 8 * if (covered) -1 else 1
                }
                .fillMaxHeight().widthIn(max = sheet.widest).fillMaxWidth(if (narrow) 1f else 0.92f)
                .onGloballyPositioned { if (top) sheets.edge = it.positionInWindow().x }
                .background(palette.surface)
                .pointerInput(top) { if (!top) awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } } }
                .imePadding().padding(start = if (narrow) 16.dp else 24.dp, end = if (narrow) 16.dp else 24.dp, top = 16.dp),
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                if (remember { deeper }) GlyphButton("back", "Back", onClick = sheets::back)
                Line(sheet.title, Modifier.weight(1f), Type.title)
                with(sheet) { Actions() }
                Gear(sheet)
                GlyphButton("close", "Close", onClick = sheets::close)
            }
            Column(
                (if (sheet.scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier).fillMaxWidth().padding(top = 12.dp, bottom = 24.dp),
                Arrangement.spacedBy(10.dp),
            ) { with(sheet) { Content() } }
        }
    }
}

@Composable
fun <T> asked(none: String, key: Any? = Unit, ask: suspend () -> List<T>): List<T>? {
    val palette = LocalPalette.current
    var tries by remember { mutableIntStateOf(0) }
    var answer by remember { mutableStateOf<Result<List<T>>?>(null) }
    LaunchedEffect(key, tries) {
        answer = try {
            Result.success(ask())
        } catch (error: ActionFailed) {
            Result.failure(error)
        }
    }
    val given = answer
    val found = given?.getOrNull()
    if (given == null) Text("Waiting for the PC", color = palette.muted)
    else if (found == null) {
        Text(given.exceptionOrNull()?.message.orEmpty(), color = palette.danger)
        TextButton("Try again", Modifier.fillMaxWidth(), "refresh") {
            answer = null
            tries++
        }
    } else if (found.isEmpty()) Text(none, color = palette.muted)
    return found?.takeIf { it.isNotEmpty() }
}

@Composable
fun Heading(text: String) = Line(text, Modifier.padding(top = 12.dp), Type.label, LocalPalette.current.muted)

@Composable
fun TextBox(value: String, hint: String, modifier: Modifier = Modifier, lines: Int = 1, keyboard: KeyboardType = KeyboardType.Text, draft: Boolean = true, onChange: (String) -> Unit) {
    val palette = LocalPalette.current
    val sheet = LocalSheet.current
    BasicTextField(
        value,
        {
            if (draft) sheet?.typed = true
            onChange(it)
        },
        modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).heightIn(min = 48.dp).padding(horizontal = 14.dp, vertical = 12.dp),
        singleLine = lines == 1,
        maxLines = lines,
        textStyle = Type.body.copy(color = palette.ink),
        cursorBrush = SolidColor(palette.ink),
        keyboardOptions = KeyboardOptions(keyboardType = keyboard),
        visualTransformation = if (keyboard == KeyboardType.NumberPassword) PasswordVisualTransformation() else VisualTransformation.None,
        decorationBox = { field ->
            Box(contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty()) Text(hint, color = palette.muted, style = Type.body)
                field()
            }
        },
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun <T> Options(all: List<T>, selected: T, name: (T) -> String, modifier: Modifier = Modifier, onChoose: (T) -> Unit) {
    val loose = all.size > 4 || all.any { name(it).split(' ').any { word -> all.size * (word.length + 5) > 40 } }
    FlowRow(
        modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp),
        maxItemsInEachRow = when {
            loose -> Int.MAX_VALUE
            all.sumOf { name(it).length } > 32 -> 2
            else -> all.size
        },
    ) { all.forEach { Choice(name(it), it == selected, if (loose) Modifier else Modifier.weight(1f)) { onChoose(it) } } }
}
