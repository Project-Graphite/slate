package com.projectgraphite.slate.library

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognitionService
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.PcStep
import com.projectgraphite.slate.link.VoiceAnswer
import com.projectgraphite.slate.link.VoiceGuess
import com.projectgraphite.slate.link.wire
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.util.Locale

private const val LONGEST = 15_000L
private const val LANGUAGE_MISSING = 12
private const val LANGUAGE_UNREADY = 13
private val SPEECH_SERVICES = ComponentName("com.google.android.tts", "com.google.android.apps.speech.tts.googletts.service.GoogleTTSRecognitionService")

sealed interface Hearing {
    data object Quiet : Hearing
    data object Barred : Hearing
    data class Listening(val words: String = "") : Hearing
    data class Working(val words: String) : Hearing
    data class Done(val words: String, val did: String) : Hearing
    data class Asking(val words: String, val what: String) : Hearing
    data class Unsure(val words: String, val maybe: List<VoiceGuess>) : Hearing
    data class Failed(val why: String) : Hearing
}

fun englishes(own: String) = listOf(own, "en-GB", "en-US").filter { it.startsWith("en-") }.distinct()

class Voice(private val context: Context, private val slate: Slate) {
    private val now = MutableStateFlow<Hearing>(Hearing.Quiet)
    val hearing: StateFlow<Hearing> = now
    private val volume = MutableStateFlow(0f)
    val loudness: StateFlow<Float> = volume
    private val asked = MutableSharedFlow<List<PcStep>>(extraBufferCapacity = 4)
    val steps: SharedFlow<List<PcStep>> = asked
    private var languages = englishes(Locale.getDefault().toLanguageTag())
    private var recognizer: SpeechRecognizer? = null
    private var ears: Ears? = null
    private var work: Job? = null
    private var closing: Job? = null

    fun receive(message: JsonObject) {
        if (message["do"]?.jsonPrimitive?.contentOrNull == "listen") listen()
        message["then"]?.let { asked.tryEmit(wire.decodeFromJsonElement(ListSerializer(PcStep.serializer()), it)) }
    }

    fun tap() {
        if (now.value is Hearing.Listening) recognizer?.stopListening() else listen()
    }

    fun listen() {
        stop()
        if (!slate.mayRecord()) return show(Hearing.Barred)
        if (slate.link.topics.off.value.value?.topics?.contains("voice") == true) return show(Hearing.Failed("Voice commands are switched off. Switch them on under Settings, Automations"))
        if (slate.link.state.value !is LinkState.Connected) return show(Hearing.Failed("Voice commands need the PC"))
        if (slate.tabletSound.speaking.value) return show(Hearing.Failed("The microphone of this device is in use for the PC. Stop that first"))
        val made = recognizer() ?: return show(Hearing.Failed("This device cannot turn speech into text by itself. Install or update Speech Recognition and Synthesis from Google"))
        recognizer = made
        slate.link.send("voice.listening") { put("on", true) }
        slate.bridge.light()
        show(Hearing.Listening())
        hear(made)
        work = slate.scope.launch {
            delay(LONGEST)
            made.stopListening()
        }
    }

    fun say(texts: List<String>, sure: Boolean = false) {
        stop()
        show(Hearing.Working(texts.first()))
        work = slate.scope.launch {
            show(
                try {
                    val answer = slate.link.act("voice.heard") {
                        put("sure", sure)
                        putJsonArray("texts") { texts.forEach { add(it) } }
                        putJsonArray("pages") {
                            slate.store.board.value.pages.forEach {
                                addJsonObject {
                                    put("id", it.id)
                                    put("name", it.name)
                                }
                            }
                        }
                    }.let { wire.decodeFromJsonElement(VoiceAnswer.serializer(), it) }
                    asked.emit(answer.then)
                    when {
                        answer.sure != null -> Hearing.Asking(answer.text, answer.sure)
                        answer.did != null -> Hearing.Done(answer.text, answer.did)
                        else -> Hearing.Unsure(answer.text, answer.maybe)
                    }
                } catch (error: ActionFailed) {
                    Hearing.Failed(error.message.orEmpty())
                },
            )
        }
    }

    fun close() {
        stop()
        show(Hearing.Quiet)
    }

    private fun stop() {
        work?.cancel()
        ears = null
        if (recognizer == null) return
        recognizer?.destroy()
        recognizer = null
        volume.value = 0f
        slate.link.send("voice.listening") { put("on", false) }
    }

    private fun show(next: Hearing) {
        now.value = next
        closing?.cancel()
        val stays = when (next) {
            is Hearing.Quiet, is Hearing.Listening, is Hearing.Working -> return
            is Hearing.Done -> 2_500L
            else -> 12_000L
        }
        closing = slate.scope.launch {
            delay(stays)
            now.value = Hearing.Quiet
        }
    }

    private fun recognizer() = when {
        Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context) -> SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        context.packageManager.queryIntentServices(Intent(RecognitionService.SERVICE_INTERFACE), 0).any { it.serviceInfo.packageName == SPEECH_SERVICES.packageName } ->
            SpeechRecognizer.createSpeechRecognizer(context, SPEECH_SERVICES)
        else -> null
    }

    private fun hear(with: SpeechRecognizer) {
        val fresh = Ears()
        ears = fresh
        with.setRecognitionListener(fresh)
        with.startListening(
            Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE, languages.first())
                .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 5),
        )
    }

    private inner class Ears : RecognitionListener {
        private var words = ""

        private fun texts(results: Bundle?) = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION).orEmpty().filter { it.isNotBlank() }

        private fun understand(texts: List<String>) = if (texts.isEmpty()) {
            stop()
            show(Hearing.Failed("Nothing was heard"))
        } else say(texts)

        override fun onPartialResults(results: Bundle?) {
            if (ears !== this) return
            words = texts(results).firstOrNull() ?: return
            now.value = Hearing.Listening(words)
        }

        override fun onResults(results: Bundle?) {
            if (ears === this) understand(texts(results).ifEmpty { listOfNotNull(words.ifEmpty { null }) })
        }

        override fun onRmsChanged(level: Float) {
            if (ears === this) volume.value = ((level + 2) / 12).coerceIn(0f, 1f)
        }

        override fun onError(error: Int) {
            if (ears !== this) return
            when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> understand(listOfNotNull(words.ifEmpty { null }))
                LANGUAGE_MISSING, LANGUAGE_UNREADY -> {
                    languages = languages.drop(1)
                    val known = recognizer
                    if (languages.isNotEmpty() && known != null) return hear(known)
                    languages = englishes(Locale.getDefault().toLanguageTag())
                    stop()
                    show(Hearing.Failed("English speech is not on this device yet. Download it in Android's settings, under On-device speech recognition"))
                }
                else -> {
                    stop()
                    show(Hearing.Failed("The device could not listen (error $error). Try again"))
                }
            }
        }

        override fun onReadyForSpeech(params: Bundle?) = Unit
        override fun onBeginningOfSpeech() = Unit
        override fun onBufferReceived(buffer: ByteArray?) = Unit
        override fun onEndOfSpeech() = Unit
        override fun onEvent(type: Int, params: Bundle?) = Unit
    }
}
