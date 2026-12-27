package com.projectgraphite.slate.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.PAD_SPEED
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Theme
import com.projectgraphite.slate.link.Film
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.widgets.CouchPad
import com.projectgraphite.slate.widgets.CouchTool
import com.projectgraphite.slate.widgets.FilmKeys
import com.projectgraphite.slate.widgets.Loudness
import com.projectgraphite.slate.widgets.Reached
import com.projectgraphite.slate.widgets.headline
import com.projectgraphite.slate.widgets.rememberMonitorLevel
import com.projectgraphite.slate.widgets.span
import kotlinx.coroutines.flow.update
import kotlinx.serialization.json.put

private val BESIDE = 640.dp
private val CONTROLS = 380.dp

@Composable
fun CouchPage(preferences: Preferences) = Looked(preferences.copy(theme = Theme.DARK, black = true)) {
    Watching(1_000) { listOf(film, sound, sonar, library.sleep) }
    Watching(5_000) { listOf(monitors) }
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val soft = remember(palette) { palette.copy(ink = lerp(palette.ink, Color.Black, 0.18f), accent = lerp(palette.accent, Color.Black, 0.18f)) }
    BackHandler { slate.couch.update { it.turned(false) } }
    CompositionLocalProvider(LocalPalette provides soft, LocalContentColor provides soft.ink) {
        BoxWithConstraints(Modifier.fillMaxSize().background(soft.background).pointerInput(Unit) {}.padding(14.dp)) {
            val film = pcData(slate.link.topics.film)
            val roomy = maxHeight >= 460.dp
            if (maxWidth < maxHeight || maxWidth < BESIDE) Column(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp)) {
                CouchHead(film)
                if (roomy) OpensItself(preferences)
                CouchPad(Modifier.weight(1f).fillMaxWidth())
                CouchControls(film, 56.dp, 84.dp)
            } else Row(Modifier.fillMaxSize(), Arrangement.spacedBy(20.dp)) {
                val controls = @Composable {
                    Column(Modifier.width(CONTROLS).fillMaxHeight(), Arrangement.spacedBy(if (roomy) 16.dp else 8.dp)) {
                        CouchHead(film)
                        if (roomy) OpensItself(preferences)
                        Spacer(Modifier.weight(1f))
                        if (roomy) CouchControls(film, 72.dp, minOf(this@BoxWithConstraints.maxHeight - 360.dp, 200.dp)) else CouchControls(film, 56.dp, 84.dp)
                    }
                }
                if (preferences.couchLeft) controls()
                CouchPad(Modifier.weight(1f).fillMaxHeight())
                if (!preferences.couchLeft) controls()
            }
        }
    }
}

@Composable
private fun CouchHead(film: Film?) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    Row(Modifier.fillMaxWidth().height(48.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 8.dp)) {
            Line(film.headline, style = Type.headline)
            if (film != null && film.title.isNotEmpty()) Line(film.app, style = Type.small, color = LocalPalette.current.muted)
        }
        if (film?.full == true && film.lacks.isNotEmpty()) GlyphButton("info", film.missing) { sheets.open(CouchSheet()) }
        GlyphButton("settings", "Options") { sheets.open(CouchSheet()) }
        GlyphButton("close", "Close the couch remote") { slate.couch.update { it.turned(false) } }
    }
}

private val Film.missing get() = "Slate knows no key for ${lacks.joinToString(" or ")} in $app"

@Composable
private fun OpensItself(preferences: Preferences) {
    val slate = LocalSlate.current
    SwitchRow("Opens by itself", "On this device, when a film fills the PC's screen", preferences.couchOpens, Modifier.fillMaxWidth()) { on ->
        slate.store.change { it.copy(preferences = it.preferences.copy(couchOpens = on)) }
    }
}

@Composable
private fun CouchControls(film: Film?, tools: Dp, keys: Dp) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val ends = pcData(slate.link.topics.library.sleep)?.ends
    val press = { what: String -> slate.act("film.press") { put("what", what) } }
    Row(Modifier.fillMaxWidth().height(tools), Arrangement.spacedBy(8.dp)) {
        if (film?.subtitles == true) CouchTool("subtitles", "Subtitles") { press("subtitles") }
        if (film?.next == true) CouchTool("next", "Next episode") { press("next") }
        CouchTool("keyboard", "Keyboard") { sheets.open(TypingSheet()) }
        CouchTool("moon", "Sleep timer", note = ends?.let { span(it - rememberTick(1_000)) }) { sheets.open(SleepSheet()) }
    }
    Reached("monitors") { Light(film) }
    Loudness()
    FilmKeys(film, Modifier.height(keys), if (keys > 96.dp) 40.dp else 32.dp)
}

@Composable
private fun Light(film: Film?) {
    val sheets = LocalSheets.current
    val screens = pcData(LocalSlate.current.link.topics.monitors)?.monitors
    val screen = screens?.run { firstOrNull { it.number == film?.screen } ?: firstOrNull { it.primary } ?: firstOrNull() }
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        GlyphButton("sun", "Every screen") { sheets.open(MonitorsSheet()) }
        val level = screen?.brightness
        if (screens == null) Slide(0, false, "Brightness", Modifier.weight(1f), enabled = false) {}
        else if (screen == null || level == null) Text("The PC cannot read the brightness of ${screen?.name?.ifEmpty { null } ?: "this screen"}", Modifier.weight(1f), LocalPalette.current.muted, Type.small, maxLines = 3)
        else key(screen.id) {
            val (busy, send) = rememberMonitorLevel(screen, "brightness")
            Slide(level, false, "Brightness of ${screen.name}", Modifier.weight(1f), busy = busy, onRelease = { send(it, false) }) { send(it, true) }
        }
    }
}

class CouchSheet : Sheet("Couch remote") {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        val film = pcData(slate.link.topics.film)
        val change = { edit: Preferences.() -> Preferences -> slate.store.change { it.copy(preferences = it.preferences.edit()) } }
        OpensItself(board.preferences)
        Heading("Pointer speed")
        Options(PAD_SPEED.choices.map { it.first.toInt() }.sorted(), board.preferences.couchSpeed, { speed -> PAD_SPEED.choices.first { it.first == "$speed" }.second }) { change { copy(couchSpeed = it) } }
        Heading("Held sideways, the keys are")
        Options(listOf(true, false), board.preferences.couchLeft, { if (it) "On the left" else "On the right" }) { change { copy(couchLeft = it) } }
        if (film?.full == true && film.lacks.isNotEmpty()) Text(film.missing, Modifier.padding(top = 12.dp), LocalPalette.current.muted, Type.small)
    }
}
