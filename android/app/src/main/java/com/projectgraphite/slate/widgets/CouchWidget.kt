package com.projectgraphite.slate.widgets

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.link.Film
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Mend
import com.projectgraphite.slate.ui.MendRow
import com.projectgraphite.slate.ui.MuteButton
import com.projectgraphite.slate.ui.Slide
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.expecting
import com.projectgraphite.slate.ui.pcData
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.switchOn
import com.projectgraphite.slate.ui.tr
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

val Film?.headline get() = if (this == null) "Nothing is playing on the PC" else title.ifEmpty { app }

@Composable
fun CouchWidget() {
    val slate = LocalSlate.current
    val film = pcData(slate.link.topics.film)
    Card(
        title = "Couch remote",
        corner = { GlyphButton("maximise", "Use the whole screen", size = 32.dp, glyph = 18.dp) { slate.couch.update { it.turned(true) } } },
        cornerStays = true,
    ) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val pad = maxHeight >= 300.dp
            val loud = maxHeight >= 124.dp
            val named = maxHeight >= 160.dp
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                if (named) Line(film.headline, style = Type.strong)
                if (pad) CouchPad(Modifier.weight(1f).fillMaxWidth())
                if (loud) Loudness()
                FilmKeys(film, if (pad) Modifier.height(72.dp) else Modifier.weight(1f))
            }
        }
    }
}

@Composable
fun CouchPad(modifier: Modifier) {
    val slate = LocalSlate.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    val state by slate.link.state.collectAsStateWithLifecycle()
    val off = pcData(slate.link.topics.off)?.behind(listOf("input"))
    Box(modifier, Alignment.Center) {
        if (off != null) return@Box Mend("${off.name} is off", switchOn(off))
        PadSurface(padSetup(board.tiles.firstOrNull { it.kind == Kind.TRACKPAD }).copy(speed = board.preferences.couchSpeed / 100f), Modifier.fillMaxSize())
        if (state is LinkState.Connected) Glyph("cursor", tint = LocalPalette.current.faint, size = 26.dp)
    }
}

@Composable
fun Reached(topic: String, content: @Composable () -> Unit) {
    val off = pcData(LocalSlate.current.link.topics.off)?.behind(listOf(topic))
    if (off == null) content() else MendRow("${off.name} is off", switchOn(off))
}

@Composable
fun Loudness() {
    val slate = LocalSlate.current
    val master = pcData(slate.link.topics.sonar)?.takeIf { it.running }?.channels?.firstOrNull { it.id == "master" }
    val output = pcData(slate.link.topics.sound)?.output
    val level = master?.volume?.roundToInt() ?: output?.volume
    val (muted, expect) = expecting(master?.muted ?: output?.muted ?: false)
    val row = @Composable {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            MuteButton("the PC", muted, enabled = level != null) {
                expect(!muted) {
                    if (master != null) slate.perform("sonar.mute") { put("channel", master.id); put("on", !muted) }
                    else slate.perform("audio.mute") { put("side", "output"); put("on", !muted) }
                }
            }
            Slide(level ?: 0, muted, "Volume of the PC", Modifier.weight(1f), enabled = level != null) { value ->
                if (master != null) slate.act("sonar.volume") { put("channel", master.id); put("value", value) }
                else slate.act("audio.volume") { put("side", "output"); put("value", value) }
            }
        }
    }
    if (level == null) Reached("audio", row) else row()
}

fun playFace(playing: Boolean?) = when (playing) {
    true -> "pause" to "Pause"
    false -> "play" to "Play"
    null -> "playPause" to "Play or pause"
}

@Composable
fun FilmKeys(film: Film?, tall: Modifier, glyph: Dp = 30.dp) = Reached("film") {
    val slate = LocalSlate.current
    val (playing, expect) = expecting(film?.playing == true, film?.app)
    val press = { what: String -> slate.act("film.press") { put("what", what) } }
    val (icon, name) = playFace(if (film != null && film.playing == null) null else playing)
    Row(tall.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
        if (film == null || film.back != null) CouchKey("rewind", "Back ${film?.back ?: 10} seconds", Modifier.weight(1f), glyph, enabled = film != null, number = film?.back) { press("back") }
        CouchKey(
            icon, name, Modifier.weight(1.6f), glyph * 1.3f, enabled = film != null,
        ) {
            if (film?.playing == null) press("play") else expect(!playing) { slate.perform("film.press") { put("what", "play") } }
        }
        if (film == null || film.forward != null) CouchKey("ahead", "Forward ${film?.forward ?: 10} seconds", Modifier.weight(1f), glyph, enabled = film != null, number = film?.forward) { press("forward") }
    }
}

@Composable
fun CouchKey(icon: String, description: String, modifier: Modifier, glyph: Dp = 24.dp, enabled: Boolean = true, number: Int? = null, note: String? = null, onPress: () -> Unit) {
    val palette = LocalPalette.current
    val ink = if (enabled) palette.ink else palette.faint
    Column(
        modifier.fillMaxHeight().clip(ControlShape).background(palette.raised)
            .clickable(enabled = enabled, role = Role.Button, onClickLabel = tr(description), onClick = rememberPress(onPress)),
        Arrangement.Center,
        Alignment.CenterHorizontally,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Glyph(icon, tint = ink, size = if (number == null) glyph else glyph * 1.35f, description = tr(description))
            if (number != null) Text("$number", Modifier.offset(y = glyph * 0.075f), color = ink, style = Type.strong.copy(fontSize = (glyph.value * 0.42f).sp, lineHeight = (glyph.value * 0.42f).sp))
        }
        if (note != null) Text(note, color = ink, style = Type.small, maxLines = 1)
    }
}

@Composable
fun RowScope.CouchTool(icon: String, description: String, note: String? = null, onPress: () -> Unit) =
    CouchKey(icon, description, Modifier.weight(1f), note = note, onPress = onPress)
