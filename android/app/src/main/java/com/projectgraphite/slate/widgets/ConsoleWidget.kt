package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.CONSOLE_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ConsoleChannelSheet
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Fader
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import kotlinx.serialization.json.put

@Composable
fun ConsoleWidget(tile: Tile) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val console by slate.link.topics.studio.console.value.collectAsStateWithLifecycle()
    val levels = slate.link.topics.studio.consoleLevels.value.collectAsStateWithLifecycle()
    Card(title = console?.edition?.ifEmpty { null } ?: "Voicemeeter") {
        val known = console ?: return@Card Hint("Waiting for the PC")
        if (!known.installed) return@Card Hint("Voicemeeter is not installed on this PC")
        if (!known.running) return@Card Hint("Start Voicemeeter on the PC")
        val channels = when (tile[CONSOLE_SHOWS]) {
            "strips" -> known.strips
            "buses" -> known.buses
            else -> known.strips + known.buses
        }
        LazyRow(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            items(channels, key = { it.id }) { channel ->
                Column(Modifier.width(72.dp).fillMaxHeight(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
                    Line(
                        channel.name,
                        Modifier.fillMaxWidth().clip(ControlShape).clickable(onClickLabel = "Open ${channel.name}") { sheets.open(ConsoleChannelSheet(channel.id, channel.name)) }.padding(vertical = 8.dp),
                        Type.label,
                    )
                    val (muted, expect) = expecting(channel.muted)
                    Fader(channel.volume, muted, channel.name, Modifier.weight(1f), { levels.value?.get(channel.id) ?: 0 }) { value ->
                        slate.link.send("console.volume") {
                            put("id", channel.id)
                            put("value", value)
                        }
                    }
                    GlyphButton("volumeMute", if (muted) "Unmute ${channel.name}" else "Mute ${channel.name}", active = muted) {
                        expect(!muted) { slate.perform("console.toggle") { put("id", channel.id) } }
                    }
                }
            }
        }
    }
}
