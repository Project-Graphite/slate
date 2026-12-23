package com.projectgraphite.slate.board

import android.util.AtomicFile
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.launchIn
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import java.io.File
import java.io.FileNotFoundException

private val format = Json {
    ignoreUnknownKeys = true
    encodeDefaults = false
}

fun encodeBoard(board: Board): String = format.encodeToString(board)

fun decodeBoard(text: String): Board = format.decodeFromString<Board>(text).let { board ->
    board.copy(
        pages = board.pages.map { page -> page.copy(tiles = page.tiles.map { tile -> tile.copy(keys = tile.keys.map(::throughNvidia)) }) },
        preferences = board.preferences.let { if (it.sleepWithPc) it.copy(sleepWithPc = false, screenOff = ScreenOff.LOCKS) else it },
    )
}

private fun throughNvidia(key: DeckKey) = when (key.action) {
    KeyAction.Hotkey("ctrl+/") -> key.copy(action = KeyAction.Do("capture.record"))
    KeyAction.Hotkey("ctrl+'") -> key.copy(action = KeyAction.Do("capture.clip"))
    else -> key
}

fun Board.shared() = copy(tools = null, fresh = false)

@OptIn(FlowPreview::class)
class BoardStore(folder: File, scope: CoroutineScope, private val keep: (Board) -> Boolean) {
    private val file = AtomicFile(File(folder, "board.json"))
    private val current = MutableStateFlow(read())
    val board: StateFlow<Board> = current

    init {
        current.drop(1).debounce(400).onEach { withContext(Dispatchers.IO) { write(it) } }.launchIn(scope)
    }

    @Synchronized
    fun change(edit: (Board) -> Board): Boolean {
        val old = current.value
        val new = edit(old).let { if (it.pages != old.pages) it.copy(fresh = false) else it }
        val kept = new.shared() == old.shared() || keep(new)
        current.value = if (kept) new else old.copy(tools = new.tools)
        return kept
    }

    @Synchronized
    fun take(board: Board) {
        current.value = board.copy(tools = current.value.tools, fresh = false)
    }

    @Synchronized
    fun release() {
        current.value = current.value.let { it.copy(preferences = it.preferences.copy(kiosk = false)) }
    }

    fun changeTile(id: String, edit: (Tile) -> Tile) = change { it.changeTile(id, edit) }

    private fun read(): Board = try {
        decodeBoard(String(file.readFully()))
    } catch (_: FileNotFoundException) {
        defaultBoard(emptySet()).copy(fresh = true)
    } catch (error: SerializationException) {
        Log.w("Slate", "the board could not be read, so the default is used", error)
        file.baseFile.copyTo(File(file.baseFile.path + ".unreadable"), overwrite = true)
        defaultBoard()
    }

    private fun write(board: Board) {
        val stream = file.startWrite()
        try {
            stream.write(encodeBoard(board).toByteArray())
            file.finishWrite(stream)
        } catch (error: java.io.IOException) {
            file.failWrite(stream)
            Log.w("Slate", "the board was not saved", error)
        }
    }
}
