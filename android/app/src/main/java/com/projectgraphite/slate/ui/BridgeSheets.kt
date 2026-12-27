package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.customised
import com.projectgraphite.slate.board.defaultKeySet
import com.projectgraphite.slate.board.keySetOf
import com.projectgraphite.slate.board.keySets
import com.projectgraphite.slate.board.keysOf
import com.projectgraphite.slate.link.Watching

class AppKeysSheet(private val tile: String) : Sheet("Keys for each app") {
    private var chosen by mutableStateOf<String?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val store = slate.store
        val sheets = LocalSheets.current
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
        KeyShelf(
            keys,
            { edit(null) },
            { from, to -> store.changeTile(tile) { it.copy(keys = moved(customised(it.keys, set), set, from, to)) } },
            { key -> if (key.dial.isEmpty()) key.label.ifEmpty { "Unnamed" } else "Dial ${key.dial}" },
        ) { edit(it) }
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
