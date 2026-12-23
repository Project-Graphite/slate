package com.projectgraphite.slate

import android.content.Context
import android.util.Base64
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.deskSettings
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.board.shared
import com.projectgraphite.slate.link.catalogue
import com.projectgraphite.slate.link.hex
import com.projectgraphite.slate.link.sha256
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.link.zoneIds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import kotlin.math.roundToInt

private const val AWAY = "The PC is away, so nothing was changed"

class BoardSync(private val context: Context, private val slate: Slate) {
    private var revision = 0L
    private var pending = 0
    private var unconfirmed: Board? = null

    private val described by lazy { catalogue(zoneIds()).let { hex(sha256(it.toString().toByteArray())) to it } }

    fun put(board: Board): Boolean {
        if (!slate.link.synced) {
            away()
            return false
        }
        pending++
        unconfirmed = board.shared()
        slate.link.send(buildJsonObject {
            put("t", "board.put")
            put("base", revision)
            put("board", sent(board))
        })
        return true
    }

    fun away() {
        val last = slate.notices.value.lastOrNull()
        if (last?.text != AWAY || System.currentTimeMillis() - last.at > 5_000) slate.notify(AWAY, false)
    }

    suspend fun offer(id: String) {
        val data = withContext(Dispatchers.IO) { slate.pictures.bytes(id)?.let { Base64.encodeToString(it, Base64.NO_WRAP) } } ?: return
        slate.link.send(buildJsonObject {
            put("t", "file.put")
            put("id", id)
            put("data", data)
        })
    }

    suspend fun received(message: JsonObject) {
        val id = message["id"]?.jsonPrimitive?.contentOrNull.orEmpty()
        when (message["t"]?.jsonPrimitive?.contentOrNull) {
            "board.hello" -> join(message["catalogue"]?.jsonPrimitive?.contentOrNull)
            "board" -> take(message)
            "board.kept" -> {
                revision = message.getValue("revision").jsonPrimitive.long
                if (--pending <= 0) unconfirmed = null
            }
            "file.need" -> offer(id)
            "file" -> withContext(Dispatchers.IO) { slate.pictures.put(id, Base64.decode(message.getValue("data").jsonPrimitive.content, Base64.DEFAULT)) }
        }
    }

    private fun sent(board: Board) = wire.parseToJsonElement(encodeBoard(board.shared()))

    private suspend fun join(known: String?) {
        val (print, list) = withContext(Dispatchers.Default) { described }
        if (print != known) slate.link.send(buildJsonObject {
            put("t", "catalogue")
            put("hash", print)
            put("version", BuildConfig.VERSION_CODE)
            put("catalogue", list)
        })
        val screen = context.resources.displayMetrics
        val board = slate.store.board.value
        slate.link.send(buildJsonObject {
            put("t", "board.join")
            put("board", sent(board))
            put("fresh", board.fresh)
            put("phone", context.resources.configuration.smallestScreenWidthDp < 600)
            putJsonArray("lacks") { deskSettings.filterNot(context::offers).forEach { add(it.key) } }
            putJsonObject("screen") {
                put("width", (screen.widthPixels / screen.density).roundToInt())
                put("height", (screen.heightPixels / screen.density).roundToInt())
            }
        })
    }

    private suspend fun take(message: JsonObject) {
        val board = try {
            decodeBoard(message.getValue("board").toString())
        } catch (_: SerializationException) {
            slate.notify("The layout from the PC could not be read", false)
            return
        }
        if (unconfirmed?.let { it != board } == true) slate.notify("The PC had a newer layout, so your last change was not kept", false)
        unconfirmed = null
        pending = 0
        revision = message.getValue("revision").jsonPrimitive.long
        slate.store.take(board)
        slate.link.synced = true
        slate.scope.launch { slate.adopt() }
        val wanted = withContext(Dispatchers.IO) {
            message.getValue("files").jsonObject.filter { (id, print) -> slate.pictures.bytes(id)?.let { hex(sha256(it)).take(20) } != print.jsonPrimitive.content }.keys
        }
        wanted.forEach {
            slate.link.send(buildJsonObject {
                put("t", "file.want")
                put("id", it)
            })
        }
    }
}
