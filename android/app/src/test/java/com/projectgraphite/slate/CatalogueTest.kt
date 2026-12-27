package com.projectgraphite.slate

import com.projectgraphite.slate.link.catalogue
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

class CatalogueTest {
    @Test
    fun thePcTestsAgainstWhatTheAppSends() {
        val sent = catalogue().toString()
        val kept = File("../../agent/src/board/catalogue.test.json")
        if (System.getenv("SLATE_WRITE_CATALOGUE") != null) kept.writeText(sent)
        assertEquals("Run this test once with SLATE_WRITE_CATALOGUE set after changing the catalogue", kept.readText(), sent)
    }
}
