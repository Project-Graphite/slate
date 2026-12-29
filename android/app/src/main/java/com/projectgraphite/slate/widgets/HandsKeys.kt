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
import com.projectgraphite.slate.board.OPEN_EXTRA_SCREEN
import com.projectgraphite.slate.library.Extra
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.library.commanded
import com.projectgraphite.slate.tools.isOn
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.ui.clocks
import com.projectgraphite.slate.ui.pcData
import com.projectgraphite.slate.ui.rememberPcNow
import com.projectgraphite.slate.ui.alarmTime
import com.projectgraphite.slate.ui.ownsHold
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private fun tool(group: String, label: String, icon: String, what: String, face: (@Composable Slate.() -> Face?)? = null) =
    Ready(group, label, icon, KeyAction.Tool(what), face = face)

private fun timeKey(label: String, icon: String, what: String, face: @Composable Slate.() -> Face?) =
    Ready("Time", label, icon, KeyAction.Tool(what), topics = { listOf(pad.timers) }, face = face)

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
    tool("Input", "Number pad", "keypad", "numbers"),
    Ready("Input", "Couch remote", "couch", KeyAction.Tool("couch"), topics = { listOf(film) }) {
        pcData(link.topics.film)?.takeIf { it.full }?.let { Face(on = true, note = it.app) }
    },
    Ready("Input", "Extra screen", "monitor", OPEN_EXTRA_SCREEN) { Face(on = extraScreen.state.collectAsStateWithLifecycle().value is Extra.On) },
    Ready("PC", "Power", "power", KeyAction.Tool("power"), topics = { listOf(power) }) {
        rememberPlan()?.let { Face(on = true, label = it.words(), note = left(it)) }
    },
    powerKey("Sleep in 30 min", "moon", "sleep", 1_800, careful = false),
    powerKey("Sleep in 1 hour", "moon", "sleep", 3_600, careful = false),
    powerKey("Sign out", "lock", "signout", 10, careful = true),
    tool("Time", "Timers", "bell", "timers"),
    timeKey("Focus", "focus", "pomodoro.toggle") {
        val session = clocks()?.pomodoro ?: return@timeKey null
        if (session.idle) null else Face(on = session.running, label = session.title, note = session.reading(rememberPcNow(1_000)), live = session.running)
    },
    timeKey("Stopwatch", "timer", "stopwatch.toggle") {
        val watch = clocks()?.stopwatch ?: return@timeKey null
        if (watch.running) Face(on = true, note = span(watch.total(rememberPcNow(1_000))), live = true)
        else if (watch.before > 0) Face(note = span(watch.before)) else null
    },
    timeKey("Alarms", "bell", "alarms") {
        clocks()?.alarms?.filter { it.on }?.minByOrNull { it.at }?.let { Face(note = alarmTime(it)) }
    },
    Ready("Sky", "Weather", "partCloud", KeyAction.Tool("weather"), topics = { listOf(weather) }) {
        val weather by link.topics.weather.value.collectAsStateWithLifecycle()
        weather?.takeIf { it.place != null }?.let { Face(label = degrees(it.temp), icon = weatherIcon(it.code, it.day), note = it.place) }
    },
    tool("Slate", "Rules", "dashboard", "rules"),
    Ready("Slate", "Voice command", "mic", KeyAction.Tool("voice"), topics = { listOf(voice.state) }) {
        val hearing by voice.hearing.collectAsStateWithLifecycle()
        Face(on = hearing.commanded is Hearing.Listening, live = hearing.commanded is Hearing.Listening)
    },
    tool("Slate", "Screen off", "screenOff", "dark"),
    tool("Slate", "Always-on display", "clock", "rest"),
    tool("Slate", "Night light", "eye", "warm") { Face(on = store.board.collectAsStateWithLifecycle().value.preferences.warm) },
)

@Composable
fun Slate.liveFace(key: DeckKey): Face? = when (val action = key.action) {
    is KeyAction.Toggle -> {
        pcData(link.topics.pad.keys)
        val on = isOn(action)
        Face(on = on, note = if (on) "On" else "Off")
    }
    is KeyAction.Hold -> Face(note = "Hold to talk").takeIf { key.icon == "mic" }
    is KeyAction.Folder -> Face(note = if (action.keys.size == 1) "1 key" else "${action.keys.size} keys")
    is KeyAction.Steps -> Face(note = if (action.steps.size == 1) "1 step" else "${action.steps.size} steps")
    is KeyAction.Do -> {
        val personal by link.topics.personal.value.collectAsStateWithLifecycle()
        personal?.keys?.firstOrNull { it.act == action.act }?.face(key.label)
    }
    else -> null
}

@Composable
fun Modifier.held(slate: Slate, keys: String, onDown: (Boolean) -> Unit) = ownsHold().pointerInput(keys) {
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
