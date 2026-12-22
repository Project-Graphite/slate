package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.AGENT_FILTER
import com.projectgraphite.slate.board.FORECAST
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.link.LimitWindow
import com.projectgraphite.slate.link.Plan
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LimitsSheet
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull
import java.time.OffsetDateTime
import kotlin.math.roundToInt

fun JsonElement?.millis(): Long? = (this as? JsonPrimitive)?.takeIf { it.isString || it.longOrNull != null }?.let { it.longOrNull ?: OffsetDateTime.parse(it.content).toInstant().toEpochMilli() }

fun LimitWindow.resetsAt(): Long? = resets.millis()

fun LimitWindow.spanMinutes(): Long? = minutes ?: name.substringBefore(',').let { span ->
    if (span == "Week") 10_080L else span.substringBefore(' ').toLongOrNull()?.let { count ->
        if (span.endsWith("hours")) count * 60 else if (span.endsWith("days")) count * 1_440 else count
    }
}

fun LimitWindow.runsOut(readAt: Long): Long? {
    val resets = resetsAt() ?: return null
    val elapsed = readAt - (resets - (spanMinutes() ?: return null) * 60_000)
    if (used <= 0 || elapsed <= 0) return null
    return (readAt + ((100 - used).coerceAtLeast(0.0) * elapsed / used).toLong()).takeIf { it < resets }
}

fun LimitWindow.forecast(readAt: Long, now: Long): String? {
    val resets = resetsAt()?.takeIf { it > now } ?: return null
    if (used >= 100) return "Limit reached"
    if (spanMinutes() == null) return null
    val out = runsOut(readAt) ?: return "At this pace it lasts until the reset"
    return if (out <= now) "At this pace it may be used up already" else "At this pace it runs out at ${clockTime(out)}, ${span(resets - out)} before the reset"
}

fun allPlans(own: List<Plan>?, lattice: Lattice?, agent: String): List<Plan>? = own?.let { plans ->
    val others = lattice?.limits.orEmpty().filter { it.name.startsWith("Claude Code, ") }.map { it.copy(name = "Claude, ${it.name.substringAfter(", ")}") }
    (plans + others).filter { agent == "all" || it.name.startsWith(agent, ignoreCase = true) }.sortedBy { it.name.substringBefore(',') }
}

fun span(millis: Long): String {
    val minutes = millis / 60_000
    return when {
        minutes < 60 -> "$minutes min"
        minutes < 1_440 -> "${minutes / 60} h ${minutes % 60} min"
        else -> "${minutes / 1_440} d ${minutes % 1_440 / 60} h"
    }
}

@Composable
fun LimitsWidget() {
    val topics = LocalSlate.current.link.topics
    val tile = checkNotNull(LocalTile.current)
    val own by topics.plans.value.collectAsStateWithLifecycle()
    val lattice by topics.lattice.value.collectAsStateWithLifecycle()
    val plans = allPlans(own, lattice, tile[AGENT_FILTER])
    val now = rememberTick(60_000)
    Card(title = "Plan limits", detail = LimitsSheet()) {
        if (plans == null) return@Card Hint("Waiting for the PC")
        if (plans.isEmpty()) return@Card Hint("No usage was found on the PC")
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(14.dp)) {
            plans.forEach { PlanBlock(it, tile.shows(FORECAST), now) }
        }
    }
}

@Composable
fun PlanBlock(plan: Plan, forecast: Boolean, now: Long) {
    val palette = LocalPalette.current
    Line(plan.name, style = Type.headline)
    plan.windows.forEach { window ->
        val reset = window.resetsAt()
        val used = if (reset != null && reset <= now) 0.0 else window.used
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                Line(window.name, Modifier.weight(1f).alignByBaseline(), Type.label)
                Line("${used.roundToInt()}%", Modifier.alignByBaseline(), Type.strong)
            }
            Bar((used / 100).toFloat(), Modifier.fillMaxWidth().height(4.dp), if (used >= 90) palette.danger else palette.ink)
            reset?.let { Line(if (it > now) "Resets in ${span(it - now)}" else "Has reset", style = Type.small, color = palette.muted) }
            if (forecast) window.forecast(plan.at.millis() ?: now, now)?.let {
                Line(it, style = Type.small, color = if (window.runsOut(plan.at.millis() ?: now) != null || used >= 100) palette.danger else palette.muted)
            }
        }
    }
}
