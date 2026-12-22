package com.projectgraphite.slate.ui

import android.app.Activity
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.view.PixelCopy
import android.view.ViewTreeObserver
import android.view.Window
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.ScreenSize
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.apply
import com.projectgraphite.slate.board.backupText
import com.projectgraphite.slate.board.restored
import com.projectgraphite.slate.board.text
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.DiscordKeys
import com.projectgraphite.slate.link.DeskScreen
import com.projectgraphite.slate.link.deskDocument
import com.projectgraphite.slate.link.wire
import kotlinx.serialization.json.decodeFromJsonElement
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.choices
import com.projectgraphite.slate.widgets.playlistKeys
import com.projectgraphite.slate.widgets.soundChoices
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import java.io.ByteArrayOutputStream
import kotlin.coroutines.resume
import kotlin.math.roundToInt

private const val PICTURE_WIDTH = 1000
private const val PICTURE_EVERY = 250L
private const val UNDOS = 30

private class Step(val before: Board, val after: Board)

@Stable
class Desk {
    var grid by mutableStateOf(Rect.Zero)
    val tracked = Modifier.onGloballyPositioned { grid = it.boundsInWindow() }
    private var steps by mutableStateOf(emptyList<Step>())

    fun undoes(board: Board) = steps.lastOrNull()?.after == board

    fun undone(board: Board): Board {
        val step = steps.lastOrNull()?.takeIf { it.after == board } ?: throw Refused("There is nothing to undo")
        steps = steps.dropLast(1)
        return step.before
    }

    fun did(before: Board, after: Board) {
        if (before != after) steps = (steps + Step(before, after)).takeLast(UNDOS)
    }
}

@Composable
fun DeskShare(desk: Desk, board: Board, page: String, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val link = slate.link
    val store = slate.store
    val sharing by link.sharing.collectAsStateWithLifecycle()
    if (!sharing) return
    val window = (LocalContext.current as Activity).window
    val density = LocalDensity.current
    val gap = LocalGap.current
    val margin = board.preferences.margin
    val shown by rememberUpdatedState(page)
    val turn by rememberUpdatedState(goTo)

    val rooms by produceState(emptyList<Ready>()) {
        value = try {
            wire.decodeFromJsonElement<DiscordKeys>(link.act("browse.keys")).choices()
        } catch (_: ActionFailed) {
            emptyList()
        }
    }

    val more = soundChoices() + playlistKeys() + rooms

    fun screen(): DeskScreen {
        val width = window.decorView.width.toFloat()
        val height = window.decorView.height.toFloat()
        val spacing = with(density) { gap.toPx() }
        return with(density) {
            DeskScreen(
                width.toDp().value.roundToInt(),
                height.toDp().value.roundToInt(),
                desk.grid.left / width,
                desk.grid.top / height,
                (desk.grid.width + spacing) / width,
                (desk.grid.height + spacing) / height,
                ScreenSize("This device", (desk.grid.width.toDp().value - 2 * margin).roundToInt(), (desk.grid.height.toDp().value - margin).roundToInt()),
            )
        }
    }

    fun message(current: Board, extra: Map<String, JsonPrimitive> = emptyMap(), showing: String = shown) = buildJsonObject {
        put("t", "desk")
        put("desk", deskDocument(current, showing, desk.undoes(current), screen(), more, slate.abilities()))
        extra.forEach(::put)
    }

    LaunchedEffect(board, page, desk.grid, more.map(Ready::label)) {
        delay(100)
        link.send(message(board))
    }

    LaunchedEffect(Unit) {
        link.edits.collect { request ->
            val op = request["op"] as? JsonObject ?: return@collect
            val extra = mutableMapOf("id" to JsonPrimitive((request["id"] as? JsonPrimitive)?.longOrNull))
            val before = store.board.value
            var showing = shown
            try {
                when (op.text("op")) {
                    "show" -> op.text("page").let { showing = it; turn(it) }
                    "undo" -> desk.undone(before).let { previous -> store.change { previous } }
                    "export" -> extra["board"] = JsonPrimitive(backupText(before, before.files(), slate.pictures::bytes))
                    "picture.add" -> extra["board"] = JsonPrimitive(slate.pictures.add(Base64.decode(op.text("data"), Base64.DEFAULT)) ?: throw Refused("That is not a picture"))
                    else -> {
                        val after = if (op.text("op") == "import") {
                            if (before.preferences.locked) throw Refused("The layout is locked. Unlock it in the tablet settings")
                            restored(op.text("board"), before).also { it.files.forEach(slate.pictures::put) }.board
                        } else before.apply(op, slate.abilities(), window.context.resources.configuration.smallestScreenWidthDp < 600)
                        store.change { after }
                        desk.did(before, after)
                        if (after.pages.size > before.pages.size && op.text("op") in setOf("add", "page.add", "page.duplicate", "page.template")) turn(after.pages.first { it !in before.pages }.id)
                    }
                }
            } catch (refused: Refused) {
                extra["error"] = JsonPrimitive(refused.message)
            }
            link.send(message(store.board.value, extra, showing))
        }
    }

    Pictures(window)
}

@Composable
private fun Pictures(window: Window) {
    val link = LocalSlate.current.link
    val drawn = remember { booleanArrayOf(true) }
    DisposableEffect(window) {
        val listener = ViewTreeObserver.OnDrawListener { drawn[0] = true }
        window.decorView.viewTreeObserver.addOnDrawListener(listener)
        onDispose { window.decorView.viewTreeObserver.removeOnDrawListener(listener) }
    }
    LaunchedEffect(window) {
        var last: Bitmap? = null
        while (true) {
            delay(PICTURE_EVERY)
            val width = window.decorView.width
            if (!drawn[0] || width == 0) continue
            drawn[0] = false
            val next = Bitmap.createBitmap(PICTURE_WIDTH, PICTURE_WIDTH * window.decorView.height / width, Bitmap.Config.ARGB_8888)
            val copied = suspendCancellableCoroutine { waiting ->
                PixelCopy.request(window, next, { waiting.resume(it == PixelCopy.SUCCESS) }, Handler(Looper.getMainLooper()))
            }
            if (!copied || withContext(Dispatchers.Default) { last?.sameAs(next) == true }) continue
            last = next
            val jpeg = withContext(Dispatchers.Default) {
                val bytes = ByteArrayOutputStream()
                next.compress(Bitmap.CompressFormat.JPEG, 70, bytes)
                Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP)
            }
            link.send(buildJsonObject {
                put("t", "picture")
                put("jpeg", jpeg)
            })
        }
    }
}
