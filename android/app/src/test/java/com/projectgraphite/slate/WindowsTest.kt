package com.projectgraphite.slate

import com.projectgraphite.slate.link.OpenWindow
import com.projectgraphite.slate.link.OpenWindows
import com.projectgraphite.slate.link.wire
import org.junit.Assert.assertEquals
import org.junit.Test

class WindowsTest {
    private val state = wire.decodeFromString(
        OpenWindows.serializer(),
        """{"monitors":2,"windows":[{"id":7,"title":"Mail","app":"Browser","monitor":2,"front":true,"top":true},{"id":8,"title":"Song","app":"Player","minimised":true,"maximised":true},{"id":9,"title":"Docs","app":"Browser","maximised":true}]}""",
    )

    @Test
    fun windowsAreGroupedByAppWithTheFrontOneFirst() {
        assertEquals(listOf("Browser", "Player"), state.byApp.keys.toList())
        assertEquals(listOf(7L, 9L), state.byApp.getValue("Browser").map(OpenWindow::id))
        assertEquals(7L, state.front?.id)
    }

    @Test
    fun aWindowSaysWhereItIs() {
        assertEquals("In front, On top, Screen 2", state.windows[0].about(2))
        assertEquals("Minimised", state.windows[1].about(1))
        assertEquals("Maximised, Screen 1", state.windows[2].about(2))
    }
}
