package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.newId
import com.projectgraphite.slate.tools.Item
import com.projectgraphite.slate.tools.Note
import com.projectgraphite.slate.tools.change
import com.projectgraphite.slate.tools.moved
import java.time.LocalDate

const val SHOWN_NOTE = "note"

class NotesSheet(private val tile: String) : Sheet("Notes") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val shown = board.pages.firstNotNullOfOrNull { page -> page.tiles.firstOrNull { it.id == tile } } ?: return
        val chosen = board.tools.notes.firstOrNull { it.id == shown.options[SHOWN_NOTE] }
        val show = { id: String? ->
            slate.store.changeTile(tile) { it.copy(options = if (id == null) it.options - SHOWN_NOTE else it.options + (SHOWN_NOTE to id)) }
        }
        Heading("This widget shows")
        Choice("Its own note", chosen == null, Modifier.fillMaxWidth(), shown.text.lineSequence().first().ifEmpty { "Empty" }) { show(null) }
        board.tools.notes.forEach { note ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Choice(note.name.ifEmpty { "Unnamed" }, note == chosen, Modifier.weight(1f), if (note.checklist) "${note.items.count { !it.done }} left" else note.text.lineSequence().first()) { show(note.id) }
                GlyphButton("edit", "Edit ${note.name}") { sheets.open(NoteSheet(note.id)) }
            }
        }
        val add = { note: Note ->
            slate.change { it.with(note) }
            show(note.id)
            sheets.open(NoteSheet(note.id))
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("New note", Modifier.weight(1f), "plus") { add(Note(newId(), "Note ${board.tools.notes.size + 1}")) }
            TextButton("New checklist", Modifier.weight(1f), "check") { add(Note(newId(), "Checklist", checklist = true)) }
        }
    }
}

class NoteSheet(private val id: String) : Sheet("Note", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val today = LocalDate.now().toEpochDay()
        val note = board.tools.notes.firstOrNull { it.id == id }?.on(today) ?: return
        val set = { edit: Note -> slate.change { it.with(edit) } }
        TextBox(note.name, "Name") { set(note.copy(name = it)) }
        if (note.checklist) {
            var added by remember { mutableStateOf("") }
            note.items.forEachIndexed { index, item ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    GlyphButton("check", "Tick ${item.text}", active = item.done) { set(note.copy(items = note.items.map { if (it.id == item.id) it.copy(done = !it.done) else it })) }
                    TextBox(item.text, "Item", Modifier.weight(1f)) { text -> set(note.copy(items = note.items.map { if (it.id == item.id) it.copy(text = text) else it })) }
                    GlyphButton("arrowUp", "Move ${item.text} up", enabled = index > 0) { set(note.copy(items = note.items.moved(index, -1))) }
                    GlyphButton("arrowDown", "Move ${item.text} down", enabled = index < note.items.lastIndex) { set(note.copy(items = note.items.moved(index, 1))) }
                    GlyphButton("trash", "Remove ${item.text}") { set(note.copy(items = note.items - item)) }
                }
            }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextBox(added, "New item", Modifier.weight(1f)) { added = it }
                GlyphButton("plus", "Add the item", enabled = added.isNotBlank()) {
                    set(note.copy(items = note.items + Item(newId(), added.trim())))
                    added = ""
                }
            }
            Heading("Ticks")
            Options(listOf(false, true), note.daily, { if (it) "Clear every day" else "Stay" }) { set(note.copy(daily = it, day = today)) }
            TextButton("Untick everything", Modifier.fillMaxWidth(), "refresh") { set(note.copy(items = note.items.map { it.copy(done = false) })) }
        } else TextBox(note.text, "Write a note", lines = 16) { set(note.copy(text = it)) }
        HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.change { it.copy(notes = it.notes.filter { known -> known.id != id }) }
            sheets.back()
        }
    }
}
