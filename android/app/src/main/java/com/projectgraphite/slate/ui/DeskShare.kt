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
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.link.readyKeys
import com.projectgraphite.slate.widgets.Ready
import com.projectgraphite.slate.widgets.offeredKeys
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import java.io.ByteArrayOutputStream
import kotlin.coroutines.resume
import kotlin.math.roundToInt

private const val PICTURE_WIDTH = 1000
private const val PICTURE_EVERY = 250L

@Stable
class Desk {
    var grid by mutableStateOf(Rect.Zero)
    val tracked = Modifier.onGloballyPositioned { grid = it.boundsInWindow() }
}

@Composable
fun DeskShare(desk: Desk, board: Board, page: String) {
    val link = LocalSlate.current.link
    val sharing by link.sharing.collectAsStateWithLifecycle()
    if (!sharing) return
    val window = (LocalContext.current as Activity).window
    val density = LocalDensity.current
    val gap = LocalGap.current
    val margin = board.preferences.margin
    val mirrored = LocalLayoutDirection.current == LayoutDirection.Rtl
    val ready = offeredKeys(600_000)

    LaunchedEffect(page, desk.grid, margin, mirrored, ready.map(Ready::label)) {
        delay(100)
        val width = window.decorView.width.toFloat()
        val height = window.decorView.height.toFloat()
        link.send(buildJsonObject {
            put("t", "desk")
            put("shown", page)
            put("ready", readyKeys(ready))
            putJsonObject("screen") {
                with(density) {
                    val spacing = gap.toPx()
                    put("width", width.toDp().value.roundToInt())
                    put("height", height.toDp().value.roundToInt())
                    put("mirrored", mirrored)
                    put("left", (desk.grid.left - if (mirrored) spacing else 0f) / width)
                    put("top", desk.grid.top / height)
                    put("gridWidth", (desk.grid.width + spacing) / width)
                    put("gridHeight", (desk.grid.height + spacing) / height)
                    put("roomWidth", (desk.grid.width.toDp().value - 2 * margin).roundToInt())
                    put("roomHeight", (desk.grid.height.toDp().value - margin).roundToInt())
                }
            }
        })
    }

    Pictures(window)
}

@Composable
private fun Pictures(window: Window) {
    val link = LocalSlate.current.link
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val drawn = remember { booleanArrayOf(true) }
    DisposableEffect(window) {
        val listener = ViewTreeObserver.OnDrawListener { drawn[0] = true }
        window.decorView.viewTreeObserver.addOnDrawListener(listener)
        onDispose { window.decorView.viewTreeObserver.removeOnDrawListener(listener) }
    }
    LaunchedEffect(window) {
        var last: Bitmap? = null
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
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
}
