package com.projectgraphite.slate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

abstract class Sheet(val title: String, val wide: Boolean = false, val scrolls: Boolean = true) {
    open val topics: List<String> = emptyList()

    @Composable
    abstract fun ColumnScope.Content()

    @Composable
    open fun RowScope.Actions() {}
}

class Sheets {
    var stack by mutableStateOf(emptyList<Sheet>())
        private set

    fun open(sheet: Sheet) {
        stack = stack + sheet
    }

    fun back() {
        stack = stack.dropLast(1)
    }

    fun close() {
        stack = emptyList()
    }
}

val LocalSheets = staticCompositionLocalOf<Sheets> { error("Sheets are not provided") }
val LocalGoTo = staticCompositionLocalOf<(String) -> Unit> { {} }

@Composable
fun SheetStack() {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val stack = sheets.stack
    if (stack.isEmpty()) return
    BackHandler(onBack = sheets::back)
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.6f)).clickable(remember { MutableInteractionSource() }, null, onClick = sheets::close))
        val narrow = LocalConfiguration.current.screenWidthDp < 600
        AnimatedContent(
            stack,
            Modifier.align(Alignment.CenterEnd),
            transitionSpec = {
                val deeper = if (targetState.size > initialState.size) 1 else -1
                (slideInHorizontally(tween(180)) { it / 8 * deeper } + fadeIn(tween(180))) togetherWith (slideOutHorizontally(tween(120)) { -it / 8 * deeper } + fadeOut(tween(120)))
            },
            contentAlignment = Alignment.CenterEnd,
        ) { shown ->
            val sheet = shown.lastOrNull() ?: return@AnimatedContent
            Column(
                Modifier.fillMaxHeight().widthIn(max = if (sheet.wide) 760.dp else 480.dp).fillMaxWidth(if (narrow) 1f else 0.92f)
                    .background(palette.surface).pointerInput(Unit) {}.imePadding().padding(start = if (narrow) 16.dp else 24.dp, end = if (narrow) 16.dp else 24.dp, top = 16.dp),
            ) {
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    if (shown.size > 1) GlyphButton("back", "Back", onClick = sheets::back)
                    Line(sheet.title, Modifier.weight(1f), Type.title)
                    with(sheet) { Actions() }
                    GlyphButton("close", "Close", onClick = sheets::close)
                }
                Column(
                    (if (sheet.scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier).fillMaxWidth().padding(top = 12.dp, bottom = 24.dp),
                    Arrangement.spacedBy(10.dp),
                ) { with(sheet) { Content() } }
            }
        }
    }
}

@Composable
fun Heading(text: String) = Line(text, Modifier.padding(top = 12.dp), Type.label, LocalPalette.current.muted)

@Composable
fun TextBox(value: String, hint: String, modifier: Modifier = Modifier, lines: Int = 1, keyboard: KeyboardType = KeyboardType.Text, onChange: (String) -> Unit) {
    val palette = LocalPalette.current
    BasicTextField(
        value, onChange,
        modifier.fillMaxWidth().clip(ControlShape).background(palette.raised).heightIn(min = 48.dp).padding(horizontal = 14.dp, vertical = 12.dp),
        singleLine = lines == 1,
        maxLines = lines,
        textStyle = Type.body.copy(color = palette.ink),
        cursorBrush = SolidColor(palette.ink),
        keyboardOptions = KeyboardOptions(keyboardType = keyboard),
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
