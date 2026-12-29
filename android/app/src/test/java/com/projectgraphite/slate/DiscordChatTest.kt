package com.projectgraphite.slate

import com.projectgraphite.slate.link.DiscordMessage
import com.projectgraphite.slate.ui.byAuthor
import org.junit.Assert.assertEquals
import org.junit.Test

class DiscordChatTest {
    private fun message(id: String, user: String, minute: Int) = DiscordMessage(id, user, author = user, at = "2026-12-29T10:%02d:00.000000+00:00".format(minute))

    @Test
    fun messagesSentTogetherShareOneNameAndPicture() {
        val said = listOf(message("1", "sam", 0), message("2", "sam", 5), message("3", "noor", 6), message("4", "sam", 7), message("5", "sam", 20))
        assertEquals(listOf(listOf("1", "2"), listOf("3"), listOf("4"), listOf("5")), said.byAuthor().map { group -> group.map { it.id } })
    }
}
