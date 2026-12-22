package com.projectgraphite.slate.widgets

import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.ui.AgentsSheet
import com.projectgraphite.slate.ui.NewSessionSheet
import com.projectgraphite.slate.ui.rememberRequests
import com.projectgraphite.slate.ui.rememberTick
import com.projectgraphite.slate.link.Agents
import kotlinx.serialization.json.JsonPrimitive
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

private const val SNOOZE_MINUTES = 30

fun clockTime(millis: Long): String = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).format(Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()))

private fun allow(vararg with: Pair<String, JsonPrimitive>, action: String = "agents.decide") = does(action, "decision" to JsonPrimitive("allow"), *with)

val agentKeys = listOf(
    Ready("Agents", "Approve next request", "check", allow(), careful = true, topics = { listOf(agents, approvals) }) {
        val next = rememberRequests().filter { it.kind == "tool" }.minByOrNull { it.created }
        if (next == null) Face(note = "Nothing waiting")
        else Face(on = true, note = next.tool, tap = allow("id" to JsonPrimitive(next.id), "session" to JsonPrimitive(next.session), action = if (next.own) "approvals.decide" else "agents.decide"))
    },
    Ready("Agents", "Agents waiting", "bell", does("agents.show"), sheet = AgentsSheet(), topics = { listOf(agents, lattice, approvals, assistants.sessions) }) {
        val agents by link.topics.agents.value.collectAsStateWithLifecycle()
        val own by link.topics.assistants.sessions.value.collectAsStateWithLifecycle()
        val needing = own?.beside(agents ?: Agents(), null).orEmpty().filter { it.state == "waiting" }.map { it.id }
        val waiting = (rememberRequests().map { it.session } + agents?.sessions.orEmpty().filter { it.row().standing == Standing.NEEDS }.map { it.id } + needing).map { it.substringAfterLast(':') }.toSet().size
        Face(on = waiting > 0, note = if (waiting > 0) "$waiting waiting" else "None")
    },
    Ready("Agents", "Snooze agents", "moon", does("agents.snooze", "minutes" to JsonPrimitive(SNOOZE_MINUTES)), topics = { listOf(agents) }) {
        val agents by link.topics.agents.value.collectAsStateWithLifecycle()
        rememberTick(60_000)
        agents?.snoozedUntil?.takeIf { it > link.pcNow() }?.let {
            Face(on = true, label = "Snoozed", note = "Until ${clockTime(it + System.currentTimeMillis() - link.pcNow())}", tap = does("agents.snooze", "minutes" to JsonPrimitive(0)))
        }
    },
    Ready("Agents", "Clear finished agents", "check", does("agents.clear"), topics = { listOf(agents) }),
    Ready("Agents", "Start agent session", "plus", does("agents.new"), sheet = NewSessionSheet(), topics = { listOf(lattice) }),
)
