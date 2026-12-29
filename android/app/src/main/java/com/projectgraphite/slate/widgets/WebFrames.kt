package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import android.webkit.WebResourceError
import android.annotation.SuppressLint
import android.graphics.Color
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.currentStateAsState
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.projectgraphite.slate.board.PAGE_ADDRESS
import com.projectgraphite.slate.board.PAGE_RELOAD
import com.projectgraphite.slate.board.PAGE_SCROLL
import com.projectgraphite.slate.board.PAGE_VERSION
import com.projectgraphite.slate.board.PAGE_ZOOM
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.TileSheet
import com.projectgraphite.slate.ui.WebPageSheet
import com.projectgraphite.slate.ui.ownsHold
import kotlinx.coroutines.delay

private const val DESKTOP = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36"

fun fullAddress(written: String) = written.trim().let { if (it.isEmpty() || "://" in it) it else "https://$it" }

@Composable
private fun visible(): Boolean {
    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    return LocalShown.current && lifecycle.isAtLeast(Lifecycle.State.STARTED)
}

@Composable
fun WebPageWidget(tile: Tile) {
    val url = fullAddress(tile[PAGE_ADDRESS])
    val visible = visible()
    var seen by remember { mutableStateOf(false) }
    if (visible) seen = true
    Card(title = "Web page", padding = 8.dp, detail = if (url.isEmpty()) TileSheet(tile.id, tile.kind) else WebPageSheet(tile.id)) {
        when {
            url.isEmpty() -> Hint("Tap to add an address")
            !seen -> Hint("Not loaded yet")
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

class Reader {
    var view by mutableStateOf<WebView?>(null)
    var deeper by mutableStateOf(false)
    var loaded by mutableStateOf(false)
    var failed by mutableStateOf(false)

    fun again() {
        failed = false
        loaded = false
        view?.reload()
    }
}

@Composable
fun WebReader(url: String, reader: Reader, modifier: Modifier = Modifier) {
    AndroidView(
        factory = { context ->
            WebView(context).apply {
                plain()
                webViewClient = object : WebViewClient() {
                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = request.url.scheme !in listOf("http", "https")

                    override fun onPageCommitVisible(view: WebView, address: String) {
                        reader.loaded = true
                    }

                    override fun doUpdateVisitedHistory(view: WebView, address: String, reloads: Boolean) {
                        reader.deeper = view.canGoBack()
                    }

                    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                        if (request.isForMainFrame) reader.failed = true
                    }
                }
                loadUrl(url)
                reader.view = this
            }
        },
        modifier = modifier.clip(ControlShape),
        onRelease = {
            reader.view = null
            it.destroy()
        },
    )
    Running(reader.view, visible(), 0, remember { Kept() })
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
            modifier = Modifier.fillMaxSize().ownsHold().clip(ControlShape),
            onRelease = { it.destroy() },
        )
    }
    Running(view, visible, tile[PAGE_RELOAD].toLong(), kept)
}
