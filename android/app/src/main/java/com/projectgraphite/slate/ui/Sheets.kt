package com.projectgraphite.slate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

sealed interface Sheet {
    data object Settings : Sheet
    data object AddTile : Sheet
    data object Places : Sheet
    data object NewSession : Sheet
    data class Session(val id: String) : Sheet
    data class Devices(val side: String) : Sheet
    data class PageName(val page: String) : Sheet
    data class TileSettings(val tile: String) : Sheet
    data class EditKey(val tile: String, val key: String?) : Sheet
}

val LocalOpenSheet = staticCompositionLocalOf<(Sheet?) -> Unit> { {} }

@Composable
fun SheetFrame(title: String, onClose: () -> Unit, scrolls: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    val palette = LocalPalette.current
    BackHandler(onBack = onClose)
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.6f)).clickable(remember { MutableInteractionSource() }, null, onClick = onClose)) {
        Column(
            Modifier.align(Alignment.CenterEnd).fillMaxHeight().widthIn(max = 480.dp).fillMaxWidth(0.92f)
                .background(palette.surface).pointerInput(Unit) {}.imePadding().padding(start = 24.dp, end = 24.dp, top = 16.dp),
        ) {
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
                Line(title, Modifier.weight(1f), Type.title)
                GlyphButton("close", "Close", onClick = onClose)
            }
            Column(
                (if (scrolls) Modifier.verticalScroll(rememberScrollState()) else Modifier).fillMaxWidth().padding(top = 12.dp, bottom = 24.dp),
                Arrangement.spacedBy(10.dp),
                content = content,
            )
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

@Composable
fun <T> Options(all: List<T>, selected: T, name: (T) -> String, modifier: Modifier = Modifier, onChoose: (T) -> Unit) =
    Row(modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        all.forEach { Choice(name(it), it == selected, Modifier.weight(1f)) { onChoose(it) } }
    }
