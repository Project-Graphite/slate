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
import kotlinx.coroutines.flow.update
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
    board.copy(pages = board.pages.map { page -> page.copy(tiles = page.tiles.map { tile -> tile.copy(keys = tile.keys.map(::throughNvidia)) }) })
}

private fun throughNvidia(key: DeckKey) = when (key.action) {
    KeyAction.Hotkey("ctrl+/") -> key.copy(action = KeyAction.Do("capture.record"))
    KeyAction.Hotkey("ctrl+'") -> key.copy(action = KeyAction.Do("capture.clip"))
    else -> key
}

@OptIn(FlowPreview::class)
class BoardStore(folder: File, scope: CoroutineScope) {
    private val file = AtomicFile(File(folder, "board.json"))
    private val current = MutableStateFlow(read())
    val board: StateFlow<Board> = current

    init {
        current.drop(1).debounce(400).onEach { withContext(Dispatchers.IO) { write(it) } }.launchIn(scope)
    }

    fun change(edit: (Board) -> Board) = current.update { old ->
        val new = edit(old)
        if (new.pages != old.pages) new.copy(fresh = false) else new
    }

    fun changeTile(id: String, edit: (Tile) -> Tile) = change { board ->
        board.copy(pages = board.pages.map { page -> page.copy(tiles = page.tiles.map { if (it.id == id) edit(it) else it }) })
    }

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
