package com.projectgraphite.slate.widgets

import androidx.compose.runtime.LaunchedEffect
import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.net.http.SslCertificate
import android.media.MediaPlayer
import android.net.http.SslError
import android.os.SystemClock
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.HOME_ADDRESS
import com.projectgraphite.slate.board.HOME_BARS
import com.projectgraphite.slate.board.HOME_VIEW
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.VOICE_ASSISTANT
import com.projectgraphite.slate.board.VOICE_SPOKEN
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.library.assist
import com.projectgraphite.slate.library.playAnswer
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.HaDashboards
import com.projectgraphite.slate.link.HaReply
import com.projectgraphite.slate.link.dashboardUrl
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.DashboardSheet
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.TextBox
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.onScreen
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import java.io.IOException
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

@Composable
fun HomeVoiceWidget(tile: Tile) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val palette = LocalPalette.current
    var listening by remember { mutableStateOf<Job?>(null) }
    var finished by remember { mutableStateOf(false) }
    var heard by remember { mutableStateOf("") }
    var reply by remember { mutableStateOf("") }
    var typed by remember { mutableStateOf("") }
    var conversation by remember { mutableStateOf<String?>(null) }
    val shown = onScreen()
    val player = remember { mutableStateOf<MediaPlayer?>(null) }
    val assistant = tile[VOICE_ASSISTANT].trim()
    val spoken = tile.shows(VOICE_SPOKEN)

    val hush = {
        player.value?.release()
        player.value = null
    }
    val answered = { answer: HaReply ->
        conversation = answer.conversation
        reply = answer.reply.orEmpty()
        answer.silent?.let { slate.notify(it, false) }
        answer.sound?.takeIf { spoken }?.let { player.value = playAnswer(it) }
    }
    val ask = { text: String ->
        hush()
        heard = text
        reply = "Asking Home Assistant"
        slate.scope.launch {
            try {
                answered(
                    wire.decodeFromJsonElement<HaReply>(
                        slate.link.act("ha.ask") {
                            put("text", text)
                            put("speak", spoken)
                            put("assistant", assistant)
                            conversation?.let { put("conversation", it) }
                        },
                    ),
                )
            } catch (error: ActionFailed) {
                reply = error.message.orEmpty()
            }
        }
    }
    val listen = {
        hush()
        heard = ""
        reply = ""
        finished = false
        listening = slate.scope.launch {
            try {
                answered(assist(slate.link, assistant, conversation, { finished }) { heard = it })
            } catch (error: ActionFailed) {
                reply = error.message.orEmpty()
            } catch (error: IOException) {
                reply = error.message ?: "The PC could not be reached"
            } finally {
                listening = null
            }
        }
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) listen() else reply = "Slate needs the microphone to hear you"
    }
    val start = {
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) listen()
        else permission.launch(Manifest.permission.RECORD_AUDIO)
    }

    DisposableEffect(shown) {
        onDispose {
            listening?.cancel()
            hush()
        }
    }

    Card(title = "Voice") {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Box(
                Modifier.size(64.dp).clip(CircleShape).background(if (listening != null) palette.accent else palette.raised)
                    .semantics {
                        role = Role.Button
                        contentDescription = "Speak to Home Assistant"
                        onClick { if (listening != null) finished = true else start(); true }
                    }
                    .pointerInput(assistant, spoken) {
                        detectTapGestures(onPress = {
                            if (listening != null) {
                                finished = true
                                return@detectTapGestures
                            }
                            val pressed = SystemClock.elapsedRealtime()
                            start()
                            if (tryAwaitRelease() && SystemClock.elapsedRealtime() - pressed > 600) finished = true
                        })
                    },
                Alignment.Center,
            ) { Glyph("mic", tint = if (listening != null) palette.onInk else palette.ink, size = 28.dp) }
            if (heard.isNotEmpty()) Text(heard, color = palette.muted, style = Type.small, textAlign = TextAlign.Center)
            Text(
                reply.ifEmpty { if (listening != null) "Listening" else "Tap or hold to speak" },
                Modifier.fillMaxWidth(),
                color = if (reply.isEmpty()) palette.muted else palette.ink,
                style = Type.body,
                textAlign = TextAlign.Center,
            )
            TextBox(typed, "Or type a sentence") { typed = it }
            if (typed.isNotBlank()) TextButton("Ask", icon = "send") {
                ask(typed)
                typed = ""
            }
        }
    }
}
