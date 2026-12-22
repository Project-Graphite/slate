package com.projectgraphite.slate.board

import com.projectgraphite.slate.tools.Tools
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.util.Base64

@Serializable
data class Backup(val slate: Int, val board: Board, val files: Map<String, String> = emptyMap())

class Restored(val board: Board, val files: Map<String, ByteArray>)

private val format = Json { ignoreUnknownKeys = true }

fun backupText(board: Board, names: Set<String>, read: (String) -> ByteArray?): String =
    format.encodeToString(Backup(1, board, names.mapNotNull { name -> read(name)?.let { name to Base64.getEncoder().encodeToString(it) } }.toMap()))

fun restored(text: String, current: Board): Restored {
    val backup = try {
        format.decodeFromString<Backup>(text)
    } catch (_: SerializationException) {
        return Restored(current.copy(pages = importedBoard(text).pages), emptyMap())
    } catch (_: IllegalArgumentException) {
        throw Refused("That file is not a Slate backup")
    }
    val board = importedBoard(encodeBoard(backup.board))
    val files = try {
        backup.files.mapValues { Base64.getDecoder().decode(it.value) }
    } catch (_: IllegalArgumentException) {
        throw Refused("That file is damaged")
    }
    val tools = if (backup.board.tools == Tools()) current.tools else board.tools
    return Restored(board.copy(tools = tools, preferences = board.preferences.copy(kiosk = current.preferences.kiosk)), files)
}
