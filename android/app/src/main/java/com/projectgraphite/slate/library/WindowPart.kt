package com.projectgraphite.slate.library

import androidx.compose.ui.graphics.ImageBitmap
import com.projectgraphite.slate.board.WindowPin
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Streamed
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.widgets.decoded
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.add
import kotlinx.serialization.json.float
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.io.DataInputStream
import java.io.IOException

private const val MOST = 32 * 1024 * 1024
private const val AGAIN = 1_000L
private const val REFUSED_AGAIN = 10_000L

@Serializable
enum class PartState {
    WAITING,
    REFUSED,
    @SerialName("live") LIVE,
    @SerialName("gone") GONE,
    @SerialName("minimised") MINIMISED,
    @SerialName("protected") PROTECTED,
    @SerialName("failed") FAILED,
}

@Serializable
private class PartNote(val state: PartState, val window: Long? = null)

data class PartSeen(val state: PartState = PartState.WAITING, val window: Long? = null, val picture: ImageBitmap? = null, val say: String = "") {
    fun after(packet: ByteArray): PartSeen = when (packet.firstOrNull()) {
        null -> this
        '{'.code.toByte() -> wire.decodeFromString<PartNote>(packet.decodeToString()).let { PartSeen(it.state, it.window, picture.takeIf { _ -> it.state == PartState.LIVE }) }
        else -> copy(picture = decodeImage(packet))
    }
}

class WindowPicture(val image: ImageBitmap, val width: Float, val height: Float)

suspend fun Link.windowPicture(window: Long, width: Int, height: Int): WindowPicture? {
    val answer = act("windowpart.picture") {
        put("window", window)
        put("width", width)
        put("height", height)
    }.jsonObject
    return decoded(answer)?.let { WindowPicture(it, answer.getValue("width").jsonPrimitive.float, answer.getValue("height").jsonPrimitive.float) }
}

fun DataInputStream.packet(): ByteArray {
    val length = readInt()
    if (length !in 0..MOST) throw IOException("The PC sent a picture that is too large")
    return ByteArray(length).also(::readFully)
}

suspend fun Link.watchPart(pin: WindowPin, width: Int, height: Int, known: PartSeen, show: (PartSeen) -> Unit): Unit = withContext(Dispatchers.IO) {
    var seen = known
    val next = { now: PartSeen ->
        seen = now
        show(now)
    }
    while (true) {
        if (state.value !is LinkState.Connected) next(PartSeen())
        state.first { it is LinkState.Connected }
        try {
            stream("windowpart") {
                put("app", pin.app)
                put("title", pin.title)
                put("window", pin.window)
                put("alone", pin.alone)
                putJsonArray("part") { pin.part.forEach { add(it) } }
                put("width", width)
                put("height", height)
            }.use { open -> read(open) { next(seen.after(it)) } }
        } catch (_: IOException) {
            ensureActive()
        } catch (error: ActionFailed) {
            next(PartSeen(PartState.REFUSED, say = error.message.orEmpty()))
            delay(REFUSED_AGAIN)
        }
        delay(AGAIN)
    }
}

private suspend fun read(open: Streamed, take: (ByteArray) -> Unit): Unit = coroutineScope {
    val closer = launch { try { awaitCancellation() } finally { open.close() } }
    try {
        val input = DataInputStream(open.input.buffered(1 shl 16))
        while (true) {
            val packet = input.packet()
            take(packet)
            if (packet.isNotEmpty()) {
                open.output.write("{\"seen\":true}\n".toByteArray())
                open.output.flush()
            }
        }
    } finally {
        closer.cancel()
    }
}
