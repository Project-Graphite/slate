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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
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
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.float
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.util.Locale

private const val LONGEST = 40_000L
private const val SLOWEST = 4_000L
private const val UNANSWERED = 2_000L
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

fun continued(before: List<String>, next: List<String>) = if (before.isEmpty()) next else if (next.isEmpty()) before else next.map { "${before.first()} $it" }

class Voice(private val context: Context, private val slate: Slate) {
    private val now = MutableStateFlow<Hearing>(Hearing.Quiet)
    val hearing: StateFlow<Hearing> = now
    private val volume = MutableStateFlow(0f)
    val loudness: StateFlow<Float> = volume
    private val asked = MutableSharedFlow<List<PcStep>>(extraBufferCapacity = 4)
    val steps: SharedFlow<List<PcStep>> = asked
    var button by mutableStateOf(Rect.Zero)
    private val keyword = MutableStateFlow("")
    private var languages = englishes(Locale.getDefault().toLanguageTag())
    private var recognizer: SpeechRecognizer? = null
    private var ears: Ears? = null
    private var own = emptyList<String>()
    private var alone = false
    private var over = false
    private var held = false
    private var trouble: String? = null
    private var work: Job? = null
    private var closing: Job? = null

    private val listens get() = slate.mayRecord() && !slate.tabletSound.speaking.value && available() != null

    fun start() {
        slate.scope.launch {
            combine(slate.link.state, slate.store.board, slate.tabletSound.speaking) { state, board, speaking -> (board.pages.map { it.id to it.name } to speaking).takeIf { state is LinkState.Connected } }
                .distinctUntilChanged().collect { if (it != null) near() }
        }
        slate.scope.launch {
            combine(keyword, slate.link.state, now, slate.bridge.inView) { word, state, hearing, inView ->
                word.isNotEmpty() && state is LinkState.Connected && inView && hearing !is Hearing.Listening && hearing !is Hearing.Working && slate.mayRecord()
            }.distinctUntilChanged().collectLatest { if (it) slate.tabletSound.forKeyword() }
        }
    }

    private fun near() = slate.link.send("voice.near") {
        put("hears", listens)
        putPages()
    }

    private fun JsonObjectBuilder.putPages() = putJsonArray("pages") {
        slate.store.board.value.pages.forEach {
            addJsonObject {
                put("id", it.id)
                put("name", it.name)
            }
        }
    }

    fun receive(message: JsonObject) {
        fun says(key: String) = message[key]?.jsonPrimitive?.booleanOrNull
        message["keyword"]?.let { keyword.value = it.jsonPrimitive.content }
        message["then"]?.let { asked.tryEmit(wire.decodeFromJsonElement(ListSerializer(PcStep.serializer()), it)) }
        message["answer"]?.let {
            work?.cancel()
            slate.scope.launch { answered(wire.decodeFromJsonElement(VoiceAnswer.serializer(), it)) }
        }
        message["failed"]?.let { fail(it.jsonPrimitive.content) }
        message["level"]?.let { if (now.value is Hearing.Listening) volume.value = (it.jsonPrimitive.float * 8).coerceIn(0f, 1f) }
        if (says("hold") == true) alongside()
        if (says("hold") == false) hush(Hearing.Quiet)
        if (says("alone") == true) onlyHere()
        if (says("yours") == true) finish()
        if (message["do"]?.jsonPrimitive?.contentOrNull == "listen") listen()
    }

    fun press() {
        hush(Hearing.Quiet)
        if (slate.link.topics.off.value.value?.topics?.contains("voice") == true) return fail("Voice commands are switched off. Switch them on under Settings, Automations")
        if (slate.link.state.value !is LinkState.Connected) return fail("Voice commands need the PC")
        held = true
        near()
        slate.link.send("voice.hold") { put("on", true) }
        show(Hearing.Listening())
        work = slate.scope.launch {
            delay(UNANSWERED)
            fail("The PC did not answer. Try again")
        }
    }

    fun release(tap: Boolean) {
        if (!held) return
        held = tap
        slate.link.send("voice.hold") {
            put("on", false)
            put("tap", tap)
        }
    }

    fun listen() {
        press()
        release(tap = true)
    }

    fun tap() {
        held = true
        if (now.value is Hearing.Listening) release(tap = false) else listen()
    }

    fun close() {
        held = false
        drop()
        hush(Hearing.Quiet)
    }

    private fun drop() = slate.link.send("voice.hold") {
        put("on", false)
        put("drop", true)
    }

    private fun alongside() {
        hush(Hearing.Listening())
        slate.bridge.light()
        if (listens) available()?.invoke()?.let {
            recognizer = it
            hear(it)
        }
        work = slate.scope.launch {
            delay(LONGEST)
            close()
        }
    }

    private fun onlyHere() {
        alone = true
        if (recognizer == null) unheard()
    }

    private fun finish() {
        over = true
        show(Hearing.Working((now.value as? Hearing.Listening)?.words.orEmpty()))
        val open = recognizer ?: return unheard()
        open.stopListening()
        work?.cancel()
        work = slate.scope.launch {
            delay(SLOWEST)
            unheard()
        }
    }

    private fun understood(texts: List<String>) {
        own = continued(own, texts)
        if (over || alone && own.isNotEmpty()) unheard() else recognizer?.let(::hear)
    }

    private fun unheard() {
        val texts = own
        when {
            texts.isNotEmpty() -> say(texts)
            !slate.mayRecord() -> hush(Hearing.Barred)
            available() == null -> fail("This device cannot turn speech into text by itself. Install or update Speech Recognition and Synthesis from Google")
            else -> fail(trouble ?: "Nothing was heard")
        }
    }

    fun say(texts: List<String>, sure: Boolean = false) {
        hush(Hearing.Working(texts.first()))
        work = slate.scope.launch {
            try {
                answered(
                    slate.link.act("voice.heard") {
                        put("sure", sure)
                        putJsonArray("texts") { texts.forEach { add(it) } }
                        putPages()
                    }.let { wire.decodeFromJsonElement(VoiceAnswer.serializer(), it) },
                )
            } catch (error: ActionFailed) {
                show(Hearing.Failed(error.message.orEmpty()))
            }
        }
    }

    private suspend fun answered(answer: VoiceAnswer) {
        silence()
        asked.emit(answer.then)
        show(
            when {
                answer.sure != null -> Hearing.Asking(answer.text, answer.sure)
                answer.did != null -> Hearing.Done(answer.text, answer.did)
                else -> Hearing.Unsure(answer.text, answer.maybe)
            },
        )
    }

    private fun fail(why: String) = hush(Hearing.Failed(why))

    private fun hush(next: Hearing) {
        work?.cancel()
        silence()
        show(next)
    }

    private fun silence() {
        if (alone) drop()
        ears = null
        trouble = null
        own = emptyList()
        alone = false
        over = false
        recognizer?.destroy()
        recognizer = null
        volume.value = 0f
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

    private fun available(): (() -> SpeechRecognizer)? = when {
        Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context) -> ({ SpeechRecognizer.createOnDeviceSpeechRecognizer(context) })
        context.packageManager.queryIntentServices(Intent(RecognitionService.SERVICE_INTERFACE), 0).any { it.serviceInfo.packageName == SPEECH_SERVICES.packageName } ->
            ({ SpeechRecognizer.createSpeechRecognizer(context, SPEECH_SERVICES) })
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

        override fun onPartialResults(results: Bundle?) {
            if (ears !== this) return
            words = texts(results).firstOrNull() ?: return
            val all = continued(own, listOf(words)).first()
            now.value = if (over) Hearing.Working(all) else Hearing.Listening(all)
        }

        override fun onResults(results: Bundle?) {
            if (ears === this) understood(texts(results).ifEmpty { listOfNotNull(words.ifEmpty { null }) })
        }

        override fun onError(error: Int) {
            if (ears !== this) return
            when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> understood(listOfNotNull(words.ifEmpty { null }))
                LANGUAGE_MISSING, LANGUAGE_UNREADY -> {
                    languages = languages.drop(1)
                    val known = recognizer
                    if (languages.isNotEmpty() && known != null) return hear(known)
                    languages = englishes(Locale.getDefault().toLanguageTag())
                    deaf("English speech is not on this device yet. Download it in Android's settings, under On-device speech recognition")
                }
                else -> deaf("The device could not listen (error $error). Try again")
            }
        }

        private fun deaf(why: String) {
            recognizer?.destroy()
            recognizer = null
            trouble = why
            if (alone || over) unheard()
        }

        override fun onRmsChanged(level: Float) = Unit
        override fun onReadyForSpeech(params: Bundle?) = Unit
        override fun onBeginningOfSpeech() = Unit
        override fun onBufferReceived(buffer: ByteArray?) = Unit
        override fun onEndOfSpeech() = Unit
        override fun onEvent(type: Int, params: Bundle?) = Unit
    }
}
