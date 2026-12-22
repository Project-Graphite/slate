package com.projectgraphite.slate.widgets

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.DICTATION_AFTER
import com.projectgraphite.slate.board.DICTATION_LANGUAGE
import com.projectgraphite.slate.board.DICTATION_OFFLINE
import com.projectgraphite.slate.board.DICTATION_WORDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.punctuated
import com.projectgraphite.slate.link.typedLength
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Type
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

private class Dictating(private val context: Context, private val slate: Slate) {
    var listening by mutableStateOf(false)
        private set
    var heard by mutableStateOf("")
        private set
    var typed by mutableStateOf("")
        private set
    var trouble by mutableStateOf<String?>(null)
    private var recogniser: SpeechRecognizer? = null

    fun start(tile: Tile) {
        val alone = tile[DICTATION_OFFLINE] == "yes"
        val here = alone && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && SpeechRecognizer.isOnDeviceRecognitionAvailable(context)
        if (alone && !here) {
            trouble = "This tablet cannot turn speech into text by itself"
            return
        }
        if (!alone && !SpeechRecognizer.isRecognitionAvailable(context)) {
            trouble = "This tablet has no speech recognition. Install or turn on Google's speech services"
            return
        }
        close()
        val made = if (here && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        else SpeechRecognizer.createSpeechRecognizer(context)
        made.setRecognitionListener(object : RecognitionListener {
            override fun onPartialResults(partialResults: Bundle) {
                first(partialResults)?.let { heard = it }
            }

            override fun onResults(results: Bundle) {
                listening = false
                val said = first(results).orEmpty()
                if (said.isBlank()) trouble = "Nothing was heard"
                else type(if (tile[DICTATION_WORDS] == "yes") punctuated(said) else said, tile[DICTATION_AFTER])
            }

            override fun onError(error: Int) {
                listening = false
                trouble = when (error) {
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> "Nothing was heard"
                    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> "Speech recognition needs the network"
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> "Speech recognition may not use the microphone"
                    12, 13 -> "That language is not on this tablet"
                    else -> "Speech recognition stopped (code $error)"
                }
            }

            override fun onReadyForSpeech(params: Bundle?) = Unit
            override fun onBeginningOfSpeech() = Unit
            override fun onRmsChanged(rmsdB: Float) = Unit
            override fun onBufferReceived(buffer: ByteArray?) = Unit
            override fun onEndOfSpeech() = Unit
            override fun onEvent(eventType: Int, params: Bundle?) = Unit
        })
        val ask = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        if (tile[DICTATION_LANGUAGE].isNotEmpty()) ask.putExtra(RecognizerIntent.EXTRA_LANGUAGE, tile[DICTATION_LANGUAGE])
        recogniser = made
        heard = ""
        trouble = null
        listening = true
        made.startListening(ask)
    }

    fun stop() {
        recogniser?.stopListening()
    }

    fun close() {
        recogniser?.destroy()
        recogniser = null
        listening = false
    }

    fun undo() {
        val count = typedLength(typed)
        slate.scope.launch { if (slate.perform("input.erase") { put("count", count) }) typed = "" }
    }

    private fun first(results: Bundle) = results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()

    private fun type(text: String, after: String) {
        val out = if (after == "space") "$text " else text
        heard = text
        slate.scope.launch {
            if (!slate.perform("input.text") { put("text", out) }) return@launch
            typed = out
            if (after == "enter" && slate.perform("input.press") { put("keys", "enter") }) typed = ""
        }
    }
}

@Composable
fun DictationWidget(tile: Tile) = Card(padding = 12.dp) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val palette = LocalPalette.current
    val dictating = remember { Dictating(context.applicationContext, slate) }
    DisposableEffect(dictating) { onDispose(dictating::close) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed ->
        if (allowed) dictating.start(tile) else dictating.trouble = "Allow the microphone for Slate in Android's settings to dictate"
    }
    val listen = {
        if (dictating.listening) dictating.stop()
        else if (ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) dictating.start(tile)
        else permission.launch(Manifest.permission.RECORD_AUDIO)
    }
    val words = dictating.trouble ?: dictating.heard.ifEmpty { if (dictating.listening) "Listening" else "Tap the microphone and speak" }
    val ink = if (dictating.trouble != null) palette.danger else if (dictating.heard.isEmpty()) palette.muted else palette.ink
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val buttons = @Composable { size: Int ->
            GlyphButton(if (dictating.listening) "micOff" else "mic", if (dictating.listening) "Stop listening" else "Dictate", size = size.dp, glyph = (size / 2).dp, active = dictating.listening, onClick = listen)
        }
        if (maxHeight < 150.dp) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            buttons(56)
            Text(words, Modifier.weight(1f), color = ink, style = Type.small, maxLines = 4, overflow = TextOverflow.Ellipsis)
        }
        else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            Text(words, Modifier.weight(1f).fillMaxWidth(), color = ink, style = Type.body, textAlign = TextAlign.Center, overflow = TextOverflow.Ellipsis)
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                GlyphButton("back", "Undo what was typed", enabled = dictating.typed.isNotEmpty(), onClick = dictating::undo)
                buttons(72)
                GlyphButton("check", "Press Enter") { slate.act("input.press") { put("keys", "enter") } }
            }
        }
    }
}
