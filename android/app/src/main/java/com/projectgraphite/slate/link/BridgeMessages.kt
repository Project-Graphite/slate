package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class PcNotice(
    val id: Long = 0,
    val app: String = "",
    val appId: String = "",
    val title: String = "",
    val text: String = "",
    val at: Long = 0,
    val code: String? = null,
)

@Serializable
data class PcNotices(
    val on: Boolean = false,
    val why: String? = null,
    val items: List<PcNotice> = emptyList(),
    val skipped: List<String> = emptyList(),
)

@Serializable
data class Dictation(val running: Boolean = false)

class BridgeTopics : TopicFamily() {
    val notices = Topic("notices", PcNotices.serializer())
    val dictation = Topic("dictation", Dictation.serializer())
    override val all: List<Topic<*>> = listOf(notices, dictation)
    override val shownBy = mapOf(Kind.PC_NOTICES to listOf<Topic<*>>(notices), Kind.DICTATION to listOf<Topic<*>>(dictation))
    override val pace = mapOf<Topic<*>, Int>(notices to 3_000, dictation to 1_000)
}

fun arrivals(known: Set<Long>?, items: List<PcNotice>): List<PcNotice> =
    if (known == null) emptyList() else items.filterNot { it.id in known }.sortedBy { it.at }

private val spoken = listOf(
    "new paragraph" to "\n\n",
    "new line" to "\n",
    "question mark" to "?",
    "exclamation mark" to "!",
    "exclamation point" to "!",
    "full stop" to ".",
    "semicolon" to ";",
    "open quote" to " \"",
    "close quote" to "\"",
    "open bracket" to " (",
    "close bracket" to ")",
    "comma" to ",",
    "period" to ".",
    "colon" to ":",
    "hyphen" to "-",
)

fun punctuated(heard: String): String {
    val marked = spoken.fold(heard) { text, (word, mark) ->
        Regex("\\s*\\b$word\\b", RegexOption.IGNORE_CASE).replace(text) { mark }
    }
    return marked
        .replace(Regex("(\\n|\\(|\\s\"|^\")[ \\t]+"), "$1")
        .replace(Regex("-[ \\t]+"), "-")
        .replace(Regex("([.?!]\\s+|\\n)(\\p{Ll})")) { it.groupValues[1] + it.groupValues[2].uppercase() }
}

fun typedLength(text: String) = text.codePointCount(0, text.length)
