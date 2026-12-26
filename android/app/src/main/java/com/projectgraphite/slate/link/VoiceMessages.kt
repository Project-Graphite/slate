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
    val shortcut get() = keys.takeIf { it.isNotEmpty() && trouble == null }?.split('+')?.joinToString(" + ") { it.replaceFirstChar(Char::uppercase) }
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
    val speaks: Long = 0,
) {
    val told get() = listOfNotNull(did, answer).filter(String::isNotEmpty).joinToString(". ")
    val waits get() = ask != null || sure != null
    val whole get() = answer != null || waits || undo || maybe.isNotEmpty() || others.isNotEmpty()
}

class VoiceTopics : TopicFamily() {
    val state = Topic("voice", VoiceState.serializer())

    override val all = listOf(state)
    override val shownBy = mapOf(Kind.VOICE_COMMANDS to listOf(state))
    override val pace = mapOf<Topic<*>, Int>(state to 2_000)
}
