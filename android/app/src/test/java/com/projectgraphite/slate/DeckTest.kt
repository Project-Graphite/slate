package com.projectgraphite.slate

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.vector.addPathNodes
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.link.Call
import com.projectgraphite.slate.ui.Icons
import com.projectgraphite.slate.ui.shifted
import com.projectgraphite.slate.ui.slotAt
import com.projectgraphite.slate.widgets.Face
import com.projectgraphite.slate.widgets.KeyWords
import com.projectgraphite.slate.widgets.SMALLEST_KEY
import com.projectgraphite.slate.widgets.catalogue
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.keyLook
import com.projectgraphite.slate.widgets.leaveFace
import com.projectgraphite.slate.widgets.muteFace
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DeckTest {
    private fun tablet(count: Int, chosen: Int = 0, named: Boolean = true) = keyLook(count, 1305f, 712f, 12f, chosen, named)

    @Test
    fun namesGetSmallerAndThenLeaveAsTheKeysShrink() {
        assertEquals(KeyWords.FULL, tablet(25).words)
        assertEquals(KeyWords.SMALL, tablet(130, 16).words)
        assertEquals(KeyWords.NUMBER, tablet(200, 20).words)
        assertEquals(KeyWords.NONE, tablet(300, 20).words)
        assertEquals(KeyWords.NUMBER, tablet(25, named = false).words)
    }

    @Test
    fun keysWithNamesOnlyKeepTheirNamesAtEverySize() {
        for (count in listOf(1, 25, 200)) assertEquals(KeyWords.ONLY, keyLook(count, 1305f, 712f, 12f, 0, named = true, pictured = false).words)
    }

    @Test
    fun everyKeyStaysBigEnoughForAFinger() {
        for (width in listOf(332f, 412f, 772f, 1305f)) for (height in listOf(80f, 300f, 712f)) for (count in listOf(1, 7, 25, 60, 200)) for (chosen in 0..20) {
            val look = keyLook(count, width, height, 12f, chosen, true)
            assertTrue("$width x $height, $count keys, $chosen across", look.height >= SMALLEST_KEY && (width - look.gap * (look.columns - 1)) / look.columns >= SMALLEST_KEY - 0.01f)
        }
    }

    @Test
    fun twentyAcrossFitATabletAndAPhoneShowsAsManyAsItCan() {
        assertEquals(20, tablet(60, 20).columns)
        assertEquals(6, keyLook(60, 332f, 600f, 12f, 20, true).columns)
        assertEquals(5, tablet(25, 5).columns)
    }

    @Test
    fun moreKeysAcrossThanFillTheWidgetStayCompact() {
        val row = tablet(20, 20)
        assertEquals((1305f - 19 * row.gap) / 20 * 1.5f, row.height, 0.01f)
        val five = tablet(25, 5)
        assertEquals(712f, five.height * 5 + five.gap * 4, 0.01f)
    }

    @Test
    fun anIconAloneIsLargerThanAnIconWithAName() {
        for (count in listOf(12, 25, 60)) assertTrue(tablet(count, named = false).icon > tablet(count).icon)
    }

    @Test
    fun theLeaveKeyIsGreyWithoutACallAndLitDuringOne() {
        val meeting = Call("teams", "Microsoft Teams")
        assertEquals(Face(off = true), leaveFace(null))
        assertEquals(Face(off = true, note = "No call"), leaveFace(emptyList()))
        assertEquals(Face(on = true, note = "Microsoft Teams", tap = does("call.leave", "call" to JsonPrimitive("teams"))), leaveFace(listOf(meeting)))
        assertEquals("General", leaveFace(listOf(Call("discord", "Discord", "General"))).note)
        assertFalse(leaveFace(listOf(Call("chrome", "Google Chrome", sure = false))).run { on || off })
        val two = leaveFace(listOf(meeting, Call("zoom", "Zoom")))
        assertEquals("2 calls", two.note)
        assertNotNull(two.sheet)
        assertEquals(null, two.tap)
    }

    @Test
    fun theOldDiscordKeyLeavesAnyCall() {
        val saved = """{"pages":[{"id":"p","name":"Home","tiles":[{"id":"t","kind":"KEYS","x":0,"y":0,"keys":[{"label":"Leave the call","icon":"callEnd","action":{"type":"do","act":"discord.leave"},"held":{"type":"do","act":"discord.mute"}}]}]}]}"""
        val key = decodeBoard(saved).pages.single().tiles.single().keys.single()
        assertEquals(does("call.leave"), key.action)
        assertEquals(does("discord.mute"), key.held)
        assertEquals("callEnd", key.icon)
    }

    @Test
    fun aMutedMicrophoneIsStruckOut() {
        assertEquals(Face(on = true, icon = "micOff", note = "Muted"), muteFace("mic", true))
        assertEquals(Face(icon = "mic"), muteFace("mic", false))
        assertEquals("speaker", muteFace("volumeMute", false).icon)
        assertEquals(null, muteFace("game", true).icon)
        assertEquals("/", Icons.path("micOff").take(1))
    }

    @Test
    fun everyIconASavedBoardMayNameIsStillThere() {
        val old = "minus eye undo pull bulb fan thermometer blinds unlock printer home docker windows maximise snapLeft snapRight clock note mixer folder screenOff " +
            "monitor sparkle settings phone screen speaker camera clipboard bell lock send back check close plus heart radio lyrics volumeDown more play pause " +
            "next previous image message pin calendar download usb wifi battery moon arrowUp arrowDown refresh trash edit info link power search copy music " +
            "scissors volumeMute sliders star volumeUp keyboard cursor dashboard forward record mic game headphones micOff headphonesOff callEnd mouse laptop " +
            "tablet bolt shuffle repeat repeatOne sun cloud partCloud rain snow fog storm"
        assertEquals(emptyList<String>(), old.split(' ') - Icons.names.toSet())
    }

    @Test
    fun everyIconIsMadeOfPathsThatCanBeDrawn() {
        val part = Regex("^[*@^]?[+=~]?M[MmLlHhVvCcSsQqTtAaZz0-9 .,-]+$")
        Icons.names.forEach { name ->
            Icons.path(name).removePrefix("/").split('|').forEach {
                assertTrue("$name: $it", part.matches(it))
                assertTrue(name, addPathNodes(it.trimStart('*', '@', '^', '+', '=', '~')).size > 1)
            }
            Icons.still(name)
            assertTrue(name, Icons[name].root.size > 0)
        }
    }

    @Test
    fun aDraggedKeyLandsWhereItIsDropped() {
        val step = Offset(80f, 74f)
        assertEquals(7, slotAt(200f, 90f, 5, step, 11))
        assertEquals(11, slotAt(390f, 400f, 5, step, 11))
        assertEquals(0, slotAt(-40f, -10f, 5, step, 11))
        assertEquals(listOf(2, 3, 1, 4), listOf(1, 2, 3, 4).shifted(0, 2))
        assertEquals(listOf(4, 1, 2, 3), listOf(1, 2, 3, 4).shifted(3, 0))
    }

    @Test
    fun theCameraKeysOpenTheRightCamera() {
        assertEquals(1, catalogue.count { it.action == KeyAction.Tool("camera") && it.label == "Camera on this device" })
        assertEquals(1, catalogue.count { it.action is KeyAction.App && it.label == "Camera on the PC" })
    }
}
