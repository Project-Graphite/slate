package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.AGENT_SHOWN
import com.projectgraphite.slate.link.AgentSession
import com.projectgraphite.slate.link.Agents
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LatticeSession
import com.projectgraphite.slate.link.OwnSession
import com.projectgraphite.slate.link.OwnSessions
import com.projectgraphite.slate.ui.plain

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
    return AgentRow(id, title ?: project ?: "Session", doing?.let(::plain)?.lineSequence()?.firstOrNull(), provider, project, standing, label, at, done, tasks, context, queued, snoozedUntil != null)
}

fun LatticeSession.row() = AgentRow(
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

fun OwnSession.row() = AgentRow(
    id,
    title ?: project ?: agentName(provider),
    doing,
    provider,
    project,
    when (state) {
        "waiting" -> Standing.NEEDS
        "working" -> Standing.WORKING
        else -> Standing.EARLIER
    },
    when (state) {
        "waiting" -> "Waiting for you"
        "working" -> "Working"
        else -> "Idle"
    },
    at,
)

fun OwnSessions.beside(agents: Agents, lattice: Lattice?): List<OwnSession> {
    val shown = (agents.sessions + agents.hidden).map { it.id.substringAfterLast(':') } + lattice?.sessions.orEmpty().filter { it.state != null }.map { it.id.substringAfterLast(':') }
    return sessions.filter { it.id.substringAfterLast(':') !in shown }
}

fun agentRows(agents: Agents?, lattice: Lattice?, agent: String, recentHours: Int, now: Long, own: OwnSessions? = null): Map<Standing, List<AgentRow>> {
    val shown = agents ?: Agents()
    val direct = own?.beside(shown, lattice).orEmpty()
    val directIds = direct.map { it.id.substringAfterLast(':') }.toSet()
    val stored = lattice?.beside(shown).orEmpty().filter { session -> session.id.substringAfterLast(':') !in directIds && shown.hidden.none { it.id.substringAfterLast(':') == session.id.substringAfterLast(':') } }
    val rows = shown.sessions.map { it.row() } + stored.map { it.row() } + direct.map { it.row() }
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

fun agentName(key: String) = AGENT_SHOWN.choices.firstOrNull { it.first == key && key != "all" }?.second ?: "Agent"

fun folderName(path: String) = path.trimEnd('\\', '/').substringAfterLast('\\').substringAfterLast('/')
