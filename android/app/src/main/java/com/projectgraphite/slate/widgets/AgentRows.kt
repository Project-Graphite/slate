package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.link.AgentSession
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LatticeSession

enum class Standing(val title: String) { NEEDS("Needs you"), WORKING("Working"), FINISHED("Finished"), EARLIER("Earlier") }

data class AgentRow(
    val id: String,
    val title: String,
    val detail: String?,
    val agent: String?,
    val project: String?,
    val standing: Standing,
    val state: String,
    val at: Long,
    val done: Int = 0,
    val tasks: Int = 0,
    val context: Long? = null,
    val queued: Int = 0,
    val snoozed: Boolean = false,
    val live: Boolean = true,
)

private val AGENT_STATES = mapOf(
    "needs_permission" to (Standing.NEEDS to "Needs approval"),
    "needs_answer" to (Standing.NEEDS to "Has a question"),
    "needs_plan_approval" to (Standing.NEEDS to "Plan to approve"),
    "needs_mcp_input" to (Standing.NEEDS to "Needs input"),
    "error" to (Standing.NEEDS to "Failed"),
    "stalled" to (Standing.NEEDS to "Stalled"),
    "starting" to (Standing.WORKING to "Starting"),
    "working" to (Standing.WORKING to "Working"),
    "done" to (Standing.FINISHED to "Finished"),
    "idle" to (Standing.EARLIER to "Idle"),
    "ended" to (Standing.EARLIER to "Ended"),
)

fun AgentSession.row(): AgentRow {
    val (standing, label) = AGENT_STATES[state] ?: (Standing.EARLIER to "Idle")
    return AgentRow(id, title ?: project ?: "Session", doing?.lineSequence()?.firstOrNull(), provider, project, standing, label, at, done, tasks, context, queued, snoozedUntil != null)
}

private fun LatticeSession.row() = AgentRow(
    id,
    title,
    doing,
    agent,
    folder?.let(::folderName),
    when (state) {
        "Needs you", "Failed", "Stalled" -> Standing.NEEDS
        "Working" -> Standing.WORKING
        "Finished" -> Standing.FINISHED
        else -> Standing.EARLIER
    },
    state ?: if (pinned) "Pinned" else "Past",
    at,
    live = state != null,
)

fun agentRows(agents: Agents?, lattice: Lattice?, agent: String, recentHours: Int, now: Long): Map<Standing, List<AgentRow>> {
    val shown = agents ?: Agents()
    val rows = shown.sessions.map { it.row() } + lattice?.beside(shown).orEmpty().filter { session -> shown.hidden.none { it.id.substringAfterLast(':') == session.id.substringAfterLast(':') } }.map { it.row() }
    return rows
        .filter { agent == "all" || it.agent == agent }
        .filter { it.standing == Standing.NEEDS || it.standing == Standing.WORKING || now - it.at < recentHours * 3_600_000L }
        .groupBy { it.standing }
        .toSortedMap()
}

fun Lattice.beside(agents: Agents): List<LatticeSession> {
    val shown = agents.sessions.map { it.id.substringAfterLast(':') }.toSet()
    return sessions.filter { it.id.substringAfterLast(':') !in shown }
}

fun agentName(key: String) = when (key) {
    "claude" -> "Claude Code"
    "codex" -> "Codex"
    "antigravity" -> "Antigravity"
    "copilot" -> "Copilot"
    else -> "Agent"
}

fun folderName(path: String) = path.trimEnd('\\', '/').substringAfterLast('\\').substringAfterLast('/')
