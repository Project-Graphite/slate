package com.projectgraphite.slate.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Lattice
import com.projectgraphite.slate.widgets.PlanBlock
import com.projectgraphite.slate.widgets.TOKEN_AGENTS
import com.projectgraphite.slate.widgets.agentName
import com.projectgraphite.slate.widgets.ago
import com.projectgraphite.slate.widgets.allPlans
import com.projectgraphite.slate.widgets.millis
import com.projectgraphite.slate.widgets.tokens
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.format.DateTimeFormatter

class LimitsSheet : Sheet("Plan limits") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val own by slate.link.topics.plans.value.collectAsStateWithLifecycle()
        val lattice by slate.link.topics.lattice.value.collectAsStateWithLifecycle()
        val now = rememberTick(30_000)
        val scope = rememberCoroutineScope()
        var busy by remember { mutableStateOf(false) }
        TextButton(if (busy) "Reading the limits" else "Refresh", Modifier.fillMaxWidth(), "refresh", strong = true, enabled = !busy) {
            busy = true
            scope.launch {
                slate.perform("quotas.refresh")
                busy = false
            }
        }
        Line("A provider that asks for a pause is left alone until it ends", style = Type.small, color = palette.muted)
        val plans = allPlans(own, lattice, "all") ?: return Text("Waiting for the PC.", color = palette.muted)
        if (plans.isEmpty()) Text("No plan limits yet. Sign in to an agent on the PC, or add a key in Slate on the PC, under Connections.", color = palette.muted)
        plans.forEach { plan ->
            Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
                PlanBlock(plan, true, now)
                plan.at.millis()?.let { Line("Read ${ago(now - it)}", style = Type.small, color = palette.muted) }
            }
        }
    }
}

private val DAY_NAME = DateTimeFormatter.ofPattern("EEE d MMM")

private fun Lattice.dayName(index: Int): String = when (val back = days.size - 1 - index) {
    0 -> "Today"
    1 -> "Yesterday"
    else -> DAY_NAME.format(LocalDate.now().minusDays(back.toLong()))
}

@Composable
private fun AmountRow(name: String, count: Long, of: Long, onOpen: (() -> Unit)? = null) = Column(
    Modifier.fillMaxWidth().clip(ControlShape).then(if (onOpen == null) Modifier else Modifier.clickable(role = Role.Button, onClick = rememberPress(onOpen)).heightIn(min = 48.dp)),
    Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
) {
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
        Line(name, Modifier.weight(1f), Type.label)
        Line(tokens(count), style = Type.strong)
        if (onOpen != null) Glyph("more", tint = LocalPalette.current.faint)
    }
    Bar(if (of > 0) count.toFloat() / of else 0f, Modifier.fillMaxWidth().height(4.dp))
}

@Composable
private fun usage(): Lattice? {
    val lattice by LocalSlate.current.link.topics.lattice.value.collectAsStateWithLifecycle()
    return lattice?.takeIf { it.running && it.days.isNotEmpty() }
}

class TokensSheet : Sheet("Tokens", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val known = usage() ?: return Text("Lattice is not open on the PC.", color = palette.muted)
        val total = known.days.sumOf { it.sum() }
        Text("${tokens(known.days.last().sum())} today, ${tokens(known.days.takeLast(7).sumOf { it.sum() })} in 7 days, ${tokens(total)} in 30 days", style = Type.headline)
        Heading("By agent, 30 days")
        TOKEN_AGENTS.forEachIndexed { index, agent -> AmountRow(agentName(agent), known.days.sumOf { it[index] }, total) }
        if (known.models.isNotEmpty()) Heading("By model, 30 days")
        known.models.forEach { model -> AmountRow(model.name, model.tokens, known.models.first().tokens) { sheets.open(ModelSheet(model.agent, model.name)) } }
        Heading("By day")
        val most = known.days.maxOf { it.sum() }
        known.days.indices.reversed().forEach { index -> AmountRow(known.dayName(index), known.days[index].sum(), most) { sheets.open(DaySheet(index)) } }
    }
}

class DaySheet(private val index: Int) : Sheet("One day") {
    @Composable
    override fun ColumnScope.Content() {
        val palette = LocalPalette.current
        val known = usage() ?: return Text("Lattice is not open on the PC.", color = palette.muted)
        val day = known.days.getOrNull(index) ?: return
        val total = day.sum()
        val average = known.days.sumOf { it.sum() } / known.days.size
        Text("${known.dayName(index)}: ${tokens(total)}", style = Type.headline)
        Line("A day uses ${tokens(average)} on average", style = Type.small, color = palette.muted)
        TOKEN_AGENTS.forEachIndexed { agent, name -> AmountRow(agentName(name), day[agent], total) }
    }
}

class ModelSheet(private val agent: String, private val name: String) : Sheet("One model") {
    @Composable
    override fun ColumnScope.Content() {
        val palette = LocalPalette.current
        val known = usage() ?: return Text("Lattice is not open on the PC.", color = palette.muted)
        val model = known.models.firstOrNull { it.agent == agent && it.name == name } ?: return Text("This model is no longer listed.", color = palette.muted)
        val ofAgent = known.days.sumOf { it.getOrElse(TOKEN_AGENTS.indexOf(agent)) { 0 } }
        val total = known.days.sumOf { it.sum() }
        Text(model.name, style = Type.headline)
        Line("${agentName(model.agent)}, ${tokens(model.tokens)} in 30 days", style = Type.small, color = palette.muted)
        AmountRow("Share of ${agentName(model.agent)}", model.tokens, ofAgent)
        AmountRow("Share of everything", model.tokens, total)
        Line("About ${tokens(model.tokens / known.days.size)} a day", style = Type.small, color = palette.muted)
    }
}
