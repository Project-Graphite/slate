package com.projectgraphite.slate.widgets

import java.time.ZoneId
import java.time.Instant
import java.time.format.DateTimeFormatter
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
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import com.projectgraphite.slate.board.LIMIT_CARDS
import com.projectgraphite.slate.board.LIMIT_DETAILS
import com.projectgraphite.slate.board.LIMIT_LOOK
import com.projectgraphite.slate.board.LIMIT_ONLY
import com.projectgraphite.slate.board.LIMIT_PROVIDER
import com.projectgraphite.slate.board.LIMIT_ROTATE
import com.projectgraphite.slate.board.LIMIT_WINDOW
import com.projectgraphite.slate.ui.TextButton
import kotlinx.coroutines.delay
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

fun LimitWindow.forecast(readAt: Long, now: Long, clock: DateTimeFormatter): String? {
    val resets = resetsAt()?.takeIf { it > now } ?: return null
    if (used >= 100) return "Limit reached"
    if (spanMinutes() == null) return null
    val out = runsOut(readAt) ?: return "At this pace it lasts until the reset"
    return if (out <= now) "At this pace it may be used up already" else "At this pace it runs out at ${clock.format(Instant.ofEpochMilli(out).atZone(ZoneId.systemDefault()))}, ${span(resets - out)} before the reset"
}

private fun Plan.isOf(provider: String) = if (id.isEmpty()) name.startsWith(provider, ignoreCase = true) else id.substringBefore('@').equals(provider, ignoreCase = true)

private fun Plan.resets() = windows.mapNotNull { it.resetsAt()?.let { at -> at / 60_000 } }.toSet()

fun allPlans(own: List<Plan>?, lattice: Lattice?, agent: String, only: String = ""): List<Plan>? = own?.let { plans ->
    val others = lattice?.limits.orEmpty()
        .filter { it.name.startsWith("Claude Code, ") }
        .map { it.copy(name = "Claude, ${it.name.substringAfter(", ")}") }
        .filter { other -> plans.none { it.name == other.name || other.resets().isNotEmpty() && it.resets() == other.resets() } }
    val named = only.split(',').map { it.trim() }.filter { it.isNotEmpty() }
    (plans + others)
        .filter { plan -> if (named.isNotEmpty()) named.any { plan.isOf(it) || plan.name.startsWith(it, ignoreCase = true) } else agent == "all" || plan.isOf(agent) }
        .sortedBy { it.name.substringBefore(',') }
}

fun LimitWindow.elapsed(now: Long): Float? {
    val resets = resetsAt()?.takeIf { it > now } ?: return null
    val length = (spanMinutes() ?: return null) * 60_000f
    return (1 - (resets - now) / length).coerceIn(0f, 1f)
}

fun <T> page(all: List<T>, size: Int, first: Int): List<T> = if (size <= 0 || all.size <= size) all else List(size) { all[(first + it).mod(all.size)] }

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
    val provider = tile[LIMIT_PROVIDER]
    val only = tile[LIMIT_ONLY]
    val plans = remember(own, lattice, provider, only) { allPlans(own, lattice, provider, only) }
    val now = rememberTick(60_000)
    val size = tile[LIMIT_CARDS].toInt()
    val every = tile[LIMIT_ROTATE].toLong()
    var first by remember { mutableIntStateOf(0) }
    val turns = plans != null && size in 1 until plans.size
    if (turns && every > 0) LaunchedEffect(first, every) {
        delay(every * 1_000)
        first++
    }
    Card(title = "Plan limits", detail = LimitsSheet()) {
        if (plans == null) return@Card Hint("Waiting for the PC")
        if (plans.isEmpty()) return@Card Hint("No plan limits yet. Sign in to an agent on the PC, or add a key in Slate on the PC, under Mods")
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), Arrangement.spacedBy(14.dp)) {
                page(plans, size, first).forEach { PlanBlock(it, tile.shows(FORECAST), now, tile[LIMIT_LOOK] == "rings", tile.shows(LIMIT_DETAILS), tile[LIMIT_WINDOW]) }
            }
            if (turns) TextButton("Next, ${first.mod(plans.size) + 1} of ${plans.size}", Modifier.fillMaxWidth()) { first++ }
        }
    }
}

@Composable
private fun LimitRing(used: Double, elapsed: Float?, color: Color, modifier: Modifier) {
    val palette = LocalPalette.current
    Box(
        modifier.size(84.dp).drawBehind {
            val stroke = 7.dp.toPx()
            val inset = Offset(stroke / 2 + 2.dp.toPx(), stroke / 2 + 2.dp.toPx())
            val arc = Size(size.width - inset.x * 2, size.height - inset.y * 2)
            drawArc(palette.outline, -90f, 360f, false, inset, arc, style = Stroke(stroke))
            drawArc(color, -90f, (used / 100).toFloat().coerceIn(0f, 1f) * 360, false, inset, arc, style = Stroke(stroke, cap = StrokeCap.Round))
            elapsed?.let { drawArc(palette.accent, -91.5f + it * 360, 3f, false, inset, arc, style = Stroke(stroke + 4.dp.toPx())) }
        },
        Alignment.Center,
    ) { Line("${used.roundToInt()}%", style = Type.strong) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PlanBlock(plan: Plan, forecast: Boolean, now: Long, rings: Boolean = false, details: Boolean = true, only: String = "all") {
    val palette = LocalPalette.current
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
            Line(plan.name, Modifier.weight(1f).alignByBaseline(), Type.headline)
            plan.plan?.let { Line(it, Modifier.alignByBaseline(), Type.small, palette.muted) }
        }
        val windows = only.toIntOrNull()?.let { listOfNotNull(plan.windows.getOrNull(it - 1)) } ?: plan.windows
        val shown = @Composable { window: LimitWindow, modifier: Modifier ->
            val reset = window.resetsAt()
            val used = if (reset != null && reset <= now) 0.0 else window.used
            val color = if (used >= 90) palette.danger else palette.ink
            val readAt = plan.at.millis() ?: now
            val resets = reset?.let { if (it > now) "Resets in ${span(it - now)}" else "Has reset" } ?: window.note
            Column(modifier, Arrangement.spacedBy(6.dp), if (rings) Alignment.CenterHorizontally else Alignment.Start) {
                if (rings) {
                    LimitRing(used, window.elapsed(now), color, Modifier)
                    Line(window.name, style = Type.label)
                } else {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                        Line(window.name, Modifier.weight(1f).alignByBaseline(), Type.label)
                        Line("${used.roundToInt()}%", Modifier.alignByBaseline(), Type.strong)
                    }
                    val elapsed = window.elapsed(now)
                    Bar(
                        (used / 100).toFloat(),
                        Modifier.fillMaxWidth().height(4.dp).drawWithContent {
                            drawContent()
                            elapsed?.let { drawRect(palette.accent, Offset(it * size.width - 1.dp.toPx(), -3.dp.toPx()), Size(2.dp.toPx(), size.height + 6.dp.toPx())) }
                        },
                        color,
                    )
                }
                resets?.let { Line(it, style = Type.small, color = palette.muted) }
                if (forecast) window.forecast(readAt, now, clockFormat())?.let {
                    Line(it, style = Type.small, color = if (window.runsOut(readAt) != null || used >= 100) palette.danger else palette.muted)
                }
            }
        }
        if (rings) FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Arrangement.spacedBy(12.dp)) {
            windows.forEach { shown(it, Modifier.width(132.dp)) }
        } else windows.forEach { shown(it, Modifier.fillMaxWidth()) }
        plan.extra?.let { Line(it, style = Type.small, color = if (it.startsWith("Limit reached")) palette.danger else palette.muted) }
        plan.error?.let { Line(it, style = Type.small, color = palette.danger) }
        if (details) plan.details?.forEach { Line(it, style = Type.small, color = palette.muted) }
    }
}
