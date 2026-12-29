package com.projectgraphite.slate.ui

import com.projectgraphite.slate.widgets.title
import com.projectgraphite.slate.widgets.modTile
import com.projectgraphite.slate.widgets.modKind
import com.projectgraphite.slate.widgets.found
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
import androidx.compose.ui.Alignment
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

@Composable
private fun MoreSettings(tile: String, kind: Kind) {
    val sheets = LocalSheets.current
    TextButton("Widget settings", Modifier.fillMaxWidth(), "edit") { sheets.open(TileSheet(tile, kind)) }
}

class PrayerSheet(private val id: String) : Sheet("Prayer times") {
    override val topics = listOf("prayers")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        PcAway()
        val prayers = pcData(slate.link.topics.pad.prayers) ?: return Line("Waiting for the PC", color = palette.muted)
        if (prayers.today.isEmpty()) Text("Enter a location below or select a weather location in Slate on the PC.", color = palette.muted)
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
        val set = { key: String, value: String -> slate.pad("prayer") { put(key, value) } }
        Heading("Method")
        Options(METHODS, METHODS.firstOrNull { it.first == prayers.method }, { it?.second.orEmpty() }) { chosen -> chosen?.let { set("method", it.first) } }
        Heading("Asr")
        Options(listOf("standard", "hanafi"), prayers.asr, { if (it == "hanafi") "Hanafi" else "Standard" }) { set("asr", it) }
        Heading("High latitudes")
        Options(listOf("angle", "midnight"), prayers.high, { if (it == "midnight") "Middle of the night" else "By angle" }) { set("high", it) }
        Heading("Prayer notifications")
        Options(listOf("off", "quiet", "sound"), prayers.notice, { if (it == "off") "Off" else if (it == "quiet") "Silent" else "With sound" }) { set("notice", it) }
        Heading("Custom location (overrides weather)")
        SavedText(prayers.typed, "30.04, 31.24, Home") { set("place", it) }
        MoreSettings(id, Kind.PRAYER)
    }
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
fun ColumnScope.StackContent(tile: Tile) {
    val store = LocalSlate.current.store
    val sheets = LocalSheets.current
    var adding by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val set = { children: List<Tile> -> store.changeTile(tile.id) { it.copy(stack = children) } }
    Heading("Widgets in stack")
    if (tile.stack.isEmpty()) Line("Nothing yet", color = LocalPalette.current.muted)
    tile.stack.forEachIndexed { index, child ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            val title = child.title()
            TextButton(child.name.ifEmpty { title }, Modifier.weight(1f), child.modKind()?.icon?.ifEmpty { null } ?: child.kind.icon) { sheets.open(TileSheet(child.id, child.kind)) }
            GlyphButton("arrowUp", "Move $title up", enabled = index > 0) { set(tile.stack.moved(index, -1)) }
            GlyphButton("arrowDown", "Move $title down", enabled = index < tile.stack.lastIndex) { set(tile.stack.moved(index, 1)) }
            GlyphButton("trash", "Delete $title") { store.changeUndoably { board -> board.changeTile(tile.id) { it.copy(stack = it.stack - child) } } }
        }
    }
    TextButton(if (adding) "Stop adding" else "Add a widget", Modifier.fillMaxWidth(), "plus", enabled = tile.stack.size < STACK_LIMIT) { adding = !adding }
    if (adding && tile.stack.size < STACK_LIMIT) Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextBox(query, "Search widgets", draft = false) { query = it }
        Kind.entries.filter { it != Kind.STACK && it != Kind.MOD && matches(query, it.title, it.about) }.forEach { kind ->
            Choice(kind.title, null, Modifier.fillMaxWidth(), kind.about) {
                set(tile.stack + Tile(kind = kind, x = 0, y = 0))
                adding = false
            }
        }
        val mods by LocalSlate.current.link.topics.mods.value.collectAsStateWithLifecycle()
        mods.found(query).forEach { (mod, widget) ->
            Choice(widget.name, null, Modifier.fillMaxWidth(), widget.about, widget.icon.ifEmpty { "sparkle" }) {
                set(tile.stack + modTile(mod.id, widget))
                adding = false
            }
        }
    }
    if (tile[STACK_ORDER] == "important") Text("Priority turns to calls, music, timers, events and low batteries", color = LocalPalette.current.muted, style = Type.small)
}
