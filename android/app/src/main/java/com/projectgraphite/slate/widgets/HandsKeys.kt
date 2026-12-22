package com.projectgraphite.slate.widgets

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.ui.alarmTime
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private fun tool(group: String, label: String, icon: String, what: String, face: (@Composable Slate.() -> Face?)? = null) =
    Ready(group, label, icon, KeyAction.Tool(what), face = face)

private fun powerKey(label: String, icon: String, what: String, seconds: Int, careful: Boolean) = Ready(
    "PC",
    label,
    icon,
    KeyAction.Do("power.plan", buildJsonObject { put("what", what); put("after", seconds) }),
    careful = careful,
    topics = { listOf(power) },
) {
    rememberPlan()?.takeIf { it.what == what }?.let { Face(on = true, note = left(it), tap = does("power.cancel")) }
}

val handsKeys = listOf(
    tool("Input", "Trackpad", "cursor", "trackpad"),
    tool("Input", "Keyboard", "keyboard", "typing"),
    tool("Input", "Number pad", "dashboard", "numbers"),
    Ready("PC", "Power", "power", KeyAction.Tool("power"), topics = { listOf(power) }) {
        rememberPlan()?.let { Face(on = true, label = it.words(), note = left(it)) }
    },
    powerKey("Sleep in 30 min", "moon", "sleep", 1_800, careful = false),
    powerKey("Sleep in 1 hour", "moon", "sleep", 3_600, careful = false),
    powerKey("Sign out", "lock", "signout", 10, careful = true),
    tool("Time", "Timers", "bell", "timers"),
    tool("Time", "Pomodoro", "timer", "pomodoro.toggle") {
        val board by store.board.collectAsStateWithLifecycle()
        val session = board.tools.pomodoro
        if (session.idle) null else {
            val now = maxOf(rememberTick(1_000), System.currentTimeMillis())
            Face(on = session.running, label = session.phase.title, note = span(session.remaining(now) + 999))
        }
    },
    tool("Time", "Stopwatch", "timer", "stopwatch.toggle") {
        val board by store.board.collectAsStateWithLifecycle()
        val watch = board.tools.stopwatch
        if (watch.running) Face(on = true, note = span(maxOf(rememberTick(1_000), System.currentTimeMillis()) - watch.since + watch.before))
        else if (watch.before > 0) Face(note = span(watch.before)) else null
    },
    tool("Time", "Alarms", "bell", "alarms") {
        val board by store.board.collectAsStateWithLifecycle()
        board.tools.alarms.filter { it.on }.minByOrNull { it.at }?.let { Face(note = alarmTime(it)) }
    },
    Ready("Sky", "Weather", "partCloud", KeyAction.Tool("weather"), topics = { listOf(weather) }) {
        val weather by link.topics.weather.value.collectAsStateWithLifecycle()
        weather?.takeIf { it.place != null }?.let { Face(label = degrees(it.temp), icon = weatherIcon(it.code, it.day), note = it.place) }
    },
    tool("Slate", "Pages that follow the PC", "dashboard", "rules"),
)

@Composable
fun Slate.liveFace(key: DeckKey): Face? = when (val action = key.action) {
    is KeyAction.Toggle -> {
        val board by store.board.collectAsStateWithLifecycle()
        val on = action in board.tools.on
        Face(on = on, note = if (on) "On" else "Off")
    }
    is KeyAction.Hold -> Face(note = "Hold to talk").takeIf { key.icon == "mic" }
    is KeyAction.Folder -> Face(note = "${action.keys.size} keys")
    is KeyAction.Steps -> Face(note = "${action.steps.size} steps")
    else -> null
}

fun Modifier.held(slate: Slate, keys: String, onDown: (Boolean) -> Unit) = pointerInput(keys) {
    val hold = { down: Boolean ->
        onDown(down)
        slate.link.send("input.hold") { put("keys", keys); put("down", down) }
    }
    awaitEachGesture {
        awaitFirstDown().consume()
        hold(true)
        val alive = slate.scope.launch {
            while (true) {
                delay(1_000)
                slate.link.send("input.alive")
            }
        }
        try {
            waitForUpOrCancellation()
        } finally {
            alive.cancel()
            hold(false)
        }
    }
}
