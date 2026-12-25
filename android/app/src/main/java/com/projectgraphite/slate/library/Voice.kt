package com.projectgraphite.slate.library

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
import com.projectgraphite.slate.readingTime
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
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray

private const val UNANSWERED = 6_000L
private const val UNHEARD = "Nothing was heard"
const val ANSWERABLE = 12_000L
private val NUMBER = Regex("\\d+")

sealed interface Hearing {
    data object Quiet : Hearing
    data class Listening(val words: String = "", val dictates: Boolean = false) : Hearing
    data class Working(val words: String) : Hearing
    data class Done(val words: String, val did: String) : Hearing {
        val news = did.takeIf { NUMBER.findAll(it).any { number -> number.value.trimStart('0') !in words } }
    }

    sealed interface Open : Hearing
    data object Barred : Open
    data object Missing : Open
    data class Asking(val words: String, val what: String) : Open
    data class Unsure(val words: String, val maybe: List<VoiceGuess>) : Open
}

class Voice(private val slate: Slate) {
    private val now = MutableStateFlow<Hearing>(Hearing.Quiet)
    val hearing: StateFlow<Hearing> = now
    private val volume = MutableStateFlow(0f)
    val loudness: StateFlow<Float> = volume
    private val asked = MutableSharedFlow<List<PcStep>>(extraBufferCapacity = 4)
    val steps: SharedFlow<List<PcStep>> = asked
    var button by mutableStateOf(Rect.Zero)
    private val permitted = MutableStateFlow(slate.mayRecord())
    @Volatile private var refusal: String? = null
    private var held = false
    private var pressed = false
    private var dictates = false
    private var work: Job? = null
    private var closing: Job? = null

    fun start() {
        slate.scope.launch {
            combine(slate.link.state, slate.link.connections, slate.store.board) { state, connection, board -> (connection to board.pages.map { it.id to it.name }).takeIf { state is LinkState.Connected } }
                .distinctUntilChanged().collect { if (it != null) near() else if (now.value is Hearing.Listening) hush(Hearing.Quiet) }
        }
        slate.scope.launch {
            combine(slate.link.state, slate.bridge.inView, slate.link.topics.off.value, permitted) { state, inView, off, permitted ->
                state is LinkState.Connected && inView && permitted && off?.topics?.contains("voice") == false
            }.distinctUntilChanged().collectLatest { if (it) slate.tabletSound.forVoice({ why -> refusal = why }) { level -> volume.value = if (now.value is Hearing.Listening) level else 0f } }
        }
    }

    fun refresh() {
        permitted.value = slate.mayRecord()
        near()
    }

    private fun near() = slate.link.send("voice.near") {
        put("hears", permitted.value)
        put("infers", slate.understanding.here)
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
        if (says("hold") == true) {
            dictates = says("dictates") == true
            if (now.value !is Hearing.Listening) pressed = false
            slate.bridge.light()
            hush(Hearing.Listening(dictates = dictates))
        }
        if (says("hold") == false) hush(Hearing.Quiet)
        if (says("missing") == true) hush(Hearing.Missing)
        if (says("barred") == true) hush(Hearing.Barred)
        message["words"]?.let { hush(Hearing.Listening(it.jsonPrimitive.content, dictates)) }
        message["then"]?.let { asked.tryEmit(wire.decodeFromJsonElement(ListSerializer(PcStep.serializer()), it)) }
        message["answer"]?.let {
            work?.cancel()
            slate.scope.launch { answered(wire.decodeFromJsonElement(VoiceAnswer.serializer(), it)) }
        }
        message["failed"]?.jsonPrimitive?.content?.let { if (it == UNHEARD) hush(Hearing.Quiet) else fail(it) }
    }

    fun press(dictating: Boolean = false) {
        if (slate.link.topics.off.value.value?.topics?.contains("voice") == true) return fail("Voice commands are switched off. Switch them on under Settings, Automations")
        if (slate.link.state.value !is LinkState.Connected) return fail("Voice commands need the PC")
        refresh()
        if (!permitted.value) return hush(Hearing.Barred)
        refusal?.let { return fail(it) }
        held = true
        pressed = true
        dictates = dictating
        slate.link.send("voice.hold") {
            put("on", true)
            put("dictates", dictating)
        }
        hush(Hearing.Listening(dictates = dictating))
        work = slate.scope.launch {
            delay(UNANSWERED)
            fail("The PC did not answer. Try again")
        }
    }

    fun release(tap: Boolean) {
        if (!held) return
        held = false
        letGo(tap)
    }

    private fun letGo(tap: Boolean) = slate.link.send("voice.hold") {
        put("on", false)
        put("tap", tap)
    }

    fun listen(dictating: Boolean = false) {
        press(dictating)
        release(tap = true)
    }

    fun tap() = if (now.value is Hearing.Listening) letGo(tap = false) else listen()

    fun close() {
        held = false
        slate.link.send("voice.hold") {
            put("on", false)
            put("drop", true)
        }
        hush(Hearing.Quiet)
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
                fail(error.message.orEmpty())
            }
        }
    }

    private suspend fun answered(answer: VoiceAnswer) {
        asked.emit(answer.then)
        answer.did?.let { slate.note(it, true) }
        when {
            answer.sure != null -> show(Hearing.Asking(answer.text, answer.sure))
            answer.did != null -> show(Hearing.Done(answer.text, answer.did))
            answer.maybe.isNotEmpty() -> show(Hearing.Unsure(answer.text, answer.maybe))
            pressed -> fail("That is not one of your commands")
            else -> show(Hearing.Quiet)
        }
    }

    private fun fail(why: String) {
        hush(Hearing.Quiet)
        slate.notify(why, false)
    }

    private fun hush(next: Hearing) {
        work?.cancel()
        show(next)
    }

    private fun show(next: Hearing) {
        now.value = next
        closing?.cancel()
        val stays = when (next) {
            is Hearing.Quiet, is Hearing.Listening, is Hearing.Working -> return
            is Hearing.Done -> next.news?.let { readingTime(it, true) } ?: 2_500L
            is Hearing.Open -> ANSWERABLE
        }
        closing = slate.scope.launch {
            delay(stays)
            now.value = Hearing.Quiet
        }
    }
}