package com.projectgraphite.slate

import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.link.Personal
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.Face
import com.projectgraphite.slate.widgets.catalogue
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.face
import com.projectgraphite.slate.widgets.offered
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeyCatalogueTest {
    @Test
    fun everyKeyIsFoundByItsOwnAction() {
        assertEquals(emptyList<String>(), catalogue.groupBy { it.action }.values.filter { it.size > 1 }.map { same -> same.joinToString { it.label } })
    }

    @Test
    fun aPersonalModBringsItsOwnKeysAndSaysWhatIsOn() {
        val told = wire.decodeFromString<Personal>("""{"dark":true,"keys":[
            {"act":"helper.lights","mod":"Helper","title":"Lights","titleOn":"","icon":"sun","on":false},
            {"act":"helper.everything","mod":"Helper","title":"Everything off","titleOn":"Wake everything","icon":"power","on":true},
            {"act":"helper.wave","mod":"Helper","title":"Wave","titleOn":"","icon":"no such icon","on":null}
        ]}""")
        val (lights, everything, wave) = told.keys
        assertEquals(true, told.dark)
        assertEquals(Face(on = false, note = "Off"), lights.face("Lights"))
        assertEquals(Face(on = true, label = "Wake everything"), everything.face("Everything off"))
        assertEquals(Face(on = true), everything.face("My own name"))
        assertNull(wave.face("Wave"))
        val offered = told.offered()
        assertEquals(listOf("sun", "power", "bolt"), offered.map { it.icon })
        assertEquals(does("helper.lights"), offered.first().action)
        assertEquals(listOf(true, false), listOf(Off(), Off(actions = setOf("helper"))).map { Topics().offers(offered.first(), it) })
    }
}
