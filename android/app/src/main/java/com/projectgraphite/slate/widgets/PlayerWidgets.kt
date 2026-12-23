package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Playable
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.RadioSheet
import com.projectgraphite.slate.ui.Slide
import com.projectgraphite.slate.ui.StationPicture
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put

@Composable
private fun time(player: Playable): String? {
    if (!player.playing) return null
    rememberTick(500)
    val now = LocalSlate.current.link.pcNow()
    return player.left(now)?.let(::runningTime) ?: player.since?.let { runningTime(now - it) }
}

@Composable
fun SoundboardWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val players by slate.link.topics.studio.players.value.collectAsStateWithLifecycle()
    val sounds = players?.sounds
    val (busy, expect) = expecting(sounds?.any { it.playing } == true)
    Card(
        title = "Soundboard",
        corner = if (busy) ({ GlyphButton("close", "Stop all sounds") { expect(false) { slate.perform("sound.stop") } } }) else null,
        cornerStays = true,
    ) {
        if (sounds == null) return@Card Hint("Waiting for the PC")
        if (sounds.isEmpty()) return@Card Hint("Add sounds in Slate on the PC, under Mods")
        LazyVerticalGrid(GridCells.Adaptive(96.dp), Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(sounds, key = { it.id }) { sound ->
                val (playing, toggling) = expecting(sound.playing)
                val toggle = rememberPress { toggling(!playing) { slate.perform("sound.toggle") { put("id", sound.id) } } }
                val ink = if (playing) palette.onInk else palette.ink
                Column(
                    Modifier.height(80.dp).clip(ControlShape).background(if (playing) palette.accent else palette.raised)
                        .clickable(onClick = toggle).padding(8.dp),
                    Arrangement.Center,
                    Alignment.CenterHorizontally,
                ) {
                    Glyph(sound.icon.ifEmpty { "music" }, tint = ink)
                    Line(sound.name, style = Type.label, color = ink)
                    time(sound)?.let { Line(it, style = Type.small, color = ink) }
                }
            }
        }
    }
}

@Composable
fun RadioWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val players by slate.link.topics.studio.players.value.collectAsStateWithLifecycle()
    val stations = players?.radios
    Card(title = "Radio", detail = RadioSheet()) {
        if (stations == null) return@Card Hint("Waiting for the PC")
        if (stations.isEmpty()) return@Card Hint("Open this widget to find a station")
        val playing = stations.firstOrNull { it.playing }
        val (on, stopping) = expecting(playing != null)
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(stations, key = { it.id }) { station ->
                    val (chosen, toggling) = expecting(station.playing)
                    val toggle = rememberPress { toggling(!chosen) { slate.perform("radio.toggle") { put("id", station.id) } } }
                    val ink = if (chosen) palette.onInk else palette.ink
                    Row(
                        Modifier.fillMaxWidth().clip(ControlShape).background(if (chosen) palette.accent else palette.raised)
                            .clickable(onClick = toggle).padding(10.dp),
                        Arrangement.spacedBy(10.dp),
                        Alignment.CenterVertically,
                    ) {
                        StationPicture(station)
                        Column(Modifier.weight(1f)) {
                            Line(station.name, style = Type.label, color = ink)
                            station.title?.let { Line(it, style = Type.small, color = ink) }
                        }
                        time(station)?.let { Line(it, style = Type.small, color = ink) }
                    }
                }
            }
            players?.ends?.let {
                rememberTick(1_000)
                Line("Stops in ${runningTime(it - slate.link.pcNow())}", style = Type.small, color = palette.muted)
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                GlyphButton("previous", "Previous station") { slate.act("radio.previous") }
                GlyphButton("close", "Stop the radio", enabled = on) { stopping(false) { slate.perform("radio.stop") } }
                GlyphButton("next", "Next station") { slate.act("radio.next") }
                if (playing != null) Slide(playing.volume, false, "Radio volume", Modifier.weight(1f)) { value ->
                    slate.link.send("radio.volume") {
                        put("id", playing.id)
                        put("value", value)
                    }
                }
            }
        }
    }
}
