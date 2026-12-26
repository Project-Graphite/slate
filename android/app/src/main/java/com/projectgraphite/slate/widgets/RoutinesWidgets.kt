package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.TIME_CHART
import com.projectgraphite.slate.board.TIME_SPAN
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.PcChoice
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.CommandsSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.PresentSheet
import com.projectgraphite.slate.ui.ProfilesSheet
import com.projectgraphite.slate.ui.RangeSheet
import com.projectgraphite.slate.ui.RulesSheet
import com.projectgraphite.slate.ui.ScreenTimeSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put

private fun opens(label: String, icon: String, sheet: String, make: Sheet) =
    Ready("Routines", label, icon, does("routine.sheet", "sheet" to JsonPrimitive(sheet)), sheet = make)

private fun press(label: String, icon: String, keys: String) =
    Ready("Presentation", label, icon, does("keys", "keys" to JsonPrimitive(keys)))

private fun desktop(label: String, icon: String, to: String) =
    Ready("Desktops", label, icon, does("desktop.go", "to" to JsonPrimitive(to)))

val routinesKeys by lazy {
    listOf(
        Ready("Routines", "Pause rules", "pause", does("rules.pause"), topics = { listOf(routines.rules) }) {
            val state by link.topics.routines.rules.value.collectAsStateWithLifecycle()
            if (state?.paused != null) Face(on = true, label = "Resume rules", icon = "play", note = "Paused") else null
        },
        opens("Layouts, screens and power", "windows", "profiles", ProfilesSheet()),
        opens("Your commands", "keyboard", "commands", CommandsSheet()),
        opens("Computer time", "clock", "time", ScreenTimeSheet()),
        opens("Presentation remote", "monitor", "present", PresentSheet()),
        press("Next slide", "next", "right"),
        press("Previous slide", "previous", "left"),
        press("Start slide show", "play", "f5"),
        press("Black screen", "moon", "b"),
        press("End slide show", "close", "esc"),
        desktop("Next desktop", "forward", "next"),
        desktop("Previous desktop", "back", "previous"),
        desktop("New desktop", "plus", "new"),
        desktop("Close desktop", "close", "close"),
    )
}

private fun JsonObject.word(key: String) = (this[key] as? JsonPrimitive)?.contentOrNull

fun routineReady(action: KeyAction.Do, label: String = "", group: String = "Routines", icon: String = "sparkle"): Ready? {
    val name = action.with.word("name") ?: action.with.word("number") ?: return null
    val title = label.ifEmpty { name }
    return when (action.act) {
        "routine.range" -> Ready(group, title, icon, action, sheet = RangeSheet(name))
        "command" -> Ready(group, title, icon, action, careful = (action.with["confirm"] as? JsonPrimitive)?.booleanOrNull == true, topics = { listOf(routines.outputs) }) {
            val outputs by link.topics.routines.outputs.value.collectAsStateWithLifecycle()
            outputs?.commands?.firstOrNull { it.name == name }?.let { command ->
                Face(on = command.on == true || command.running, note = command.value?.let(::tidy) ?: "Failed".takeIf { command.ok == false })
            }
        }
        "rules.toggle" -> Ready(group, title, icon, action, topics = { listOf(routines.rules) }) {
            val state by link.topics.routines.rules.value.collectAsStateWithLifecycle()
            if (state?.held?.any { it.name == name } == true) Face(on = true, note = "On") else null
        }
        "powerplan.set" -> Ready(group, title, icon, action, topics = { listOf(routines.profiles) }) {
            val profiles by link.topics.routines.profiles.value.collectAsStateWithLifecycle()
            if (profiles?.plans?.any { it.active && it.name == name } == true) Face(on = true) else null
        }
        "desktop.go" -> Ready(group, title, icon, action, topics = { listOf(routines.profiles) }) {
            val profiles by link.topics.routines.profiles.value.collectAsStateWithLifecycle()
            if (profiles?.desktop?.at == name.toIntOrNull()) Face(on = true) else null
        }
        "layout.apply", "display.apply" -> Ready(group, title, icon, action)
        else -> null
    }
}

@Composable
fun routineChoices(every: Long): List<Ready> {
    val found = kept("routine", every) { offered<PcChoice>("routine.choices") }
    return found.mapNotNull { routineReady(KeyAction.Do(it.act, it.with), it.label, it.group, it.icon) } +
        (1..4).mapNotNull { routineReady(KeyAction.Do("desktop.go", buildJsonObject { put("number", it) }), "Desktop $it", "Desktops", "windows") }
}

fun tidy(number: Double) = if (number % 1.0 == 0.0) "${number.toLong()}" else "$number"

fun lasted(seconds: Long) = when {
    seconds < 60 -> "$seconds s"
    seconds < 3_600 -> "${seconds / 60} min"
    else -> "${seconds / 3_600} h ${seconds / 60 % 60} min"
}

@Composable
fun RoutinesWidgets(tile: Tile, preferences: Preferences) {
    when (tile.kind) {
        Kind.RULES -> RulesWidget()
        Kind.SCREEN_TIME -> ScreenTimeWidget(tile)
        else -> Unit
    }
}

@Composable
private fun RulesWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
    Card(title = "Rules", detail = RulesSheet()) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        if (known.rules.isEmpty()) return@Card Hint("Tap to add a rule, or add one in Slate on the PC, under Routines")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
                if (known.held.isEmpty()) item { Text(if (known.paused != null) "Paused" else "No rule holds now", color = palette.muted, style = Type.small) }
                items(known.held, { it.id }) { rule ->
                    Column(Modifier.fillMaxWidth().heightIn(min = 40.dp)) {
                        Line(rule.name, style = Type.strong)
                        Line(rule.says, style = Type.small, color = palette.muted)
                    }
                }
            }
            val (paused, expect) = expecting(known.paused != null)
            TextButton(if (paused) "Resume" else "Pause for an hour", Modifier.fillMaxWidth(), if (paused) "play" else "pause") { expect(!paused) { slate.perform("rules.pause") } }
        }
    }
}

@Composable
private fun ScreenTimeWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val state by slate.link.topics.routines.screenTime.value.collectAsStateWithLifecycle()
    val week = tile[TIME_SPAN] == "week"
    Card(title = if (week) "Computer time, 7 days" else "Computer time today", detail = ScreenTimeSheet()) {
        val known = state ?: return@Card Hint("Waiting for the PC")
        if (!known.on) return@Card Hint("Turn it on in Slate on the PC, under Routines")
        val apps = if (week) known.week else known.today
        if (apps.isEmpty()) return@Card Hint("Nothing recorded yet")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            Line(lasted(apps.sumOf { it.seconds }), style = Type.title)
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(apps, { it.app }) { app ->
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                            Line(app.app, Modifier.weight(1f), Type.small)
                            Line(lasted(app.seconds), style = Type.small, color = palette.muted)
                        }
                        Bar(app.seconds.toFloat() / apps.first().seconds, Modifier.fillMaxWidth().height(4.dp))
                    }
                }
            }
            if (tile.shows(TIME_CHART)) DayBars(known.days)
        }
    }
}

@Composable
fun DayBars(days: List<Long>) {
    val palette = LocalPalette.current
    val most = (days.maxOrNull() ?: 0).coerceAtLeast(1)
    Row(Modifier.fillMaxWidth().height(48.dp), Arrangement.spacedBy(4.dp), Alignment.Bottom) {
        days.forEachIndexed { index, seconds ->
            Box(Modifier.weight(1f).fillMaxHeight(), Alignment.BottomCenter) {
                Box(Modifier.fillMaxWidth().fillMaxHeight((seconds.toFloat() / most).coerceAtLeast(0.04f)).clip(ControlShape).background(if (index == days.lastIndex) palette.accent else palette.outline))
            }
        }
    }
}
