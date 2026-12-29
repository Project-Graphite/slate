package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.tools.Item
import com.projectgraphite.slate.tools.Note
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

const val SHOWN_NOTE = "note"

private fun Slate.note(id: String, action: String, build: JsonObjectBuilder.() -> Unit = {}) = pad("note.$action") {
    put("id", id)
    build()
}

private fun Note.words() = if (checklist) "${items.count { !it.done }} left" else text.lineSequence().first()

private fun Slate.newNote(name: String, checklist: Boolean): String = newId().also { id ->
    note(id, "save") {
        put("name", name)
        put("checklist", checklist)
    }
}

@Composable
private fun NewNotes(count: Int, made: (String) -> Unit) {
    val slate = LocalSlate.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextButton("New note", Modifier.weight(1f), "plus") { made(slate.newNote("Note ${count + 1}", false)) }
        TextButton("New checklist", Modifier.weight(1f), "check") { made(slate.newNote("Checklist", true)) }
    }
}

class NotesSheet : Sheet("Notes") {
    override val topics = listOf("notes")

    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val notes = pcData(LocalSlate.current.link.topics.pad.notes)?.notes.orEmpty()
        PcAway()
        notes.forEach { note -> Choice(note.name.ifEmpty { "Unnamed" }, null, Modifier.fillMaxWidth(), note.words()) { sheets.open(NoteSheet(note.id)) } }
        NewNotes(notes.size) { sheets.open(NoteSheet(it)) }
    }
}

@Composable
fun NoteShown(tile: Tile) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val notes = pcData(slate.link.topics.pad.notes)?.notes.orEmpty()
    val chosen = notes.firstOrNull { it.id == tile.options[SHOWN_NOTE] }
    val show = { id: String? -> slate.store.changeTile(tile.id) { it.copy(options = if (id == null) it.options - SHOWN_NOTE else it.options + (SHOWN_NOTE to id)) } }
    Titled("Note") {
        PcAway()
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Choice("Its own note", chosen == null, Modifier.fillMaxWidth(), tile.text.lineSequence().first().ifEmpty { "Empty" }) { show(null) }
            notes.forEach { note ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    Choice(note.name.ifEmpty { "Unnamed" }, note == chosen, Modifier.weight(1f), note.words()) { show(note.id) }
                    GlyphButton("edit", "Edit ${note.name}") { sheets.open(NoteSheet(note.id)) }
                }
            }
        }
        NewNotes(notes.size) {
            show(it)
            sheets.open(NoteSheet(it))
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
        val note = pcData(slate.link.topics.pad.notes)?.notes?.firstOrNull { it.id == id } ?: return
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
            Options(listOf(false, true), note.daily, { if (it) "Clear every day" else "Keep" }) { daily -> slate.note(id, "save") { put("daily", daily) } }
            TextButton("Untick all", Modifier.fillMaxWidth(), "refresh") { slate.note(id, "untick") }
        } else {
            SavedText(note.text, "Write a note", lines = 16) { text -> slate.note(id, "save") { put("text", text) } }
        }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.note(id, "remove")
            sheets.back()
        }
    }
}
