package com.projectgraphite.slate.widgets

import com.projectgraphite.slate.board.get
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.PET_AGENTS
import com.projectgraphite.slate.board.PET_CAPTION
import com.projectgraphite.slate.board.PET_COLOUR
import com.projectgraphite.slate.ui.ownColour
import androidx.compose.ui.graphics.Color
import com.projectgraphite.slate.board.PET_CHECKS
import com.projectgraphite.slate.board.PET_CPU
import com.projectgraphite.slate.board.PET_LOAD
import com.projectgraphite.slate.board.PET_MUSIC
import com.projectgraphite.slate.board.PET_QUOTA
import com.projectgraphite.slate.board.PET_SOUNDS
import com.projectgraphite.slate.tools.chirp
import com.projectgraphite.slate.board.PET_SLEEP
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.tools.Mood
import com.projectgraphite.slate.tools.PetSignals
import com.projectgraphite.slate.tools.mood
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalShown
import com.projectgraphite.slate.ui.Palette
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.rememberPress
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.io.FileNotFoundException
import kotlin.math.abs
import kotlin.math.sin

const val PET_FRAMES = "frames"

private fun frames(context: Context, folder: Uri): Map<Mood, List<ImageBitmap>> = try {
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(folder, DocumentsContract.getTreeDocumentId(folder))
    val found = mutableListOf<Pair<String, String>>()
    context.contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use {
        while (it.moveToNext()) found += it.getString(1).lowercase() to it.getString(0)
    }
    Mood.entries.associateWith { mood ->
        val wanted = Regex("${mood.name.lowercase()}([-_]?\\d+)?\\.png")
        found.filter { wanted.matches(it.first) }.sortedBy { it.first }.take(12).mapNotNull { (_, id) ->
            context.contentResolver.openInputStream(DocumentsContract.buildDocumentUriUsingTree(folder, id))?.use { decodeImage(it.readBytes()) }
        }
    }.filterValues { it.isNotEmpty() }
} catch (_: SecurityException) {
    emptyMap()
} catch (_: FileNotFoundException) {
    emptyMap()
}

@Composable
fun PetWidget(tile: Tile) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val palette = LocalPalette.current
    val shown = LocalShown.current
    val agents by slate.link.topics.agents.value.collectAsStateWithLifecycle()
    val stats by slate.link.topics.stats.value.collectAsStateWithLifecycle()
    val github by slate.link.topics.github.value.collectAsStateWithLifecycle()
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val plans by slate.link.topics.plans.value.collectAsStateWithLifecycle()
    var touches by remember { mutableIntStateOf(0) }
    var touched by remember { mutableStateOf(false) }
    var justDone by remember { mutableStateOf(false) }
    var quiet by remember { mutableStateOf(false) }
    val working = tile.shows(PET_AGENTS) && agents?.sessions?.any { it.state == "working" || it.state == "starting" } == true
    var worked by remember { mutableStateOf(false) }
    LaunchedEffect(touches) {
        if (touches == 0) return@LaunchedEffect
        touched = true
        delay(2_500)
        touched = false
    }
    LaunchedEffect(working) {
        if (working) worked = true else if (worked) {
            worked = false
            justDone = true
            delay(8_000)
            justDone = false
        }
    }
    val signals = PetSignals(
        touched = touched,
        waiting = tile.shows(PET_AGENTS) && agents?.let { known -> known.requests.isNotEmpty() || known.sessions.any { it.state.startsWith("needs_") } } == true,
        failing = tile.shows(PET_CHECKS) && github?.let { found -> found.mine.any { it.checks == "failing" } } == true,
        hot = tile.shows(PET_LOAD) && stats?.let { (it.cpu ?: 0.0) >= tile[PET_CPU].toInt() || (it.gpu?.temp ?: 0) >= 80 } == true,
        busy = working,
        quota = tile.shows(PET_QUOTA) && plans?.any { plan -> plan.windows.any { it.used >= 90 } } == true,
        music = tile.shows(PET_MUSIC) && media?.playing == true,
        justDone = justDone,
        quiet = quiet,
    )
    val current = mood(signals)
    var heard by remember { mutableStateOf(current) }
    LaunchedEffect(current) {
        if (current == heard) return@LaunchedEffect
        heard = current
        if (shown && tile.shows(PET_SOUNDS)) chirp(current, slate.store.board.value.preferences.volume)
    }
    LaunchedEffect(signals.copy(quiet = false), tile.options[PET_SLEEP.key]) {
        quiet = false
        delay(tile[PET_SLEEP].toLong() * 60_000)
        quiet = true
    }
    val folder = tile.options[PET_FRAMES]
    val own by produceState(emptyMap<Mood, List<ImageBitmap>>(), folder) {
        value = if (folder == null) emptyMap() else withContext(Dispatchers.IO) { frames(context, Uri.parse(folder)) }
    }
    val pictures = own[current] ?: own[Mood.IDLE]
    var seconds by remember { mutableFloatStateOf(0f) }
    var blink by remember { mutableStateOf(false) }
    var frame by remember { mutableIntStateOf(0) }
    val lively = current in setOf(Mood.HAPPY, Mood.WAITING, Mood.HOT, Mood.BUSY, Mood.MUSIC)
    LaunchedEffect(lively, shown, pictures) {
        seconds = 0f
        if (!shown) return@LaunchedEffect
        if (pictures != null) while (pictures.size > 1) {
            delay(350)
            frame++
        } else if (lively) {
            val start = withFrameMillis { it }
            while (true) withFrameMillis { seconds = (it - start) / 1_000f }
        }
    }
    LaunchedEffect(shown, current, pictures) {
        blink = false
        while (shown && pictures == null && current != Mood.SLEEPY) {
            delay(4_000)
            blink = true
            delay(150)
            blink = false
        }
    }
    Card {
        Column(
            Modifier.fillMaxSize().clickable(remember { MutableInteractionSource() }, null, onClickLabel = "Pet it", onClick = rememberPress { touches++ }),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            val body = Modifier.weight(1f).fillMaxWidth()
            if (pictures != null) Image(pictures[frame % pictures.size], current.caption, body)
            else {
                val colour = ownColour(tile[PET_COLOUR])
                Canvas(body) { drawPet(current, seconds, blink, if (colour == null) palette else palette.copy(raised = colour, ink = Color(0xFF0C0C0E), background = Color.White)) }
            }
            if (tile.shows(PET_CAPTION)) Line(current.caption, style = Type.small, color = palette.muted)
        }
    }
}

private fun DrawScope.drawPet(mood: Mood, seconds: Float, blink: Boolean, palette: Palette) {
    val unit = minOf(size.width / 120f, size.height / 100f)
    val bounce = if (mood == Mood.HAPPY) abs(sin(seconds * 7)) * 6 else 0f
    val breathe = sin(seconds * if (mood == Mood.BUSY) 6f else 3f) * 1.5f
    val shake = if (mood == Mood.HOT) sin(seconds * 30) * 0.8f else 0f
    val nod = if (mood == Mood.MUSIC) sin(seconds * 5) * 3 else 0f
    fun x(value: Float) = center.x + (value - 60 + shake) * unit
    fun y(value: Float) = center.y + (value - 50 - bounce + nod) * unit
    fun at(px: Float, py: Float) = Offset(x(px), y(py))
    drawOval(palette.outline, Offset(center.x - 32 * unit, center.y + 36 * unit), Size(64 * unit, 9 * unit))
    val body = Path().apply {
        moveTo(x(22f), y(82f))
        cubicTo(x(14f - breathe), y(62f), x(28f), y(20f - breathe), x(60f), y(20f - breathe))
        cubicTo(x(92f), y(20f - breathe), x(106f + breathe), y(62f), x(98f), y(82f))
        cubicTo(x(92f), y(91f), x(28f), y(91f), x(22f), y(82f))
        close()
    }
    drawPath(body, palette.raised)
    drawPath(body, palette.muted, style = Stroke(1.6f * unit))
    val line = Stroke(2.4f * unit, cap = StrokeCap.Round)
    val eyes = listOf(44f, 76f)
    val shut = blink || mood == Mood.SLEEPY || mood == Mood.MUSIC
    eyes.forEach { eye ->
        when {
            shut -> drawLine(palette.ink, at(eye - 6, 50f), at(eye + 6, 50f), line.width, StrokeCap.Round)
            mood == Mood.HAPPY -> drawArc(palette.ink, 180f, 180f, false, at(eye - 6, 45f), Size(12 * unit, 11 * unit), style = line)
            else -> {
                val wide = if (mood == Mood.WAITING) 8f else 6f
                val high = if (mood == Mood.BUSY || mood == Mood.TIRED) 4f else wide
                drawOval(palette.ink, at(eye - wide, 50 - high), Size(wide * 2 * unit, high * 2 * unit))
                drawCircle(palette.background, 2.2f * unit, at(eye + 1.5f, if (mood == Mood.BUSY) 51f else 48f))
            }
        }
    }
    if (mood == Mood.SAD || mood == Mood.BUSY) eyes.forEach { eye ->
        val inner = if (eye < 60) 7f else -7f
        val lift = if (mood == Mood.SAD) -4f else 3f
        drawLine(palette.ink, at(eye - inner, 39f), at(eye + inner, 39f + lift), line.width, StrokeCap.Round)
    }
    when (mood) {
        Mood.HAPPY -> drawArc(palette.ink, 0f, 180f, true, at(50f, 58f), Size(20 * unit, 18 * unit))
        Mood.WAITING, Mood.HOT -> drawOval(palette.ink, at(55f, 62f), Size(10 * unit, 12 * unit))
        Mood.SAD -> drawArc(palette.ink, 180f, 180f, false, at(52f, 66f), Size(16 * unit, 12 * unit), style = line)
        Mood.TIRED, Mood.BUSY -> drawLine(palette.ink, at(53f, 67f), at(67f, 67f), line.width, StrokeCap.Round)
        Mood.IDLE, Mood.MUSIC, Mood.SLEEPY -> drawArc(palette.ink, 20f, 140f, false, at(52f, 58f), Size(16 * unit, 12 * unit), style = line)
    }
    if (mood == Mood.MUSIC) {
        drawArc(palette.accent, 190f, 160f, false, at(18f, 10f), Size(84 * unit, 80 * unit), style = Stroke(5 * unit, cap = StrokeCap.Round))
        listOf(13f, 97f).forEach { drawRoundRect(palette.accent, at(it, 42f), Size(10 * unit, 24 * unit), androidx.compose.ui.geometry.CornerRadius(5 * unit)) }
    }
    if (mood == Mood.HOT || mood == Mood.SAD) {
        val drop = at(if (mood == Mood.HOT) 90f else 80f, if (mood == Mood.HOT) 34f + (seconds * 14) % 14 else 58f)
        drawCircle(if (mood == Mood.HOT) palette.danger else palette.muted, 3.5f * unit, drop)
        drawLine(if (mood == Mood.HOT) palette.danger else palette.muted, Offset(drop.x, drop.y - 7 * unit), drop, 2 * unit, StrokeCap.Round)
    }
    if (mood == Mood.WAITING) {
        drawLine(palette.accent, at(106f, 6f), at(106f, 22f), 5 * unit, StrokeCap.Round)
        drawCircle(palette.accent, 3 * unit, at(106f, 31f))
    }
    if (mood == Mood.SLEEPY) listOf(Triple(88f, 24f, 8f), Triple(100f, 10f, 11f)).forEach { (left, top, side) ->
        val z = Path().apply {
            moveTo(x(left), y(top))
            lineTo(x(left + side), y(top))
            lineTo(x(left), y(top + side))
            lineTo(x(left + side), y(top + side))
        }
        drawPath(z, palette.muted, style = Stroke(1.8f * unit, cap = StrokeCap.Round))
    }
}
