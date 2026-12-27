package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.POWER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.PowerPlan
import com.projectgraphite.slate.tools.span as counted
import com.projectgraphite.slate.ui.Bubble
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.HoldButton
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.PowerSheet
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put

val POWERS = listOf(Triple("sleep", "Sleep", "moon"), Triple("hibernate", "Hibernate", "moon"), Triple("restart", "Restart", "refresh"), Triple("shutdown", "Shut down", "power"), Triple("signout", "Sign out", "lock"))

fun powers(abilities: Set<String>) = POWERS.filter { it.first != "hibernate" || "hibernate" in abilities }

fun Slate.plan(what: String, seconds: Int) = act("power.plan") { put("what", what); put("after", seconds) }

fun PowerPlan.words() = when (what) {
    "sleep" -> "Sleeps"
    "hibernate" -> "Hibernates"
    "restart" -> "Restarts"
    "shutdown" -> "Shuts down"
    else -> "Signs out"
}

@Composable
fun rememberPlan(): PowerPlan? {
    val plan by LocalSlate.current.link.topics.power.value.collectAsStateWithLifecycle()
    return plan?.takeIf { it.what != null }
}

@Composable
fun left(plan: PowerPlan): String {
    rememberTick(1_000)
    return counted((plan.at - LocalSlate.current.link.pcNow() + 999).coerceAtLeast(0))
}

@Composable
fun PowerBubble() {
    val plan = rememberPlan() ?: return
    val sheets = LocalSheets.current
    Bubble("${plan.words()} in ${left(plan)}", "power", named = true, tint = LocalPalette.current.danger) { sheets.open(PowerSheet()) }
}

@Composable
fun PowerWidget(tile: Tile) = if (tile[POWER_SHOWS] == "state") MachineWidget() else Card(title = "Power", detail = PowerSheet()) {
    val slate = LocalSlate.current
    val machine by slate.link.topics.machine.value.collectAsStateWithLifecycle()
    val now = rememberTick(60_000)
    val plan = rememberPlan()
    val pc by slate.link.topics.pc.value.collectAsStateWithLifecycle()
    val (planned, expect) = expecting(plan != null)
    val choices = powers(pc?.abilities.orEmpty().toSet()).dropLast(1)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val word = 108.dp * LocalDensity.current.fontScale
        val beside = ((maxWidth + 8.dp) / (word + 8.dp)).toInt().coerceIn(1, choices.size)
        val lines = { room: Dp -> ((room + 8.dp) / 56.dp).toInt().coerceIn(1, choices.size) }
        val told = maxHeight > 90.dp && (machine?.restart != null || lines(maxHeight - 28.dp) * beside >= choices.size || lines(maxHeight) * beside < choices.size)
        val rows = lines(if (told) maxHeight - 28.dp else maxHeight)
        val columns = if (beside == choices.size) beside else (choices.size + rows - 1) / rows
        val across = columns.coerceAtMost(beside)
        val drawn = (maxWidth + 8.dp) / across - 8.dp > word + 30.dp
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically)) {
            if (plan != null && planned) {
                Line("${plan.words()} in", style = Type.label, color = LocalPalette.current.muted)
                Figure(left(plan), Modifier.weight(1f).fillMaxWidth())
                TextButton("Cancel", Modifier.fillMaxWidth(), "close", strong = true) { expect(false) { slate.perform("power.cancel") } }
                return@Column
            }
            machine?.takeIf { told }?.let { known ->
                val waits = known.restart
                Line(if (waits == null) "On for ${span(now - known.booted * 1_000)}" else "Restart waiting for $waits", style = Type.small, color = if (waits == null) LocalPalette.current.muted else LocalPalette.current.warning)
            }
            choices.take(rows * across).chunked(across).forEach { row ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                    row.forEach { (what, name, icon) -> HoldButton(name, Modifier.weight(1f), icon.takeIf { drawn }) { slate.plan(what, 10) } }
                }
            }
        }
    }
}
