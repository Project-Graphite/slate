package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class VoiceCommand(
    val id: String = "",
    val group: String = "",
    val name: String = "",
    val on: Boolean = true,
    val say: List<String> = emptyList(),
    val then: List<PcStep> = emptyList(),
    val ask: Boolean = false,
    val own: Boolean = false,
    val changed: Boolean = false,
) {
    val quoted get() = say.joinToString("  ") { "“$it”" }
}

@Serializable
data class VoiceHeard(val at: Long, val text: String, val did: String? = null, val failed: String? = null)

@Serializable
data class VoiceSlot(val slot: String, val about: String)

@Serializable
data class VoiceModel(val ready: Boolean = true, val size: Long = 0, val done: Long? = null, val failed: String? = null)

@Serializable
data class VoiceState(
    val commands: List<VoiceCommand> = emptyList(),
    val heard: List<VoiceHeard> = emptyList(),
    val quiet: Boolean = true,
    val slots: List<VoiceSlot> = emptyList(),
    val keys: String = "",
    val dictation: String = "",
    val keyword: String = "",
    val trouble: String? = null,
    val dictationTrouble: String? = null,
    val model: VoiceModel = VoiceModel(),
) {
    val shortcut get() = keys.takeIf { trouble == null }?.pressed
    val typingShortcut get() = dictation.takeIf { dictationTrouble == null }?.pressed

    private val String.pressed get() = ifEmpty { null }?.split('+')?.joinToString(" + ") { it.replaceFirstChar(Char::uppercase) }
}

@Serializable
data class VoiceGuess(val name: String = "", val say: String = "", val id: String = "") {
    val whole get() = '{' !in say
}

@Serializable
data class VoiceAnswer(
    val text: String = "",
    val did: String? = null,
    val then: List<PcStep> = emptyList(),
    val answer: String? = null,
    val sure: String? = null,
    val ask: String? = null,
    val choices: List<String> = emptyList(),
    val maybe: List<VoiceGuess> = emptyList(),
    val others: List<VoiceGuess> = emptyList(),
    val undo: Boolean = false,
    val unknown: Boolean = false,
    val memory: Boolean = false,
    val speaks: Long = 0,
) {
    val told get() = listOfNotNull(did, answer).filter(String::isNotEmpty).joinToString(". ")
    val waits get() = ask != null || sure != null
    val whole get() = answer != null || waits || undo || maybe.isNotEmpty() || others.isNotEmpty()
}

@Serializable
data class VoiceWord(val write: String = "", val heard: List<String> = emptyList())

@Serializable
data class VoicePiece(val text: String, val heard: String? = null)

@Serializable
data class VoiceTyped(val at: Long, val said: List<VoicePiece>)

@Serializable
data class VoiceSample(val text: String, val everyday: Boolean = false)

@Serializable
data class VoiceWords(
    val words: List<VoiceWord> = emptyList(),
    val typed: List<VoiceTyped> = emptyList(),
    val learns: Boolean = false,
    val lesson: Int = 0,
    val samples: List<VoiceSample> = emptyList(),
)

class VoiceTopics : TopicFamily() {
    val state = Topic("voice", VoiceState.serializer())
    val words = Topic("words", VoiceWords.serializer())

    override val all: List<Topic<*>> = listOf(state, words)
    override val shownBy = mapOf(Kind.VOICE_COMMANDS to listOf<Topic<*>>(state), Kind.DICTATION to listOf<Topic<*>>(state))
    override val pace = mapOf<Topic<*>, Int>(state to 2_000)
}
