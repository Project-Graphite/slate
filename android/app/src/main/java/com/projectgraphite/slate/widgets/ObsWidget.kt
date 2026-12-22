package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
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
        if (!known.connected) return@Card Hint(known.why ?: "OBS is not connected")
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
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TextButton(
            if (obs.record.on) obs.record.time(now) else "Record",
            Modifier.weight(1f),
            "record",
            strong = obs.record.on,
        ) { slate.act("obs.record") }
        if (obs.record.on) GlyphButton(if (obs.record.paused) "play" else "pause", if (obs.record.paused) "Carry on recording" else "Pause recording", active = obs.record.paused) { slate.act("obs.pause") }
        HoldButton(if (obs.stream.on) "Hold to stop ${obs.stream.time(now)}" else "Hold to stream", Modifier.weight(1f), "send") { slate.act("obs.stream") { put("value", !obs.stream.on) } }
    }
    if (obs.stream.on) obs.stream.health()?.let { Line(it, style = Type.small, color = LocalPalette.current.muted) }
}

@Composable
private fun Replay(obs: Obs) {
    val slate = LocalSlate.current
    if (!obs.replay.there) return Line("Turn on the replay buffer in OBS under Settings, Output", style = Type.small, color = LocalPalette.current.muted)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (obs.replay.on) "Replay on" else "Start replay", Modifier.weight(1f), "refresh", strong = obs.replay.on) { slate.act("obs.replay") }
        TextButton("Save replay", Modifier.weight(1f), "download", enabled = obs.replay.on) { slate.act("obs.save") }
    }
}

@Composable
private fun Camera(obs: Obs) {
    val slate = LocalSlate.current
    if (!obs.camera.there) return Line("This OBS has no virtual camera", style = Type.small, color = LocalPalette.current.muted)
    TextButton(if (obs.camera.on) "Virtual camera on" else "Start virtual camera", Modifier.fillMaxWidth(), "camera", strong = obs.camera.on) { slate.act("obs.camera") }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Scenes(obs: Obs) {
    val slate = LocalSlate.current
    FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp), maxItemsInEachRow = 3) {
        obs.scenes.forEach { scene ->
            Choice(scene, obs.program == scene, Modifier.weight(1f), "Preview".takeIf { obs.studio && obs.preview == scene }) { slate.act("obs.scene") { put("name", scene) } }
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton(if (obs.studio) "Studio mode on" else "Studio mode off", Modifier.weight(1f), strong = obs.studio) { slate.act("obs.studio") }
        if (obs.studio) TextButton("Go live", Modifier.weight(1f), "next") { slate.act("obs.cut") }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Sources(obs: Obs) {
    val slate = LocalSlate.current
    FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp), maxItemsInEachRow = 2) {
        obs.sources.forEach { source ->
            Choice(source.name, source.on, Modifier.weight(1f), if (source.on) "Shown" else "Hidden") { slate.act("obs.source") { put("name", source.name) } }
        }
    }
}

@Composable
private fun Inputs(obs: Obs) {
    val slate = LocalSlate.current
    val levels by slate.link.topics.studio.obsLevels.value.collectAsStateWithLifecycle()
    obs.inputs.forEach { input ->
        Column {
            Line(input.name, style = Type.label)
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Slide(input.volume, input.muted, input.name, Modifier.weight(1f)) { value ->
                    slate.link.send("obs.volume") {
                        put("id", input.name)
                        put("value", value)
                    }
                }
                GlyphButton("volumeMute", if (input.muted) "Unmute ${input.name}" else "Mute ${input.name}", active = input.muted) { slate.act("obs.mute") { put("name", input.name) } }
            }
            Bar((levels?.get(input.name) ?: 0) / 100f, Modifier.fillMaxWidth().height(4.dp))
        }
    }
}

@Composable
private fun Transitions(obs: Obs) {
    val slate = LocalSlate.current
    obs.transitions.forEach { transition ->
        Choice(transition, obs.transition == transition, Modifier.fillMaxWidth(), obs.duration?.takeIf { obs.transition == transition }?.let { "$it ms" }) { slate.act("obs.transition") { put("name", transition) } }
    }
}
