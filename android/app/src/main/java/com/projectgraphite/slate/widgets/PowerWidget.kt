package com.projectgraphite.slate.widgets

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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.PowerPlan
import com.projectgraphite.slate.tools.span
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

val POWERS = listOf(Triple("sleep", "Sleep", "moon"), Triple("restart", "Restart", "refresh"), Triple("shutdown", "Shut down", "power"), Triple("signout", "Sign out", "lock"))

fun Slate.plan(what: String, seconds: Int) = act("power.plan") { put("what", what); put("after", seconds) }

fun PowerPlan.words() = when (what) {
    "sleep" -> "Sleeps"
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
    return span((plan.at - LocalSlate.current.link.pcNow() + 999).coerceAtLeast(0))
}

@Composable
fun PowerBubble() {
    val plan = rememberPlan() ?: return
    val sheets = LocalSheets.current
    Bubble("${plan.words()} in ${left(plan)}", "power", named = true, tint = LocalPalette.current.danger) { sheets.open(PowerSheet()) }
}

@Composable
fun PowerWidget() = Card(title = "Power", detail = PowerSheet()) {
    val slate = LocalSlate.current
    val plan = rememberPlan()
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth > 360.dp
        val shown = if (maxHeight > 220.dp || wide) 3 else (maxHeight / 56.dp).toInt().coerceIn(1, 3)
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically)) {
            if (plan != null) {
                Line("${plan.words()} in", style = Type.label, color = LocalPalette.current.muted)
                Figure(left(plan), Modifier.weight(1f).fillMaxWidth())
                TextButton("Cancel", Modifier.fillMaxWidth(), "close", strong = true) { slate.act("power.cancel") }
            } else if (wide) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                POWERS.take(3).forEach { (what, name, icon) -> HoldButton(name, Modifier.weight(1f), icon.takeIf { this@BoxWithConstraints.maxWidth > 480.dp }) { slate.plan(what, 10) } }
            } else POWERS.take(shown).forEach { (what, name, icon) -> HoldButton(name, Modifier.fillMaxWidth(), icon) { slate.plan(what, 10) } }
        }
    }
}
