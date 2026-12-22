package com.projectgraphite.slate

import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Page
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.apply
import com.projectgraphite.slate.board.customised
import com.projectgraphite.slate.board.defaultKeySet
import com.projectgraphite.slate.board.keySetOf
import com.projectgraphite.slate.board.keySets
import com.projectgraphite.slate.board.keysOf
import com.projectgraphite.slate.link.PcNotice
import com.projectgraphite.slate.link.arrivals
import com.projectgraphite.slate.link.punctuated
import com.projectgraphite.slate.ui.moved
import com.projectgraphite.slate.widgets.aimed
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BridgeTest {
    @Test
    fun spokenPunctuationBecomesMarks() {
        assertEquals("hello, world. Again?", punctuated("hello comma world full stop again question mark"))
        assertEquals("one\nTwo \"three\" (four)", punctuated("one new line two open quote three close quote open bracket four close bracket"))
        assertEquals("the periodic table", punctuated("the periodic table"))
    }

    @Test
    fun onlyNewNotificationsAreAnnounced() {
        val items = listOf(PcNotice(id = 2, at = 20), PcNotice(id = 1, at = 10))
        assertEquals(emptyList<PcNotice>(), arrivals(null, items))
        assertEquals(listOf(2L), arrivals(setOf(1), items).map { it.id })
    }

    @Test
    fun keysFollowTheProgramAndEditsReplaceTheReadyOnes() {
        assertEquals("browser", keySetOf("Chrome.exe", emptyList()))
        assertEquals("", keySetOf("game.exe", emptyList()))
        assertEquals(defaultKeySet.keys, keysOf("", emptyList()))
        val own = customised(emptyList(), "game.exe")
        assertEquals("game.exe", keySetOf("Game.exe", own))
        assertEquals(defaultKeySet.keys.map { it.label }, keysOf("game.exe", own).map { it.label })
        assertEquals(own, customised(own, "game.exe"))
        val changed = customised(own, "browser").let { all -> all.filterNot { it.set == "browser" && it.label != "New tab" } }
        assertEquals(listOf("New tab"), keysOf("browser", changed).map { it.label })
        assertEquals(listOf(own[1], own[0]) + own.drop(2), moved(own, "game.exe", 1, 0))
    }

    @Test
    fun everyReadySetUsesKeysThePcKnows() {
        val named = setOf(
            "ctrl", "alt", "altgr", "shift", "win", "enter", "esc", "tab", "space", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown",
            "left", "right", "up", "down", "printscreen", "pause", "plus", "playpause", "nexttrack", "prevtrack", "volumeup", "volumedown", "volumemute",
        )
        val unknown = (keySets + defaultKeySet).flatMap { it.keys }.flatMap { (it.action as KeyAction.Hotkey).keys.split('+') }
            .filterNot { it in named || it.length == 1 || it.matches(Regex("f([1-9]|1[0-9]|2[0-4])")) }
        assertEquals(emptyList<String>(), unknown)
        assertTrue((keySets + defaultKeySet).all { set -> set.keys.map { it.dial }.filter(String::isNotEmpty) == listOf("left", "right", "press") })
        assertEquals(keySets.flatMap { it.programs }.size, keySets.flatMap { it.programs }.toSet().size)
    }

    @Test
    fun aHotkeyNamesTheProgramItWasShownFor() {
        val action = aimed(DeckKey(label = "Save", action = KeyAction.Hotkey("ctrl+s")), "code.exe").action as KeyAction.Do
        assertEquals("code.exe", action.with["program"]?.jsonPrimitive?.content)
        assertEquals("keys", action.act)
    }

    @Test
    fun aReadySetCanBeStartedFromThePc() {
        val board = Board(listOf(Page(id = "a", name = "Home", tiles = listOf(Tile(id = "k", kind = Kind.APP_KEYS, x = 0, y = 0)))))
        val after = board.apply(Json.parseToJsonElement("""{"op":"keys.customise","tile":"k","set":"excel"}""").jsonObject)
        assertTrue(after.pages[0].tiles[0].keys.all { it.set == "excel" })
    }

    @Test
    fun onlyChosenAppsAndPlainNotificationsReachThePc() {
        val notice = TabletNotice("1", "chat", "Chat", "Hi", "there", false)
        assertTrue(forwards(notice, "slate", false, listOf("chat")))
        assertTrue(forwards(notice, "slate", true, emptyList()))
        assertTrue(!forwards(notice, "slate", false, emptyList()))
        assertTrue(!forwards(notice.copy(packageName = "slate"), "slate", true, emptyList()))
        assertTrue(!forwards(notice.copy(passing = true), "slate", true, emptyList()))
        assertTrue(!forwards(notice.copy(title = "", text = " "), "slate", true, emptyList()))
    }

    @Test
    fun theChargerIsRemindedOnlyPastALevel() {
        assertNull(reminder(60, true, 40, 80))
        assertNull(reminder(60, false, 40, 80))
        assertEquals("Unplug the tablet, it is at 80%", reminder(80, true, 40, 80))
        assertEquals("Plug the tablet in, it is at 40%", reminder(40, false, 40, 80))
    }

    @Test
    fun aWakeSignalIsSixBytesThenTheAddressSixteenTimes() {
        val mac = macBytes("01:23:45:67:89:ab")!!
        val packet = magicPacket(mac)
        assertEquals(102, packet.size)
        assertEquals(0xff.toByte(), packet[5])
        assertArrayEquals(mac, packet.copyOfRange(96, 102))
        assertNull(macBytes("01:23:45"))
        assertNull(macBytes("zz:23:45:67:89:ab"))
        assertTrue(sameSubnet(byteArrayOf(10, 0, 1, 5), byteArrayOf(10, 0, 1, 200.toByte()), 24))
        assertTrue(!sameSubnet(byteArrayOf(10, 0, 1, 5), byteArrayOf(10, 0, 2, 5), 24))
    }
}
