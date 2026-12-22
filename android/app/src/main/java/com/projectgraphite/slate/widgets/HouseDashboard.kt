package com.projectgraphite.slate.widgets

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.PackageManager
import android.net.http.SslCertificate
import android.net.http.SslError
import android.os.Bundle
import android.os.SystemClock
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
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
import com.projectgraphite.slate.board.VOICE_LANGUAGE
import com.projectgraphite.slate.board.VOICE_OFFLINE
import com.projectgraphite.slate.board.VOICE_SPOKEN
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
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
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.onScreen
import kotlinx.coroutines.launch
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import java.security.MessageDigest
import java.util.Locale

private fun fingerprint(certificate: SslCertificate): String? = SslCertificate.saveState(certificate)?.getByteArray("x509-certificate")?.let { bytes ->
    MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
}

@Composable
fun DashboardWidget(tile: Tile) {
    Card(title = "Dashboard", detail = DashboardSheet(tile.id), padding = 8.dp) {
        if (onScreen()) Dashboard(tile) else Hint("Dashboard paused")
    }
}

@SuppressLint("SetJavaScriptEnabled", "WebViewClientOnReceivedSslError")
@Composable
private fun Dashboard(tile: Tile) {
    val slate = LocalSlate.current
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
    var listening by remember { mutableStateOf(false) }
    var heard by remember { mutableStateOf("") }
    var reply by remember { mutableStateOf("") }
    var conversation by remember { mutableStateOf<String?>(null) }
    val shown = onScreen()
    val speaker = remember { mutableStateOf<TextToSpeech?>(null) }
    val recognizer = remember { mutableStateOf<SpeechRecognizer?>(null) }
    val language = tile[VOICE_LANGUAGE].trim().ifEmpty { Locale.getDefault().toLanguageTag() }
    val spoken = tile.shows(VOICE_SPOKEN)

    val say = { text: String ->
        if (spoken) {
            val ready = speaker.value
            if (ready != null) {
                ready.language = Locale.forLanguageTag(language)
                ready.speak(text, TextToSpeech.QUEUE_FLUSH, null, "reply")
            } else speaker.value = TextToSpeech(context.applicationContext) { status ->
                if (status == TextToSpeech.SUCCESS) speaker.value?.run {
                    this.language = Locale.forLanguageTag(language)
                    speak(text, TextToSpeech.QUEUE_FLUSH, null, "reply")
                }
            }
        }
    }
    val ask = { text: String ->
        heard = text
        reply = "Asking Home Assistant"
        slate.scope.launch {
            reply = try {
                val answer = wire.decodeFromJsonElement<HaReply>(
                    slate.link.act("ha.ask") {
                        put("text", text)
                        put("language", language.substringBefore('-'))
                        conversation?.let { put("conversation", it) }
                    },
                )
                conversation = answer.conversation
                say(answer.reply)
                answer.reply
            } catch (error: ActionFailed) {
                error.message.orEmpty()
            }
        }
    }
    val listen = {
        speaker.value?.stop()
        val engine = recognizer.value ?: SpeechRecognizer.createSpeechRecognizer(context).also { recognizer.value = it }
        engine.setRecognitionListener(object : RecognitionListener {
            override fun onResults(results: Bundle) {
                listening = false
                results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.takeIf { it.isNotBlank() }?.let(ask)
            }

            override fun onPartialResults(results: Bundle) {
                results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.let { heard = it }
            }

            override fun onError(error: Int) {
                listening = false
                reply = when (error) {
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> "Nothing was heard"
                    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> "Speech recognition needs a network"
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "Allow the microphone for Slate in Android settings"
                    else -> "Speech recognition failed"
                }
            }

            override fun onReadyForSpeech(params: Bundle?) = Unit
            override fun onBeginningOfSpeech() = Unit
            override fun onRmsChanged(rmsdB: Float) = Unit
            override fun onBufferReceived(buffer: ByteArray?) = Unit
            override fun onEndOfSpeech() = Unit
            override fun onEvent(eventType: Int, params: Bundle?) = Unit
        })
        heard = ""
        reply = ""
        listening = true
        engine.startListening(
            Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE, language)
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, tile[VOICE_OFFLINE] == "yes"),
        )
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) listen() else reply = "Slate needs the microphone to hear you"
    }
    val start = {
        when {
            !SpeechRecognizer.isRecognitionAvailable(context) -> reply = "This tablet has no speech recognition"
            context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED -> listen()
            else -> permission.launch(Manifest.permission.RECORD_AUDIO)
        }
    }
    val stop = { recognizer.value?.stopListening() }

    DisposableEffect(shown) {
        onDispose {
            recognizer.value?.destroy()
            recognizer.value = null
            speaker.value?.shutdown()
            speaker.value = null
            listening = false
        }
    }

    Card(title = "Voice") {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            Box(
                Modifier.size(64.dp).clip(CircleShape).background(if (listening) palette.accent else palette.raised)
                    .semantics {
                        role = Role.Button
                        contentDescription = "Speak to Home Assistant"
                        onClick { if (listening) stop() else start(); true }
                    }
                    .pointerInput(language, spoken) {
                        detectTapGestures(onPress = {
                            if (listening) {
                                stop()
                                return@detectTapGestures
                            }
                            val pressed = SystemClock.elapsedRealtime()
                            start()
                            if (tryAwaitRelease() && SystemClock.elapsedRealtime() - pressed > 600) stop()
                        })
                    },
                Alignment.Center,
            ) { Glyph("mic", tint = if (listening) palette.onInk else palette.ink, size = 28.dp) }
            if (heard.isNotEmpty()) Text(heard, color = palette.muted, style = Type.small, textAlign = TextAlign.Center)
            Text(
                reply.ifEmpty { if (listening) "Listening" else "Tap or hold to speak" },
                Modifier.fillMaxWidth(),
                color = if (reply.isEmpty()) palette.muted else palette.ink,
                style = Type.body,
                textAlign = TextAlign.Center,
            )
        }
    }
}
