package com.projectgraphite.slate.widgets

import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.LaunchedEffect
import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Capture
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.Stagehand
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.discordChoices
import com.projectgraphite.slate.tools.attempt
import com.projectgraphite.slate.tools.request
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

data class Face(
    val on: Boolean = false,
    val label: String? = null,
    val icon: String? = null,
    val note: String? = null,
    val since: Long? = null,
    val tap: KeyAction? = null,
)

class Ready(
    val group: String,
    val label: String,
    val icon: String,
    val action: KeyAction,
    val held: KeyAction? = null,
    val careful: Boolean = false,
    val sheet: Sheet? = null,
    val topics: Topics.() -> List<Topic<*>> = { emptyList() },
    val face: (@Composable Slate.() -> Face?)? = null,
)

fun does(act: String, vararg with: Pair<String, JsonPrimitive>) = KeyAction.Do(act, JsonObject(with.toMap()))

fun readyFor(action: KeyAction): Ready? = catalogue.firstOrNull { it.action == action } ?: (action as? KeyAction.Do)?.let { soundReady(it) ?: routineReady(it) ?: studioReady(it) } ?: chosenDiscordKey(action) ?: houseReady(action) ?: chosenWorkflowKey(action)

private fun musicKey(label: String, icon: String, what: String) = Ready("Music", label, icon, KeyAction.Media(what), topics = { listOf(media) })

private val musicKeys = listOf(
    Ready("Music", "Play", "play", KeyAction.Media("toggle"), topics = { listOf(media) }) {
        val media by link.topics.media.value.collectAsStateWithLifecycle()
        if (media?.playing == true) Face(label = "Pause", icon = "pause") else null
    },
    musicKey("Next", "next", "next"),
    musicKey("Previous", "previous", "previous"),
)

private fun sonarMute(label: String, icon: String, channel: String) = Ready("Sound", label, icon, KeyAction.SonarMute(channel), topics = { listOf(sonar) }) {
    val sonar by link.topics.sonar.value.collectAsStateWithLifecycle()
    if (sonar?.channels?.any { it.id == channel && it.muted } == true) Face(on = true, note = "Muted") else null
}

private fun windowsMute(label: String, icon: String, side: String) = Ready("Sound", label, icon, KeyAction.WindowsMute(side), topics = { listOf(sound) }) {
    val sound by link.topics.sound.value.collectAsStateWithLifecycle()
    if ((if (side == "input") sound?.input else sound?.output)?.muted == true) Face(on = true, note = "Muted") else null
}

private fun sonarSwap(label: String, icon: String, side: String) = Ready("Sound", label, icon, KeyAction.SonarSwap(side), topics = { listOf(sonar) }) {
    val sonar by link.topics.sonar.value.collectAsStateWithLifecycle()
    val device = sonar?.routes?.get(if (side == "mic") "mic" else "game")
    val devices = sonar?.let { if (side == "mic") it.inputs else it.outputs }.orEmpty()
    devices.firstOrNull { it.id == device }?.let { current ->
        Face(note = if (devices.any { !it.excluded && it.id != current.id }) current.name else "No other allowed in Sonar")
    }
}

private val soundKeys = listOf(
    windowsMute("Mute the PC", "volumeMute", "output"),
    windowsMute("Mute the microphone", "mic", "input"),
    sonarSwap("Swap Sonar output", "speaker", "output"),
    sonarSwap("Swap Sonar microphone", "refresh", "mic"),
    sonarMute("Mute Sonar master", "volumeMute", "master"),
    sonarMute("Mute Sonar game", "game", "game"),
    sonarMute("Mute Sonar chat", "message", "chat"),
    sonarMute("Mute Sonar media", "music", "media"),
    sonarMute("Mute Sonar aux", "sparkle", "aux"),
    sonarMute("Mute Sonar microphone", "mic", "mic"),
)

private fun captureKey(label: String, icon: String, action: KeyAction, held: KeyAction? = null, face: (Capture) -> Face?) =
    Ready("Recording", label, icon, action, held, topics = { listOf(capture) }) {
        val capture by link.topics.capture.value.collectAsStateWithLifecycle()
        capture?.let { state ->
            val gameBar = state.by == "gamebar"
            if (!state.running) return@let Face(note = if (gameBar) "Game Bar is off" else "NVIDIA app is closed")
            val shown = face(state)
            if (gameBar) (shown ?: Face()).copy(note = "Game Bar") else shown
        }
    }

private val captureKeys = listOf(
    captureKey("Record", "record", does("capture.record")) { if (it.recording) Face(on = true, label = "Recording", since = it.since) else null },
    captureKey("Save clip", "download", does("capture.clip"), held = does("capture.replay")) {
        if (it.replay) Face(note = "Last ${it.seconds} s") else Face(label = "Turn clips on", icon = "power", tap = does("capture.replay", "value" to JsonPrimitive(true)))
    },
    captureKey("Instant replay", "refresh", does("capture.replay")) { Face(on = it.replay, note = if (it.replay) "On, ${it.seconds} s" else "Off") },
    captureKey("Screenshot", "image", does("capture.screenshot")) { null },
    captureKey("Performance overlay", "dashboard", does("capture.stats")) { Face(on = it.stats) },
)

private val pcKeys = listOf(
    Ready("PC", "Lock", "lock", KeyAction.System("lock"), topics = { listOf(pc) }) {
        val pc by link.topics.pc.value.collectAsStateWithLifecycle()
        if (pc?.locked == true) Face(on = true, note = "Locked") else null
    },
    Ready("PC", "Turn the displays off", "monitor", KeyAction.System("displays-off")),
    Ready("PC", "Sleep", "moon", KeyAction.System("sleep"), careful = true),
    Ready("PC", "Hibernate", "moon", KeyAction.System("hibernate"), careful = true),
    Ready("PC", "Restart", "refresh", KeyAction.System("restart"), careful = true),
    Ready("PC", "Shut down", "power", KeyAction.System("shutdown"), careful = true),
    Ready("PC", "Cancel the shutdown", "close", KeyAction.System("stay")),
)

private fun stagehandKey(label: String, icon: String, name: String, face: (Stagehand) -> Face?) = Ready("Stagehand", label, icon, does("stagehand.$name"), topics = { listOf(stagehand) }) {
    val stagehand by link.topics.stagehand.value.collectAsStateWithLifecycle()
    stagehand?.let(face)
}

val stagehandKeys = listOf(
    stagehandKey("Lights", "sun", "lights") { Face(on = it.lights, note = if (it.lights) "On" else "Off") },
    stagehandKey("Screens", "monitor", "screens") { Face(on = it.screens, note = if (it.screens) "On" else "Off") },
    stagehandKey("Everything off", "power", "everything") { if (it.everythingOff) Face(on = true, label = "Wake everything", note = "Everything is off") else null },
)

fun appThere(action: KeyAction, agents: Agents?, lattice: Lattice?) = when (action.request()?.act) {
    "agents.snooze", "agents.clear" -> agents?.running == true
    "agents.new" -> lattice?.running == true
    else -> true
}

suspend inline fun <reified T> Slate.offered(action: String): List<T> = try {
    wire.decodeFromJsonElement(link.act(action))
} catch (_: ActionFailed) {
    emptyList()
}

private val listed = mutableStateMapOf<String, Pair<Long, List<Any>>>()

@Composable
fun <T : Any> kept(name: String, every: Long, ask: suspend Slate.() -> List<T>): List<T> {
    val slate = LocalSlate.current
    LaunchedEffect(name) {
        if (listed[name]?.let { it.second.isNotEmpty() && SystemClock.elapsedRealtime() - it.first < every } != true) listed[name] = SystemClock.elapsedRealtime() to slate.ask()
    }
    @Suppress("UNCHECKED_CAST")
    return listed[name]?.second.orEmpty() as List<T>
}

@Composable
fun offeredKeys(every: Long = 0): List<Ready> {
    val topics = LocalSlate.current.link.topics
    Watching(3_000) { listOf(stagehand, agents, lattice) }
    val off by topics.off.value.collectAsStateWithLifecycle()
    val stagehand by topics.stagehand.value.collectAsStateWithLifecycle()
    val asked = kept("discord", every) { discordChoices() } + kept("house", every) { houseChoices() }
    val ready = (if (stagehand == null) catalogue - stagehandKeys else catalogue) + routineChoices(every) + soundChoices(every) + studioChoices(every) + playlistKeys(every) + workflowKeys(every) + asked
    val pc by topics.pc.value.collectAsStateWithLifecycle()
    val agents by topics.agents.value.collectAsStateWithLifecycle()
    val lattice by topics.lattice.value.collectAsStateWithLifecycle()
    return ready.filter { topics.offers(it, off) && appThere(it.action, agents, lattice) && (it.action != KeyAction.System("hibernate") || "hibernate" in pc?.abilities.orEmpty()) }
}

val catalogue by lazy {
    captureKeys + musicKeys + playerKeys + soundKeys + mixingKeys + discordKeys + pcKeys + systemKeys + calendarKeys + batteryKeys + agentKeys + handsKeys + windowsKeys + dockerKeys + githubKeys + monitorsKeys + networkKeys + privacyKeys + clipboardKeys + gamesKeys +
        houseKeys + studioKeys + libraryKeys + webKeys + peopleKeys + assistantsKeys + routinesKeys + bridgeKeys + deskKeys + stagehandKeys
}

fun Slate.run(action: KeyAction, goTo: (String) -> Unit) {
    val request = action.request()
    if (request != null) act(request.act) { request.with.forEach(::put) }
    else scope.launch {
        val failure = attempt(action, goTo)
        if (failure != null) notify(failure, false)
        else if (action is KeyAction.Steps) notify("All ${action.steps.size} steps are done", true)
    }
}
