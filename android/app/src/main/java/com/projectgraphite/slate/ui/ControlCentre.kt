package com.projectgraphite.slate.ui

import android.os.SystemClock
import android.provider.Settings
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.About
import com.projectgraphite.slate.board.Around
import com.projectgraphite.slate.board.BATTERY
import com.projectgraphite.slate.board.Board
import com.projectgraphite.slate.board.CHOICE
import com.projectgraphite.slate.board.CLOCK
import com.projectgraphite.slate.board.DOWNLOAD
import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.GRAPHS
import com.projectgraphite.slate.board.HEAD
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.MOD_WIDGET
import com.projectgraphite.slate.board.Matter
import com.projectgraphite.slate.board.Need
import com.projectgraphite.slate.board.PAD
import com.projectgraphite.slate.board.Fitted
import com.projectgraphite.slate.board.ROW
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.SONG
import com.projectgraphite.slate.board.STEADY
import com.projectgraphite.slate.board.SWITCHES_ACROSS
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.board.WHOLE_SONG
import com.projectgraphite.slate.board.WINDOW
import com.projectgraphite.slate.board.Warning
import com.projectgraphite.slate.board.ahead
import com.projectgraphite.slate.board.arrivals
import com.projectgraphite.slate.board.audible
import com.projectgraphite.slate.board.centre
import com.projectgraphite.slate.board.columned
import com.projectgraphite.slate.board.dimmable
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.hoursAhead
import com.projectgraphite.slate.board.justPlugged
import com.projectgraphite.slate.board.listeners
import com.projectgraphite.slate.board.liveMods
import com.projectgraphite.slate.board.needs
import com.projectgraphite.slate.board.playedGames
import com.projectgraphite.slate.board.requests
import com.projectgraphite.slate.board.rooms
import com.projectgraphite.slate.board.switches
import com.projectgraphite.slate.board.warnings
import com.projectgraphite.slate.calendar.Event
import com.projectgraphite.slate.calendar.callLink
import com.projectgraphite.slate.calendar.countdown
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Sonar
import com.projectgraphite.slate.link.Sound
import com.projectgraphite.slate.link.SoundDevice
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.widgets.CallControls
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.DownloadRow
import com.projectgraphite.slate.widgets.DownloadsSheet
import com.projectgraphite.slate.widgets.Hourly
import com.projectgraphite.slate.widgets.KeyButton
import com.projectgraphite.slate.widgets.KeyWords
import com.projectgraphite.slate.widgets.LeaveCallButton
import com.projectgraphite.slate.widgets.LikeButton
import com.projectgraphite.slate.widgets.MicrophoneButton
import com.projectgraphite.slate.widgets.ModWidget
import com.projectgraphite.slate.widgets.Position
import com.projectgraphite.slate.widgets.ProgramIcon
import com.projectgraphite.slate.widgets.Sparkline
import com.projectgraphite.slate.widgets.Transport
import com.projectgraphite.slate.widgets.WindowRow
import com.projectgraphite.slate.widgets.allBatteries
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.degrees
import com.projectgraphite.slate.widgets.glyph
import com.projectgraphite.slate.widgets.left
import com.projectgraphite.slate.widgets.modTile
import com.projectgraphite.slate.widgets.playedFor
import com.projectgraphite.slate.widgets.rememberMonitorLevel
import com.projectgraphite.slate.widgets.rememberNowAt
import com.projectgraphite.slate.widgets.rememberPlan
import com.projectgraphite.slate.widgets.share
import com.projectgraphite.slate.widgets.shown
import com.projectgraphite.slate.widgets.text
import com.projectgraphite.slate.widgets.time
import com.projectgraphite.slate.widgets.weatherIcon
import com.projectgraphite.slate.widgets.withoutSpotify
import com.projectgraphite.slate.widgets.words
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import kotlin.math.ceil
import kotlin.math.roundToInt

private const val SETTLES = 700L
private const val BLINK = 1_500L
private const val FRESH = 30_000L
private val FIXED_WIDTH = 408.dp
private val HEADER = 56.dp

private class Kept<T>(var value: T)

private data class Seen(val needs: List<Need>, val warnings: List<Warning>, val switches: List<DeckKey>)

private val textScale @Composable get() = 1f + (LocalDensity.current.fontScale - 1f).coerceAtLeast(0f) * 0.6f

@Composable
private fun tall(units: Int) = (units * textScale).dp

@Composable
fun <T : Any> lastly(value: T?): T? {
    val kept = remember { Kept(value) }
    if (value != null) kept.value = value
    return kept.value
}

@Composable
private fun rememberSeen(keys: List<DeckKey>, board: Board, state: LinkState, power: Power, open: () -> Boolean): Seen {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val now = rememberNowAt(15_000)
    val aside by slate.putAside.collectAsStateWithLifecycle()
    val mods = pcData(topics.mods)
    val gap = LocalGap.current.value.roundToInt()
    val warned = remember { Kept(emptyList<Warning>()) }
    val look = {
        val around = Around(now, state is LinkState.Connected, state is LinkState.Away, power, aside, slate.history.value.takeLast(STEADY).filter { SystemClock.elapsedRealtime() - it.at < FRESH }.map { it.stats }, warned.value)
        warned.value = topics.warnings(board.preferences.lowBattery, around)
        Seen(topics.needs(board, keys, gap, around, warned.value), warned.value, topics.switches(keys, around.connected))
    }
    val seen by remember(keys, board, state, power, now, aside, mods, gap) {
        combine((topics.centre() + listOf(topics.off, topics.power, topics.asking, topics.pad.timers)).map { it.value } + snapshotFlow(open)) {}.filter { open() }.map { look() }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(remember { look() })
    return seen
}

@Composable
fun ColumnScope.ControlCentre(keys: List<DeckKey>, board: Board, state: LinkState, power: Power, moves: Boolean, open: () -> Boolean, close: () -> Unit) {
    val margin = board.preferences.margin.dp
    Header(board, state, Modifier.padding(start = margin + 4.dp, end = margin, top = margin / 2, bottom = 4.dp), close)
    val seen = rememberSeen(keys, board, state, power, open)
    val gap = LocalGap.current
    val scale = textScale
    val touched = remember { mutableStateOf(false) }
    var still by remember { mutableStateOf(false) }
    LaunchedEffect(touched.value) {
        if (!touched.value) delay(SETTLES)
        still = touched.value
    }
    val blinks by produceState(true, state) {
        value = state is LinkState.Connecting
        delay(BLINK)
        value = false
    }
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(horizontal = margin).touches(touched)) {
        val wanted = remember(seen.needs, maxWidth, maxHeight, gap, scale) {
            seen.needs.columned(maxWidth.value.toInt(), (maxHeight.value / scale).toInt(), ceil(gap.value / scale).toInt())
        }
        val kept = remember(maxWidth, maxHeight, gap, scale) { Kept(wanted) }
        if (!still && !touched.value && !blinks) kept.value = wanted
        val columns = kept.value
        Row(Modifier.fillMaxSize(), Arrangement.spacedBy(gap)) {
            columns.forEachIndexed { at, placed ->
                key(columns.size, at) {
                    Stack(placed, moves && LocalShown.current, if (at == 0 && columns.size == 3) Modifier.width(FIXED_WIDTH) else Modifier.weight(1f)) { Content(it, seen, board, state, power) }
                }
            }
        }
    }
}

@Composable
private fun Stack(placed: List<Fitted>, moves: Boolean, modifier: Modifier, content: @Composable (Fitted) -> Unit) {
    val gap = LocalGap.current
    val known = remember { mutableMapOf<String, Fitted>() }
    val first = remember { Kept(true) }
    val here = placed.associateBy { it.need.key }
    known += here
    LaunchedEffect(Unit) { first.value = false }
    Column(modifier.fillMaxHeight().verticalScroll(rememberScrollState())) {
        (known.values.filter { it.need.key !in here } + placed).sortedBy { it.need.matter }.forEach { one ->
            key(one.need.key) {
                val seen = remember { MutableTransitionState(first.value) }
                seen.targetState = one.need.key in here
                AnimatedVisibility(
                    seen,
                    enter = if (moves) expandVertically(spring(stiffness = Spring.StiffnessMediumLow), Alignment.Top) + fadeIn(tween(220, 60)) else EnterTransition.None,
                    exit = if (moves) shrinkVertically(spring(stiffness = Spring.StiffnessMediumLow), Alignment.Top) + fadeOut(tween(120)) else ExitTransition.None,
                ) {
                    val whole = tall(one.height)
                    val height by animateDpAsState(whole, if (moves) spring(stiffness = Spring.StiffnessMediumLow) else snap())
                    Box(Modifier.padding(bottom = gap).fillMaxWidth().height(height).then(if (height == whole) Modifier else Modifier.clip(CardShape))) {
                        Box(Modifier.fillMaxWidth().wrapContentHeight(Alignment.Top, unbounded = true).height(whole)) { content(one) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Content(placed: Fitted, seen: Seen, board: Board, state: LinkState, power: Power) {
    val colour = board.preferences.colour
    val room = placed.height
    val connected = state is LinkState.Connected
    when (placed.need.matter) {
        Matter.SWITCHES -> Switches(seen.switches, colour)
        Matter.SOUND -> Levels(room, colour)
        Matter.BRIGHTNESS -> Brightness(board)
        Matter.AWAY -> Away(state)
        Matter.CALL -> Call(colour)
        Matter.LISTENING -> Listening(board)
        Matter.RECORDING -> Recordings()
        Matter.GAME -> Playing()
        Matter.COUCH -> OnTheCouch()
        Matter.MUSIC -> Song(room, colour)
        Matter.DRIVE -> Plugged()
        Matter.DOWNLOADS -> Running()
        Matter.PLAN -> Plans()
        Matter.REQUEST -> Request(placed.need.of)
        Matter.TIMERS -> Timers(connected)
        Matter.WARNINGS -> Warnings(seen.warnings)
        Matter.EVENT -> Upcoming(connected)
        Matter.MOD -> Mod(placed.need.of, board)
        Matter.ROOMS -> Rooms(room, colour)
        Matter.GAMES -> LastGames()
        Matter.WINDOWS -> Windows(room)
        Matter.AGENDA -> Later(room)
        Matter.READINGS -> Readings(room)
        Matter.BATTERIES -> Batteries(room, power, board.preferences.lowBattery)
        Matter.WEATHER -> Hours()
    }
}

@Composable
private fun Header(board: Board, state: LinkState, modifier: Modifier, close: () -> Unit) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val guarded = rememberGuard()
    val now = rememberNowAt(60_000)
    val weather = pcData(slate.link.topics.weather)?.takeIf { it.temp != null }
    Row(modifier.fillMaxWidth().height(HEADER), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Text(clockFormat().format(now), style = Type.figure.copy(fontSize = 34.sp, lineHeight = 40.sp), maxLines = 1, softWrap = false)
        BoxWithConstraints(Modifier.weight(1f)) {
            val roomy = maxWidth > 240.dp
            Column {
                Line(DateTimeFormatter.ofPattern(if (roomy) "EEEE d MMMM" else "EEE d MMM").format(now), style = Type.label)
                if (weather != null) Row(
                    Modifier.clip(ControlShape).clickable(onClickLabel = "Weather", onClick = rememberPress { sheets.open(WeatherSheet()) }),
                    Arrangement.spacedBy(6.dp),
                    Alignment.CenterVertically,
                ) {
                    Glyph(weatherIcon(weather.code, weather.day), tint = palette.muted, size = 16.dp)
                    Line(listOfNotNull(degrees(weather.temp), weather.place?.takeIf { roomy }).joinToString(" in "), style = Type.small, color = palette.muted)
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            if (state !is LinkState.Away) ConnectionBubble(board, state, false)
            VoiceBubble()
            if (LocalConfiguration.current.screenWidthDp >= 600) {
                CouchBubble(state)
                ExtraScreenBubble(state)
            }
            Bubble("Settings", "settings") { guarded { sheets.open(SettingsSheet()) } }
            Bubble("Close", "arrowUp", onClick = close)
        }
    }
}

@Composable
private fun Part(detail: Sheet? = null, content: @Composable ColumnScope.() -> Unit) {
    val sheets = LocalSheets.current
    Column(
        Modifier.fillMaxSize().cardSurface()
            .then(if (detail == null) Modifier else Modifier.clickable(onClickLabel = "More", onClick = rememberPress { sheets.open(detail) }))
            .padding(16.dp, (PAD / 2).dp),
        content = content,
    )
}

@Composable
private fun Title(text: String, note: String = "") = Row(Modifier.fillMaxWidth().height(tall(HEAD)), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
    val palette = LocalPalette.current
    Line(text, Modifier.weight(1f), Type.label, palette.muted)
    if (note.isNotEmpty()) Line(note, style = Type.small, color = palette.muted)
    Glyph("more", tint = palette.faint, size = 16.dp)
}

@Composable
private fun One(units: Int = ROW, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null, content: @Composable RowScope.() -> Unit) = Row(
    modifier.fillMaxWidth().height(tall(units)).then(if (onClick == null) Modifier else Modifier.clip(ControlShape).clickable(onClick = rememberPress(onClick))),
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
    content,
)

@Composable
private fun Told(title: String, note: String?, modifier: Modifier = Modifier) = Column(modifier) {
    Line(title, style = Type.strong)
    if (!note.isNullOrEmpty()) Line(note, style = Type.small, color = LocalPalette.current.muted)
}

@Composable
private fun Switches(keys: List<DeckKey>, colour: Boolean) {
    val gap = LocalGap.current
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(gap)) {
        keys.chunked(SWITCHES_ACROSS).forEach { row ->
            Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(gap)) { row.forEach { key(it.id) { KeyButton(it, KeyWords.FULL, colour, 22.dp, Modifier.weight(1f)) } } }
        }
    }
}

@Composable
private fun Level(name: String, value: Int, muted: Boolean, icon: @Composable () -> Unit, onOpen: () -> Unit, onRelease: ((Int) -> Unit)? = null, busy: Boolean = false, end: @Composable () -> Unit = {}, onChange: (Int) -> Unit) {
    One {
        Row(Modifier.width(128.dp).fillMaxHeight().clip(ControlShape).clickable(onClick = rememberPress(onOpen)), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Box(Modifier.size(22.dp), Alignment.Center) { icon() }
            Fitted(name, style = Type.label, color = LocalPalette.current.run { if (muted) this.muted else ink })
        }
        end()
        Slide(value, muted, name, Modifier.weight(1f), reading = Int::toString, onRelease = onRelease, busy = busy, onChange = onChange)
    }
}

private class Speaker(val devices: List<SoundDevice>, id: String?, val sheet: Sheet, val swaps: String) {
    val name = devices.firstOrNull { it.id == id }?.name?.substringBefore(" (").orEmpty()
}

private fun speaker(sound: Sound?, sonar: Sonar?): Speaker =
    if (sonar == null) Speaker(sound?.output?.devices.orEmpty(), sound?.output?.id, DeviceSheet("output"), "audio.swap")
    else Speaker(sonar.outputs, if (sonar.mode == "stream") sonar.streams?.get("monitoring") else sonar.routes["game"], SonarSheet(), "sonar.swap")

@Composable
private fun Levels(room: Int, colour: Boolean) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val topics = slate.link.topics
    val sound = lastly(pcData(topics.sound))
    val sonar = lastly(pcData(topics.sonar))?.takeIf { it.running }
    val apps = topics.audible
    val out = speaker(sound, sonar)
    Part {
        One(onClick = { sheets.open(out.sheet) }) {
            Line(out.name.ifEmpty { "Sound" }, Modifier.weight(1f), Type.label, LocalPalette.current.muted)
            if (out.devices.count { !it.excluded } > 1) GlyphButton("refresh", "Switch output") {
                slate.act(out.swaps) { put(if (sonar == null) "side" else "channel", "output") }
            }
        }
        listOf("output" to "Volume", "input" to "Microphone").forEach { (side, name) ->
            val channel = sonar?.channels?.firstOrNull { it.id == if (side == "input") "mic" else "master" }
            val level = if (side == "input") sound?.input else sound?.output
            val muted = channel?.muted ?: level?.muted ?: return@forEach
            val icon = if (side == "input") (if (muted) "micOff" else "mic") else if (muted) "volumeMute" else "speaker"
            Level(
                name, channel?.volume?.roundToInt() ?: level?.volume ?: 0, muted, { Glyph(icon) },
                { sheets.open(if (channel == null) DeviceSheet(side) else ChannelSheet(channel.id, channel.name)) },
            ) { value ->
                if (channel == null) slate.act("audio.volume") { put("side", side); put("value", value) }
                else slate.act("sonar.volume") { put("channel", channel.id); put("value", value) }
            }
        }
        apps.take((room - PAD) / ROW - if (sonar != null || sound?.input != null) 3 else 2).forEach { app ->
            key(app.name) {
                Level(app.name, app.volume, app.muted, { ProgramIcon(app.name, colour, 22.dp) }, { sheets.open(AppSheet(app.name)) }) {
                    slate.act("audio.volume") { put("app", app.name); put("value", it) }
                }
            }
        }
    }
}

@Composable
private fun Brightness(board: Board) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val guarded = rememberGuard()
    val context = LocalContext.current
    Part {
        slate.link.topics.dimmable.forEach { screen ->
            key(screen.id) {
                val (busy, send) = rememberMonitorLevel(screen, "brightness")
                Level(screen.name.ifEmpty { "Screen ${screen.number}" }, screen.brightness ?: 0, false, { Glyph("monitor") }, { sheets.open(MonitorsSheet()) }, { send(it, false) }, busy) { send(it, true) }
            }
        }
        val own = board.preferences.brightness
        val android = remember(LocalShown.current) { Settings.System.getInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS, 128) * 100 / 255 }
        val set = { value: Int ->
            slate.store.change { it.copy(preferences = it.preferences.copy(brightness = value, autoBrightness = value == 0 && it.preferences.autoBrightness)) }
            slate.lit = null
        }
        Level(
            "This device", slate.lit ?: own.takeIf { it > 0 } ?: android, false, { Glyph("tablet") }, { guarded { sheets.open(SettingsSheet(Section.SCREEN)) } }, { set(it.coerceAtLeast(1)) },
            end = { if (own > 0) GlyphButton("undo", "Use Android brightness settings", size = 36.dp, glyph = 18.dp) { set(0) } },
        ) { slate.lit = it.coerceAtLeast(1) }
    }
}

@Composable
private fun Away(state: LinkState) {
    val slate = LocalSlate.current
    val away = lastly(state as? LinkState.Away) ?: return
    Part(SettingsSheet(Section.PC)) {
        One {
            Glyph("monitor", tint = LocalPalette.current.danger, size = 26.dp)
            Told("${away.pc} is disconnected", away.reason, Modifier.weight(1f))
        }
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), Arrangement.spacedBy(8.dp)) {
            if (slate.link.trust.macs.isNotEmpty()) TextButton("Wake the PC", Modifier.weight(1f), "power", strong = true, onClick = slate.bridge::wakeThePc)
            TextButton("Try again", Modifier.weight(1f), "refresh", onClick = slate.link::retry)
        }
    }
}

@Composable
private fun Call(colour: Boolean) {
    val sheets = LocalSheets.current
    val state = lastly(discordState()?.takeIf { it.call != null }) ?: return
    val call = state.call ?: return
    Part(DiscordSheet(true, colour)) {
        One(WINDOW) {
            Told(call.name, listOfNotNull(call.server ?: call.place, "sharing your screen".takeIf { state.sharing }).joinToString(", ").ifEmpty { "Discord" }, Modifier.weight(1f))
            Box(Modifier.width(if (state.canShare) 204.dp else 156.dp)) { CallControls(state, false) }
        }
        LazyVerticalGrid(GridCells.Fixed(2), Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(call.people, { it.id }) { person -> PersonRow(person, true, colour) { sheets.open(if (person.me) DiscordSheet(true, colour) else PersonSheet(person.id, person.name, true, colour)) } }
        }
    }
}

@Composable
private fun Listening(board: Board) {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    pcData(topics.privacy)
    val (mics, cameras) = lastly(topics.listeners(board.preferences.quietApps).takeIf { it.first.isNotEmpty() || it.second.isNotEmpty() }) ?: return
    val input = pcData(topics.sound)?.input
    Part(PrivacySheet()) {
        One {
            Glyph(if (mics.isEmpty()) "camera" else "mic", tint = LocalPalette.current.positive)
            Told((mics + cameras).distinct().joinToString(", "), listOfNotNull("microphone".takeIf { mics.isNotEmpty() }, "camera".takeIf { cameras.isNotEmpty() }).joinToString(" and ").replaceFirstChar(Char::uppercase) + " in use", Modifier.weight(1f))
            if (mics.isNotEmpty() && input != null) MicrophoneButton(input)
            if (pcData(topics.calls.going)?.any { it.sure } == true) LeaveCallButton()
        }
    }
}

@Composable
private fun Run(title: String, time: String, note: String?, buttons: @Composable () -> Unit) = One(CLOCK) {
    Box(Modifier.size(12.dp).background(LocalPalette.current.danger, CircleShape))
    Told(title, note, Modifier.weight(1f))
    Line(time, style = Type.headline)
    buttons()
}

@Composable
private fun Recordings() {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val capture = pcData(topics.capture)?.takeIf { it.recording }
    val obs = pcData(topics.studio.obs)?.takeIf { it.connected && (it.record.on || it.stream.on) }
    val (own, studio) = lastly((capture to obs).takeIf { capture != null || obs != null }) ?: return
    rememberTick(1_000)
    val now = slate.link.pcNow()
    Part(if (studio == null) null else ObsSheet()) {
        if (own != null) Run("Recording", span(own.since?.let { now - it } ?: 0), if (own.by == "gamebar") "Game Bar" else "NVIDIA app") {
            TextButton("Stop") { slate.act("capture.record") }
        }
        if (studio?.record?.on == true) Run(if (studio.record.paused) "Recording paused" else "Recording", studio.record.time(now), listOfNotNull("OBS", studio.program).joinToString(", ")) {
            GlyphButton(if (studio.record.paused) "play" else "pause", if (studio.record.paused) "Resume recording" else "Pause recording") { slate.act("obs.pause") }
            TextButton("Stop") { slate.act("obs.record") }
        }
        if (studio?.stream?.on == true) Run("Live", studio.stream.time(now), listOfNotNull("OBS", studio.program).joinToString(", ")) {
            HoldButton("Hold to stop") { slate.act("obs.stream") { put("value", false) } }
        }
    }
}

@Composable
private fun Playing() {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val palette = LocalPalette.current
    val games = pcData(topics.games)
    val running = lastly(games?.running?.takeIf { it.name.isNotEmpty() }) ?: return
    val known = games?.games?.firstOrNull { it.id == running.id }
    val capture = pcData(topics.capture)?.takeIf { it.running }
    val stats = pcData(topics.stats)
    rememberTick(30_000)
    Part(if (known == null) GamesSheet("recent", "all") else GameSheet(known.id, known.name)) {
        One(88) {
            if (known != null) Cover(known, Modifier.size(56.dp, 80.dp))
            else Box(Modifier.size(56.dp).clip(ControlShape).background(palette.raised), Alignment.Center) { Glyph("game", size = 28.dp) }
            BoxWithConstraints(Modifier.weight(1f)) {
                val roomy = maxWidth > 170.dp
                Column {
                    Line(running.name, style = Type.headline)
                    running.since?.let { Line((if (roomy) "Playing for " else "") + playedFor(slate.link.pcNow() - it), style = Type.small, color = palette.muted) }
                    listOf(Reading.GPU, Reading.CPU).take(if (roomy) 2 else 1).mapNotNull { reading -> stats?.shown(reading)?.let { "${reading.title} ${it.value}% ${it.corner}".trim() } }.takeIf { it.isNotEmpty() }
                        ?.let { Line(it.joinToString("   "), style = Type.small, color = palette.muted) }
                }
            }
            if (capture != null) Row {
                if (capture.replay) GlyphButton("download", "Save the last ${capture.seconds} seconds") { slate.act("capture.clip") }
                GlyphButton("image", "Screenshot") { slate.act("capture.screenshot") }
                if (!capture.recording) GlyphButton("record", "Record") { slate.act("capture.record") }
            }
        }
    }
}

@Composable
private fun OnTheCouch() {
    val slate = LocalSlate.current
    val film = lastly(pcData(slate.link.topics.film)?.takeIf { it.full }) ?: return
    Part {
        One(CLOCK, onClick = { slate.couch.update { it.turned(true) } }) {
            Glyph("couch")
            Told("Couch remote", "${film.app} is in full screen", Modifier.weight(1f))
            Glyph("maximise", tint = LocalPalette.current.muted, size = 20.dp)
        }
    }
}

@Composable
private fun Song(room: Int, colour: Boolean) {
    val topics = LocalSlate.current.link.topics
    val media = lastly(pcData(topics.media)?.takeIf { it.title.isNotEmpty() }) ?: return
    val spotify = pcData(topics.spotify)?.takeIf { media.app == "Spotify" }
    val whole = media.duration > 0 && room >= PAD + WHOLE_SONG
    val sheets = LocalSheets.current
    Part(NowPlayingSheet(colour)) {
        One(if (whole) WHOLE_SONG else SONG) {
            Cover(media.art, colour, Modifier.fillMaxHeight().padding(vertical = 4.dp).aspectRatio(1f, true))
            Column(Modifier.weight(1f)) {
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Line(media.title, style = Type.headline)
                        Line(media.artist.ifEmpty { media.app }, style = Type.small, color = LocalPalette.current.muted)
                    }
                    if (spotify?.reached == true) LikeButton(spotify.liked)
                    spotify?.why?.let { why -> GlyphButton("info", withoutSpotify(why)) { sheets.open(NowPlayingSheet(colour)) } }
                }
                if (whole) Position(media)
                Transport(media, false)
            }
        }
    }
}

@Composable
private fun Running() {
    val topics = LocalSlate.current.link.topics
    pcData(topics.downloads)
    val arrivals = lastly(topics.arrivals.takeIf { it.isNotEmpty() }) ?: return
    Part(DownloadsSheet()) { arrivals.take(3).forEach { key(it.id) { DownloadRow(it, Modifier.height(tall(DOWNLOAD))) } } }
}

@Composable
private fun Plugged() {
    val slate = LocalSlate.current
    pcData(slate.link.topics.plugged)
    val drives = lastly(slate.link.topics.justPlugged(rememberPcNow(60_000)).takeIf { it.isNotEmpty() }) ?: return
    Part {
        drives.take(3).forEach { drive ->
            key(drive.id) {
                One(CLOCK) {
                    Glyph("usb")
                    Told(drive.name, drive.id, Modifier.weight(1f))
                    TextButton("Eject") { slate.act("plugged.eject") { put("drive", drive.id) } }
                }
            }
        }
    }
}

@Composable
private fun Plans() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val plan = rememberPlan()
    val ends = pcData(slate.link.topics.library.sleep)?.ends
    val (off, quiet) = lastly((plan to ends).takeIf { plan != null || ends != null }) ?: return
    Part {
        if (off != null) One(CLOCK, onClick = { sheets.open(PowerSheet()) }) {
            Glyph("power", tint = LocalPalette.current.danger)
            Line("${off.words()} in ${left(off)}", Modifier.weight(1f), Type.strong)
            TextButton("Cancel") { slate.act("power.cancel") }
        }
        if (quiet != null) One(CLOCK, onClick = { sheets.open(SleepSheet()) }) {
            Glyph("moon")
            Line("The sound stops in ${span(quiet - rememberTick(1_000))}", Modifier.weight(1f), Type.strong)
            TextButton("Cancel") { slate.act("sleeptimer.cancel") }
        }
    }
}

@Composable
private fun Request(name: String) {
    val slate = LocalSlate.current
    pcData(slate.link.topics.asking)
    val notice = lastly(slate.link.topics.requests(setOf(name), 0).firstOrNull()) ?: return
    Part {
        One(CLOCK) {
            Glyph(notice.icon.ifEmpty { "sparkle" })
            Told(notice.title, notice.text, Modifier.weight(1f))
            TextButton(if (notice.buttons.isEmpty()) "Show" else "Answer") { slate.putAside.update { it - notice.name } }
        }
    }
}

private class Clock(val name: String, val time: String, val share: Float?, val going: Boolean, val reset: String?, val toggle: () -> Unit, val stop: () -> Unit)

@Composable
private fun Timers(connected: Boolean) {
    val slate = LocalSlate.current
    val kept = lastly(clocks()) ?: return
    val now = rememberPcNow(if (kept.timing) 1_000 else 60_000)
    val on = { id: String, action: String -> slate.pad(action) { put("id", id) } }
    val shown = kept.timers.filter { !it.idle }.map { timer ->
        val rest = timer.remaining(now)
        Clock(timer.name.ifEmpty { "Timer" }, span(rest + 999), rest.toFloat() / timer.millis, timer.running, "Stop the timer", { on(timer.id, if (timer.running) "timer.pause" else "timer.start") }) { on(timer.id, "timer.reset") }
    } + listOfNotNull(
        kept.pomodoro.takeIf { !it.idle }?.let { session ->
            Clock(session.title, session.reading(now), if (session.open) null else session.remaining(now).toFloat() / session.length, session.running, "End focus", { slate.pad("pomodoro.toggle") }) { slate.pad("pomodoro.reset") }
        },
        kept.stopwatch.takeIf { it.running }?.let { watch -> Clock("Stopwatch", span(watch.total(now)), null, true, null, { slate.pad("stopwatch.toggle") }) {} },
    )
    Part(TimeSheet()) {
        shown.forEach { clock ->
            One(CLOCK) {
                Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                        Line(clock.name, Modifier.weight(1f).alignByBaseline(), Type.strong)
                        Line(clock.time, Modifier.alignByBaseline(), Type.headline)
                    }
                    clock.share?.let { Bar(it, Modifier.fillMaxWidth().height(4.dp)) }
                }
                if (connected) {
                    GlyphButton(if (clock.going) "pause" else "play", if (clock.going) "Pause" else "Resume", onClick = clock.toggle)
                    clock.reset?.let { GlyphButton("close", it, onClick = clock.stop) }
                }
            }
        }
    }
}

@Composable
private fun Warnings(warnings: List<Warning>) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val shown = lastly(warnings.takeIf { it.isNotEmpty() }) ?: return
    Part {
        shown.forEach { warning ->
            val (icon, sheet) = when (warning.about) {
                About.BATTERY -> "battery" to BatteriesSheet()
                About.HEAT -> "thermometer" to ReadingSheet(if ("processor" in warning.title) Reading.CPU_TEMP else Reading.GPU_TEMP)
                About.MEMORY -> "dashboard" to ReadingSheet(Reading.RAM)
                About.DISK -> "folder" to MachineSheet()
                About.RESTART -> "refresh" to MachineSheet()
                About.OFFLINE -> "wifi" to NetworkSheet()
            }
            val calm = warning.about == About.RESTART
            One(onClick = { sheets.open(sheet) }) {
                Glyph(icon, tint = if (calm) palette.ink else palette.danger)
                Line(warning.title, Modifier.weight(1f), Type.strong)
                Line(warning.detail, style = Type.strong, color = if (calm) palette.muted else palette.danger)
            }
        }
    }
}

@Composable
private fun Upcoming(connected: Boolean) {
    val slate = LocalSlate.current
    val now = rememberNowAt(15_000)
    pcData(slate.link.topics.calendar)
    val event = lastly(slate.link.topics.ahead(now).first) ?: return
    val call = event.callLink(rememberDetails(event))
    val clock = clockFormat()
    Part(EventSheet(event)) {
        One(CLOCK) {
            Glyph("calendar", tint = event.colour?.let(::Color) ?: LocalPalette.current.ink)
            Column(Modifier.weight(1f)) {
                Line(event.title, style = Type.headline)
                Line(listOfNotNull(countdown(event, now), if (event.ends > event.starts) "${clock.format(event.starts)} to ${clock.format(event.ends)}" else clock.format(event.starts), event.location?.takeUnless { "://" in it }).joinToString(", "), style = Type.small, color = LocalPalette.current.muted)
            }
            if (call != null && connected) TextButton("Join", icon = "camera", strong = event.starts <= now.plusMinutes(10)) { slate.act("link") { put("url", JsonPrimitive(call)) } }
        }
    }
}

@Composable
private fun Mod(widget: String, board: Board) {
    val (mod, kind) = lastly(LocalSlate.current.link.topics.liveMods.firstOrNull { (mod, kind) -> "${mod.id}/${kind.id}" == widget }) ?: return
    ModWidget(board.tiles.firstOrNull { it.kind == Kind.MOD && it[MOD_WIDGET] == widget }?.copy(name = "") ?: remember(widget) { modTile(mod.id, kind) })
}

private fun rows(room: Int, row: Int) = (room - PAD - HEAD) / row

@Composable
private fun Rooms(room: Int, colour: Boolean) {
    val slate = LocalSlate.current
    discordState()
    val shown = lastly(slate.link.topics.rooms.takeIf { it.isNotEmpty() }) ?: return
    Part(DiscordSheet(true, colour)) {
        Title("Discord")
        shown.take(rows(room, CHOICE) * 2).chunked(2).forEach { pair ->
            Row(Modifier.fillMaxWidth().height(tall(CHOICE)), Arrangement.spacedBy(8.dp)) {
                pair.forEach { Choice(it.name, null, Modifier.weight(1f), it.place ?: it.server, "headphones") { slate.join(it.id) } }
                if (pair.size == 1) Box(Modifier.weight(1f))
            }
        }
    }
}

@Composable
private fun LastGames() {
    val sheets = LocalSheets.current
    val topics = LocalSlate.current.link.topics
    pcData(topics.games)
    val shown = lastly(topics.playedGames.takeIf { it.isNotEmpty() }) ?: return
    Part(GamesSheet("recent", "all")) {
        Title("Games")
        BoxWithConstraints(Modifier.fillMaxSize().padding(bottom = 8.dp)) {
            val gap = 8.dp
            val fitting = ((maxWidth + gap) / (maxHeight * 2 / 3 + gap)).roundToInt().coerceAtLeast(1)
            val across = if (shown.size == fitting - 1) shown.size else fitting
            val width = (maxWidth - gap * (across - 1)) / across
            Row(Modifier.fillMaxSize(), Arrangement.spacedBy(gap)) {
                shown.take(across).forEach { game -> Cover(game, Modifier.width(width).fillMaxHeight()) { sheets.open(GameSheet(game.id, game.name)) } }
            }
        }
    }
}

@Composable
private fun Windows(room: Int) {
    val slate = LocalSlate.current
    val state = lastly(pcData(slate.link.topics.openWindows)?.takeIf { it.windows.isNotEmpty() }) ?: return
    Part(WindowsSheet()) {
        Title("Open windows", "${state.windows.size}")
        state.windows.take(rows(room, WINDOW)).forEach { window ->
            key(window.id) { WindowRow(window, window.about(state.monitors), { slate.act("window.front") { put("window", window.id) } }) }
        }
    }
}

@Composable
private fun Later(room: Int) {
    val now = rememberNowAt(60_000)
    val topics = LocalSlate.current.link.topics
    pcData(topics.calendar)
    val shown = lastly(topics.ahead(now).second.takeIf { it.isNotEmpty() }) ?: return
    Part(MonthSheet()) {
        Title("Later")
        shown.take(rows(room, ROW)).forEach { LaterRow(it, now) }
    }
}

@Composable
private fun LaterRow(event: Event, now: ZonedDateTime) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    One(onClick = { sheets.open(EventSheet(event)) }) {
        Box(Modifier.size(22.dp), Alignment.Center) { Box(Modifier.size(8.dp).background(event.colour?.let(::Color) ?: palette.muted, CircleShape)) }
        Told(event.title, listOfNotNull("Tomorrow".takeIf { event.starts.toLocalDate() > now.toLocalDate() }, event.detail).joinToString(", "), Modifier.weight(1f))
        Line(if (event.allDay) "All day" else clockFormat().format(event.starts), style = Type.small, color = palette.muted)
    }
}

@Composable
private fun Readings(room: Int) {
    val stats = lastly(pcData(LocalSlate.current.link.topics.stats)) ?: return
    val network = LocalUnits.current.network
    val shown = listOf(Reading.CPU, Reading.GPU, Reading.RAM, Reading.NETWORK).mapNotNull { reading -> stats.shown(reading, network)?.let { reading to it } }
    val drawn = room >= PAD + GRAPHS
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    Part {
        shown.chunked(if (drawn) 2 else 4).forEach { row ->
            Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(20.dp)) {
                row.forEach { (reading, now) ->
                    Column(
                        Modifier.weight(1f).fillMaxHeight().clip(ControlShape).clickable(onClickLabel = reading.title, onClick = rememberPress { sheets.open(ReadingSheet(reading)) }).padding(vertical = 6.dp),
                        Arrangement.spacedBy(if (drawn) 6.dp else 2.dp),
                    ) {
                        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp)) {
                            Line(reading.title, Modifier.weight(1f).alignByBaseline(), Type.small, palette.muted)
                            if (drawn && now.corner.isNotEmpty()) Line(now.corner, Modifier.alignByBaseline(), Type.small, palette.muted)
                            if (drawn) Line(now.text, Modifier.alignByBaseline(), Type.strong)
                        }
                        if (drawn) Sparkline(reading, palette.accent, Modifier.weight(1f).fillMaxWidth())
                        else Line(now.text, style = Type.strong)
                        if (!drawn && now.top != null) Bar(now.share, Modifier.fillMaxWidth().height(3.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun Hours() {
    val topics = LocalSlate.current.link.topics
    pcData(topics.weather)
    val hours = lastly(topics.hoursAhead(rememberNowAt(60_000)).takeIf { it.isNotEmpty() }) ?: return
    Part(WeatherSheet()) {
        BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) { Hourly(hours.take((maxWidth / 58.dp).toInt())) }
    }
}

@Composable
private fun Batteries(room: Int, power: Power, low: Int) {
    val palette = LocalPalette.current
    val all = allBatteries(pcData(LocalSlate.current.link.topics.batteries), power).take(rows(room, BATTERY) * 2)
    Part(BatteriesSheet()) {
        Title("Batteries")
        all.chunked(2).forEach { pair ->
            Row(Modifier.fillMaxWidth().height(tall(BATTERY)), Arrangement.spacedBy(24.dp), Alignment.CenterVertically) {
                pair.forEach { battery ->
                    val tint = if (battery.isLow(low)) palette.danger else if (battery.away) palette.muted else palette.ink
                    Row(Modifier.weight(1f), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                        Glyph(battery.glyph, tint = tint, size = 20.dp)
                        Line(battery.title, Modifier.weight(1f), Type.label, if (battery.away) palette.muted else palette.ink)
                        if (battery.charging == true) Glyph("bolt", tint = palette.muted, size = 14.dp, description = "Charging")
                        Line("${battery.level}%", style = Type.strong, color = tint)
                    }
                }
                if (pair.size == 1) Box(Modifier.weight(1f))
            }
        }
    }
}
