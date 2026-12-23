package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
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
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.tools.Item
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

const val SHOWN_NOTE = "note"

private fun Slate.note(id: String, action: String, build: JsonObjectBuilder.() -> Unit = {}) = pad("note.$action") {
    put("id", id)
    build()
}

class NotesSheet(private val tile: String) : Sheet("Notes") {
    override val topics = listOf("notes")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val notes = pcData(slate.link.topics.pad.notes)?.notes.orEmpty()
        val shown = board.tileOf(tile) ?: return
        val chosen = notes.firstOrNull { it.id == shown.options[SHOWN_NOTE] }
        val show = { id: String? ->
            slate.store.changeTile(tile) { it.copy(options = if (id == null) it.options - SHOWN_NOTE else it.options + (SHOWN_NOTE to id)) }
        }
        PcAway()
        Heading("This widget shows")
        Choice("Its own note", chosen == null, Modifier.fillMaxWidth(), shown.text.lineSequence().first().ifEmpty { "Empty" }) { show(null) }
        notes.forEach { note ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Choice(note.name.ifEmpty { "Unnamed" }, note == chosen, Modifier.weight(1f), if (note.checklist) "${note.items.count { !it.done }} left" else note.text.lineSequence().first()) { show(note.id) }
                GlyphButton("edit", "Edit ${note.name}") { sheets.open(NoteSheet(note.id)) }
            }
        }
        val add = { name: String, checklist: Boolean ->
            val id = newId()
            slate.note(id, "save") {
                put("name", name)
                put("checklist", checklist)
            }
            show(id)
            sheets.open(NoteSheet(id))
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("New note", Modifier.weight(1f), "plus") { add("Note ${notes.size + 1}", false) }
            TextButton("New checklist", Modifier.weight(1f), "check") { add("Checklist", true) }
        }
    }
}

class NoteSheet(private val id: String) : Sheet("Note", wide = true) {
    override val topics = listOf("notes")
    private var removed by mutableStateOf<Item?>(null)

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        PcAway()
        val book = pcData(slate.link.topics.pad.notes) ?: return
        val note = book.notes.firstOrNull { it.id == id } ?: return
        SavedText(note.name, "Name") { name -> slate.note(id, "save") { put("name", name) } }
        if (note.checklist) {
            var added by remember { mutableStateOf("") }
            note.items.forEachIndexed { index, item ->
                val change = { action: String, build: JsonObjectBuilder.() -> Unit ->
                    slate.note(id, "item.$action") {
                        put("item", item.id)
                        build()
                    }
                }
                key(item.id) {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                        GlyphButton("check", "Tick ${item.text}", active = item.done) { change("set") { put("done", !item.done) } }
                        SavedText(item.text, "Item", Modifier.weight(1f)) { text -> change("set") { put("text", text) } }
                        GlyphButton("arrowUp", "Move ${item.text} up", enabled = index > 0) { change("move") { put("by", -1) } }
                        GlyphButton("arrowDown", "Move ${item.text} down", enabled = index < note.items.lastIndex) { change("move") { put("by", 1) } }
                        GlyphButton("trash", "Remove ${item.text}") {
                            removed = item
                            change("remove") {}
                        }
                    }
                }
            }
            removed?.let { item ->
                TextButton("Undo", Modifier.fillMaxWidth(), "undo") {
                    slate.note(id, "item.add") {
                        put("item", item.id)
                        put("text", item.text)
                    }
                    if (item.done) slate.note(id, "item.set") {
                        put("item", item.id)
                        put("done", true)
                    }
                    removed = null
                }
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextBox(added, "New item", Modifier.weight(1f)) { added = it }
                GlyphButton("plus", "Add the item", enabled = added.isNotBlank()) {
                    val text = added.trim()
                    slate.note(id, "item.add") {
                        put("item", newId())
                        put("text", text)
                    }
                    added = ""
                }
            }
            Heading("Ticks")
            Options(listOf(false, true), note.daily, { if (it) "Clear every day" else "Stay" }) { daily -> slate.note(id, "save") { put("daily", daily) } }
            TextButton("Untick everything", Modifier.fillMaxWidth(), "refresh") { slate.note(id, "untick") }
        } else {
            SavedText(note.text, "Write a note", lines = 16) { text -> slate.note(id, "save") { put("text", text) } }
            if (book.strata?.on == true) Text("Editing a Strata note here saves it as plain text, without its formatting.", color = LocalPalette.current.muted, style = Type.small)
        }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.note(id, "remove")
            sheets.back()
        }
    }
}
