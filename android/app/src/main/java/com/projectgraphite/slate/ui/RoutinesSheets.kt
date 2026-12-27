package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.CommandState
import com.projectgraphite.slate.widgets.tidy
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

@Composable
private fun Output(lines: List<String>) {
    lines.forEach { Text(it, style = Type.small.copy(fontFamily = FontFamily.Monospace)) }
}

class CommandsSheet : Sheet("Your commands", wide = true) {
    override val topics = listOf("outputs")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val outputs by slate.link.topics.routines.outputs.value.collectAsStateWithLifecycle()
        val known = outputs ?: return Text("Waiting for the PC", color = palette.muted)
        if (known.commands.isEmpty()) Text("Add a command in Slate on the PC, under Commands.", color = palette.muted)
        known.commands.forEach { command ->
            Heading(listOfNotNull(command.name, command.value?.let(::tidy), command.on?.let { if (it) "on" else "off" }).joinToString(", ") { tr(it) })
            if (command.range != null) {
                TextButton("Choose a number", Modifier.fillMaxWidth(), "dashboard") { sheets.open(RangeSheet(command.name)) }
            } else {
                Run(command)
            }
            Output(command.lines.takeLast(8))
        }
    }

    @Composable
    private fun Run(command: CommandState) {
        val slate = LocalSlate.current
        val run = { slate.act("command") { put("name", command.name) } }
        if (command.confirm) HoldButton("Hold to run", Modifier.fillMaxWidth(), "play", onHeld = run)
        else TextButton(if (command.running) "Running" else "Run", Modifier.fillMaxWidth(), "play", enabled = !command.running) { run() }
    }
}

class RangeSheet(private val name: String) : Sheet(name) {
    override val topics = listOf("outputs")
    private var chosen by mutableStateOf<Int?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val outputs by slate.link.topics.routines.outputs.value.collectAsStateWithLifecycle()
        val command = outputs?.commands?.firstOrNull { it.name == name }
        val (low, high, step) = command?.range ?: return Text("This command takes no number", color = LocalPalette.current.muted)
        val width = (high - low).coerceAtLeast(1e-9)
        val percent = chosen ?: command.value?.let { ((it - low) / width * 100).roundToInt().coerceIn(0, 100) } ?: 0
        val number = (low + width * percent / 100).let { if (step > 0) low + ((it - low) / step).roundToInt() * step else it }.coerceIn(low, high)
        val shown = (number * 1_000).roundToInt() / 1_000.0
        Line(tidy(shown), style = Type.headline)
        Slide(percent, false, name, Modifier.fillMaxWidth()) { chosen = it }
        TextButton("Run with ${tidy(shown)}", Modifier.fillMaxWidth(), "play", strong = true) {
            slate.act("routine.run") {
                put("name", name)
                put("value", shown)
            }
        }
    }
}
