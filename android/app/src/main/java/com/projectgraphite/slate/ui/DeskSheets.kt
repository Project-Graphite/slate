package com.projectgraphite.slate.ui

import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.COUNTER_STEP
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MINUTES
import com.projectgraphite.slate.board.MOON_VIEW
import com.projectgraphite.slate.board.STACK_LIMIT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.Count
import com.projectgraphite.slate.widgets.checkHabit
import com.projectgraphite.slate.widgets.meeting
import com.projectgraphite.slate.widgets.of
import kotlinx.serialization.json.put
import com.projectgraphite.slate.tools.Mood
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.moonAt
import com.projectgraphite.slate.tools.moved
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.widgets.clockTime
import com.projectgraphite.slate.widgets.FAVOURITES
import com.projectgraphite.slate.widgets.MoonDisc
import com.projectgraphite.slate.widgets.PET_FRAMES
import com.projectgraphite.slate.widgets.TabletAppIcon
import com.projectgraphite.slate.widgets.daysUntil
import com.projectgraphite.slate.widgets.favourites
import com.projectgraphite.slate.widgets.focusMinutes
import com.projectgraphite.slate.widgets.hoursAndMinutes
import com.projectgraphite.slate.widgets.installedApps
import com.projectgraphite.slate.widgets.openApp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlin.math.roundToInt

@Composable
private fun MoreSettings(tile: String, kind: Kind) {
    val sheets = LocalSheets.current
    TextButton("Widget settings", Modifier.fillMaxWidth(), "edit") { sheets.open(TileSheet(tile, kind)) }
}

class PrayerSheet(private val id: String) : Sheet("Prayer times") {
    override val topics = listOf("prayers")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        PcAway()
        val prayers = pcData(slate.link.topics.pad.prayers) ?: return Line("Waiting for the PC", color = palette.muted)
        if (prayers.today.isEmpty()) Text("No place yet. Type one below, or choose a place for the weather in Slate on the PC.", color = palette.muted)
        else {
            listOf(prayers.today to "Today", prayers.tomorrow to "Tomorrow").forEach { (times, title) ->
                Heading(title)
                times.forEach { prayer ->
                    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                        Line(prayer.name)
                        Line(clockTime(prayer.at), style = Type.strong)
                    }
                }
            }
            if (prayers.estimated) Text("Estimated, the sun does not go low enough here", style = Type.small, color = palette.muted)
            Line(
                if (prayers.typed.isNotBlank()) "For the typed place ${prayers.place.orEmpty()}" else "For the PC's weather place ${prayers.place.orEmpty()}",
                style = Type.small,
                color = palette.muted,
            )
        }
        val set = { key: String, value: String -> slate.pad("prayer") { put(key, value) } }
        Heading("Method")
        Options(METHODS, METHODS.firstOrNull { it.first == prayers.method }, { it?.second.orEmpty() }) { chosen -> chosen?.let { set("method", it.first) } }
        Heading("Asr")
        Options(listOf("standard", "hanafi"), prayers.asr, { if (it == "hanafi") "Hanafi" else "Standard" }) { set("asr", it) }
        Heading("Far north and south")
        Options(listOf("angle", "midnight"), prayers.high, { if (it == "midnight") "Middle of the night" else "By angle" }) { set("high", it) }
        Heading("Notice at each time")
        Options(listOf("off", "quiet", "sound"), prayers.notice, { if (it == "off") "Off" else if (it == "quiet") "Silent" else "With sound" }) { set("notice", it) }
        Heading("Place, if not the weather place")
        SavedText(prayers.typed, "30.04, 31.24, Home") { set("place", it) }
        MoreSettings(id, Kind.PRAYER)
    }
}

private val METHODS = listOf("mwl" to "Muslim World League", "isna" to "ISNA", "egypt" to "Egyptian General Authority", "makkah" to "Umm al-Qura", "diyanet" to "Diyanet", "karachi" to "Karachi")

class WaterSheet(private val id: String) : Sheet("Water") {
    override val topics = listOf("habits")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val units = LocalUnits.current
        PcAway()
        val habits = habitsKept() ?: return Line("Waiting for the PC", color = palette.muted)
        val water = habits.water
        val drink = { amount: Int -> slate.pad("water.drink") { put("amount", amount) } }
        val set = { key: String, value: Int -> slate.pad("water.set") { put(key, value) } }
        Figure(units.volume(water.today), Modifier.fillMaxWidth().height(90.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf(water.glass, water.glass * 2, -water.glass).forEach { amount ->
                TextButton(if (amount > 0) "+ ${units.volume(amount)}" else "Take back", Modifier.weight(1f)) { drink(amount) }
            }
        }
        var own by remember { mutableStateOf("") }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(own, if (units.inInches()) "Another amount in fl oz" else "Another amount in ml", Modifier.weight(1f), keyboard = KeyboardType.Number) { own = it.filter(Char::isDigit).take(4) }
            GlyphButton("plus", "Add this amount", enabled = own.isNotEmpty()) {
                drink(if (units.inInches()) (own.toInt() * 29.5735).roundToInt() else own.toInt())
                own = ""
            }
        }
        Heading("The last seven days, goal ${units.volume(water.goal)}")
        (0L..6L).forEach { back ->
            val day = habits.day - back
            val drunk = water.days.of(day)
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Line(dayLabel(LocalDate.ofEpochDay(day)), Modifier.weight(1f), color = palette.muted)
                Bar(drunk.toFloat() / water.goal, Modifier.weight(2f).height(6.dp))
                Line(units.volume(drunk), style = Type.small)
            }
        }
        Heading("Goal each day")
        Options(listOf(1500, 2000, 2500, 3000, 3500, 4000), water.goal, { units.volume(it) }) { set("goal", it) }
        Heading("Glass")
        Options(listOf(150, 200, 250, 330, 500, 750), water.glass, { units.volume(it) }) { set("glass", it) }
        Heading("Remind me after")
        Options(listOf(0, 30, 60, 90, 120), water.remind, { if (it == 0) "Never" else "$it min" }) { set("remind", it) }
        Heading("Reminder sound")
        Options(listOf(false, true), water.sound, { if (it) "On" else "Off" }) { sound -> slate.pad("water.set") { put("sound", sound) } }
        MoreSettings(id, Kind.WATER)
    }
}

private fun dayLabel(day: LocalDate) = DateTimeFormatter.ofPattern("EEE d MMM").format(day)

class CounterSheet(private val id: String) : Sheet("Counter") {
    override val topics = listOf("habits")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        PcAway()
        val kept = habitsKept()?.counts?.get(id) ?: Count()
        val step = tile[COUNTER_STEP].toInt()
        val add = { by: Int ->
            slate.pad("count") {
                put("id", id)
                put("by", by)
            }
        }
        Figure("${kept.n}", Modifier.fillMaxWidth().height(110.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("- $step", Modifier.weight(1f)) { add(-step) }
            TextButton("+ $step", Modifier.weight(1f), strong = true) { add(step) }
        }
        HoldButton("Hold to set back to zero", Modifier.fillMaxWidth(), "refresh") { slate.pad("count.reset") { put("id", id) } }
        Heading("Starts again")
        Options(listOf(true, false), kept.daily, { if (it) "Every day" else "Only by hand" }) { daily ->
            slate.pad("count.set") {
                put("id", id)
                put("daily", daily)
            }
        }
        MoreSettings(id, Kind.COUNTER)
    }
}

class FocusSheet : Sheet("Focus history") {
    override val topics = listOf("habits")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        PcAway()
        val focus = habitsKept()?.focus ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
        val session = clocks()?.pomodoro
        val now = rememberPcNow(60_000)
        val today = LocalDate.now()
        val days = (0L..61L).map(today::minusDays).map { it to focusMinutes(focus, session, it.toEpochDay(), today.toEpochDay(), now) }
        val most = days.maxOf { it.second }.coerceAtLeast(1)
        Line("${hoursAndMinutes(days.take(7).sumOf { it.second })} in the last seven days", style = Type.strong)
        days.filterIndexed { index, day -> index < 7 || day.second > 0 }.forEach { (day, minutes) ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Line(dayLabel(day), Modifier.weight(1f), color = LocalPalette.current.muted)
                Bar(minutes.toFloat() / most, Modifier.weight(2f).height(6.dp))
                Line(hoursAndMinutes(minutes), style = Type.small)
            }
        }
        Heading("Goal each day")
        Options(listOf(0, 60, 120, 180, 240), focus.goal, { if (it == 0) "None" else hoursAndMinutes(it) }) { goal -> slate.pad("focus") { put("goal", goal) } }
        TextButton("Open the Pomodoro timer", Modifier.fillMaxWidth(), "clock") { sheets.open(TimeSheet(TimeTool.POMODORO)) }
    }
}

class HabitsSheet : Sheet("Habits") {
    override val topics = listOf("habits")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        PcAway()
        val kept = habitsKept() ?: return Line("Waiting for the PC", color = palette.muted)
        var added by remember { mutableStateOf("") }
        kept.habits.forEach { habit ->
            key(habit.id) {
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    GlyphButton("check", "Tick ${habit.name}", active = habit.done) { slate.checkHabit(habit) }
                    SavedText(habit.name, "Name", Modifier.weight(1f)) { name ->
                        slate.pad("habit.save") {
                            put("id", habit.id)
                            put("name", name)
                        }
                    }
                    Line("${habit.thisWeek}/${habit.perWeek}", style = Type.small, color = palette.muted)
                }
                Options((1..7).toList(), habit.perWeek, { "$it" }) { days ->
                    slate.pad("habit.save") {
                        put("id", habit.id)
                        put("perWeek", days)
                    }
                }
                HoldButton("Hold to delete ${habit.name}", Modifier.fillMaxWidth(), "trash") { slate.pad("habit.remove") { put("id", habit.id) } }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(added, "New habit", Modifier.weight(1f)) { added = it }
            GlyphButton("plus", "Add the habit", enabled = added.isNotBlank()) {
                val name = added.trim()
                slate.pad("habit.save") { put("name", name) }
                added = ""
            }
        }
    }
}

class MoonSheet(private val tile: String) : Sheet("Moon") {
    @Composable
    override fun ColumnScope.Content() {
        val board by LocalSlate.current.store.board.collectAsStateWithLifecycle()
        val now = ZonedDateTime.now()
        val moon = moonAt(now.toInstant())
        MoonDisc(moon.phase, board.tileOf(tile)?.get(MOON_VIEW) == "south", Modifier.fillMaxWidth().height(180.dp))
        Line(moon.name, style = Type.strong)
        Line("${(moon.lit * 100).toInt()}% lit", color = LocalPalette.current.muted)
        listOf("Next full moon" to moon.nextFull, "Next new moon" to moon.nextNew).forEach { (title, at) ->
            Heading(title)
            Line("${longDay(at, now.zone)}, ${daysUntil(at, now)}")
        }
        MoreSettings(tile, Kind.MOON)
    }
}

private fun longDay(at: Instant, zone: ZoneId) = DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).format(at.atZone(zone))

class AppsSheet(private val tile: String?, private val colour: Boolean) : Sheet("Apps on this device") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val context = LocalContext.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val apps by produceState(emptyList()) { value = withContext(Dispatchers.IO) { context.installedApps() } }
        val favourites = tile?.let(board::tileOf)?.favourites().orEmpty()
        var query by remember { mutableStateOf("") }
        if (board.preferences.kiosk) Text("This device is locked to Slate. Other apps open after you turn off Lock to Slate in Settings.", color = LocalPalette.current.muted)
        TextBox(query, "Search apps", draft = false) { query = it }
        if (tile != null && favourites.isEmpty()) Text("Star apps to show only those on the widget", style = Type.small, color = LocalPalette.current.muted)
        apps.filter { it.name.contains(query.trim(), ignoreCase = true) }.sortedBy { it.id !in favourites }.forEach { app ->
            val starred = app.id in favourites
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape).clickable(onClickLabel = "Open ${app.name}", onClick = rememberPress { slate.openApp(context, app) }), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                TabletAppIcon(app, colour, Modifier.size(32.dp))
                Line(app.name, Modifier.weight(1f))
                if (tile != null) GlyphButton("star", if (starred) "Remove ${app.name} from favourites" else "Add ${app.name} to favourites", active = starred) {
                    slate.store.changeTile(tile) { it.copy(options = it.options + (FAVOURITES to (if (starred) favourites - app.id else favourites + app.id).joinToString(","))) }
                }
            }
        }
    }
}

class ComputersSheet : Sheet("Computers") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val state by slate.link.state.collectAsStateWithLifecycle()
        var changes by remember { mutableStateOf(0) }
        val paired = remember(state, changes) { slate.link.trust.paired() }
        var follow by remember { mutableStateOf(slate.link.trust.follow) }
        paired.all.forEach { pc ->
            val active = pc.fingerprint == paired.current?.fingerprint
            Choice(pc.name, active, Modifier.fillMaxWidth(), if (active) "In use" else "Tap to switch") {
                if (!active) {
                    slate.link.switchTo(pc.fingerprint)
                    changes++
                }
            }
            HoldButton("Hold to forget ${pc.name}", Modifier.fillMaxWidth(), "trash") {
                slate.link.forget(pc.fingerprint)
                changes++
            }
        }
        Heading("Which PC to use")
        Options(listOf(false, true), follow, { if (it) "Whichever answers" else "By hand" }) {
            slate.link.trust.follow = it
            follow = it
        }
        TextButton("Pair another PC", Modifier.fillMaxWidth(), "plus") {
            sheets.close()
            slate.link.addAnother(true)
        }
    }
}

class MeetingSheet(private val id: String) : Sheet("Meeting timer") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        PcAway()
        val watch = clocks()?.meetings?.get(id) ?: Stopwatch(minutes = tile.minutes)
        val now = rememberPcNow(1_000)
        val left = watch.minutes * 60_000L - watch.total(now)
        Figure(if (left >= 0) span(left + 999) else "+${span(-left)}", Modifier.fillMaxWidth().height(110.dp), color = if (left >= 0) LocalPalette.current.ink else LocalPalette.current.danger)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton(if (watch.running) "Pause" else "Start", Modifier.weight(1f), if (watch.running) "pause" else "play", strong = true) {
                slate.meeting("toggle", tile, watch.minutes)
            }
            TextButton("Reset", Modifier.weight(1f), "refresh", enabled = watch.total(now) > 0) { slate.pad("meeting.reset") { put("id", id) } }
        }
        Heading("Meeting length")
        Options(MINUTES.choices.map { it.first.toInt() }, watch.minutes, { "$it min" }) { minutes ->
            slate.store.changeTile(id) { it.copy(minutes = minutes) }
            slate.meeting("set", tile, minutes)
        }
    }
}

@Composable
fun ColumnScope.StackContent(tile: Tile) {
    val store = LocalSlate.current.store
    val sheets = LocalSheets.current
    var adding by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val set = { children: List<Tile> -> store.changeTile(tile.id) { it.copy(stack = children) } }
    Heading("Widgets in this stack")
    if (tile.stack.isEmpty()) Line("Nothing yet", color = LocalPalette.current.muted)
    tile.stack.forEachIndexed { index, child ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            TextButton(child.name.ifEmpty { child.kind.title }, Modifier.weight(1f), child.kind.icon) { sheets.open(TileSheet(child.id, child.kind)) }
            GlyphButton("arrowUp", "Move ${child.kind.title} up", enabled = index > 0) { set(tile.stack.moved(index, -1)) }
            GlyphButton("arrowDown", "Move ${child.kind.title} down", enabled = index < tile.stack.lastIndex) { set(tile.stack.moved(index, 1)) }
            GlyphButton("trash", "Delete ${child.kind.title}") { store.changeUndoably { board -> board.changeTile(tile.id) { it.copy(stack = it.stack - child) } } }
        }
    }
    TextButton(if (adding) "Stop adding" else "Add a widget", Modifier.fillMaxWidth(), "plus", enabled = tile.stack.size < STACK_LIMIT) { adding = !adding }
    if (adding && tile.stack.size < STACK_LIMIT) Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        TextBox(query, "Search widgets", draft = false) { query = it }
        Kind.entries.filter { it != Kind.STACK && matches(query, it.title, it.about) }.forEach { kind ->
            Choice(kind.title, null, Modifier.fillMaxWidth(), kind.about) {
                set(tile.stack + Tile(kind = kind, x = 0, y = 0))
                adding = false
            }
        }
    }
}

@Composable
fun PetFrames(tile: Tile) {
    val store = LocalSlate.current.store
    val context = LocalContext.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { folder ->
        if (folder != null) {
            context.contentResolver.takePersistableUriPermission(folder, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            store.changeTile(tile.id) { it.copy(options = it.options + (PET_FRAMES to folder.toString())) }
        }
    }
    Heading("Your own pet")
    Text(
        "Optional. A folder of PNG pictures named ${Mood.entries.joinToString(", ") { it.name.lowercase() + ".png" }}. A second frame ends in -2.png. A missing picture uses the drawn pet.",
        color = LocalPalette.current.muted,
        style = Type.small,
    )
    TextButton("Choose the folder", Modifier.fillMaxWidth(), "folder") { pick.launch(null) }
    if (tile.options[PET_FRAMES] != null) TextButton("Use the drawn pet", Modifier.fillMaxWidth(), "refresh") {
        store.changeTile(tile.id) { it.copy(options = it.options - PET_FRAMES) }
    }
}
