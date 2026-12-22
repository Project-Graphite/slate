package com.projectgraphite.slate.widgets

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
    Card(
        title = "Soundboard",
        corner = if (sounds?.any { it.playing } == true) ({ GlyphButton("close", "Stop all sounds", size = 36.dp, glyph = 18.dp) { slate.act("sound.stop") } }) else null,
    ) {
        if (sounds == null) return@Card Hint("Waiting for the PC")
        if (sounds.isEmpty()) return@Card Hint("Add sounds in Slate on the PC")
        LazyVerticalGrid(GridCells.Adaptive(96.dp), Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(sounds, key = { it.id }) { sound ->
                val ink = if (sound.playing) palette.onInk else palette.ink
                Column(
                    Modifier.height(80.dp).clip(ControlShape).background(if (sound.playing) palette.accent else palette.raised)
                        .clickable { slate.act("sound.toggle") { put("id", sound.id) } }.padding(8.dp),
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
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(stations, key = { it.id }) { station ->
                    val ink = if (station.playing) palette.onInk else palette.ink
                    Row(
                        Modifier.fillMaxWidth().clip(ControlShape).background(if (station.playing) palette.accent else palette.raised)
                            .clickable { slate.act("radio.toggle") { put("id", station.id) } }.padding(10.dp),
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
                GlyphButton("close", "Stop the radio", enabled = playing != null) { slate.act("radio.stop") }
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
