package com.projectgraphite.slate.tools

import java.time.LocalDate
import com.projectgraphite.slate.ui.ComputersSheet
import com.projectgraphite.slate.ui.AppsSheet
import com.projectgraphite.slate.ui.FocusSheet
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.WATER_GLASS
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.widgets.speak
import com.projectgraphite.slate.widgets.listen
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.ui.FolderSheet
import com.projectgraphite.slate.ui.toolSheet
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.readyFor
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonPrimitive

fun KeyAction.request(): KeyAction.Do? = when (this) {
    is KeyAction.App -> does("open", "app" to JsonPrimitive(id))
    is KeyAction.Link -> does("link", "url" to JsonPrimitive(url))
    is KeyAction.Hotkey -> does("keys", "keys" to JsonPrimitive(keys))
    is KeyAction.System -> does("system", "what" to JsonPrimitive(what))
    is KeyAction.Media -> does("media.$what")
    is KeyAction.Command -> does("command", "name" to JsonPrimitive(name))
    is KeyAction.SonarMute -> does("sonar.mute", "channel" to JsonPrimitive(channel))
    is KeyAction.SonarSwap -> does("sonar.swap", "channel" to JsonPrimitive(side))
    is KeyAction.WindowsMute -> does("audio.mute", "side" to JsonPrimitive(side))
    is KeyAction.Text -> does("input.text", "text" to JsonPrimitive(text))
    is KeyAction.Hold -> does("input.press", "keys" to JsonPrimitive(keys))
    is KeyAction.Do -> this
    is KeyAction.Page, is KeyAction.Steps, is KeyAction.Toggle, is KeyAction.Folder, is KeyAction.Tool -> null
}

fun KeyAction.words(): String = readyFor(this)?.label ?: when (this) {
    is KeyAction.App -> "Open an app"
    is KeyAction.Link -> "Open $url"
    is KeyAction.Hotkey -> "Press $keys"
    is KeyAction.System -> "PC: $what"
    is KeyAction.Command -> "Run $name"
    is KeyAction.Text -> "Type “${text.take(24)}”"
    is KeyAction.Hold -> "Hold $keys"
    is KeyAction.Page -> "Show a page"
    is KeyAction.Steps -> "${steps.size} steps"
    is KeyAction.Toggle -> "On and off"
    is KeyAction.Folder -> "${keys.size} keys"
    else -> "Action"
}

suspend fun Slate.attempt(action: KeyAction, goTo: (String) -> Unit): String? {
    readyFor(action)?.sheet?.let {
        sheets.open(it)
        return null
    }
    val request = action.request()
    if (request != null) return try {
        link.act(request.act) { request.with.forEach(::put) }
        null
    } catch (error: ActionFailed) {
        error.message.orEmpty()
    }
    when (action) {
        is KeyAction.Page -> {
            if (sheets.stack.lastOrNull() is FolderSheet) sheets.close()
            goTo(action.page)
        }
        is KeyAction.Folder -> sheets.open(FolderSheet(action.keys))
        is KeyAction.Tool -> use(action.what)
        is KeyAction.Toggle -> {
            val on = action in store.board.value.tools.on
            val next = if (on) action.off else action.on
            val told = next.request()
            if (told == null || readyFor(next)?.sheet != null) attempt(next, goTo)?.let { return it }
            else if (!perform(told.act) { told.with.forEach(::put) }) return null
            change { it.copy(on = if (on) it.on - action else it.on + action) }
        }
        is KeyAction.Steps -> action.steps.forEachIndexed { index, step ->
            delay(step.wait.toLong())
            attempt(step.action, goTo)?.let { return "Step ${index + 1} of ${action.steps.size}, ${step.action.words()}, failed. $it" }
        }
        else -> Unit
    }
    return null
}

fun Slate.change(edit: (Tools) -> Tools) = store.change { it.copy(tools = edit(it.tools)) }

private fun Slate.use(what: String) {
    val now = System.currentTimeMillis()
    when (what) {
        "pomodoro.toggle" -> change { it.copy(pomodoro = if (it.pomodoro.running) it.pomodoro.halt(now) else it.pomodoro.start(now)) }
        "stopwatch.toggle" -> change { it.copy(stopwatch = if (it.stopwatch.running) it.stopwatch.stop(now) else it.stopwatch.start(now)) }
        "water.add" -> {
            val glass = store.board.value.tiles.firstOrNull { it.kind == Kind.WATER }?.get(WATER_GLASS)?.toInt() ?: WATER_GLASS.choices.first().first.toInt()
            change { it.copy(desk = it.desk.drink(glass, LocalDate.now().toEpochDay(), now)) }
        }
        "listen" -> if (tabletSound.listening.value) tabletSound.stopListening() else tabletSound.listen(firstTile(Kind.LISTEN))
        "microphone" -> when {
            tabletSound.speaking.value -> tabletSound.stopSpeaking()
            mayRecord() -> tabletSound.speak(firstTile(Kind.TABLET_MIC))
            else -> notify("Slate may not use the microphone yet. Start it once from the Device microphone tile", false)
        }
        "microphone.mute" -> if (tabletSound.speaking.value) tabletSound.mute(!tabletSound.muted.value) else notify("The device microphone is off", false)
        "focus" -> sheets.open(FocusSheet())
        "apps" -> sheets.open(AppsSheet(null, store.board.value.preferences.colour))
        "computers" -> sheets.open(ComputersSheet())
        else -> sheets.open(toolSheet(what))
    }
}

private fun Slate.firstTile(kind: Kind) = store.board.value.tiles.firstOrNull { it.kind == kind } ?: Tile(kind = kind, x = 0, y = 0)

fun <T> List<T>.moved(index: Int, by: Int) = toMutableList().apply { add(index + by, removeAt(index)) }
