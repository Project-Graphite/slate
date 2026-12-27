package com.projectgraphite.slate.ui

import android.os.SystemClock
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.GameView
import com.projectgraphite.slate.board.HOT_CPU
import com.projectgraphite.slate.board.HOT_GPU
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.board.now
import com.projectgraphite.slate.board.recordingKeys
import com.projectgraphite.slate.board.sameNameAs
import com.projectgraphite.slate.link.Discord
import com.projectgraphite.slate.link.Game
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.RunningGame
import com.projectgraphite.slate.link.SoundApp
import com.projectgraphite.slate.link.SteamFriend
import com.projectgraphite.slate.tools.CardButton
import com.projectgraphite.slate.tools.CardEvent
import com.projectgraphite.slate.tools.NoticeCard
import com.projectgraphite.slate.widgets.CallControls
import com.projectgraphite.slate.widgets.Cover
import com.projectgraphite.slate.widgets.FriendFace
import com.projectgraphite.slate.widgets.KeyButton
import com.projectgraphite.slate.widgets.KeyWords
import com.projectgraphite.slate.widgets.LeaveCallButton
import com.projectgraphite.slate.widgets.MicrophoneButton
import com.projectgraphite.slate.widgets.Shown
import com.projectgraphite.slate.widgets.TapRow
import com.projectgraphite.slate.widgets.clockFormat
import com.projectgraphite.slate.widgets.dateFormat
import com.projectgraphite.slate.widgets.playedFor
import com.projectgraphite.slate.widgets.rememberNowAt
import com.projectgraphite.slate.widgets.shown
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.serialization.json.put
import kotlin.math.abs

private const val CALM = 1_500L
private const val FADES = 240
private val WIDE = 640.dp
private val TILE = 128.dp
private val LINE = 72.dp
private val KEY = 84.dp
private val PERSON = 48.dp

@Stable
class GameStage {
    var game by mutableStateOf<RunningGame?>(null)
        private set
    var offered by mutableStateOf<RunningGame?>(null)
    var aside by mutableStateOf("")
        private set
    val view get() = if (game != null) GameView.SHOWN else if (offered != null) GameView.WAITING else GameView.NONE

    fun show(running: RunningGame?) {
        game = running
    }

    fun bring() {
        aside = ""
        game = offered
    }

    fun leave() {
        aside = game?.run ?: return
        game = null
    }
}

fun gamePageFor(running: RunningGame?, preferences: Preferences, ruled: Boolean) =
    running?.takeIf { it.name.isNotEmpty() && preferences.gamePage && it.name !in preferences.gamesWithoutPage && !ruled }

fun mayCome(untouched: Long, fingers: Boolean, dimmed: Boolean, busy: Boolean) = !fingers && !busy && (dimmed || untouched >= CALM)

@Composable
fun rememberGameStage(preferences: Preferences, state: LinkState, fingers: Fingers, dimmed: Boolean, busy: () -> Boolean): GameStage {
    val slate = LocalSlate.current
    val topics = slate.link.topics
    val stage = remember { GameStage() }
    var ruled by remember { mutableStateOf("") }
    val held by rememberUpdatedState(busy)
    pcData(topics.off)
    pcData(topics.games)
    val running = topics.now(topics.games)?.running?.takeIf { state !is LinkState.Away }
    val rules = pcData(topics.routines.rules)
    val full = pcData(topics.front)?.full == true
    val turns = running != null && (ruled == running.run || rules?.turnFor(running, full, slate::mine) == true)
    val offered = gamePageFor(running, preferences, turns)
    val wanted = offered?.takeIf { it.run != stage.aside }
    SideEffect {
        if (turns) ruled = running.run
        stage.offered = offered
    }
    LaunchedEffect(wanted, dimmed) {
        if (wanted == null) snapshotFlow { fingers.any }.first { !it }
        else if (stage.game?.run != wanted.run) while (!mayCome(SystemClock.uptimeMillis() - slate.touchedAt, fingers.any, dimmed, held())) delay(100)
        stage.show(wanted)
    }
    val plays = stage.game != null
    DisposableEffect(plays) {
        slate.playing = plays
        onDispose { slate.playing = false }
    }
    return stage
}

private fun Slate.withoutPage(name: String, title: String, change: (Preferences, Boolean) -> Preferences) {
    val turn = { on: Boolean -> store.change { it.copy(preferences = change(it.preferences, on)) } }
    if (turn(false)) cards.say(NoticeCard(title, "“Dock and pages” in the settings brings it back.", tag = "gamepage:$name", buttons = listOf(CardButton("Undo")))) { event ->
        if (event is CardEvent.Pressed) turn(true)
        true
    }
}

@Composable
fun GameBackdrop(game: RunningGame?, preferences: Preferences, seen: () -> Float) {
    val last = lastly(game) ?: return
    if (game == null && seen() == 0f) return
    val palette = LocalPalette.current
    val cover = last.id?.let { rememberIcon("game", it) }.takeIf { preferences.theme != Theme.EINK && preferences.theme != Theme.CONTRAST }
    val soft = remember(cover) { cover?.softened() }
    Box(Modifier.fillMaxSize().graphicsLayer { alpha = seen() }.background(palette.background)) {
        if (soft != null) Image(soft, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alpha = 0.34f, colorFilter = pictureFilter(preferences.colour))
    }
}

@Composable
fun GameLayer(stage: GameStage, preferences: Preferences, dock: Dp, moves: Boolean) = AnimatedContent(
    stage.game,
    Modifier.fillMaxSize(),
    contentKey = { it?.run },
    transitionSpec = { if (moves) fadeIn(tween(FADES)) togetherWith fadeOut(tween(FADES / 2)) else EnterTransition.None togetherWith ExitTransition.None },
) { game ->
    if (game == null) Box(Modifier.fillMaxSize())
    else {
        var aside by remember { mutableFloatStateOf(0f) }
        val far = with(LocalDensity.current) { 140.dp.toPx() }
        BoxWithConstraints(
            Modifier.fillMaxSize()
                .draggable(
                    rememberDraggableState { aside += it }, Orientation.Horizontal,
                    onDragStopped = { speed -> if (abs(aside) > far || abs(speed) > far * 8) stage.leave() else aside = 0f },
                )
                .graphicsLayer {
                    translationX = aside
                    alpha = 1f - (abs(aside) / size.width).coerceIn(0f, 1f)
                }
                .padding(preferences.margin.dp, preferences.margin.dp, preferences.margin.dp, dock),
        ) { GamePage(game, stage, preferences, maxWidth, maxHeight) }
    }
}

private class Block(val tall: Dp, val most: Dp = tall, val content: @Composable (Modifier) -> Unit)

@Composable
private fun GamePage(game: RunningGame, stage: GameStage, preferences: Preferences, across: Dp, high: Dp) {
    val gap = LocalGap.current
    val wide = across >= WIDE && across > high
    val blocks = rememberBlocks(game, preferences)
    val known = pcData(LocalSlate.current.link.topics.games)?.games?.firstOrNull { it.id == game.id }
    if (wide) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(gap * 2)) {
        Column(Modifier.width(across * 0.36f).fillMaxHeight()) {
            Time(minOf(high * 0.3f, across * 0.15f), "long")
            Spacer(Modifier.weight(1f))
            Played(game, known, minOf(high * 0.42f, 280.dp))
        }
        Column(Modifier.weight(1f).fillMaxHeight(), Arrangement.spacedBy(gap)) {
            Box(Modifier.fillMaxWidth().heightIn(min = PERSON), Alignment.CenterEnd) { PutAway(game, stage) }
            Blocks(blocks, high - PERSON - gap, gap, Modifier.weight(1f))
        }
    } else Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(gap)) {
        Row {
            Time(LINE, "short", Modifier.weight(1f))
            Box(Modifier.widthIn(max = 200.dp).heightIn(min = LINE), Alignment.CenterEnd) { PutAway(game, stage) }
        }
        Played(game, known, 120.dp)
        blocks.forEach { it.content(Modifier.fillMaxWidth().height(it.tall)) }
    }
}

@Composable
private fun Blocks(blocks: List<Block>, high: Dp, gap: Dp, modifier: Modifier) {
    val fits = blocks.fold(0.dp) { sum, block -> sum + block.tall + gap } - gap <= high
    Column(if (fits) modifier else modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(gap, Alignment.Bottom)) {
        blocks.forEach { block -> block.content(Modifier.fillMaxWidth().then(if (fits && block.most > block.tall) Modifier.weight(1f, false).height(block.most) else Modifier.height(block.tall))) }
    }
}

@Composable
private fun Time(tall: Dp, date: String, modifier: Modifier = Modifier) = Column(modifier) {
    val now = rememberNowAt(60_000)
    Figure(clockFormat().format(now), Modifier.fillMaxWidth().height(tall), limit = 168.dp)
    Line(dateFormat(date).format(now), color = LocalPalette.current.muted)
}

@Composable
private fun Played(game: RunningGame, known: Game?, tall: Dp) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    rememberTick(30_000)
    Row(Modifier.fillMaxWidth().height(tall), Arrangement.spacedBy(16.dp), Alignment.Bottom) {
        if (known != null) Cover(known, Modifier.fillMaxHeight().aspectRatio(2f / 3f, true)) { sheets.open(GameSheet(known.id, known.name)) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Text(game.name, color = palette.ink, style = Type.title, maxLines = 3)
            game.since?.let { Line("Playing for ${playedFor(slate.link.pcNow() - it)}", color = palette.muted) }
        }
    }
}

@Composable
private fun PutAway(game: RunningGame, stage: GameStage) {
    val slate = LocalSlate.current
    var asks by remember { mutableStateOf(false) }
    if (asks) {
        LaunchedEffect(Unit) {
            delay(8_000)
            asks = false
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton("Close for now", strong = true, onClick = stage::leave)
            TextButton("Never for this game") {
                slate.withoutPage(game.name, "No page for ${game.name} any more") { kept, on -> kept.copy(gamesWithoutPage = if (on) kept.gamesWithoutPage - game.name else kept.gamesWithoutPage - game.name + game.name) }
            }
            TextButton("Never for any game") { slate.withoutPage("", "No page for games any more") { kept, on -> kept.copy(gamePage = on) } }
        }
    } else GlyphButton("close", "Put the game page away") { asks = true }
}

@Composable
private fun rememberBlocks(game: RunningGame, preferences: Preferences): List<Block> {
    val topics = LocalSlate.current.link.topics
    pcData(topics.off)
    val stats = pcData(topics.stats)
    val heats = listOfNotNull(
        stats?.shown(Reading.GPU_TEMP)?.let { Heat("GPU", it, stats.gpu?.load?.toDouble(), HOT_GPU) },
        stats?.shown(Reading.CPU_TEMP)?.let { Heat("CPU", it, stats.cpu, HOT_CPU) },
    )
    pcData(topics.discord)
    val discord = topics.now(topics.discord)?.takeIf { it.ready && it.call != null }
    pcData(topics.privacy)
    val calls = pcData(topics.calls.going)?.filter { it.sure }.orEmpty()
    val other = calls.firstOrNull()?.takeIf { discord == null && topics.now(topics.privacy)?.mic.orEmpty().isNotEmpty() }
    val sound = pcData(topics.sound)
    val app = sound?.apps?.firstOrNull { app -> game.sounds.any { it.equals(app.name, ignoreCase = true) } || app.name.sameNameAs(game.name) }
    val capture = pcData(topics.capture)?.takeIf { it.running }
    val friends = pcData(topics.people.steam)?.friends.orEmpty().filter { it.game?.sameNameAs(game.name) == true }
    return listOfNotNull(
        Block(TILE, 220.dp) { modifier -> Heats(heats, modifier) }.takeIf { heats.isNotEmpty() },
        discord?.let { state ->
            val rows = ((state.call?.people.orEmpty().size + 1) / 2).coerceAtLeast(1)
            Block(LINE + PERSON * minOf(rows, 2), LINE + PERSON * rows) { modifier -> Talk(state, preferences, modifier) }
        },
        other?.let { call ->
            Block(LINE) { modifier ->
                Strip(modifier) {
                    Glyph("mic", tint = LocalPalette.current.positive)
                    Line(listOfNotNull(call.name, call.place).joinToString(", "), Modifier.weight(1f), Type.strong)
                    sound?.input?.let { MicrophoneButton(it) }
                    LeaveCallButton()
                }
            }
        },
        Block(LINE) { modifier -> Together(friends, modifier) }.takeIf { friends.isNotEmpty() },
        app?.let { Block(LINE) { modifier -> Loudness(it, modifier) } },
        Block(KEY) { modifier -> Captures(preferences, modifier) }.takeIf { capture != null },
    )
}

@Composable
private fun Strip(modifier: Modifier, content: @Composable RowScope.() -> Unit) =
    Row(modifier.cardSurface().padding(horizontal = 16.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically, content)

private class Heat(val name: String, val shown: Shown, val load: Double?, val hot: Int)

@Composable
private fun Heats(heats: List<Heat>, modifier: Modifier) = Row(modifier, Arrangement.spacedBy(LocalGap.current)) {
    val palette = LocalPalette.current
    heats.forEach { heat ->
        Column(Modifier.weight(1f).fillMaxHeight().cardSurface().padding(16.dp, 12.dp), Arrangement.spacedBy(6.dp)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                Line(heat.name, Modifier.weight(1f), Type.label, palette.muted)
                heat.load?.let { Line("${it.toInt()}% busy", style = Type.small, color = palette.muted) }
            }
            Figure(heat.shown.value, Modifier.weight(1f).fillMaxWidth(), heat.shown.unit, 96.dp, if (heat.shown.level >= heat.hot) palette.danger else palette.ink)
            heat.load?.let { Bar((it / 100).toFloat(), Modifier.fillMaxWidth().height(4.dp)) }
        }
    }
}

@Composable
private fun Talk(state: Discord, preferences: Preferences, modifier: Modifier) {
    val sheets = LocalSheets.current
    val call = state.call ?: return
    Column(modifier.cardSurface().padding(16.dp, 8.dp)) {
        Row(Modifier.fillMaxWidth().height(56.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Line(call.name, style = Type.strong)
                Line(call.server ?: call.place ?: "Discord", style = Type.small, color = LocalPalette.current.muted)
            }
            Box(Modifier.width(if (state.canShare) 204.dp else 156.dp)) { CallControls(state, false) }
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            call.people.chunked(2).forEach { two ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
                    two.forEach { person ->
                        key(person.id) {
                            PersonRow(person, true, preferences.colour, Modifier.weight(1f)) { sheets.open(if (person.me) DiscordSheet(true, preferences.colour) else PersonSheet(person.id, person.name, true, preferences.colour)) }
                        }
                    }
                    if (two.size == 1) Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun Together(friends: List<SteamFriend>, modifier: Modifier) = Strip(modifier) {
    val sheets = LocalSheets.current
    Line("Playing it too", style = Type.label, color = LocalPalette.current.muted)
    friends.take(3).forEach { friend ->
        key(friend.id) {
            TapRow({ sheets.open(FriendSheet(friend.id, friend.name)) }, Modifier.weight(1f)) {
                FriendFace(friend, 32.dp, true)
                Line(friend.name, Modifier.weight(1f), Type.strong)
            }
        }
    }
    if (friends.size > 3) Line("+${friends.size - 3}", style = Type.strong)
}

@Composable
private fun Loudness(app: SoundApp, modifier: Modifier) = Strip(modifier) {
    val slate = LocalSlate.current
    val (muted, expect) = expecting(app.muted)
    MuteButton("the game", muted) {
        expect(!muted) {
            slate.perform("audio.mute") {
                put("app", app.name)
                put("on", !muted)
            }
        }
    }
    Line("Game", style = Type.strong)
    Slide(app.volume, muted, "Game volume", Modifier.weight(1f), reading = Int::toString) { value ->
        slate.act("audio.volume") {
            put("app", app.name)
            put("value", value)
        }
    }
}

@Composable
private fun Captures(preferences: Preferences, modifier: Modifier) = Row(modifier, Arrangement.spacedBy(LocalGap.current)) {
    recordingKeys.filter { it.label != "Instant replay" }.forEach { key(it.label) { KeyButton(it, KeyWords.FULL, preferences.colour, 24.dp, Modifier.weight(1f).fillMaxHeight()) } }
}
