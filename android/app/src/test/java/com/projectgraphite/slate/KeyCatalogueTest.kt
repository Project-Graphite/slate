package com.projectgraphite.slate

import com.projectgraphite.slate.widgets.catalogue
import org.junit.Assert.assertEquals
import org.junit.Test

class KeyCatalogueTest {
    @Test
    fun everyKeyIsFoundByItsOwnAction() {
        assertEquals(emptyList<String>(), catalogue.groupBy { it.action }.values.filter { it.size > 1 }.map { same -> same.joinToString { it.label } })
    }
}
