package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WaterSheet
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.Habit
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.HabitsSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.PcAway
import com.projectgraphite.slate.ui.habitsKept
import kotlinx.serialization.json.put

@Composable
fun WaterWidget(tile: Tile) {
    val slate = LocalSlate.current
    val units = LocalUnits.current
    val water = habitsKept()?.water
    Card(title = "Water", detail = WaterSheet(tile.id)) {
        if (water == null) return@Card Hint("Waiting for the PC")
        val (today, expect) = expecting(water.today)
        val add = { amount: Int ->
            expect((today + amount).coerceAtLeast(0)) {
                slate.pad("water.drink") { put("amount", amount) }
                true
            }
        }
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
            Figure(units.volume(today).substringBefore(' '), Modifier.weight(1f).fillMaxWidth(), "of ${units.volume(water.goal)}")
            Bar(today.toFloat() / water.goal, Modifier.fillMaxWidth().height(4.dp))
            PcAway()
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                GlyphButton("minus", "Take a glass back", enabled = today > 0) { add(-water.glass) }
                GlyphButton("plus", "Add ${units.volume(water.glass)}", active = today < water.goal) { add(water.glass) }
            }
        }
    }
}

@Composable
fun HabitsWidget() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val kept = habitsKept()
    Card(title = "Habits", detail = HabitsSheet()) {
        if (kept == null) return@Card Hint("Waiting for the PC")
        if (kept.habits.isEmpty()) return@Card Hint("Tap to add a habit")
        Column(Modifier.fillMaxSize()) {
            PcAway()
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                kept.habits.forEach { habit ->
                    val (done, expect) = expecting(habit.done, habit.id)
                    val check = rememberPress {
                        expect(!done) {
                            slate.checkHabit(habit.copy(done = done))
                            true
                        }
                    }
                    Row(Modifier.fillMaxWidth().height(48.dp).clickable(onClick = check), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                        Glyph(if (done) "check" else "record", tint = if (done) palette.muted else palette.ink, size = 20.dp)
                        Line(habit.name, Modifier.weight(1f), color = if (done) palette.muted else palette.ink)
                        Line("${habit.thisWeek}/${habit.perWeek}", style = Type.small, color = palette.muted)
                    }
                }
            }
        }
    }
}

fun List<List<Long>>.of(day: Long) = firstOrNull { it.first() == day }?.last()?.toInt() ?: 0

fun Slate.checkHabit(habit: Habit) = pad("habit.check") {
    put("id", habit.id)
    put("done", !habit.done)
}
