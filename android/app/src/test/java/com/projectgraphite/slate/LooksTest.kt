package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Refused
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.apply
import com.projectgraphite.slate.board.arrange
import com.projectgraphite.slate.board.backupText
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.nightNow
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.board.restored
import com.projectgraphite.slate.board.settings
import com.projectgraphite.slate.board.templates
import com.projectgraphite.slate.board.turnTo
import com.projectgraphite.slate.link.Languages
import com.projectgraphite.slate.link.Words
import com.projectgraphite.slate.link.placeholder
import com.projectgraphite.slate.link.pluralForm
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.Locale

class LooksTest {
    private val clock = Tile(id = "c", kind = Kind.CLOCK, x = 0, y = 0)
    private val board = Board(listOf(Page(id = "a", name = "Home", tiles = listOf(clock)), Page(id = "b", name = "Two")))

    private fun Board.after(op: String) = apply(Json.parseToJsonElement(op).jsonObject)

    private fun Page.sound() = tiles.all { tile -> accepts(tile) } && tiles.none { it.kind in setOf(Kind.SONAR, Kind.ROUTING) }

    @Test
    fun everyReadyMadePageFitsTheGrid() = templates.forEach { template ->
        val page = template.page(null)!!
        assertEquals(template.title, template.tiles.size, page.tiles.size)
        page.tiles.forEach { assertTrue("${template.title}: ${it.kind}", page.accepts(it)) }
    }

    @Test
    fun aPcWithoutSonarGetsNoSonarPageOrKeys() {
        assertNull(templates.first { it.id == "sonar" }.page(emptySet()))
        val pages = defaultBoard(emptySet()).pages
        assertTrue(pages.all { it.sound() })
        val keys = pages.flatMap { it.tiles }.flatMap { it.keys }
        assertTrue(keys.none { it.action is KeyAction.SonarMute || it.action is KeyAction.SonarSwap || it.action == KeyAction.Do("capture.clip") || it.action == KeyAction.App("Spotify") })
        assertTrue(defaultBoard(setOf("sonar")).pages.any { it.name == "Sonar" })
    }

    @Test
    fun aPageOverridesOnlyWhatItSays() {
        val own = Preferences(corners = 4, textSize = 90).over(mapOf("corners" to "28", "textSize" to "", "kiosk" to "true", "font" to "nonsense"))
        assertEquals(Preferences(corners = 28, textSize = 90), own)
        val light = settings.first { it.key == "black" }.write(Preferences(), "light")
        assertEquals(Theme.LIGHT, light.theme)
        assertEquals(Preferences(black = false), settings.first { it.key == "black" }.write(light, "false"))
    }

    @Test
    fun nightFollowsTheTimesTheRoomAndThePc() {
        val timed = Preferences(nightAt = true, nightFrom = "23:00", nightTo = "07:00")
        assertTrue(timed.nightNow(2 * 60, null, 0))
        assertTrue(!timed.nightNow(12 * 60, null, 0))
        assertTrue(Preferences(nightDark = true).nightNow(0, 1f, 0))
        assertTrue(!Preferences(nightDark = true).nightNow(0, null, 0))
        assertTrue(Preferences(nightAway = 5).nightNow(0, null, 300_000))
        assertTrue(!Preferences().nightNow(0, 0f, Long.MAX_VALUE))
    }

    @Test
    fun pagesTurnAfterAPauseAndGoHome() {
        val turning = board.copy(preferences = Preferences(turnEvery = 10, turnPause = 30))
        assertNull(turning.turnTo(0, idleMillis = 5_000, sinceTurnMillis = 60_000))
        assertEquals(1, turning.turnTo(0, idleMillis = 31_000, sinceTurnMillis = 11_000))
        val home = board.copy(preferences = Preferences(homeAfter = 30, homePage = "b"))
        assertEquals(1, home.turnTo(0, idleMillis = 31_000, sinceTurnMillis = 0))
        assertNull(home.turnTo(1, idleMillis = 31_000, sinceTurnMillis = 0))
    }

    @Test
    fun anUprightLayoutIsKeptApart() {
        val page = board.pages.first()
        val turned = page.turned()
        val own = page.keepTurned(turned.copy(tiles = listOf(clock.copy(x = 1, y = 3, w = 4, h = 2))))
        assertEquals(clock, own.tiles.single())
        assertEquals(3, own.arrange(portrait = true).tiles.single().y)
        assertEquals(0, own.arrange(portrait = false).tiles.single().y)
    }

    @Test
    fun aLockedLayoutRefusesChangesButNotSettings() {
        val locked = board.copy(preferences = Preferences(locked = true))
        assertThrows(Refused::class.java) { locked.after("""{"op":"delete","page":"a","tile":"c"}""") }
        assertEquals(false, locked.after("""{"op":"setting","key":"locked","value":"false"}""").preferences.locked)
        assertEquals(1, board.after("""{"op":"tile.copy","tile":"c","page":"b"}""").pages[1].tiles.size)
    }

    @Test
    fun aBackupBringsEverythingBackButTheLock() {
        val full = board.after("""{"op":"layout.save","name":"Mine"}""").copy(preferences = Preferences(kiosk = true, corners = 4))
        val back = restored(backupText(full, setOf("p")) { byteArrayOf(1, 2) }, board)
        assertEquals(4, back.board.preferences.corners)
        assertEquals(false, back.board.preferences.kiosk)
        assertEquals("Mine", back.board.saved.single().name)
        assertEquals(2, back.files.getValue("p").size)
        assertThrows(Refused::class.java) { restored("nonsense", board) }
    }

    @Test
    fun textsWithNumbersAndNamesAreTranslated() {
        val words = Words.read("pl", """{"Done":"Gotowe","{0} is away":"{0} jest niedostępny","{n} agents are waiting for you":{"few":"{n} agenci czekają","many":"{n} agentów czeka","other":"{n} agenta czeka"}}""")
        assertEquals("Gotowe", words.of("Done"))
        assertEquals("DESK jest niedostępny", words.of("DESK is away"))
        assertEquals("3 agenci czekają", words.of("3 agents are waiting for you"))
        assertEquals("5 agentów czeka", words.of("5 agents are waiting for you"))
        assertEquals("Untouched", words.of("Untouched"))
        assertEquals("zh-Hant", Languages.chosen("auto", Locale.TAIWAN))
        assertEquals("en", Languages.chosen("auto", Locale.forLanguageTag("sv")))
        assertEquals("two", pluralForm("ar", 2))
    }

    @Test
    fun everyDictionaryKeepsItsPlaceholders() {
        val languages = Languages.all.map { it.first } - "en"
        languages.forEach { language ->
            val entries = Json.parseToJsonElement(File("src/main/assets/lang/$language.json").readText()).jsonObject
            entries.forEach { (english, translation) ->
                val wanted = placeholder.findAll(english).map { it.value }.toSet()
                if (translation is JsonObject) assertTrue("$language: $english needs “other”", "other" in translation)
                val forms = if (translation is JsonObject) translation.values.toList() else listOf(translation)
                forms.forEach { form ->
                    val text = (form as JsonPrimitive).content
                    assertTrue("$language: $english is empty", text.isNotBlank())
                    val found = placeholder.findAll(text).map { it.value }.toSet()
                    assertTrue("$language: $english has $found", if (translation is JsonObject) wanted.containsAll(found) && (wanted - "{n}").all { it in found } else found == wanted)
                }
            }
        }
    }
}
