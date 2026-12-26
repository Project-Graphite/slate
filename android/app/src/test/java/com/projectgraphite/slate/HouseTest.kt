package com.projectgraphite.slate

import com.projectgraphite.slate.board.Chosen
import com.projectgraphite.slate.board.chosenEntities
import com.projectgraphite.slate.board.written
import com.projectgraphite.slate.link.HaEntity
import com.projectgraphite.slate.link.HomeStates
import com.projectgraphite.slate.link.dashboardUrl
import com.projectgraphite.slate.link.lit
import com.projectgraphite.slate.link.risky
import com.projectgraphite.slate.link.says
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.does
import com.projectgraphite.slate.widgets.houseReady
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HouseTest {
    @Test
    fun chosenEntitiesKeepTheirOrderAndNames() {
        val chosen = chosenEntities("light.desk=Desk, switch.fan\nnot an id, light.desk=Again")
        assertEquals(listOf(Chosen("light.desk", "Desk"), Chosen("switch.fan")), chosen)
        assertEquals("light.desk=Desk, switch.fan", written(chosen))
        assertEquals("light.desk=A B", written(listOf(Chosen("light.desk", "A,B"))))
    }

    @Test
    fun statesReadInPlainWords() {
        val home = wire.decodeFromString<HomeStates>(
            """{"state":"ok","entities":{"light.desk":{"name":"Desk","state":"on","brightness":40},"cover.big":{"state":"closed","kind":"garage"},"sensor.t":{"state":"21.50","unit":"°C"},"lock.gone":{"state":"missing"}}}""",
        )
        assertEquals("40%", home.entities.getValue("light.desk").says("light.desk"))
        assertTrue(home.entities.getValue("light.desk").lit("light.desk"))
        assertTrue(home.entities.getValue("cover.big").risky("cover.big"))
        assertFalse(HaEntity(kind = "blind").risky("cover.blind"))
        assertEquals("21.5 °C", home.entities.getValue("sensor.t").says("sensor.t"))
        assertEquals("Not found", home.entities.getValue("lock.gone").says("lock.gone"))
    }

    @Test
    fun aDashboardAddressHidesTheBarsUnlessAsked() {
        assertEquals("http://ha.local:8123/lovelace/0?kiosk", dashboardUrl("ha.local:8123/", "/lovelace/0", false))
        assertEquals("https://ha.example/lovelace", dashboardUrl("https://ha.example", "lovelace", true))
    }

    @Test
    fun keysThatCouldHurtAskToBeHeld() {
        assertTrue(houseReady(does("ha.toggle", "entity" to JsonPrimitive("lock.front"), "held" to JsonPrimitive(true)))!!.careful)
        assertFalse(houseReady(does("ha.toggle", "entity" to JsonPrimitive("light.desk")))!!.careful)
        assertNull(houseReady(does("docker.launch")))
    }
}
