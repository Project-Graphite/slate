package com.projectgraphite.slate

import com.projectgraphite.slate.link.GitHub
import com.projectgraphite.slate.link.Pull
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.GitHubList
import com.projectgraphite.slate.widgets.entries
import com.projectgraphite.slate.widgets.everything
import com.projectgraphite.slate.widgets.mergeBlocker
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GitHubTest {
    @Test
    fun whatThePcSendsIsReadAndTheUrgentRowsComeFirst() {
        val state = wire.decodeFromString(
            GitHub.serializer(),
            """{"state":"ok","login":"me",
            "mine":[{"repo":"o/r","number":1,"title":"Fine","url":"u1","author":"me","at":"2026-01-02T00:00:00Z","head":"a","draft":false,"checks":"passing","review":"approved","conflicts":false,"canMerge":true,"method":"squash"},
                    {"repo":"o/r","number":2,"title":"Broken","url":"u2","author":null,"at":"2026-01-01T00:00:00Z","head":"b","draft":false,"checks":"failing","review":"none","conflicts":false,"canMerge":false,"method":null}],
            "notifications":[{"thread":"9","repo":"o/r","title":"Seen","kind":"Issue","reason":"mention","at":"2026-01-01T00:00:00Z","url":"u"}],
            "runs":[{"repo":"o/r","run":12345678901,"name":"CI","title":"Run","branch":"main","status":"failing","at":"2026-01-01T00:00:00Z","url":"u"}]}""",
        )
        assertEquals("merge", state.mine[1].method)
        assertEquals(listOf("Broken", "Seen", "Fine", "Run"), state.everything().map { it.title })
        assertEquals("9", state.entries(GitHubList.NOTIFICATIONS).single().thread)
        assertEquals("o/r #2, Checks fail", state.entries(GitHubList.PULLS)[1].detail)
    }

    @Test
    fun aFailedFirstReadHasOnlyTheReason() {
        val state = wire.decodeFromString(GitHub.serializer(), """{"state":"error","error":"GitHub is signed out"}""")
        assertEquals("GitHub is signed out", state.error)
        assertEquals("", state.login)
        assertEquals(emptyList<Any>(), state.everything())
    }

    @Test
    fun aPullRequestSaysWhyItCannotBeMerged() {
        val pull = Pull("o/r", 1, at = "2026-01-01T00:00:00Z")
        assertNull(pull.copy(canMerge = true).mergeBlocker())
        assertEquals("It is a draft.", pull.copy(draft = true, checks = "failing").mergeBlocker())
        assertEquals("Its checks are still running.", pull.copy(checks = "pending").mergeBlocker())
        assertEquals("GitHub does not let you merge it now.", pull.mergeBlocker())
    }
}
