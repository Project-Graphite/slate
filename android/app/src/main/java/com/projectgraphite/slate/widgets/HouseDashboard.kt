package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import androidx.compose.runtime.LaunchedEffect
import android.annotation.SuppressLint
import android.net.http.SslCertificate
import android.net.http.SslError
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.HOME_ADDRESS
import com.projectgraphite.slate.board.HOME_BARS
import com.projectgraphite.slate.board.HOME_VIEW
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.HaDashboards
import com.projectgraphite.slate.link.dashboardUrl
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.DashboardSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.onScreen
import kotlinx.serialization.json.decodeFromJsonElement
import java.security.MessageDigest

private fun fingerprint(certificate: SslCertificate): String? = SslCertificate.saveState(certificate)?.getByteArray("x509-certificate")?.let { bytes ->
    MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
}

@Composable
fun DashboardWidget(tile: Tile) {
    val shown = onScreen()
    var seen by remember { mutableStateOf(false) }
    if (shown) seen = true
    Card(title = "Dashboard", detail = DashboardSheet(tile.id), padding = 8.dp) {
        if (seen) Dashboard(tile, shown) else Hint("Dashboard paused")
    }
}

@SuppressLint("SetJavaScriptEnabled", "WebViewClientOnReceivedSslError")
@Composable
private fun Dashboard(tile: Tile, shown: Boolean) {
    val slate = LocalSlate.current
    var page by remember { mutableStateOf<WebView?>(null) }
    LaunchedEffect(page, shown) { page?.run { if (shown) onResume() else onPause() } }
    var attempt by remember { mutableStateOf(0) }
    var failure by remember { mutableStateOf<String?>(null) }
    val known by produceState<HaDashboards?>(null, attempt) {
        failure = null
        value = try {
            wire.decodeFromJsonElement<HaDashboards>(slate.link.act("ha.dashboard"))
        } catch (error: ActionFailed) {
            failure = error.message
            null
        }
    }
    val own = tile[HOME_ADDRESS].trim()
    val address = own.ifEmpty { known?.address.orEmpty() }
    if (address.isEmpty()) return Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Text(failure ?: "Asking the PC for the address", color = LocalPalette.current.muted, style = Type.small, textAlign = TextAlign.Center)
        if (failure != null) TextButton("Try again", icon = "refresh") { attempt++ }
    }
    val url = dashboardUrl(address, tile[HOME_VIEW].ifBlank { known?.views?.firstOrNull()?.path ?: "lovelace" }, tile.shows(HOME_BARS))
    AndroidView(
        { context ->
            WebView(context).apply {
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                webViewClient = object : WebViewClient() {
                    override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
                        val pinned = known?.print
                        if (pinned != null && fingerprint(error.certificate) == pinned) handler.proceed() else handler.cancel()
                    }

                    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                        if (request.isForMainFrame) view.postDelayed({ view.loadUrl(request.url.toString()) }, 15_000)
                    }
                }
                page = this
            }
        },
        Modifier.fillMaxSize(),
        onRelease = WebView::destroy,
    ) { view ->
        if (view.tag != url) {
            view.tag = url
            view.loadUrl(url)
        }
    }
}
