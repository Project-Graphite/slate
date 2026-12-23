package com.projectgraphite.slate.ui

import android.content.Intent
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.customised
import com.projectgraphite.slate.board.defaultKeySet
import com.projectgraphite.slate.board.keySetOf
import com.projectgraphite.slate.board.keySets
import com.projectgraphite.slate.board.keysOf
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.mayListen
import com.projectgraphite.slate.widgets.KeyIcon
import com.projectgraphite.slate.widgets.NOTICES_OFF
import com.projectgraphite.slate.widgets.NoticeRow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.delay
import kotlinx.serialization.json.put

class PcNoticesSheet : Sheet("PC notifications") {
    override val topics = listOf("notices")
    private var open by mutableStateOf<Long?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val known by slate.link.topics.bridge.notices.value.collectAsStateWithLifecycle()
        val notices = known ?: return Text("Waiting for the PC", color = palette.muted)
        if (!notices.on) return Text(NOTICES_OFF, color = palette.muted)
        notices.why?.let { return Text(it, color = palette.muted) }
        if (notices.items.isEmpty()) Text("No notifications on the PC", color = palette.muted)
        else HoldButton("Hold to clear all", Modifier.fillMaxWidth(), "trash") { slate.act("notices.clear") }
        notices.items.forEach { notice ->
            val chosen = open == notice.id
            NoticeRow(notice, true, if (chosen) 40 else 2) { open = notice.id.takeUnless { chosen } }
            if (chosen) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                TextButton("Open on the PC", Modifier.weight(1f), "windows") { slate.act("notices.open") { put("id", notice.id) } }
                TextButton("Hide ${notice.app}", Modifier.weight(1f), "close") { slate.act("notices.mute") { put("app", notice.app) } }
            }
        }
        if (notices.skipped.isNotEmpty()) {
            Heading("Hidden apps")
            notices.skipped.forEach { app ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Line(app, Modifier.weight(1f))
                    TextButton("Show again") { slate.act("notices.unmute") { put("app", app) } }
                }
            }
        }
    }
}

class AppKeysSheet(private val tile: String) : Sheet("Keys for each app") {
    private var chosen by mutableStateOf<String?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val store = slate.store
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val board by store.board.collectAsStateWithLifecycle()
        val own = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tile } }?.keys ?: return
        Watching(1_000) { listOf(front) }
        val front by slate.link.topics.front.value.collectAsStateWithLifecycle()
        val program = front?.program.orEmpty().lowercase()
        val names = (listOf(defaultKeySet) + keySets).associate { it.id to it.name } + own.map(DeckKey::set).distinct().filter { set -> set.isNotEmpty() && keySets.none { it.id == set } }.associateWith { it }
        val set = chosen ?: keySetOf(program, own)
        Options(names.keys.toList(), set, { names[it] ?: it }) { chosen = it }
        if (program.isNotEmpty() && keySetOf(program, own).isEmpty()) TextButton("Make keys for $program", Modifier.fillMaxWidth(), "plus") {
            store.changeTile(tile) { it.copy(keys = customised(it.keys, program)) }
            chosen = program
        }
        val keys = keysOf(set, own)
        val changed = own.any { it.set == set }
        val edit = { index: Int? ->
            store.changeTile(tile) { it.copy(keys = customised(it.keys, set)) }
            val mine = store.board.value.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tile } }?.keys.orEmpty().filter { it.set == set }
            sheets.open(KeySheet(tile, index?.let(mine::getOrNull), set))
        }
        TextButton("Add a key", Modifier.fillMaxWidth(), "plus") { edit(null) }
        keys.forEachIndexed { index, key ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                KeyIcon(key, 24.dp, false, palette.ink)
                val slot = if (key.dial.isEmpty()) "" else " (dial ${key.dial})"
                TextButton(key.label.ifEmpty { "Unnamed" } + slot, Modifier.weight(1f)) { edit(index) }
                GlyphButton("arrowUp", "Move ${key.label} earlier", enabled = index > 0) {
                    store.changeTile(tile) { it.copy(keys = moved(customised(it.keys, set), set, index, index - 1)) }
                }
                GlyphButton("arrowDown", "Move ${key.label} later", enabled = index < keys.lastIndex) {
                    store.changeTile(tile) { it.copy(keys = moved(customised(it.keys, set), set, index, index + 1)) }
                }
            }
        }
        if (changed) HoldButton(if (keySets.any { it.id == set } || set.isEmpty()) "Hold to go back to the ready-made keys" else "Hold to delete these keys", Modifier.fillMaxWidth(), "refresh") {
            store.changeTile(tile) { it.copy(keys = it.keys.filterNot { key -> key.set == set }) }
            if (keySets.none { it.id == set }) chosen = null
        }
    }
}

fun moved(keys: List<DeckKey>, set: String, from: Int, to: Int): List<DeckKey> {
    val mine = keys.filter { it.set == set }.toMutableList()
    mine.add(to, mine.removeAt(from))
    val next = mine.iterator()
    return keys.map { if (it.set == set) next.next() else it }
}

class TabletNoticesSheet : Sheet("This device's notifications", scrolls = false) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val context = LocalContext.current
        val palette = LocalPalette.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val preferences = board.preferences
        var allowed by remember { mutableStateOf(context.mayListen()) }
        LaunchedEffect(Unit) {
            while (!allowed) {
                delay(1_000)
                allowed = context.mayListen()
            }
        }
        if (allowed) LaunchedEffect(Unit) { slate.bridge.listen() }
        val apps by produceState(emptyList<Pair<String, String>>()) {
            value = withContext(Dispatchers.IO) {
                val packages = context.packageManager
                packages.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
                    .map { it.activityInfo.packageName to it.loadLabel(packages).toString() }
                    .distinctBy { it.first }
                    .filterNot { it.first == context.packageName }
                    .sortedWith(compareBy({ it.first !in preferences.tabletNoticeApps }, { it.second.lowercase() }))
            }
        }
        var query by remember { mutableStateOf("") }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            item { Text("Slate can show this device's notifications on the PC's screen. Android asks you to allow Slate to read them, and Slate reads only the apps you choose.", color = palette.muted) }
            if (!allowed) item {
                TextButton("Allow in Android's settings", Modifier.fillMaxWidth(), "bell", strong = true) {
                    context.startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }
            } else {
                item {
                    Choice("All apps", preferences.tabletNoticesAll, Modifier.fillMaxWidth()) {
                        slate.store.change { it.copy(preferences = it.preferences.copy(tabletNoticesAll = !it.preferences.tabletNoticesAll)) }
                    }
                }
                if (!preferences.tabletNoticesAll) {
                    item { TextBox(query, "Search apps", draft = false) { query = it } }
                    items(apps.filter { it.second.contains(query.trim(), ignoreCase = true) }, { it.first }) { (id, name) ->
                        Choice(name, id in preferences.tabletNoticeApps, Modifier.fillMaxWidth()) {
                            slate.store.change {
                                val known = it.preferences.tabletNoticeApps
                                it.copy(preferences = it.preferences.copy(tabletNoticeApps = if (id in known) known - id else known + id))
                            }
                        }
                    }
                }
            }
        }
    }
}
