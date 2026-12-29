package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.title
import com.projectgraphite.slate.widgets.modKind
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.STACK_LIMIT
import com.projectgraphite.slate.board.STACK_ORDER
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import kotlinx.serialization.json.put
import com.projectgraphite.slate.tools.moved
import com.projectgraphite.slate.widgets.clockTime

class PrayerSheet : Sheet("Prayer times") {
    override val kind = Kind.PRAYER
    override val topics = listOf("prayers")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        PcAway()
        val prayers = pcData(slate.link.topics.pad.prayers) ?: return Line("Waiting for the PC", color = palette.muted)
        if (prayers.today.isEmpty()) Text("No location is set.", color = palette.muted)
        else {
            listOf(prayers.today to "Today", prayers.tomorrow to "Tomorrow").forEach { (times, title) ->
                Heading(title)
                times.forEach { prayer ->
                    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                        Line(prayer.name)
                        Line(clockTime(prayer.at), style = Type.strong)
                    }
                }
            }
            if (prayers.estimated) Text("Estimated from latitude", style = Type.small, color = palette.muted)
            Line(
                if (prayers.typed.isNotBlank()) "Custom location: ${prayers.place.orEmpty()}" else "Weather location: ${prayers.place.orEmpty()}",
                style = Type.small,
                color = palette.muted,
            )
        }
    }
}

@Composable
fun PrayerSettings() {
    val slate = LocalSlate.current
    val prayers = pcData(slate.link.topics.pad.prayers) ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
    val set = { key: String, value: String -> slate.pad("prayer") { put(key, value) } }
    PcAway()
    Titled("Method") { Picks(METHODS, prayers.method) { set("method", it) } }
    Titled("Asr") { Picks(listOf("standard" to "Standard", "hanafi" to "Hanafi"), prayers.asr) { set("asr", it) } }
    Titled("High latitudes") { Picks(listOf("angle" to "By angle", "midnight" to "Middle of the night"), prayers.high) { set("high", it) } }
    Titled("Notifications") { Picks(listOf("off" to "Off", "quiet" to "Silent", "sound" to "With sound"), prayers.notice) { set("notice", it) } }
    Titled("Location", if (prayers.typed.isBlank()) prayers.place.orEmpty() else "") { SavedText(prayers.typed, "30.04, 31.24, Home") { set("place", it) } }
}
private val METHODS = listOf("mwl" to "Muslim World League", "isna" to "ISNA", "egypt" to "Egyptian General Authority", "makkah" to "Umm al-Qura", "diyanet" to "Diyanet", "karachi" to "Karachi")

class ComputersSheet : Sheet("Computers") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state by slate.link.state.collectAsStateWithLifecycle()
        var changes by remember { mutableStateOf(0) }
        val paired = remember(state, changes) { slate.link.trust.paired() }
        var follow by remember { mutableStateOf(slate.link.trust.follow) }
        paired.all.forEach { pc ->
            val active = pc.fingerprint == paired.current?.fingerprint
            Choice(pc.name, active, Modifier.fillMaxWidth(), if (active) "In use" else "Tap to switch") {
                if (!active) {
                    slate.link.switchTo(pc.fingerprint)
                    changes++
                }
            }
            HoldButton("Hold to forget ${pc.name}", Modifier.fillMaxWidth(), "trash") {
                slate.link.forget(pc.fingerprint)
                changes++
            }
        }
        Heading("Which PC to use")
        Options(listOf(false, true), follow, { if (it) "First to respond" else "Manual" }) {
            slate.link.trust.follow = it
            follow = it
        }
        TextButton("Pair another PC", Modifier.fillMaxWidth(), "plus") {
            sheets.close()
            slate.link.addAnother(true)
        }
    }
}

@Composable
fun StackContent(tile: Tile) {
    val store = LocalSlate.current.store
    val sheets = LocalSheets.current
    val set = { children: List<Tile> -> store.changeTile(tile.id) { it.copy(stack = children) } }
    Titled("Widgets in stack") {
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            tile.stack.forEachIndexed { index, child ->
                val title = child.name.ifEmpty { child.title() }
                SettingRow(title, child.modKind()?.icon?.ifEmpty { null } ?: child.kind.icon, { sheets.open(TileSheet(child.id, child.kind)) }) {
                    GlyphButton("arrowUp", "Move $title up", enabled = index > 0) { set(tile.stack.moved(index, -1)) }
                    GlyphButton("arrowDown", "Move $title down", enabled = index < tile.stack.lastIndex) { set(tile.stack.moved(index, 1)) }
                    GlyphButton("trash", "Delete $title") { store.changeUndoably { it.without(child.id) } }
                }
            }
            TextButton("Add a widget", Modifier.fillMaxWidth(), "plus", enabled = tile.stack.size < STACK_LIMIT) {
                store.board.value.pages.first { tile in it.tiles }.let { sheets.open(AddTileSheet(it.id, tile.id)) }
            }
        }
    }
    if (tile[STACK_ORDER] == "important") Text("Priority turns to calls, music, timers, events and low batteries", color = LocalPalette.current.muted, style = Type.small)
}
