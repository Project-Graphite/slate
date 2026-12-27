package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.Mend
import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.OBS_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.Obs
import com.projectgraphite.slate.link.ObsRun
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.MuteButton
import com.projectgraphite.slate.ui.ObsSheet
import com.projectgraphite.slate.ui.Slide
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put
import java.util.Locale

@Composable
fun ObsWidget(tile: Tile) {
    val slate = LocalSlate.current
    val obs by slate.link.topics.studio.obs.value.collectAsStateWithLifecycle()
    Card(title = "OBS Studio", detail = ObsSheet()) {
        val known = obs ?: return@Card Hint("Waiting for the PC")
        if (!known.connected) return@Card Mend(known.why ?: "OBS is not connected", known.fix)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            ObsParts(known, tile[OBS_SHOWS])
        }
    }
}

@Composable
fun ObsParts(obs: Obs, shows: String) {
    fun wanted(part: String) = shows == "all" || shows == part
    if (wanted("record")) Running(obs)
    if (wanted("replay")) Replay(obs)
    if (wanted("camera")) Camera(obs)
    if (wanted("scenes")) Scenes(obs)
    if (wanted("sources")) Sources(obs)
    if (wanted("sound")) Inputs(obs)
    if (shows == "transition") Transitions(obs)
    when {
        shows == "sources" && obs.sources.isEmpty() -> "This scene has no sources"
        shows == "sound" && obs.inputs.isEmpty() -> "OBS has no sound sources"
        shows == "transition" && obs.transitions.isEmpty() -> "OBS has no transitions"
        else -> null
    }?.let { Line(it, style = Type.small, color = LocalPalette.current.muted) }
}

fun ObsRun.time(now: Long): String = runningTime(since?.let { now - it } ?: ms)

fun ObsRun.health(): String? {
    val lost = if (total == null || total == 0L) null else String.format(Locale.ROOT, "%.1f%% dropped", (dropped ?: 0) * 100.0 / total)
    return listOfNotNull("Reconnecting".takeIf { reconnecting == true }, kbps?.takeIf { it > 0 }?.let { "$it kbps" }, lost).joinToString(", ").ifEmpty { null }
}

@Composable
private fun Running(obs: Obs) {
    val slate = LocalSlate.current
    if (obs.record.on || obs.stream.on) rememberTick(1_000)
    val now = slate.link.pcNow()
    val (recording, record) = expecting(obs.record.on)
    val (paused, pause) = expecting(obs.record.paused)
    val (live, stream) = expecting(obs.stream.on)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TextButton(
            if (recording) obs.record.time(now) else "Record",
            Modifier.weight(1f),
            "record",
            strong = recording,
        ) { record(!recording) { slate.perform("obs.record") } }
        if (recording) GlyphButton(if (paused) "play" else "pause", if (paused) "Carry on recording" else "Pause recording", active = paused) { pause(!paused) { slate.perform("obs.pause") } }
        HoldButton(if (live) "Hold to stop ${obs.stream.time(now)}" else "Hold to stream", Modifier.weight(1f), "send") { stream(!live) { slate.perform("obs.stream") { put("value", !live) } } }
    }
    if (obs.stream.on) obs.stream.health()?.let { Line(it, style = Type.small, color = LocalPalette.current.muted) }
}

@Composable
private fun Replay(obs: Obs) {
    val slate = LocalSlate.current
    if (!obs.replay.there) return Line("Turn on the replay buffer in OBS under Settings, Output", style = Type.small, color = LocalPalette.current.muted)
    val (on, expect) = expecting(obs.replay.on)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (on) "Replay on" else "Start replay", Modifier.weight(1f), "refresh", strong = on) { expect(!on) { slate.perform("obs.replay") } }
        TextButton("Save replay", Modifier.weight(1f), "download", enabled = on) { slate.act("obs.save") }
    }
}

@Composable
private fun Camera(obs: Obs) {
    val slate = LocalSlate.current
    if (!obs.camera.there) return Line("This OBS has no virtual camera", style = Type.small, color = LocalPalette.current.muted)
    val (on, expect) = expecting(obs.camera.on)
    TextButton(if (on) "Virtual camera on" else "Start virtual camera", Modifier.fillMaxWidth(), "camera", strong = on) { expect(!on) { slate.perform("obs.camera") } }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Scenes(obs: Obs) {
    val slate = LocalSlate.current
    val (picked, pick) = expecting((if (obs.studio) obs.preview else obs.program).orEmpty())
    val (studio, expect) = expecting(obs.studio)
    FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp), maxItemsInEachRow = 3) {
        obs.scenes.forEach { scene ->
            Choice(scene, (if (obs.studio) obs.program else picked) == scene, Modifier.weight(1f), "Preview".takeIf { obs.studio && picked == scene }) { pick(scene) { slate.perform("obs.scene") { put("name", scene) } } }
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (studio) "Studio mode on" else "Studio mode off", Modifier.weight(1f), strong = studio) { expect(!studio) { slate.perform("obs.studio") } }
        if (obs.studio) TextButton("Go live", Modifier.weight(1f), "next") { slate.act("obs.cut") }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Sources(obs: Obs) {
    val slate = LocalSlate.current
    FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp), maxItemsInEachRow = 2) {
        obs.sources.forEach { source ->
            val (on, expect) = expecting(source.on, source.name)
            Choice(source.name, on, Modifier.weight(1f), if (on) "Shown" else "Hidden") { expect(!on) { slate.perform("obs.source") { put("name", source.name) } } }
        }
    }
}

@Composable
private fun Inputs(obs: Obs) {
    val slate = LocalSlate.current
    val levels = slate.link.topics.studio.obsLevels.value.collectAsStateWithLifecycle()
    obs.inputs.forEach { input ->
        key(input.name) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.Bottom) {
                val (muted, expect) = expecting(input.muted, input.name)
                val peak = { levels.value?.let { ((it[input.name] ?: 0) * 100 / input.volume.coerceAtLeast(1)).coerceAtMost(100) } }
                Slide(input.volume, muted, input.name, Modifier.weight(1f), label = input.name, reading = Int::toString, peak = peak) { value ->
                    slate.link.send("obs.volume") {
                        put("id", input.name)
                        put("value", value)
                    }
                }
                MuteButton(input.name, muted) { expect(!muted) { slate.perform("obs.mute") { put("name", input.name) } } }
            }
        }
    }
}

@Composable
private fun Transitions(obs: Obs) {
    val slate = LocalSlate.current
    val (chosen, expect) = expecting(obs.transition.orEmpty())
    obs.transitions.forEach { transition ->
        Choice(transition, chosen == transition, Modifier.fillMaxWidth(), obs.duration?.takeIf { chosen == transition }?.let { "$it ms" }) { expect(transition) { slate.perform("obs.transition") { put("name", transition) } } }
    }
}
