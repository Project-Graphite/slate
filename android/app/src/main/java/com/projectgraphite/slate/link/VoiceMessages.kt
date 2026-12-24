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
    val trouble: List<String?> = emptyList(),
    val model: VoiceModel = VoiceModel(),
) {
    val shortcut get() = shown(keys, 0)
    val typing get() = shown(dictation, 1)

    private fun shown(keys: String, at: Int) = keys.takeIf { it.isNotEmpty() && trouble.getOrNull(at) == null }?.split('+')?.joinToString(" + ") { it.replaceFirstChar(Char::uppercase) }
}

@Serializable
data class VoiceGuess(val name: String, val say: String) {
    val whole get() = '{' !in say
}

@Serializable
data class VoiceAnswer(
    val text: String,
    val did: String? = null,
    val then: List<PcStep> = emptyList(),
    val sure: String? = null,
    val maybe: List<VoiceGuess> = emptyList(),
)

class VoiceTopics : TopicFamily() {
    val state = Topic("voice", VoiceState.serializer())

    override val all = listOf(state)
    override val shownBy = mapOf(Kind.VOICE_COMMANDS to listOf(state))
    override val pace = mapOf<Topic<*>, Int>(state to 2_000)
}
