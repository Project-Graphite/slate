package com.projectgraphite.slate

import com.projectgraphite.slate.board.COMMON
import com.projectgraphite.slate.link.catalogue
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

class CatalogueTest {
    @Test
    fun thePcTestsAgainstWhatTheAppSends() {
        val sent = catalogue().toString()
        val kept = File("../../agent/src/board/catalogue.test.json")
        if (System.getenv("SLATE_WRITE_CATALOGUE") != null) kept.writeText(sent)
        assertEquals("Run this test once with SLATE_WRITE_CATALOGUE set after changing the catalogue", kept.readText(), sent)
    }

    @Test
    fun thePcKnowsWhatIsAppearanceAndWhatAChipShows() {
        catalogue().getValue("kinds").jsonArray.map { it.jsonObject }.forEach { kind ->
            val options = kind.getValue("options").jsonArray.map { it.jsonObject }
            assertEquals(COMMON.map { it.key }, options.filter { "appearance" in it }.map { it.getValue("key").jsonPrimitive.content })
            options.filter { "chip" in it }.forEach { option -> assertEquals(1, option.getValue("choices").jsonArray.count { it.jsonArray.first() == option["chip"] }) }
        }
    }
}
