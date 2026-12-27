package com.projectgraphite.slate.tools

import com.projectgraphite.slate.board.CardPlace
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.readingTime
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import java.util.concurrent.atomic.AtomicLong

const val MOST_CARDS = 4
private const val MOST_LASTING = 3
private const val KEPT = 20
private const val READING = 6_000L
private const val A_LETTER = 50L
private const val LONGEST_TITLE = 60
private val sentence = Regex("(?<=[\\p{Ll}\\d”\"%]{2}|\\))\\. (?=[\\p{Lu}“])")

enum class CardTone { DONE, PROBLEM, NEWS, ASKS }

data class CardButton(val label: String, val holds: Boolean = false, val replies: Boolean = false)

data class NoticeCard(
    val title: String,
    val text: String = "",
    val tone: CardTone = CardTone.NEWS,
    val tag: String = "",
    val from: String = "Slate",
    val icon: String = "",
    val opens: Boolean = false,
    val lasts: Boolean = false,
    val urgent: Boolean = false,
    val wakes: Boolean = urgent,
    val whole: Boolean = false,
    val buttons: List<CardButton> = emptyList(),
    val choices: List<String> = emptyList(),
) {
    val acts get() = opens || lasts || buttons.isNotEmpty()

    fun stays(chosen: Int): Long? = when {
        lasts -> null
        acts -> maxOf(chosen * 1_000L, READING + (title.length + text.length) * A_LETTER)
        else -> readingTime("$title $text".trim(), if (tone == CardTone.DONE) true else null, chosen)
    }
}

fun written(text: String): Pair<String, String> {
    val said = text.trim()
    return when {
        '\n' in said -> said.substringBefore('\n').trim() to said.substringAfter('\n').trim()
        said.length <= LONGEST_TITLE -> said to ""
        else -> sentence.find(said)?.takeIf { it.range.first <= LONGEST_TITLE }?.let { said.take(it.range.first) to said.drop(it.range.last + 1) } ?: ("" to said)
    }
}

sealed interface CardEvent {
    data object Opened : CardEvent
    data object Closed : CardEvent
    data class Pressed(val button: Int, val reply: String = "") : CardEvent
}

data class Popped(val id: Long, val card: NoticeCard, val said: Int = 0, val heard: (CardEvent) -> Boolean = { true }) {
    fun holds(other: NoticeCard) = if (other.tag.isEmpty()) card == other else card.tag == other.tag
}

data class CardStack(val shown: List<Popped> = emptyList(), val waiting: List<Popped> = emptyList()) {
    val all get() = shown + waiting

    fun say(new: Popped) = if (shown.any { it.holds(new.card) }) copy(shown = shown.map { if (it.holds(new.card)) it.copy(card = new.card, said = it.said + 1, heard = new.heard) else it })
    else copy(waiting = (waiting.filterNot { it.holds(new.card) } + new).takeLast(KEPT)).filled()

    fun without(leaves: (Popped) -> Boolean) = CardStack(shown.filterNot(leaves), waiting.filterNot(leaves)).filled()

    fun unseen(): CardStack {
        val newest = all.filterNot { it.card.lasts }.takeLast(MOST_CARDS).map(Popped::id)
        return without { !it.card.lasts && it.id !in newest }
    }

    private fun filled(): CardStack {
        var any = MOST_CARDS - shown.size
        var lasting = MOST_LASTING - shown.count { it.card.lasts }
        val (now, later) = waiting.partition { popped ->
            popped.card.urgent || (any > 0 && (!popped.card.lasts || lasting > 0)).also {
                if (!it) return@also
                any--
                if (popped.card.lasts) lasting--
            }
        }
        return CardStack(shown + now, later)
    }
}

class Cards {
    private val now = MutableStateFlow(CardStack())
    private val ids = AtomicLong()
    val stack: StateFlow<CardStack> = now
    @Volatile var seen = true

    fun say(card: NoticeCard, heard: (CardEvent) -> Boolean = { true }) {
        val new = Popped(ids.incrementAndGet(), card, heard = heard)
        now.update { stack -> stack.say(new).let { if (seen) it else it.unseen() } }
    }

    fun close(id: Long) = now.update { stack -> stack.without { it.id == id } }

    fun keep(source: String, cards: Map<NoticeCard, (CardEvent) -> Boolean>) {
        val tags = cards.keys.map(NoticeCard::tag).toSet()
        now.update { stack -> stack.without { it.card.tag.startsWith("$source:") && it.card.tag !in tags } }
        cards.forEach(::say)
    }
}

data class Lifted(val tall: Float, val lift: Float?, val leaves: Boolean = false)

fun lifts(cards: List<Lifted>, gap: Float, frozen: Boolean): List<Float> {
    var next = 0f
    return cards.map { card ->
        if (card.leaves) return@map card.lift ?: next
        (card.lift.takeIf { frozen } ?: next).also { next = maxOf(next, it + card.tall + gap) }
    }
}

data class Area(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val wide get() = right - left
    val high get() = bottom - top

    fun holds(x: Float, y: Float) = x in left..right && y in top..bottom
}

fun Area.at(place: CardPlace, wide: Float, high: Float, lift: Float): Area {
    val x = when (place.across) {
        -1 -> left
        1 -> right - wide
        else -> (left + right - wide) / 2
    }
    val y = if (place.above) top + lift else bottom - lift - high
    return Area(x, y, x + wide, y + high)
}

fun Area.clearOf(dock: Area, side: Side, place: CardPlace, wide: Float, gap: Float): Area {
    if (dock.wide <= 0 || dock.high <= 0) return this
    return when (side) {
        Side.LEFT -> copy(left = maxOf(left, dock.right + gap))
        Side.RIGHT -> copy(right = minOf(right, dock.left - gap))
        Side.TOP -> copy(top = maxOf(top, dock.bottom + gap))
        Side.BOTTOM -> copy(bottom = minOf(bottom, dock.top - gap))
        Side.FLOATING, Side.HIDDEN -> {
            val card = at(place, wide, 0f, 0f)
            if (place.above || card.left >= dock.right + gap || card.right <= dock.left - gap) this else copy(bottom = minOf(bottom, dock.top - gap))
        }
    }
}
