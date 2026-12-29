package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.tools.typed
import com.projectgraphite.slate.widgets.MediaKeys
import com.projectgraphite.slate.widgets.MouseButtons
import com.projectgraphite.slate.widgets.powers
import com.projectgraphite.slate.widgets.PadSurface
import com.projectgraphite.slate.widgets.PressKey
import com.projectgraphite.slate.widgets.SendKey
import com.projectgraphite.slate.widgets.left
import com.projectgraphite.slate.widgets.padSetup
import com.projectgraphite.slate.widgets.plan
import com.projectgraphite.slate.widgets.rememberPlan
import com.projectgraphite.slate.widgets.run
import com.projectgraphite.slate.widgets.words
import kotlinx.serialization.json.put

private const val GUARD = "  "

class TrackpadSheet(private val tile: String? = null) : Sheet("Trackpad", wide = true, scrolls = false) {
    @Composable
    override fun RowScope.Actions() {
        val slate = LocalSlate.current
        GlyphButton("couch", "Couch remote") { slate.run(KeyAction.Tool("couch")) {} }
    }

    @Composable
    override fun ColumnScope.Content() {
        val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
        val tiles = board.pages.flatMap { it.tiles }
        val source = tiles.firstOrNull { it.id == tile } ?: tiles.firstOrNull { it.kind == Kind.TRACKPAD }
        PadSurface(padSetup(source), Modifier.weight(1f).fillMaxWidth())
        MouseButtons()
        Text("Use two fingers to scroll or pinch to zoom. Hold and drag to move items. Use three fingers to switch apps and desktops.", color = LocalPalette.current.muted, style = Type.small)
    }
}

class TypingSheet : Sheet("Type on the PC", wide = true) {
    private var latched by mutableStateOf(emptySet<String>())

    @Composable
    override fun ColumnScope.Content() {
        val link = LocalSlate.current.link
        val palette = LocalPalette.current
        val press = { keys: String ->
            val held = listOf("ctrl", "shift", "alt", "win").filter(latched::contains)
            link.send("input.press") { put("keys", (held + keys).joinToString("+")) }
            latched = emptySet()
        }
        var field by remember { mutableStateOf(TextFieldValue(GUARD, TextRange(GUARD.length))) }
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { focus.requestFocus() }
        BasicTextField(
            field,
            { next ->
                val change = typed(field.text, next.text)
                repeat(change.erased) { press("backspace") }
                val single = change.text.singleOrNull()?.lowercaseChar()
                if (latched.isNotEmpty() && single != null && (single.isLetterOrDigit() || single == ' ')) press(if (single == ' ') "space" else "$single")
                else if (change.text.isNotEmpty()) link.send("input.text") { put("text", change.text) }
                field = if (next.text.length < GUARD.length || next.text.endsWith('\n')) TextFieldValue(GUARD, TextRange(GUARD.length)) else next
            },
            Modifier.fillMaxWidth().focusRequester(focus).clip(ControlShape).background(palette.raised).heightIn(min = 56.dp).padding(14.dp),
            maxLines = 3,
            textStyle = Type.body.copy(color = palette.ink),
            cursorBrush = SolidColor(palette.ink),
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Text),
        )
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf("ctrl" to "Ctrl", "shift" to "Shift", "alt" to "Alt", "win" to "Win").forEach { (name, label) ->
                SendKey(label, Modifier.weight(1f), on = name in latched) { latched = if (name in latched) latched - name else latched + name }
            }
            SendKey("Start", Modifier.weight(1f)) { press("win") }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf("Esc" to "esc", "Tab" to "tab", "Home" to "home", "End" to "end").forEach { (label, keys) -> SendKey(label, Modifier.weight(1f)) { press(keys) } }
            SendKey("Backspace", Modifier.weight(1.4f), repeats = true) { press("backspace") }
            SendKey("Enter", Modifier.weight(1.4f)) { press("enter") }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            SendKey("Left", Modifier.weight(1f), "back", repeats = true) { press("left") }
            SendKey("Down", Modifier.weight(1f), "arrowDown", repeats = true) { press("down") }
            SendKey("Up", Modifier.weight(1f), "arrowUp", repeats = true) { press("up") }
            SendKey("Right", Modifier.weight(1f), "forward", repeats = true) { press("right") }
            SendKey("Delete", Modifier.weight(1f)) { press("delete") }
        }
        Heading("Media")
        MediaKeys()
    }
}

class NumbersSheet : Sheet("Number pad") {
    @Composable
    override fun ColumnScope.Content() {
        val link = LocalSlate.current.link
        listOf(listOf("7", "8", "9", "/"), listOf("4", "5", "6", "*"), listOf("1", "2", "3", "-"), listOf("0", ".", "=", "+")).forEach { row ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                row.forEach { sign -> SendKey(sign, Modifier.weight(1f)) { link.send("input.text") { put("text", sign) } } }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            PressKey("Backspace", "backspace", Modifier.weight(1f), repeats = true)
            PressKey("Tab", "tab", Modifier.weight(1f))
            PressKey("Enter", "enter", Modifier.weight(2f))
        }
    }
}

class PowerSheet : Sheet("Power") {
    private var delay by mutableIntStateOf(10)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val plan = rememberPlan()
        if (plan != null) {
            Figure(left(plan), Modifier.fillMaxWidth().heightIn(min = 90.dp, max = 90.dp))
            Text("${plan.words()} when the countdown ends.", color = LocalPalette.current.muted)
            TextButton("Cancel", Modifier.fillMaxWidth(), "close", strong = true) { slate.act("power.cancel") }
        }
        Heading("After")
        Options(listOf(10, 300, 900, 1_800, 3_600, 7_200), delay, { if (it < 60) "$it s" else "${it / 60} min" }) { delay = it }
        Heading("Hold to schedule")
        val pc by slate.link.topics.pc.value.collectAsStateWithLifecycle()
        powers(pc?.abilities.orEmpty().toSet()).forEach { (what, name, icon) -> HoldButton(name, Modifier.fillMaxWidth(), icon) { slate.plan(what, delay) } }
    }
}

fun toolSheet(what: String): Sheet = when (what) {
    "trackpad" -> TrackpadSheet()
    "typing" -> TypingSheet()
    "numbers" -> NumbersSheet()
    "power" -> PowerSheet()
    "alarms" -> TimeSheet(TimeTool.ALARMS)
    "weather" -> WeatherSheet()
    "rules" -> SettingsSheet(Section.RULES)
    "voice.list" -> SettingsSheet(Section.VOICE)
    else -> TimeSheet()
}
