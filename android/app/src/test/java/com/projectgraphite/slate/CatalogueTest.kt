package com.projectgraphite.slate

import com.projectgraphite.slate.link.catalogue
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File
import java.util.TimeZone

class CatalogueTest {
    @Test
    fun thePcTestsAgainstWhatTheAppSends() {
        TimeZone.setDefault(TimeZone.getTimeZone("UTC"))
        val sent = catalogue(listOf("Africa/Cairo", "America/New_York", "Asia/Tokyo", "Europe/London")).toString()
        val kept = File("../../agent/src/board/catalogue.test.json")
        if (!kept.isFile) kept.writeText(sent)
        assertEquals("Delete ${kept.name} and run this test again after changing the catalogue", kept.readText(), sent)
    }
}
