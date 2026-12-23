package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.ui.expecting
import com.projectgraphite.slate.board.get
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.BREATHE_OWN
import com.projectgraphite.slate.board.BREATHE_RHYTHM
import com.projectgraphite.slate.board.COUNTER_STEP
import com.projectgraphite.slate.board.COUNTER_TARGET
import com.projectgraphite.slate.board.QUOTE_EVERY
import com.projectgraphite.slate.board.QUOTE_FROM
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.CounterSheet
import com.projectgraphite.slate.ui.Figure
import com.projectgraphite.slate.ui.FocusSheet
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.LocalUnits
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WaterSheet
import com.projectgraphite.slate.ui.rememberPress
import java.time.LocalDate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.link.Focus
import com.projectgraphite.slate.link.Habit
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.HabitsSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.PcAway
import com.projectgraphite.slate.ui.clocks
import com.projectgraphite.slate.ui.habitsKept
import com.projectgraphite.slate.ui.rememberPcNow
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.serialization.json.put
import java.time.format.TextStyle
import java.util.Locale

fun focusMinutes(focus: Focus, session: Pomodoro?, day: Long, today: Long, now: Long): Int {
    val running = day == today && session != null && session.phase == Phase.WORK && !session.idle
    return focus.days.of(day) + if (running) ((session.length - session.remaining(now)) / 60_000).toInt() else 0
}

fun List<List<Long>>.of(day: Long) = firstOrNull { it.first() == day }?.last()?.toInt() ?: 0

fun hoursAndMinutes(minutes: Int) = if (minutes < 60) "$minutes min" else "${minutes / 60} h ${minutes % 60} min"

@Composable
fun FocusWidget() {
    val palette = LocalPalette.current
    val focus = habitsKept()?.focus ?: Focus()
    val session = clocks()?.pomodoro
    val now = rememberPcNow(60_000)
    val today = LocalDate.now()
    val days = (6L downTo 0L).map(today::minusDays)
    val minutes = days.map { focusMinutes(focus, session, it.toEpochDay(), today.toEpochDay(), now) }
    val goal = focus.goal
    val top = maxOf(minutes.max(), goal, 1)
    Card(title = "Focus history", detail = FocusSheet(), corner = { Line(hoursAndMinutes(minutes.last()), style = Type.label) }) {
        Row(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
            days.forEachIndexed { index, date ->
                Column(Modifier.weight(1f).fillMaxHeight(), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) {
                    Box(Modifier.weight(1f).fillMaxWidth(), Alignment.BottomCenter) {
                        Box(
                            Modifier.fillMaxWidth().fillMaxHeight(maxOf(minutes[index].toFloat() / top, 0.02f)).clip(ControlShape)
                                .background(if (minutes[index] == 0) palette.outline else if (goal > 0 && minutes[index] >= goal || index == 6) palette.accent else palette.muted),
                        )
                    }
                    Line(date.dayOfWeek.getDisplayName(TextStyle.NARROW, Locale.getDefault()), style = Type.small, color = palette.muted)
                }
            }
        }
    }
}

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
fun CounterWidget(tile: Tile) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val (count, expect) = expecting(habitsKept()?.counts?.get(tile.id)?.n ?: 0)
    val step = tile[COUNTER_STEP].toInt()
    val target = tile[COUNTER_TARGET].trim().toIntOrNull()?.takeIf { it > 0 }
    val add = { by: Int ->
        expect(count + by) {
            slate.pad("count") {
                put("id", tile.id)
                put("by", by)
            }
            true
        }
    }
    Card(title = "Counter", detail = CounterSheet(tile.id), padding = 10.dp) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val buttons = maxHeight > 90.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(4.dp)) {
                Figure(
                    "$count",
                    Modifier.weight(1f).fillMaxWidth().clip(ControlShape).clickable(onClickLabel = "Add $step", onClick = rememberPress { add(step) }),
                    if (target == null) "" else "/ $target",
                    color = if (target != null && count >= target) palette.accent else palette.ink,
                )
                PcAway()
                if (target != null) Bar(count.toFloat() / target, Modifier.fillMaxWidth().height(4.dp))
                if (buttons) Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                    GlyphButton("minus", "Take $step away") { add(-step) }
                    GlyphButton("plus", "Add $step") { add(step) }
                }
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

fun Slate.checkHabit(habit: Habit) = pad("habit.check") {
    put("id", habit.id)
    put("done", !habit.done)
}

data class Breath(val word: String, val seconds: Int)

fun rhythm(chosen: String, own: String): List<Breath> {
    val seconds = when (chosen) {
        "relax" -> listOf(4, 7, 8, 0)
        "calm" -> listOf(5, 0, 5, 0)
        "unwind" -> listOf(4, 0, 6, 0)
        "own" -> own.split(',', ' ').mapNotNull { it.trim().toIntOrNull()?.coerceIn(0, 60) }.takeIf { it.size in 3..4 && it[0] > 0 && it[2] > 0 } ?: listOf(4, 4, 4, 4)
        else -> listOf(4, 4, 4, 4)
    }
    return listOf("Breathe in", "Hold", "Breathe out", "Hold").zip(seconds) { word, length -> Breath(word, length) }.filter { it.seconds > 0 }
}

data class Breathing(val breath: Breath, val left: Int, val fill: Float)

fun breathing(rhythm: List<Breath>, elapsed: Long): Breathing {
    var into = elapsed % (rhythm.sumOf { it.seconds } * 1_000L)
    var fill = 0f
    for (breath in rhythm) {
        val length = breath.seconds * 1_000L
        if (into < length) {
            val share = into.toFloat() / length
            fill = when (breath.word) {
                "Breathe in" -> share
                "Breathe out" -> 1 - share
                else -> fill
            }
            return Breathing(breath, ((length - into + 999) / 1_000).toInt(), fill)
        }
        into -= length
        fill = if (breath.word == "Breathe in") 1f else if (breath.word == "Breathe out") 0f else fill
    }
    return Breathing(rhythm.first(), rhythm.first().seconds, 0f)
}

@Composable
fun BreatheWidget(tile: Tile) {
    val palette = LocalPalette.current
    var since by rememberSaveable { mutableLongStateOf(0L) }
    var now by remember { mutableLongStateOf(0L) }
    val shown = LocalShown.current
    LaunchedEffect(since, shown) {
        while (since > 0 && shown) withFrameMillis { now = System.currentTimeMillis() }
    }
    val state = if (since > 0) breathing(rhythm(tile[BREATHE_RHYTHM], tile[BREATHE_OWN]), maxOf(now - since, 0)) else null
    Card {
        Column(
            Modifier.fillMaxSize().clickable(onClickLabel = if (state == null) "Start" else "Stop", onClick = rememberPress { since = if (since > 0) 0 else System.currentTimeMillis() }),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Canvas(Modifier.weight(1f).fillMaxWidth()) {
                val radius = size.minDimension / 2
                drawCircle(palette.outline, radius)
                drawCircle(palette.accent.copy(alpha = 0.75f), radius * (0.4f + 0.6f * (state?.fill ?: 0f)))
            }
            Line(state?.let { "${it.breath.word}, ${it.left}" } ?: "Tap to breathe", style = Type.strong)
        }
    }
}

data class Quote(val text: String, val by: String = "")

val builtInQuotes = listOf(
    Quote("Well begun is half done.", "Aristotle"),
    Quote("The best way out is always through.", "Robert Frost"),
    Quote("The impediment to action advances action. What stands in the way becomes the way.", "Marcus Aurelius"),
    Quote("Waste no more time arguing what a good man should be. Be one.", "Marcus Aurelius"),
    Quote("We suffer more often in imagination than in reality.", "Seneca"),
    Quote("It is not that we have a short time to live, but that we waste a lot of it.", "Seneca"),
    Quote("No great thing is created suddenly.", "Epictetus"),
    Quote("A journey of a thousand miles begins with a single step.", "Laozi"),
    Quote("It does not matter how slowly you go as long as you do not stop.", "Confucius"),
    Quote("Knowledge is power.", "Francis Bacon"),
    Quote("Lost time is never found again.", "Benjamin Franklin"),
    Quote("Nothing great was ever achieved without enthusiasm.", "Ralph Waldo Emerson"),
    Quote("Our life is frittered away by detail. Simplify, simplify.", "Henry David Thoreau"),
    Quote("Brevity is the soul of wit.", "William Shakespeare"),
    Quote("Drop by drop, a lake is formed.", "Proverb"),
    Quote("Measure twice, cut once.", "Proverb"),
)

fun ownQuotes(text: String) = text.lineSequence().map(String::trim).filter(String::isNotEmpty).map { line ->
    val split = Regex("\\s[-—]\\s").findAll(line).lastOrNull()
    if (split == null) Quote(line) else Quote(line.substring(0, split.range.first), line.substring(split.range.last + 1))
}.toList()

fun quotes(from: String, own: String): List<Quote> {
    val mine = ownQuotes(own)
    return when {
        from == "built" || mine.isEmpty() -> builtInQuotes
        from == "own" -> mine
        else -> mine + builtInQuotes
    }
}

@Composable
fun QuoteWidget(tile: Tile) {
    val palette = LocalPalette.current
    val every = tile[QUOTE_EVERY].toLong() * 60_000
    var tapped by rememberSaveable { mutableStateOf(0) }
    val all = quotes(tile[QUOTE_FROM], tile.text)
    val quote = all[((rememberTick(60_000) / every + tapped) % all.size).toInt()]
    Card {
        Column(
            Modifier.fillMaxSize().clickable(onClickLabel = "Next quote", onClick = rememberPress { tapped++ }).verticalScroll(rememberScrollState()),
            Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
        ) {
            Text(quote.text, color = palette.ink, style = if (quote.text.length < 60) Type.title else Type.headline, textAlign = TextAlign.Start)
            if (quote.by.isNotEmpty()) Text(quote.by, color = palette.muted, style = Type.small)
        }
    }
}
