package com.projectgraphite.slate.ui

import android.Manifest
import android.content.Intent
import android.os.Build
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import com.projectgraphite.slate.board.COUNTER_DAILY
import com.projectgraphite.slate.board.COUNTER_STEP
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MINUTES
import com.projectgraphite.slate.board.MOON_VIEW
import com.projectgraphite.slate.board.PRAYER_NOTICE
import com.projectgraphite.slate.board.PRAYER_PLACE
import com.projectgraphite.slate.board.STACK_LIMIT
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WATER_GLASS
import com.projectgraphite.slate.board.WATER_GOAL
import com.projectgraphite.slate.board.WATER_REMIND
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.tools.Mood
import com.projectgraphite.slate.tools.Prayer
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.change
import com.projectgraphite.slate.tools.moonAt
import com.projectgraphite.slate.tools.moved
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.widgets.clockTime
import com.projectgraphite.slate.tools.prayerPlace
import com.projectgraphite.slate.tools.prayers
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

@Composable
private fun AskToNotify(wanted: Boolean) {
    val slate = LocalSlate.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (!granted) slate.notify("Reminders cannot show without notifications. Allow them in Android settings", false)
    }
    LaunchedEffect(wanted) { if (wanted && Build.VERSION.SDK_INT >= 33) ask.launch(Manifest.permission.POST_NOTIFICATIONS) }
}

@Composable
private fun MoreSettings(tile: String, kind: Kind) {
    val sheets = LocalSheets.current
    TextButton("Widget settings", Modifier.fillMaxWidth(), "edit") { sheets.open(TileSheet(tile, kind)) }
}

class PrayerSheet(private val id: String) : Sheet("Prayer times") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        val zone = ZoneId.systemDefault()
        val place = tile.prayerPlace()
        AskToNotify(tile[PRAYER_NOTICE] != "off")
        if (place == null) Text("No place yet. Type one in the widget's settings, or connect to the PC and choose a place for the weather.", color = palette.muted)
        else {
            listOf(LocalDate.now() to "Today", LocalDate.now().plusDays(1) to "Tomorrow").forEach { (date, title) ->
                val day = tile.prayers(date, place, zone)
                Heading(title)
                Prayer.entries.forEach { prayer ->
                    day.times[prayer]?.let { at ->
                        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                            Line(prayer.title)
                            Line(clockTime(at.toInstant().toEpochMilli()), style = Type.strong)
                        }
                    }
                }
                if (day.estimated) Line("Estimated, the sun does not go low enough here", style = Type.small, color = palette.muted)
            }
            Line(
                if (tile[PRAYER_PLACE].isNotBlank()) "For the typed place ${place.name}" else "For the PC's weather place ${place.name}",
                style = Type.small,
                color = palette.muted,
            )
        }
        MoreSettings(id, Kind.PRAYER)
    }
}

class WaterSheet(private val id: String) : Sheet("Water") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val units = LocalUnits.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        val today = LocalDate.now().toEpochDay()
        val goal = tile[WATER_GOAL].toInt()
        val glass = tile[WATER_GLASS].toInt()
        AskToNotify(tile[WATER_REMIND] != "0")
        Figure(units.volume(board.tools.desk.water[today] ?: 0), Modifier.fillMaxWidth().height(90.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            listOf(glass, glass * 2, -glass).forEach { amount ->
                TextButton(if (amount > 0) "+ ${units.volume(amount)}" else "Take back", Modifier.weight(1f)) {
                    slate.change { it.copy(desk = it.desk.drink(amount, today, System.currentTimeMillis())) }
                }
            }
        }
        Heading("The last seven days, goal ${units.volume(goal)}")
        (0L..6L).map { LocalDate.now().minusDays(it) }.forEach { day ->
            val drunk = board.tools.desk.water[day.toEpochDay()] ?: 0
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Line(dayLabel(day), Modifier.weight(1f), color = palette.muted)
                Bar(drunk.toFloat() / goal, Modifier.weight(2f).height(6.dp))
                Line(units.volume(drunk), style = Type.small)
            }
        }
        MoreSettings(id, Kind.WATER)
    }
}

private fun dayLabel(day: LocalDate) = DateTimeFormatter.ofPattern("EEE d MMM").format(day)

class CounterSheet(private val id: String) : Sheet("Counter") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val tile = board.tileOf(id) ?: return
        val today = LocalDate.now().toEpochDay()
        val count = board.tools.desk.count(tile.id, today, tile[COUNTER_DAILY] == "yes")
        val step = tile[COUNTER_STEP].toInt()
        val set = { value: Int -> slate.change { it.copy(desk = it.desk.counted(tile.id, value, today)) } }
        Figure("$count", Modifier.fillMaxWidth().height(110.dp))
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("- $step", Modifier.weight(1f)) { set(count - step) }
            TextButton("+ $step", Modifier.weight(1f), strong = true) { set(count + step) }
        }
        HoldButton("Hold to set back to zero", Modifier.fillMaxWidth(), "refresh") { set(0) }
        MoreSettings(id, Kind.COUNTER)
    }
}

class FocusSheet : Sheet("Focus history") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val now = maxOf(rememberTick(60_000), System.currentTimeMillis())
        val today = LocalDate.now()
        val days = (0L..61L).map(today::minusDays).map { it to focusMinutes(board.tools, it.toEpochDay(), today.toEpochDay(), now) }
        val most = days.maxOf { it.second }.coerceAtLeast(1)
        Line("${hoursAndMinutes(days.take(7).sumOf { it.second })} in the last seven days", style = Type.strong)
        days.filterIndexed { index, day -> index < 7 || day.second > 0 }.forEach { (day, minutes) ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Line(dayLabel(day), Modifier.weight(1f), color = LocalPalette.current.muted)
                Bar(minutes.toFloat() / most, Modifier.weight(2f).height(6.dp))
                Line(hoursAndMinutes(minutes), style = Type.small)
            }
        }
        TextButton("Open the Pomodoro timer", Modifier.fillMaxWidth(), "clock") { sheets.open(TimeSheet(TimeTool.POMODORO)) }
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

class AppsSheet(private val tile: String?, private val colour: Boolean) : Sheet("Apps on this tablet") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val context = LocalContext.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val apps by produceState(emptyList()) { value = withContext(Dispatchers.IO) { context.installedApps() } }
        val favourites = tile?.let(board::tileOf)?.favourites().orEmpty()
        var query by remember { mutableStateOf("") }
        if (board.preferences.kiosk) Text("This tablet is locked to Slate. Other apps open after you turn off Lock to Slate in Settings.", color = LocalPalette.current.muted)
        TextBox(query, "Search apps") { query = it }
        if (tile != null && favourites.isEmpty()) Line("Star apps to show only those on the widget", style = Type.small, color = LocalPalette.current.muted)
        apps.filter { it.name.contains(query.trim(), ignoreCase = true) }.sortedBy { it.id !in favourites }.forEach { app ->
            val starred = app.id in favourites
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                TabletAppIcon(app, colour, Modifier.size(32.dp))
                Line(app.name, Modifier.weight(1f).clip(ControlShape).clickable(onClickLabel = "Open ${app.name}", onClick = rememberPress { slate.openApp(context, app) }))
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
        val watch = board.tools.desk.meetings[id] ?: Stopwatch()
        val now = maxOf(rememberTick(1_000), System.currentTimeMillis())
        val set = { edit: Stopwatch -> slate.change { it.copy(desk = it.desk.copy(meetings = it.desk.meetings + (id to edit))) } }
        val left = tile.minutes * 60_000L - watch.total(now)
        AskToNotify(true)
        Figure(if (left >= 0) span(left + 999) else "+${span(-left)}", Modifier.fillMaxWidth().height(110.dp), color = if (left >= 0) LocalPalette.current.ink else LocalPalette.current.danger)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton(if (watch.running) "Pause" else "Start", Modifier.weight(1f), if (watch.running) "pause" else "play", strong = true) {
                set(if (watch.running) watch.stop(System.currentTimeMillis()) else watch.start(System.currentTimeMillis()))
            }
            TextButton("Reset", Modifier.weight(1f), "refresh", enabled = watch.total(now) > 0) { set(Stopwatch()) }
        }
        Heading("Meeting length")
        Options(MINUTES.choices.map { it.first.toInt() }, tile.minutes, { "$it min" }) { minutes -> slate.store.changeTile(id) { it.copy(minutes = minutes) } }
    }
}

@Composable
fun ColumnScope.StackContent(tile: Tile) {
    val store = LocalSlate.current.store
    val sheets = LocalSheets.current
    var adding by remember { mutableStateOf(false) }
    val set = { children: List<Tile> -> store.changeTile(tile.id) { it.copy(stack = children) } }
    Heading("Widgets in this stack")
    if (tile.stack.isEmpty()) Line("Nothing yet", color = LocalPalette.current.muted)
    tile.stack.forEachIndexed { index, child ->
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            TextButton(child.name.ifEmpty { child.kind.title }, Modifier.weight(1f), child.kind.icon) { sheets.open(TileSheet(child.id, child.kind)) }
            GlyphButton("arrowUp", "Move ${child.kind.title} up", enabled = index > 0) { set(tile.stack.moved(index, -1)) }
            GlyphButton("arrowDown", "Move ${child.kind.title} down", enabled = index < tile.stack.lastIndex) { set(tile.stack.moved(index, 1)) }
            GlyphButton("trash", "Remove ${child.kind.title}") { set(tile.stack - child) }
        }
    }
    TextButton(if (adding) "Stop adding" else "Add a widget", Modifier.fillMaxWidth(), "plus", enabled = tile.stack.size < STACK_LIMIT) { adding = !adding }
    if (adding && tile.stack.size < STACK_LIMIT) Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        Kind.entries.filter { it != Kind.STACK }.forEach { kind ->
            Choice(kind.title, false, Modifier.fillMaxWidth(), kind.about) {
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
