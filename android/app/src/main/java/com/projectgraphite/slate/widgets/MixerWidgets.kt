package com.projectgraphite.slate.widgets

import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.gestures.stopScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.rememberCoroutineScope
import com.projectgraphite.slate.ui.LocalSettle
import com.projectgraphite.slate.ui.Mend
import com.projectgraphite.slate.ui.touches
import com.projectgraphite.slate.ui.expecting
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.APP_ORDER
import com.projectgraphite.slate.board.CHANNEL_APPS
import com.projectgraphite.slate.board.CHAT_MIX
import com.projectgraphite.slate.board.COMPACT
import com.projectgraphite.slate.board.METERS
import com.projectgraphite.slate.board.MICROPHONE
import com.projectgraphite.slate.board.ONE_APP
import com.projectgraphite.slate.board.PRESET_NAMES
import com.projectgraphite.slate.board.SONAR_CHANNELS
import com.projectgraphite.slate.board.SYSTEM_SOUNDS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.Peaks
import com.projectgraphite.slate.link.Sonar
import com.projectgraphite.slate.link.SonarApp
import com.projectgraphite.slate.link.SonarChannel
import com.projectgraphite.slate.link.SoundApp
import com.projectgraphite.slate.link.SoundDevice
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.AppSheet
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ChannelSheet
import com.projectgraphite.slate.ui.ChatMixSlide
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.DeviceSheet
import com.projectgraphite.slate.ui.Fader
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Heading
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.MixerSheet
import com.projectgraphite.slate.ui.MuteButton
import com.projectgraphite.slate.ui.SonarSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberPulse
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

private const val HIDDEN = "hidden"

val Tile.hiddenApps get() = options[HIDDEN].orEmpty().split('\n').filter(String::isNotEmpty).toSet()

fun Tile.hiding(apps: Set<String>) = copy(options = options + (HIDDEN to apps.joinToString("\n")))

fun channelIcon(id: String) = when (id) {
    "game" -> "game"
    "chat" -> "message"
    "media" -> "music"
    "aux" -> "sparkle"
    "mic" -> "mic"
    else -> "speaker"
}

fun refusal(channel: SonarChannel) =
    if (channel.off) "${channel.name} is off. Turn it on in the channel settings" else "Apps cannot be moved to ${channel.name}"

fun outputName(device: String?): String {
    val channel = device?.substringAfter("SteelSeries Sonar - ", "")?.substringBefore(" (").orEmpty()
    return if (channel.isEmpty()) "Volume" else "Sonar ${if (channel == "Gaming") "Game" else channel}"
}

class AppRow {
    private val places = mutableListOf<String>()
    private var shown = emptyList<String>()
    var quiet = 0
        private set

    fun show(apps: List<SoundApp>, heard: Map<String, Float>, touched: Boolean): List<SoundApp> {
        if (!touched) {
            val recent = apps.filter(SoundApp::recent).map(SoundApp::name)
            places += (recent - places.toSet()).sortedBy(String::lowercase)
            shown = recent.sortedWith(compareByDescending<String> { (heard[it] ?: 0f).roundToInt() / 10 }.thenBy(places::indexOf))
            quiet = apps.size - recent.size
        }
        val known = apps.associateBy(SoundApp::name)
        return shown.mapNotNull(known::get)
    }
}

private class Strip(
    val key: String,
    val name: String,
    val volume: Int,
    val muted: Boolean,
    val detail: String? = null,
    val microphone: Boolean = false,
    val enabled: Boolean = true,
    val peak: () -> Int?,
    val onOpen: () -> Unit,
    val onMute: suspend (Boolean) -> Boolean,
    val onVolume: (Int) -> Unit,
    val icon: @Composable () -> Unit,
)

@Composable
private fun FaderColumn(strip: Strip, plain: Boolean, modifier: Modifier, below: @Composable ColumnScope.() -> Unit = {}) {
    val (muted, expect) = expecting(strip.muted, strip.key)
    val pulse = rememberPulse(strip.peak)
    val calm by animateFloatAsState(if (muted) 1f else 0f, tween(150))
    Column(modifier.fillMaxHeight(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Column(
            Modifier.fillMaxWidth().clip(ControlShape).clickable(onClickLabel = "Open ${strip.name}", onClick = strip.onOpen).padding(vertical = 4.dp),
            Arrangement.spacedBy(4.dp),
            Alignment.CenterHorizontally,
        ) {
            if (!plain) Box(Modifier.size(36.dp).graphicsLayer { alpha = (0.5f + 0.5f * pulse.life.value) * (1 - 0.5f * calm) }, Alignment.Center) { strip.icon() }
            Line(strip.name, style = Type.label)
        }
        Fader(strip.volume, muted, strip.name, pulse, Modifier.weight(1f), strip.enabled, strip.onVolume)
        MuteButton(strip.name, muted, strip.microphone, strip.enabled) { expect(!muted) { strip.onMute(!muted) } }
        if (strip.detail != null) Line(strip.detail, style = Type.small, color = LocalPalette.current.muted)
        below()
    }
}

@Composable
private fun settling(scroll: ScrollableState): () -> Unit {
    val scope = rememberCoroutineScope()
    val whole = LocalSettle.current
    return {
        whole()
        scope.launch { scroll.stopScroll(MutatePriority.PreventUserInput) }
    }
}

private fun columnWidth(total: Dp, count: Int, compact: Boolean): Dp {
    val room = (total / if (compact) 60.dp else 92.dp).toInt().coerceAtLeast(1)
    return (total + 8.dp) / (if (count > room) room - 0.5f else count.toFloat()) - 8.dp
}

@Composable
private fun loudness(wanted: Boolean, peaks: State<Peaks?>, touched: State<Boolean>): Map<String, Float> {
    var heard by remember { mutableStateOf(emptyMap<String, Float>()) }
    LaunchedEffect(wanted) {
        heard = emptyMap()
        while (wanted) {
            delay(1_500)
            if (touched.value) continue
            val now = peaks.value?.apps.orEmpty()
            heard = (heard.keys + now.keys).associateWith { maxOf((heard[it] ?: 0f) * 0.7f, now[it]?.toFloat() ?: 0f) }
        }
    }
    return heard
}

@Composable
fun MixerWidget(colour: Boolean) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val tile = LocalTile.current ?: return
    val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
    val peaks = slate.link.topics.peaks.value.collectAsStateWithLifecycle()
    val touched = remember { mutableStateOf(false) }
    val lately by produceState(false, touched.value) {
        if (!touched.value) delay(2_000)
        value = touched.value
    }
    val held = rememberUpdatedState(touched.value || lately)
    val loud = tile[APP_ORDER] == "loud"
    val heard = loudness(loud, peaks, held)
    val meters = tile.shows(METERS)
    val known = sound ?: return Card { Hint("Waiting for the PC") }
    val sides = listOfNotNull(known.output?.let { "output" to it }, known.input?.takeIf { tile.shows(MICROPHONE) }?.let { "input" to it }).map { (side, level) ->
        val output = side == "output"
        Strip(
            key = "side $side ${level.id}",
            name = if (output) outputName(level.devices.firstOrNull { it.id == level.id }?.name) else "Microphone",
            volume = level.volume,
            muted = level.muted,
            microphone = !output,
            peak = { if (meters) peaks.value?.on(side) else null },
            onOpen = { sheets.open(DeviceSheet(side)) },
            onMute = { muted -> slate.perform("audio.mute") { put("side", side); put("id", level.id); put("on", muted) } },
            onVolume = { slate.act("audio.volume") { put("side", side); put("id", level.id); put("value", it) } },
        ) { Glyph(if (output) "speaker" else "mic") }
    }
    val only = tile[ONE_APP].trim()
    val row = remember { AppRow() }
    val wanted = remember(known.apps, tile.options) {
        val hidden = tile.hiddenApps
        known.apps.filter { if (only.isEmpty()) it.name !in hidden && (tile.shows(SYSTEM_SOUNDS) || it.name != "System sounds") else it.name.equals(only, ignoreCase = true) }
    }
    val listed = remember(wanted, heard, held.value) { if (only.isEmpty()) row.show(wanted, heard, held.value) else wanted }
    val quiet = if (only.isEmpty()) row.quiet else 0
    val apps = listed.map { app ->
        Strip(
            key = app.name,
            name = app.name,
            volume = app.volume,
            muted = app.muted,
            detail = "Only this".takeIf { known.solo == app.name },
            peak = { if (meters) peaks.value?.of(app.name) else null },
            onOpen = { sheets.open(AppSheet(app.name, tile.id)) },
            onMute = { muted -> slate.perform("audio.mute") { put("app", app.name); put("on", muted) } },
            onVolume = { slate.act("audio.volume") { put("app", app.name); put("value", it) } },
        ) {
            if (app.icon) ProgramIcon(app.name, colour) else Glyph("bell")
        }
    }
    val strips = if (only.isEmpty()) sides + apps else apps
    val compact = tile.shows(COMPACT)
    Card(detail = MixerSheet(tile.id)) {
        if (strips.isEmpty()) return@Card Hint(if (only.isEmpty()) "The PC has no sound device" else "$only is not playing sound")
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val width = columnWidth(maxWidth - if (quiet > 0) 56.dp else 0.dp, strips.size, compact)
            val plain = compact || maxHeight < 300.dp
            val scroll = rememberLazyListState()
            val settle = settling(scroll)
            DisposableEffect(strips.map(Strip::key)) {
                if (loud || scroll.firstVisibleItemIndex == 0) scroll.requestScrollToItem(scroll.firstVisibleItemIndex, scroll.firstVisibleItemScrollOffset)
                onDispose {}
            }
            Row(
                Modifier.fillMaxSize().touches(touched),
                Arrangement.spacedBy(8.dp),
            ) {
                key(strips.first().key) { FaderColumn(strips.first(), plain, Modifier.width(width)) }
                LazyRow(Modifier.weight(1f).fillMaxHeight(), scroll, horizontalArrangement = Arrangement.spacedBy(8.dp), flingBehavior = rememberSnapFlingBehavior(scroll, SnapPosition.Start)) {
                    items(strips.drop(1), Strip::key) {
                        CompositionLocalProvider(LocalSettle provides settle) { FaderColumn(it, plain, Modifier.width(width).animateItem()) }
                    }
                    if (quiet > 0) item("quiet") {
                        Box(Modifier.width(48.dp).fillMaxHeight().clip(ControlShape).clickable(onClickLabel = "All apps") { sheets.open(MixerSheet(tile.id)) }.animateItem(), Alignment.Center) {
                            Line("+$quiet", style = Type.strong, color = LocalPalette.current.muted)
                        }
                    }
                }
            }
        }
    }
}

private class AppDrag {
    var app by mutableStateOf<String?>(null)
    var from = ""
    var at by mutableStateOf(Offset.Zero)
    val columns = mutableStateMapOf<String, Rect>()

    fun over() = columns.entries.firstOrNull { at.x >= it.value.left && at.x < it.value.right }?.key
}

@Composable
fun ProgramIcon(name: String, colour: Boolean, size: Dp = 28.dp) = AppIcon("program", name, Modifier.size(size), colour)

@Composable
private fun AppChip(app: SonarApp, channel: String, colour: Boolean, drag: AppDrag, onTap: () -> Unit, onDrop: () -> Unit) {
    var origin by remember { mutableStateOf(Offset.Zero) }
    val drop by rememberUpdatedState(onDrop)
    DisposableEffect(app.name) { onDispose { if (drag.app == app.name && drag.from == channel) drag.app = null } }
    Box(
        Modifier.size(48.dp).onGloballyPositioned { origin = it.positionInRoot() }.clip(ControlShape)
            .clickable(onClickLabel = "Open ${app.name}", onClick = onTap)
            .pointerInput(app.name, channel) {
                detectDragGestures(
                    onDragStart = {
                        drag.from = channel
                        drag.at = origin + it
                        drag.app = app.name
                    },
                    onDragEnd = {
                        drop()
                        drag.app = null
                    },
                    onDragCancel = { drag.app = null },
                ) { change, amount ->
                    change.consume()
                    drag.at += amount
                }
            }
            .alpha(if (drag.app == app.name) 0.25f else if (app.active) 1f else 0.55f),
        Alignment.Center,
    ) { ProgramIcon(app.name, colour) }
}

@Composable
private fun ChannelApps(channel: SonarChannel, rows: Int, width: Dp, colour: Boolean, drag: AppDrag, onDrop: () -> Unit) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val open = { sheets.open(ChannelSheet(channel.id, channel.name)) }
    Column(Modifier.fillMaxWidth().height(48.dp * rows), Arrangement.Top, Alignment.CenterHorizontally) {
        if (!channel.takesApps) {
            val why = when (channel.id) {
                "master" -> "All apps"
                "mic" -> "Your voice"
                else -> "Turned off"
            }
            Box(Modifier.fillMaxWidth().height(48.dp).clip(ControlShape).clickable(onClick = open), Alignment.Center) {
                Line(why, style = Type.small, color = palette.muted)
            }
        } else {
            val across = (width / 48.dp).toInt().coerceAtLeast(1)
            val room = across * rows
            val all: List<SonarApp?> = channel.apps
            val more = if (all.size > room) all.size - room + 1 else 0
            (if (more > 0) all.take(room - 1) + listOf<SonarApp?>(null) else all)
                .chunked(across)
                .forEach { line ->
                    Row {
                        line.forEach { app ->
                            if (app == null) Box(Modifier.size(48.dp).clip(ControlShape).clickable(onClickLabel = "All apps on ${channel.name}", onClick = open), Alignment.Center) {
                                Line("+$more", style = Type.strong, color = palette.muted)
                            } else AppChip(app, channel.id, colour, drag, { sheets.open(AppSheet(app.name)) }, onDrop)
                        }
                    }
                }
        }
    }
}

@Composable
fun SonarWidget(colour: Boolean) {
    val slate = LocalSlate.current
    val tile = LocalTile.current ?: return
    val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
    val known = sonar
    Card(detail = SonarSheet()) {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Mend(known.why, known.fix)
        val channels = known.channels.filter { channel -> SONAR_CHANNELS[channel.id]?.let(tile::shows) != false }
        if (channels.isEmpty()) return@Card Hint("All channels are hidden")
        SonarBoard(known, channels, tile, colour)
    }
}

@Composable
private fun SonarBoard(known: Sonar, channels: List<SonarChannel>, tile: Tile, colour: Boolean) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
    val peaks by slate.link.topics.peaks.value.collectAsStateWithLifecycle()
    val meters = tile.shows(METERS)
    val drag = remember { AppDrag() }
    var origin by remember { mutableStateOf(Offset.Zero) }
    var row by remember { mutableStateOf(Rect.Zero) }
    val scroll = rememberScrollState()
    val latest by rememberUpdatedState(known)
    val compact = tile.shows(COMPACT)
    val places = remember(known.channels) { known.channels.flatMap { channel -> channel.apps.map { it.name to channel.id } }.toMap() }
    val (placed, expect) = expecting(places)
    val placing by rememberUpdatedState(expect)
    val current by rememberUpdatedState(placed)
    val drop = {
        val app = drag.app
        val target = latest.channels.firstOrNull { it.id == drag.over() }
        if (app != null && target != null && target.id != drag.from) {
            if (target.takesApps) placing(current + (app to target.id)) { slate.perform("sonar.move") { put("id", app); put("channel", target.id) } }
            else slate.notify(refusal(target))
        }
    }
    val edge = with(LocalDensity.current) { 40.dp.toPx() }
    LaunchedEffect(drag.app != null) {
        while (drag.app != null) {
            withFrameNanos {}
            if (drag.at.x > row.right - edge) scroll.scrollBy(edge / 4) else if (drag.at.x < row.left + edge) scroll.scrollBy(-edge / 4)
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInRoot() }) {
        val width = columnWidth(maxWidth, channels.size, compact)
        val mixing = tile.shows(CHAT_MIX) && known.mix.enabled && maxHeight > 420.dp
        val rows = if (!tile.shows(CHANNEL_APPS) || maxHeight < 280.dp) 0 else if (maxHeight < 400.dp) 1 else if (maxHeight < 500.dp) 2 else 3
        val plain = compact || maxHeight < 360.dp
        val column: @Composable (SonarChannel) -> Unit = { channel ->
            DisposableEffect(channel.id) { onDispose { drag.columns.remove(channel.id) } }
            val over = drag.app != null && drag.over() == channel.id && channel.takesApps && drag.from != channel.id
            val strip = Strip(
                key = channel.id,
                name = channel.name,
                volume = channel.volume.roundToInt(),
                muted = channel.muted,
                detail = if (!tile.shows(PRESET_NAMES) || compact) null else if (known.solo == channel.id) "Only this" else if (channel.off && rows == 0) "Turned off" else channel.preset.orEmpty(),
                microphone = channel.id == "mic",
                enabled = !channel.off,
                peak = { if (meters) peaks?.through(channel, known.channels, sound?.apps.orEmpty()) else null },
                onOpen = { sheets.open(ChannelSheet(channel.id, channel.name)) },
                onMute = { muted -> slate.perform("sonar.mute") { put("channel", channel.id); put("on", muted) } },
                onVolume = { slate.act("sonar.volume") { put("channel", channel.id); put("value", it) } },
            ) { Glyph(channelIcon(channel.id)) }
            FaderColumn(
                strip,
                plain,
                Modifier.width(width).onGloballyPositioned { drag.columns[channel.id] = it.boundsInRoot() }
                    .clip(ControlShape)
                    .then(if (over) Modifier.background(palette.raised).border(2.dp, palette.accent, ControlShape) else Modifier),
            ) {
                if (rows > 0) {
                    val shown = if (placed == places) channel else channel.copy(apps = known.channels.flatMap { it.apps }.filter { placed[it.name] == channel.id })
                    ChannelApps(shown, rows, width, colour, drag, drop)
                }
            }
        }
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                key(channels.first().id) { column(channels.first()) }
                Row(
                    Modifier.weight(1f).fillMaxHeight().onGloballyPositioned { row = it.boundsInRoot() }.horizontalScroll(scroll),
                    Arrangement.spacedBy(8.dp),
                ) { CompositionLocalProvider(LocalSettle provides settling(scroll)) { channels.drop(1).forEach { key(it.id) { column(it) } } } }
            }
            if (mixing) ChatMixSlide(known.mix.balance)
        }
        drag.app?.let { app ->
            val half = with(LocalDensity.current) { 28.dp.toPx() }
            Box(
                Modifier.offset { IntOffset((drag.at.x - origin.x - half).roundToInt(), (drag.at.y - origin.y - half * 2).roundToInt()) }
                    .size(56.dp).shadow(12.dp, ControlShape).background(palette.raised),
                Alignment.Center,
            ) { ProgramIcon(app, colour) }
        }
    }
}

@Composable
fun RoutingWidget() {
    val slate = LocalSlate.current
    val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
    val known = sonar
    Card(detail = SonarSheet()) {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (!known.running) return@Card Mend(known.why, known.fix)
        val (output, sending) = expecting(known.routes["game"].orEmpty())
        val (input, listening) = expecting(known.routes["mic"].orEmpty())
        val mic = known.channels.firstOrNull { it.id == "mic" }
        val (chosen, choosing) = expecting(mic?.presetId.orEmpty())
        val route: suspend (String, String) -> Boolean = { channel, id -> slate.perform("sonar.route") { put("channel", channel); put("id", id) } }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            Line("Output", style = Type.label, color = LocalPalette.current.muted)
            DeviceChoices(known.outputs.filter { !it.excluded || it.id == output }, output) { id -> sending(id) { route("output", id) } }
            Heading("Microphone")
            DeviceChoices(known.inputs.filter { !it.excluded || it.id == input }, input) { id -> listening(id) { route("mic", id) } }
            if (mic != null && mic.presets.isNotEmpty()) {
                Heading("Voice preset")
                mic.presets.forEach { preset ->
                    Choice(preset.name, preset.id == chosen, Modifier.fillMaxWidth()) { choosing(preset.id) { slate.perform("sonar.preset") { put("id", preset.id) } } }
                }
            }
        }
    }
}

@Composable
fun DeviceChoices(devices: List<SoundDevice>, current: String?, onChoose: (String) -> Unit) {
    val (excluded, offered) = devices.partition { it.excluded && it.id != current }
    offered.forEach { Choice(it.name, it.id == current, Modifier.fillMaxWidth()) { onChoose(it.id) } }
    if (excluded.isNotEmpty()) Heading("Excluded in Sonar")
    excluded.forEach { Choice(it.name, null, Modifier.fillMaxWidth()) { onChoose(it.id) } }
}
