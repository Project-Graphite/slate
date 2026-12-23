package com.projectgraphite.slate.widgets

import android.webkit.WebResourceError
import android.annotation.SuppressLint
import android.graphics.Color
import android.util.Base64
import android.view.MotionEvent
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.PAGE_ADDRESS
import com.projectgraphite.slate.board.PAGE_FOLDER
import com.projectgraphite.slate.board.PAGE_RELOAD
import com.projectgraphite.slate.board.PAGE_SCROLL
import com.projectgraphite.slate.board.PAGE_VERSION
import com.projectgraphite.slate.board.PAGE_ZOOM
import com.projectgraphite.slate.board.PICTURE_ADDRESS
import com.projectgraphite.slate.board.PICTURE_CAPTION
import com.projectgraphite.slate.board.PICTURE_EVERY
import com.projectgraphite.slate.board.PICTURE_FIT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.OwnFile
import com.projectgraphite.slate.link.OwnWidget
import com.projectgraphite.slate.link.Snapshot
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WebPageSheet
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put
import java.io.ByteArrayInputStream

private const val WIDGET_HOST = "widget.slate"
private const val DESKTOP = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36"

fun fullAddress(written: String) = written.trim().let { if (it.isEmpty() || "://" in it) it else "https://$it" }

@Composable
private fun visible(): Boolean {
    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    return LocalShown.current && lifecycle.isAtLeast(Lifecycle.State.STARTED)
}

@Composable
fun PictureWidget(tile: Tile) {
    val link = LocalSlate.current.link
    val palette = LocalPalette.current
    val url = tile[PICTURE_ADDRESS].trim()
    val every = tile[PICTURE_EVERY].toLong()
    val caption = tile[PICTURE_CAPTION]
    val scale = if (tile[PICTURE_FIT] == "fit") ContentScale.Fit else ContentScale.Crop
    var image by remember(url) { mutableStateOf<ImageBitmap?>(null) }
    var why by remember(url) { mutableStateOf<String?>(null) }
    var full by remember { mutableStateOf(false) }
    val state by link.state.collectAsStateWithLifecycle()
    val visible = visible()
    Card(padding = 8.dp) {
        if (url.isEmpty()) return@Card Hint("Add an address in this widget's settings")
        BoxWithConstraints(Modifier.fillMaxSize().clip(ControlShape)) {
            val width = if (full) 1_920 else constraints.maxWidth
            LaunchedEffect(url, every, visible, state is LinkState.Connected, width) {
                while (visible) {
                    why = try {
                        val sent = link.act("picture.get") {
                            put("url", url)
                            put("width", width)
                        }
                        image = decodeSnapshot(wire.decodeFromJsonElement(Snapshot.serializer(), sent).jpeg)
                        null
                    } catch (error: ActionFailed) {
                        error.message
                    }
                    if (why == null && every == 0L) break
                    delay(maxOf(every, 10) * 1_000)
                }
            }
            val shown = image ?: return@BoxWithConstraints Hint(why ?: "Fetching the picture")
            Image(shown, caption.ifEmpty { "Picture" }, Modifier.fillMaxSize().clickable { full = true }, contentScale = scale)
            val note = why ?: caption
            if (note.isNotEmpty()) Line(note, Modifier.align(Alignment.BottomStart).background(palette.surface.copy(alpha = 0.8f)).padding(horizontal = 8.dp, vertical = 4.dp), Type.small)
        }
    }
    val large = image
    if (full && large != null) Dialog({ full = false }, DialogProperties(usePlatformDefaultWidth = false)) {
        Box(Modifier.fillMaxSize().background(palette.background).clickable { full = false }) {
            Image(large, caption.ifEmpty { "Picture" }, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
        }
    }
}

@Composable
fun WebPageWidget(tile: Tile) {
    val url = fullAddress(tile[PAGE_ADDRESS])
    val folder = tile[PAGE_FOLDER].trim()
    val visible = visible()
    var seen by remember { mutableStateOf(false) }
    if (visible) seen = true
    Card(title = "Web page", padding = 8.dp, detail = WebPageSheet(tile.id)) {
        when {
            url.isEmpty() && folder.isEmpty() -> Hint("Add an address or your own widget in this widget's settings")
            !seen -> Hint("Not loaded yet")
            folder.isNotEmpty() -> OwnPage(tile, folder, visible)
            else -> RemotePage(tile, url, visible)
        }
    }
}

private class Kept {
    var scroll: Int? = null
}

private fun WebView.plain() {
    setBackgroundColor(Color.TRANSPARENT)
    settings.javaScriptEnabled = true
    settings.domStorageEnabled = true
    settings.allowFileAccess = false
    settings.allowContentAccess = false
    settings.setGeolocationEnabled(false)
    isVerticalScrollBarEnabled = false
}

@Composable
private fun Running(view: WebView?, visible: Boolean, reload: Long, kept: Kept) {
    LaunchedEffect(view, visible, reload) {
        if (view == null) return@LaunchedEffect
        if (!visible) return@LaunchedEffect view.onPause()
        view.onResume()
        while (reload > 0) {
            delay(reload * 1_000)
            kept.scroll = view.scrollY
            view.reload()
        }
    }
}

private fun WebView.settle(zoom: String, scroll: Int) {
    evaluateJavascript("document.documentElement.style.zoom='$zoom%'", null)
    if (scroll > 0) postDelayed({ scrollTo(0, scroll) }, 300)
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun RemotePage(tile: Tile, url: String, visible: Boolean) {
    val zoom = tile[PAGE_ZOOM]
    val desktop = tile[PAGE_VERSION] == "desktop"
    val start = with(LocalDensity.current) { (tile[PAGE_SCROLL].trim().toIntOrNull() ?: 0).dp.roundToPx() }
    val kept = remember(url) { Kept() }
    var view by remember { mutableStateOf<WebView?>(null) }
    androidx.compose.runtime.key(url, zoom, desktop, start) {
        AndroidView(
            factory = { context ->
                WebView(context).apply {
                    plain()
                    if (desktop) {
                        settings.userAgentString = DESKTOP
                        settings.useWideViewPort = true
                        settings.loadWithOverviewMode = true
                    }
                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = request.url.scheme !in listOf("http", "https")

                        override fun onPageFinished(view: WebView, address: String) = view.settle(zoom, kept.scroll ?: start)

                        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                            if (request.isForMainFrame) view.postDelayed({ view.loadUrl(request.url.toString()) }, 15_000)
                        }
                    }
                    loadUrl(url)
                    view = this
                }
            },
            modifier = Modifier.fillMaxSize().clip(ControlShape),
            onRelease = { it.destroy() },
        )
    }
    Running(view, visible, tile[PAGE_RELOAD].toLong(), kept)
}

private class Bridge(private val slate: Slate, private val widget: OwnWidget, private val view: WebView) {
    val gate = TouchGate { android.os.SystemClock.elapsedRealtime() }
    val wanted = mutableSetOf<String>()

    fun hold(on: Boolean) = slate.link.hold(this, if (on) wanted.associateWith { 2_000 } else null)

    fun give(topic: String) {
        val value = slate.link.topics.latest[topic] ?: return
        view.evaluateJavascript("window.slate&&slate._give(${JsonPrimitive(topic)},$value)", null)
    }

    @JavascriptInterface
    fun watch(topic: String) {
        view.post {
            if (topic !in widget.topics) return@post
            wanted.add(topic)
            hold(true)
            give(topic)
        }
    }

    @JavascriptInterface
    fun act(action: String, arguments: String) {
        view.post {
            if (!gate.take()) return@post
            if (!permitted(widget.actions, action) || !permitted(widget.allowed, action)) {
                slate.notify("$action is not allowed. Add it to slate.json and in Slate on the PC, under Mods, Web pages and pictures", false)
                return@post
            }
            val given = try {
                wire.parseToJsonElement(arguments) as? JsonObject
            } catch (_: SerializationException) {
                null
            }
            slate.act(action) { given?.filterKeys { it !in listOf("t", "ask", "act", "tell") }?.forEach { (key, value) -> put(key, value) } }
        }
    }
}

fun bridgeScript(options: Map<String, String>): String {
    val given = JsonObject(options.mapValues { JsonPrimitive(it.value) })
    return "window.slate={options:$given,_on:{},_last:{}," +
        "on(t,f){(this._on[t]=this._on[t]||[]).push(f);if(t in this._last)f(this._last[t]);SlateBridge.watch(t)}," +
        "_give(t,v){this._last[t]=v;(this._on[t]||[]).forEach(f=>f(v))}," +
        "act(a,o){SlateBridge.act(a,JSON.stringify(o||{}))}}"
}

private fun answer(kind: String, bytes: ByteArray, status: Int = 200) = WebResourceResponse(
    kind,
    "utf-8",
    status,
    if (status == 200) "OK" else "Not available",
    mapOf("Content-Security-Policy" to "default-src 'self' 'unsafe-inline' data:; frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'", "Cache-Control" to "no-store"),
    ByteArrayInputStream(bytes),
)

private fun ownFile(slate: Slate, folder: String, path: String, script: String): WebResourceResponse = try {
    val sent = runBlocking(Dispatchers.Main) {
        slate.link.act("webpage.file") {
            put("folder", folder)
            put("path", path)
        }
    }
    val file = wire.decodeFromJsonElement(OwnFile.serializer(), sent)
    val bytes = Base64.decode(file.data, Base64.DEFAULT)
    answer(file.kind, if (file.kind == "text/html") withScript(bytes.decodeToString(), script).encodeToByteArray() else bytes)
} catch (error: ActionFailed) {
    answer("text/plain", error.message.orEmpty().encodeToByteArray(), 404)
}

@SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
@Composable
private fun OwnPage(tile: Tile, folder: String, visible: Boolean) {
    val slate = LocalSlate.current
    val state by slate.link.state.collectAsStateWithLifecycle()
    var why by remember(folder) { mutableStateOf<String?>(null) }
    val widget by produceState<OwnWidget?>(null, folder, state is LinkState.Connected, visible) {
        if (!visible) return@produceState
        try {
            val sent = slate.link.act("webpage.load") { put("folder", folder) }
            value = wire.decodeFromJsonElement(OwnWidget.serializer(), sent)
        } catch (error: ActionFailed) {
            why = error.message
        }
    }
    val loaded = widget ?: return Hint(why ?: "Loading $folder")
    val options = loaded.options.associate { it.key to (tile.options["w.${it.key}"] ?: it.default) }
    val zoom = tile[PAGE_ZOOM]
    val kept = remember(folder) { Kept() }
    var shown by remember { mutableStateOf<Pair<WebView, Bridge>?>(null) }
    androidx.compose.runtime.key(loaded, options, zoom) {
        AndroidView(
            factory = { context ->
                WebView(context).apply {
                    plain()
                    val bridge = Bridge(slate, loaded, this)
                    val script = bridgeScript(options)
                    addJavascriptInterface(bridge, "SlateBridge")
                    setOnTouchListener { _, event ->
                        if (event.actionMasked == MotionEvent.ACTION_UP) bridge.gate.touch()
                        false
                    }
                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = request.url.host != WIDGET_HOST

                        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) =
                            if (request.url.host == WIDGET_HOST) ownFile(slate, folder, request.url.path.orEmpty().removePrefix("/"), script)
                            else answer("text/plain", ByteArray(0), 403)

                        override fun onPageFinished(view: WebView, address: String) = view.settle(zoom, kept.scroll ?: 0)
                    }
                    loadUrl("https://$WIDGET_HOST/index.html")
                    shown = this to bridge
                }
            },
            modifier = Modifier.fillMaxSize().clip(ControlShape),
            onRelease = {
                shown?.takeIf { pair -> pair.first === it }?.second?.hold(false)
                it.destroy()
            },
        )
    }
    val (view, bridge) = shown ?: return
    Running(view, visible, tile[PAGE_RELOAD].toLong(), kept)
    DisposableEffect(bridge, visible) {
        bridge.hold(visible)
        onDispose { bridge.hold(false) }
    }
    LaunchedEffect(bridge, visible) {
        if (!visible) return@LaunchedEffect
        bridge.wanted.forEach(bridge::give)
        slate.link.topics.heard.collect { if (it in bridge.wanted) bridge.give(it) }
    }
}
