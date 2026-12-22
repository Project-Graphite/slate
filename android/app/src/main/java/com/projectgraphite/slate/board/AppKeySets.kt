package com.projectgraphite.slate.board

class KeySet(val id: String, val name: String, val programs: List<String>, val keys: List<DeckKey>)

private class Making(private val set: String) {
    val made = mutableListOf<DeckKey>()

    fun key(label: String, keys: String, icon: String = "keyboard", dial: String = "") {
        made += DeckKey("$set-${made.size}", label, icon, KeyAction.Hotkey(keys), set, dial)
    }

    fun dial(left: Pair<String, String>, right: Pair<String, String>, press: Pair<String, String>) {
        key(left.first, left.second, dial = "left")
        key(right.first, right.second, dial = "right")
        key(press.first, press.second, dial = "press")
    }
}

private fun programSet(id: String, name: String, vararg programs: String, keys: Making.() -> Unit) = KeySet(id, name, programs.toList(), Making(id).apply(keys).made)

val defaultKeySet = programSet("", "Every other app") {
    key("Copy", "ctrl+c", "copy")
    key("Paste", "ctrl+v", "clipboard")
    key("Undo", "ctrl+z", "back")
    key("Redo", "ctrl+y", "forward")
    key("Save", "ctrl+s", "download")
    key("Find", "ctrl+f", "search")
    key("Select all", "ctrl+a", "check")
    key("Switch app", "alt+tab", "windows")
    dial("Quieter" to "volumedown", "Louder" to "volumeup", "Mute" to "volumemute")
}

val keySets = listOf(
    programSet("browser", "Web browsers", "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "zen.exe") {
        key("New tab", "ctrl+t", "plus")
        key("Close tab", "ctrl+w", "close")
        key("Reopen tab", "ctrl+shift+t", "refresh")
        key("Back", "alt+left", "back")
        key("Forward", "alt+right", "forward")
        key("Reload", "ctrl+r", "refresh")
        key("Address", "ctrl+l", "link")
        key("Find", "ctrl+f", "search")
        dial("Tab before" to "ctrl+shift+tab", "Next tab" to "ctrl+tab", "Normal size" to "ctrl+0")
    },
    programSet("code", "Code editors", "code.exe", "code - insiders.exe", "cursor.exe", "windsurf.exe") {
        key("Commands", "ctrl+shift+p", "sparkle")
        key("Open file", "ctrl+p", "folder")
        key("Terminal", "ctrl+`", "monitor")
        key("Save", "ctrl+s", "download")
        key("Comment", "ctrl+/", "message")
        key("Format", "alt+shift+f", "sliders")
        key("Search all", "ctrl+shift+f", "search")
        key("Run", "f5", "play")
        dial("Editor before" to "ctrl+pageup", "Next editor" to "ctrl+pagedown", "Side bar" to "ctrl+b")
    },
    programSet("photoshop", "Photoshop", "photoshop.exe") {
        key("Undo", "ctrl+z", "back")
        key("Redo", "ctrl+shift+z", "forward")
        key("Brush", "b", "edit")
        key("Eraser", "e", "trash")
        key("Move", "v", "cursor")
        key("Deselect", "ctrl+d", "close")
        key("New layer", "ctrl+shift+n", "plus")
        key("Save", "ctrl+s", "download")
        dial("Smaller brush" to "[", "Bigger brush" to "]", "Swap colours" to "x")
    },
    programSet("premiere", "Premiere Pro", "adobe premiere pro.exe") {
        key("Play", "space", "play")
        key("Cut", "ctrl+k", "scissors")
        key("Mark in", "i", "back")
        key("Mark out", "o", "forward")
        key("Undo", "ctrl+z", "back")
        key("Ripple delete", "shift+delete", "trash")
        key("Select", "v", "cursor")
        key("Razor", "c", "scissors")
        dial("Frame back" to "left", "Frame on" to "right", "Play" to "space")
    },
    programSet("resolve", "DaVinci Resolve", "resolve.exe") {
        key("Play", "space", "play")
        key("Split", "ctrl+b", "scissors")
        key("Mark in", "i", "back")
        key("Mark out", "o", "forward")
        key("Undo", "ctrl+z", "back")
        key("Ripple delete", "shift+backspace", "trash")
        key("Select", "a", "cursor")
        key("Blade", "b", "scissors")
        dial("Frame back" to "left", "Frame on" to "right", "Play" to "space")
    },
    programSet("blender", "Blender", "blender.exe") {
        key("Grab", "g", "cursor")
        key("Rotate", "r", "refresh")
        key("Scale", "s", "maximise")
        key("Extrude", "e", "arrowUp")
        key("Undo", "ctrl+z", "back")
        key("Edit mode", "tab", "edit")
        key("Add", "shift+a", "plus")
        key("Render", "f12", "image")
        dial("Frame back" to "left", "Frame on" to "right", "Play" to "space")
    },
    programSet("figma", "Figma", "figma.exe") {
        key("Move", "v", "cursor")
        key("Frame", "f", "maximise")
        key("Rectangle", "r", "image")
        key("Text", "t", "note")
        key("Undo", "ctrl+z", "back")
        key("Duplicate", "ctrl+d", "copy")
        key("Group", "ctrl+g", "folder")
        key("Zoom to fit", "shift+1", "search")
        dial("Zoom out" to "ctrl+-", "Zoom in" to "ctrl+plus", "Actual size" to "shift+0")
    },
    programSet("powerpoint", "PowerPoint", "powerpnt.exe") {
        key("Start show", "f5", "play")
        key("From here", "shift+f5", "forward")
        key("Previous", "left", "back")
        key("Next", "right", "forward")
        key("Black screen", "b", "monitor")
        key("End show", "esc", "close")
        key("New slide", "ctrl+m", "plus")
        key("Save", "ctrl+s", "download")
        dial("Previous" to "left", "Next" to "right", "Black screen" to "b")
    },
    programSet("excel", "Excel", "excel.exe") {
        key("Save", "ctrl+s", "download")
        key("Undo", "ctrl+z", "back")
        key("Sum", "alt+=", "plus")
        key("Filter", "ctrl+shift+l", "sliders")
        key("Today", "ctrl+;", "calendar")
        key("Edit cell", "f2", "edit")
        key("Find", "ctrl+f", "search")
        key("Paste values", "ctrl+shift+v", "clipboard")
        dial("Sheet before" to "ctrl+pageup", "Next sheet" to "ctrl+pagedown", "First cell" to "ctrl+home")
    },
    programSet("word", "Word", "winword.exe") {
        key("Bold", "ctrl+b", "edit")
        key("Italic", "ctrl+i", "edit")
        key("Underline", "ctrl+u", "edit")
        key("Save", "ctrl+s", "download")
        key("Undo", "ctrl+z", "back")
        key("Redo", "ctrl+y", "forward")
        key("Find", "ctrl+f", "search")
        key("Print", "ctrl+p", "note")
        dial("Page up" to "pageup", "Page down" to "pagedown", "Save" to "ctrl+s")
    },
    programSet("discord", "Discord", "discord.exe") {
        key("Mute", "ctrl+shift+m", "micOff")
        key("Deafen", "ctrl+shift+d", "headphonesOff")
        key("Find", "ctrl+k", "search")
        key("Mark read", "esc", "check")
        dial("Channel up" to "alt+up", "Channel down" to "alt+down", "Find" to "ctrl+k")
    },
    programSet("explorer", "File Explorer", "explorer.exe") {
        key("New folder", "ctrl+shift+n", "folder")
        key("Rename", "f2", "edit")
        key("Up", "alt+up", "arrowUp")
        key("Back", "alt+left", "back")
        key("Address", "ctrl+l", "link")
        key("Copy", "ctrl+c", "copy")
        key("Paste", "ctrl+v", "clipboard")
        key("Delete", "delete", "trash")
        dial("Up" to "up", "Down" to "down", "Open" to "enter")
    },
)

fun setFor(program: String): KeySet? = keySets.firstOrNull { program.lowercase() in it.programs }

private fun ready(id: String) = if (id.isEmpty()) defaultKeySet else keySets.firstOrNull { it.id == id }

fun keySetOf(program: String, own: List<DeckKey>): String {
    val known = setFor(program)?.id
    return when {
        program.isNotEmpty() && own.any { it.set == program.lowercase() } -> program.lowercase()
        known != null -> known
        else -> ""
    }
}

fun keysOf(set: String, own: List<DeckKey>): List<DeckKey> = own.filter { it.set == set }.ifEmpty { ready(set)?.keys.orEmpty() }

fun customised(own: List<DeckKey>, set: String): List<DeckKey> =
    if (own.any { it.set == set }) own
    else own + (ready(set)?.keys ?: defaultKeySet.keys).map { it.copy(id = newId(), set = set) }
