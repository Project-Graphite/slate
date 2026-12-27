package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.tools.Quiet
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.PcAway
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.TimeSheet
import com.projectgraphite.slate.ui.TimeTool
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.clocks
import com.projectgraphite.slate.ui.expecting
import com.projectgraphite.slate.ui.rememberPcNow
import com.projectgraphite.slate.ui.rememberPress
import kotlinx.serialization.json.put

private val focusLengths = listOf(25, 50, 90, 0)

fun Pomodoro.words() = when {
    left > 0 -> "Paused"
    phase == Phase.WORK -> if (breaks) "$title, round $round of $rounds" else title
    else -> title
}

@Composable
fun FocusWidget() = Card(title = "Focus", detail = TimeSheet(TimeTool.FOCUS)) {
    val slate = LocalSlate.current
    val kept = clocks() ?: return@Card Hint("Waiting for the PC")
    val (session, expect) = expecting(kept.pomodoro)
    Column(Modifier.fillMaxSize()) {
        BoxWithConstraints(Modifier.weight(1f)) {
            if (session.idle) FocusLengths(if (maxWidth > maxHeight * 1.8f) 4 else 2, Modifier.fillMaxSize()) { minutes ->
                expect(session.begun(minutes, slate.link.pcNow())) {
                    slate.pad("pomodoro.start") { put("work", minutes) }
                    true
                }
            } else FocusRuns(session, kept.quiet, maxWidth >= 520.dp && maxHeight < 200.dp, maxHeight, { slate.pad("pomodoro.toggle") }) {
                expect(session.ended()) {
                    slate.pad("pomodoro.reset")
                    true
                }
            }
        }
        PcAway()
    }
}

@Composable
fun FocusLengths(across: Int, modifier: Modifier, onStart: (Int) -> Unit) = Column(modifier, Arrangement.spacedBy(8.dp)) {
    focusLengths.chunked(across).forEach { row ->
        Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(8.dp)) { row.forEach { minutes -> FocusLength(minutes, Modifier.weight(1f).fillMaxHeight()) { onStart(minutes) } } }
    }
}

@Composable
private fun FocusLength(minutes: Int, modifier: Modifier, onStart: () -> Unit) {
    val palette = LocalPalette.current
    BoxWithConstraints(
        modifier.clip(ControlShape).background(palette.raised)
            .clickable(role = Role.Button, onClickLabel = if (minutes == 0) "Focus with an open end" else "Focus for $minutes minutes", onClick = rememberPress(onStart)),
        Alignment.Center,
    ) {
        val named = maxHeight >= 64.dp
        val size = with(LocalDensity.current) { minOf(maxHeight * if (named) 0.46f else 0.62f, maxWidth * 0.4f, 64.dp).toSp() }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(if (minutes == 0) "∞" else "$minutes", style = Type.figure.copy(fontSize = size, lineHeight = size), maxLines = 1, softWrap = false)
            if (named) Text(if (minutes == 0) "open end" else "min", color = palette.muted, style = Type.small, maxLines = 1)
        }
    }
}

@Composable
private fun FocusRuns(session: Pomodoro, quiet: Quiet, wide: Boolean, room: Dp, onResume: () -> Unit, onEnd: () -> Unit) {
    val palette = LocalPalette.current
    val now = rememberPcNow(if (session.running) 250 else 60_000)
    val figure = @Composable { modifier: Modifier -> Figure(session.reading(now), modifier, color = if (session.running) palette.ink else palette.muted) }
    val foot = @Composable { modifier: Modifier ->
        Row(modifier, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Hushed(session, quiet, wide)
            if (!session.running) TextButton("Carry on", onClick = onResume)
            TextButton("End", onClick = onEnd)
        }
    }
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
        if (wide) Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(20.dp), Alignment.CenterVertically) {
            figure(Modifier.weight(1f).fillMaxHeight())
            foot(Modifier)
        } else figure(Modifier.weight(1f).fillMaxWidth())
        if (room >= 150.dp && (session.breaks || session.phase != Phase.WORK || !session.running)) Line(session.words(), style = Type.small, color = palette.muted)
        if (room >= 110.dp && !session.open) Bar(session.remaining(now).toFloat() / session.length, Modifier.fillMaxWidth().height(4.dp))
        if (!wide) foot(Modifier.fillMaxWidth())
    }
}

@Composable
private fun RowScope.Hushed(session: Pomodoro, quiet: Quiet, wide: Boolean) {
    val stretch = if (wide) Modifier.widthIn(max = 240.dp) else Modifier.weight(1f)
    if (!session.running || session.phase != Phase.WORK) return Spacer(stretch)
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    if (quiet.deafened) Glyph("headphonesOff", tint = palette.muted, size = 18.dp, description = "Discord is deafened")
    if (quiet.started) Glyph("music", tint = palette.muted, size = 18.dp, description = "Your focus music plays")
    if (quiet.why.isEmpty()) Spacer(stretch)
    else Box(stretch.heightIn(min = 48.dp).clickable(role = Role.Button, onClickLabel = "More", onClick = rememberPress { sheets.open(TimeSheet(TimeTool.FOCUS)) }), Alignment.CenterStart) {
        Text(quiet.why.values.joinToString(". "), color = palette.muted, style = Type.small, maxLines = 2)
    }
}
