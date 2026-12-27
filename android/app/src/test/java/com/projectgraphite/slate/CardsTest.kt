package com.projectgraphite.slate

import androidx.compose.ui.graphics.Color
import com.projectgraphite.slate.board.AodPicture
import com.projectgraphite.slate.board.CardPlace
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Side
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.glance
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.link.Asking
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.Area
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.CardStack
import com.projectgraphite.slate.tools.CardTone
import com.projectgraphite.slate.tools.Cards
import com.projectgraphite.slate.tools.Lifted
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.tools.at
import com.projectgraphite.slate.tools.clearOf
import com.projectgraphite.slate.tools.lifts
import com.projectgraphite.slate.tools.written
import com.projectgraphite.slate.ui.card
import com.projectgraphite.slate.ui.contrastOf
import com.projectgraphite.slate.ui.pictures
import com.projectgraphite.slate.ui.veilOver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CardsTest {
    private val CardStack.titles get() = shown.map { it.card.title }

    @Test
    fun `a card one can answer stays as long as on the PC and a lasting one until it is answered`() {
        assertEquals(4_000L, NoticeCard("Saved", tone = CardTone.DONE).stays(4))
        assertEquals(6_000L, NoticeCard("The PC is away", tone = CardTone.PROBLEM).stays(4))
        assertEquals(6_200L, NoticeCard("Mail", opens = true).stays(4))
        assertEquals(11_000L, NoticeCard("", "a".repeat(100), buttons = listOf(CardButton("Copy"))).stays(4))
        assertEquals(20_000L, NoticeCard("Mail", opens = true).stays(20))
        assertNull(NoticeCard("Wants to use Bash", lasts = true).stays(4))
    }

    @Test
    fun `the first line is the title and long words without one are split at a sentence`() {
        assertEquals("Mail" to "Anna: see you at eight\nBring the notes", written(" Mail\nAnna: see you at eight\nBring the notes "))
        assertEquals("Copied. Paste it on any page" to "", written("Copied. Paste it on any page"))
        assertEquals("Not allowed" to "You can still allow it in Android's settings, under Apps, Slate", written("Not allowed. You can still allow it in Android's settings, under Apps, Slate"))
        val song = "Playing Mr. Brightside by The Killers from the album Hot Fuss in Your library"
        assertEquals("" to song, written(song))
    }

    @Test
    fun `at most four cards show, three of them lasting, and the next comes when one leaves`() {
        val cards = Cards()
        listOf("a", "b", "c", "d").forEach { cards.say(NoticeCard(it, tag = it, lasts = true)) }
        listOf("e", "f").forEach { cards.say(NoticeCard(it)) }
        assertEquals(listOf("a", "b", "c", "e"), cards.stack.value.titles)
        cards.close(cards.stack.value.shown.first { it.card.title == "b" }.id)
        assertEquals(listOf("a", "c", "e", "d"), cards.stack.value.titles)
        cards.say(NoticeCard("Alarm", tag = "ring", lasts = true, urgent = true))
        assertEquals(listOf("a", "c", "e", "d", "Alarm"), cards.stack.value.titles)
    }

    @Test
    fun `a newer card with the same tag takes the place of the older`() {
        val cards = Cards()
        cards.say(NoticeCard("One new", tag = "mail"))
        cards.say(NoticeCard("Saved"))
        cards.say(NoticeCard("Two new", tag = "mail"))
        cards.say(NoticeCard("Saved"))
        assertEquals(listOf("Two new", "Saved"), cards.stack.value.titles)
        assertEquals(listOf(1, 1), cards.stack.value.shown.map { it.said })
    }

    @Test
    fun `what came while nobody looked keeps the requests and the newest four`() {
        val cards = Cards()
        cards.seen = false
        cards.say(NoticeCard("Asks", tag = "ask:1", lasts = true))
        (1..9).forEach { cards.say(NoticeCard("$it")) }
        assertEquals(listOf("Asks", "6", "7", "8", "9"), cards.stack.value.all.map { it.card.title }.sortedBy { it != "Asks" })
    }

    @Test
    fun `a source takes back only its own cards and a kept card hears its newest listener`() {
        val cards = Cards()
        val heard = mutableListOf<String>()
        val listener = { name: String -> { _: CardEvent -> heard.add(name) } }
        cards.say(NoticeCard("Saved"))
        cards.keep("ask", mapOf(NoticeCard("One", tag = "ask:1", lasts = true) to listener("old"), NoticeCard("Two", tag = "ask:2", lasts = true) to listener("two")))
        cards.keep("ask", mapOf(NoticeCard("One", tag = "ask:1", lasts = true) to listener("new")))
        assertEquals(listOf("Saved", "One"), cards.stack.value.titles)
        cards.stack.value.shown.last().heard(CardEvent.Closed)
        assertEquals(listOf("new"), heard)
    }

    @Test
    fun `the others close the gap of a card that leaves, but not under a finger`() {
        val three = listOf(Lifted(100f, 0f, leaves = true), Lifted(60f, 108f), Lifted(80f, null))
        assertEquals(listOf(0f, 0f, 68f), lifts(three, 8f, frozen = false))
        assertEquals(listOf(0f, 108f, 176f), lifts(three, 8f, frozen = true))
    }

    @Test
    fun `cards sit in the chosen place and grow away from the edge`() {
        val room = Area(16f, 16f, 1317f, 784f)
        assertEquals(Area(16f, 16f, 316f, 116f), room.at(CardPlace.TOP_LEFT, 300f, 100f, 0f))
        assertEquals(Area(516.5f, 124f, 816.5f, 224f), room.at(CardPlace.TOP, 300f, 100f, 108f))
        assertEquals(Area(1017f, 576f, 1317f, 676f), room.at(CardPlace.BOTTOM_RIGHT, 300f, 100f, 108f))
    }

    @Test
    fun `a card keeps clear of the dock wherever it is`() {
        val room = Area(16f, 16f, 1317f, 784f)
        val floating = Area(500f, 730f, 833f, 790f)
        assertEquals(722f, room.clearOf(floating, Side.FLOATING, CardPlace.BOTTOM, 396f, 8f).bottom)
        assertEquals(room, room.clearOf(floating, Side.FLOATING, CardPlace.BOTTOM_LEFT, 396f, 8f))
        assertEquals(room, room.clearOf(floating, Side.FLOATING, CardPlace.TOP, 396f, 8f))
        val phone = Area(16f, 16f, 344f, 784f)
        assertEquals(722f, phone.clearOf(Area(60f, 730f, 300f, 790f), Side.FLOATING, CardPlace.BOTTOM_LEFT, 328f, 8f).bottom)
        assertEquals(82f, room.clearOf(Area(0f, 0f, 74f, 800f), Side.LEFT, CardPlace.TOP_LEFT, 396f, 8f).left)
        assertEquals(82f, room.clearOf(Area(0f, 0f, 1333f, 74f), Side.TOP, CardPlace.TOP, 396f, 8f).top)
        assertEquals(718f, room.clearOf(Area(0f, 726f, 1333f, 800f), Side.BOTTOM, CardPlace.BOTTOM, 396f, 8f).bottom)
        assertEquals(room, room.clearOf(Area(0f, 0f, 0f, 0f), Side.HIDDEN, CardPlace.BOTTOM, 396f, 8f))
    }

    @Test
    fun `a request of a mod waits for its answer and can ask for words`() {
        val asked = """{"asking":[{"id":1,"mod":"agents","title":"Which branch?","buttons":[{"title":"Reply","press":{"id":1},"replies":true},{"title":"Hold to skip","press":{},"hold":true}],"choices":["main"]},{"id":2,"mod":"agents","title":"Done","quiet":true}]}"""
        val (question, news) = wire.decodeFromString(Asking.serializer(), asked).notices.map { it.card("Coding agents") }
        assertEquals(listOf(CardButton("Reply", replies = true), CardButton("Hold to skip", holds = true)), question.buttons)
        assertEquals(listOf("main"), question.choices)
        assertEquals(listOf(CardTone.ASKS, CardTone.NEWS), listOf(question.tone, news.tone))
        assertEquals(listOf(true, false), listOf(question.wakes, news.wakes))
        assertNull(news.stays(4))
    }

    @Test
    fun `photos behind the clock from an older Slate stay the folder`() {
        val saved = { value: String -> decodeBoard("""{"pages":[],"preferences":{$value}}""").preferences.aodPicture }
        assertEquals(AodPicture.FOLDER, saved(""""aodPhotos":true"""))
        assertEquals(AodPicture.NONE, saved(""""aodPhotos":false"""))
        assertEquals(AodPicture.OWN, saved(""""aodPhotos":true,"aodPicture":"OWN""""))
        assertEquals(AodPicture.NONE, saved(""))
    }

    @Test
    fun `what is on the picture is asked only when there is a picture`() {
        val asked = { preferences: Preferences -> settings.filter { it.key.startsWith("aod") && it.matters(preferences) }.map { it.key }.toSet() }
        val beside = setOf("aodMusic", "aodWeather", "aodEvents", "aodBatteries")
        assertEquals(setOf("aod"), asked(Preferences(aod = false, aodPicture = AodPicture.OWN)))
        assertEquals(setOf("aod", "aodPicture") + beside, asked(Preferences()))
        assertEquals(setOf("aod", "aodPicture", "aodClock") + beside, asked(Preferences(aodPicture = AodPicture.OWN)))
        assertEquals(setOf("aod", "aodPicture", "aodClock"), asked(Preferences(aodPicture = AodPicture.COVER, aodClock = false)))
    }

    @Test
    fun `the picture behind the clock is kept and the cover is asked for only when it shows`() {
        assertEquals(setOf("abc"), decodeBoard("""{"pages":[],"preferences":{"aodOwn":"abc"}}""").pictures())
        assertFalse("art" in Topics().glance())
        assertTrue("art" in Topics().glance(cover = true))
    }

    @Test
    fun `the clock stays readable on any picture and a dark one keeps its colours`() {
        val ink = Color(0xFFE8E8EA)
        assertEquals(0.25f, veilOver(listOf(Color(0xFF101820)), ink))
        listOf(Color.White, Color(0xFFFFE070), Color(0xFF5AA0E0)).forEach { bright ->
            val veil = veilOver(listOf(Color.Black, bright), ink)
            assertTrue(contrastOf(ink, Color(bright.red * (1 - veil), bright.green * (1 - veil), bright.blue * (1 - veil))) >= 4.5f)
        }
    }
}
