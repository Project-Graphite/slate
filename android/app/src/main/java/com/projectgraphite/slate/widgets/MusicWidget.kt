package com.projectgraphite.slate.widgets

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.drag
import com.projectgraphite.slate.ui.LocalScrolls
import com.projectgraphite.slate.ui.HANDLE_REACH
import com.projectgraphite.slate.ui.claim
import com.projectgraphite.slate.ui.expecting
import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.coverSize
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.lyricSize
import com.projectgraphite.slate.board.playerBars
import com.projectgraphite.slate.board.playerLike
import com.projectgraphite.slate.board.playerName
import com.projectgraphite.slate.board.playerQueue
import com.projectgraphite.slate.board.playerSaved
import com.projectgraphite.slate.board.playerVolume
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Entry
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.Media
import com.projectgraphite.slate.link.Spotify
import com.projectgraphite.slate.link.lineAt
import com.projectgraphite.slate.link.playerOf
import com.projectgraphite.slate.link.savedLabel
import com.projectgraphite.slate.link.volumeOf
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Choice
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Fitted
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.MuteButton
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalStyle
import com.projectgraphite.slate.ui.LyricsSheet
import com.projectgraphite.slate.ui.MendRow
import com.projectgraphite.slate.ui.NowPlayingSheet
import com.projectgraphite.slate.ui.SavedSheet
import com.projectgraphite.slate.ui.Slide
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.ownsHold
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberTick
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.util.Locale

@Composable
fun MediaWidget(tile: Tile, colour: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    val media by slate.link.topics.media.value.collectAsStateWithLifecycle()
    val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
    val playing = media?.takeIf { it.title.isNotEmpty() }
    Card(detail = NowPlayingSheet(colour)) {
        if (playing == null) return@Card Hint("Nothing is playing on the PC")
        val here = spotify?.takeIf { playing.app == "Spotify" }
        val mine = here?.takeIf { it.reached }
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val (width, height) = maxWidth to maxHeight
            val tall = height > 210.dp
            val named = tile.shows(playerName)
            val volume = tile.shows(playerVolume) && height > 270.dp
            val picker = named && height > 330.dp && playing.players.size > 1
            val queued = mine?.takeIf { tile.shows(playerQueue) && height > 440.dp }?.queue.orEmpty()
            val rows = (((height - 440.dp) / with(LocalDensity.current) { maxOf(52.dp, Type.strong.lineHeight.toDp() + Type.small.lineHeight.toDp() + 12.dp) }).toInt() + 1).coerceAtLeast(0)
            val sound = coverColour(playing.art, colour)
            if (tile.shows(playerBars) && queued.isEmpty()) SoundBars(sound, 0.24f, Modifier.align(Alignment.BottomCenter).fillMaxHeight(0.42f).toTheEdge())
            Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp)) {
                Row(Modifier.weight(1f).fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                    val cover = tile[coverSize]
                    if (cover != "none") {
                        Cover(playing.art, colour, Modifier.widthIn(max = width * if (cover == "large") 0.5f else 0.4f).fillMaxHeight(if (cover == "small") 0.6f else 1f).wrapContentSize().aspectRatio(1f, matchHeightConstraintsFirst = cover != "large"))
                    }
                    Box(Modifier.weight(1f).fillMaxHeight(), Alignment.CenterStart) {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            if (height < 280.dp) Line(playing.title, style = Type.title) else Text(playing.title, style = Type.title, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Line(playing.artist, color = palette.muted)
                            if (height > 300.dp && named) Line(playing.app, Modifier.padding(top = 4.dp), Type.small, palette.muted)
                            if (tile.shows(playerBars) && queued.isNotEmpty()) SoundBars(sound, 0.4f, Modifier.weight(1f, fill = false).fillMaxWidth().height(36.dp))
                        }
                    }
                    if (here?.reached == false && height <= 330.dp) GlyphButton("info", withoutSpotify(here.why.orEmpty())) { sheets.open(NowPlayingSheet(colour)) }
                    if (mine != null) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            if (tile.shows(playerLike)) LikeButton(mine.liked)
                            if (tall && tile.shows(playerSaved)) SavedButton(mine, colour, named = height > 280.dp)
                        }
                    }
                }
                if (picker) PlayerChips(playing)
                if (tall && playing.duration > 0) Position(playing)
                Transport(playing)
                if (volume) PlayerVolume(playing.app)
                here?.why?.takeIf { height > 330.dp }?.let { MendRow(withoutSpotify(it), here.fix) }
                queued.take(rows).forEach { entry ->
                    EntryRow(entry, colour, onClick = if (entry.uri.isEmpty()) null else ({ slate.act("spotify.skip") { put("uri", entry.uri); put("uid", entry.uid) } }))
                }
            }
        }
    }
}

@Composable
private fun Modifier.toTheEdge() = LocalStyle.current.inner.let { inner ->
    layout { measurable, constraints ->
        val beyond = inner.roundToPx()
        val laid = measurable.measure(Constraints.fixed(constraints.maxWidth + 2 * beyond, constraints.maxHeight + beyond))
        layout(constraints.maxWidth, constraints.maxHeight) { laid.place(-beyond, 0) }
    }
}

@Composable
fun Transport(playing: Media, whole: Boolean = true) {
    val slate = LocalSlate.current
    val (shuffled, shuffling) = expecting(playing.shuffle == true)
    val (going, toggling) = expecting(playing.playing)
    val (repeat, repeating) = expecting(playing.repeat.orEmpty())
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        val side = Modifier.weight(48f, fill = false)
        if (whole || playing.shuffle != null) GlyphButton("shuffle", "Shuffle", side, enabled = playing.shuffle != null, active = shuffled) { shuffling(!shuffled) { slate.perform("media.shuffle") } }
        if (whole || playing.canPrevious) GlyphButton("previous", "Previous", side, enabled = playing.canPrevious) { slate.act("media.previous") }
        GlyphButton(if (going) "pause" else "play", if (going) "Pause" else "Play", Modifier.weight(60f, fill = false), size = 60.dp, glyph = 34.dp) { toggling(!going) { slate.perform("media.toggle") } }
        if (whole || playing.canNext) GlyphButton("next", "Next", side, enabled = playing.canNext) { slate.act("media.next") }
        if (whole || playing.repeat != null) GlyphButton(if (repeat == "track") "repeatOne" else "repeat", "Repeat", side, enabled = playing.repeat != null, active = repeat == "track" || repeat == "list") {
            repeating(if (repeat == "none") "list" else if (repeat == "list") "track" else "none") { slate.perform("media.repeat") }
        }
    }
}

@Composable
fun LikeButton(liked: Boolean) {
    val slate = LocalSlate.current
    val (shown, expect) = expecting(liked)
    GlyphButton("heart", if (shown) "Remove from Liked songs" else "Add to Liked songs", active = shown) { expect(!shown) { slate.perform("spotify.like") { put("value", !shown) } } }
}

@Composable
fun SavedButton(spotify: Spotify, colour: Boolean, named: Boolean = true) {
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val playlists = spotify.savedIn ?: return
    Column(
        Modifier.width(92.dp).heightIn(min = 48.dp).clip(ControlShape)
            .clickable(onClickLabel = "Choose playlists") { sheets.open(SavedSheet(spotify.uri, spotify.title, colour)) }
            .padding(horizontal = 6.dp, vertical = 4.dp),
        Arrangement.Center,
        Alignment.CenterHorizontally,
    ) {
        Glyph(if (playlists.isEmpty()) "plus" else "check", size = 20.dp, description = savedLabel(playlists).takeUnless { named })
        if (named) Fitted(savedLabel(playlists), color = if (playlists.isEmpty()) palette.muted else palette.ink, style = Type.small, textAlign = TextAlign.Center)
    }
}

fun withoutSpotify(why: String) = "$why. Likes, playlists and Spotify volume are unavailable"

@Composable
fun PlayerVolume(app: String) {
    val slate = LocalSlate.current
    val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
    val spotify by slate.link.topics.spotify.value.collectAsStateWithLifecycle()
    val own = sound?.playerOf(app)
    val volume = volumeOf(app, sound, spotify) ?: return
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        if (own != null) {
            val (muted, expect) = expecting(own.muted, own.name)
            MuteButton(app, muted) { expect(!muted) { slate.perform("audio.mute") { put("app", own.name) } } }
        }
        val inside = spotify?.full == true && app == "Spotify"
        key(inside) {
            Slide(volume, own?.muted == true, "$app volume", Modifier.weight(1f)) {
                if (inside) slate.act("spotify.volume") { put("value", it) }
                else if (own != null) slate.act("audio.volume") { put("app", own.name); put("value", it) }
            }
        }
        if (app == "Spotify" && !inside) Line("In Windows", style = Type.small, color = LocalPalette.current.muted)
    }
}

@Composable
private fun PlayerChips(playing: Media) {
    val slate = LocalSlate.current
    val (app, expect) = expecting(playing.app)
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        playing.players.forEach { player ->
            Choice(player.app, player.app == app) { expect(player.app) { slate.perform("media.choose") { put("value", player.id) } } }
        }
    }
}

fun livePosition(media: Media, pcNow: Long) = (media.position + if (media.playing) pcNow - media.updated else 0).coerceIn(0, maxOf(media.duration, 0))

@Composable
fun Position(media: Media) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    if (media.playing) rememberTick(1_000)
    var dragged by remember { mutableStateOf<Float?>(null) }
    var sent by remember { mutableStateOf<Float?>(null) }
    LaunchedEffect(media.position, media.updated, media.art) { sent = null }
    LaunchedEffect(sent) {
        if (sent != null) {
            delay(2_500)
            sent = null
        }
    }
    val length by rememberUpdatedState(media.duration)
    val canSeek by rememberUpdatedState(media.canSeek)
    val seek = { fraction: Float -> slate.act("media.seek") { put("value", (length * fraction).toLong()) } }
    val position = (dragged ?: sent)?.let { (it * media.duration).toLong() } ?: livePosition(media, slate.link.pcNow())
    val fraction = if (media.duration > 0) position.toFloat() / media.duration else 0f
    val at by rememberUpdatedState(fraction)
    val turns = Orientation.Horizontal in LocalScrolls.current
    Column {
        Box(
            Modifier.fillMaxWidth().height(48.dp).ownsHold()
                .semantics {
                    contentDescription = "Position"
                    progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f)
                    setProgress { seek(it.coerceIn(0f, 1f)); true }
                }
                .pointerInput(Unit) {
                    detectTapGestures {
                        if (canSeek) {
                            sent = it.x / size.width
                            seek(it.x / size.width)
                        }
                    }
                }
                .pointerInput(turns) {
                    awaitEachGesture {
                        val first = awaitFirstDown(requireUnconsumed = false)
                        if (!canSeek) return@awaitEachGesture
                        val taken = claim(first, upright = false, abs(first.position.x - size.width * at) <= HANDLE_REACH.toPx(), turns) ?: return@awaitEachGesture
                        dragged = (taken.position.x / size.width).coerceIn(0f, 1f)
                        try {
                            val finished = drag(first.id) {
                                it.consume()
                                dragged = (it.position.x / size.width).coerceIn(0f, 1f)
                            }
                            if (finished) dragged?.let { sent = it; seek(it) }
                        } finally {
                            dragged = null
                        }
                    }
                }
                .drawBehind {
                    val thick = (if (dragged == null) 4.dp else 6.dp).toPx()
                    val top = (size.height - thick) / 2
                    val round = CornerRadius(thick / 2)
                    drawRoundRect(palette.outline, Offset(0f, top), Size(size.width, thick), round)
                    drawRoundRect(palette.accent, Offset(0f, top), Size(size.width * fraction, thick), round)
                    if (media.canSeek) drawCircle(palette.accent, (if (dragged == null) 6.dp else 10.dp).toPx(), Offset(size.width * fraction, size.height / 2))
                },
        )
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Line(duration(position), style = if (dragged == null) Type.small else Type.title, color = if (dragged == null) palette.muted else palette.ink)
            Line(duration(media.duration), style = Type.small, color = palette.muted)
        }
    }
}

private fun duration(millis: Long) = "%d:%02d".format(Locale.ROOT, millis / 60_000, millis / 1_000 % 60)

@Composable
fun Cover(key: String, colour: Boolean, modifier: Modifier) {
    val cover by LocalSlate.current.cover.collectAsStateWithLifecycle()
    Picture(cover?.takeIf { it.key == key }?.image, colour, modifier, 32.dp)
}

private val covers = LruCache<String, ImageBitmap>(80)
private const val SMALL = 160
private const val LARGE = 640

private suspend fun Link.picture(url: String, side: Int): ImageBitmap? = if (!url.startsWith("https://")) null else try {
    val bytes = Base64.decode(act("look.cover") { put("url", url) }.jsonPrimitive.content, Base64.DEFAULT)
    withContext(Dispatchers.Default) {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = maxOf(bounds.outWidth / side, 1) })?.asImageBitmap()
    }
} catch (_: ActionFailed) {
    null
}

@Composable
fun rememberLargeCover(url: String): ImageBitmap? {
    val link = LocalSlate.current.link
    val image by produceState<ImageBitmap?>(null, url) {
        value = null
        value = link.picture(url, LARGE)
    }
    return image
}

@Composable
fun RemoteCover(url: String, colour: Boolean, modifier: Modifier) {
    val link = LocalSlate.current.link
    val image by produceState(covers[url], url) {
        value = covers[url]
        if (value == null) value = link.picture(url, SMALL)?.also { covers.put(url, it) }
    }
    Picture(image, colour, modifier, 20.dp)
}

@Composable
private fun Picture(image: ImageBitmap?, colour: Boolean, modifier: Modifier, glyph: Dp) =
    Box(modifier.clip(ControlShape).background(LocalPalette.current.raised), Alignment.Center) {
        if (image != null) Image(image, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, colorFilter = pictureFilter(colour))
        else Glyph("music", tint = LocalPalette.current.muted, size = glyph)
    }

@Composable
fun EntryRow(entry: Entry, colour: Boolean, modifier: Modifier = Modifier, onClick: (() -> Unit)?, trailing: @Composable () -> Unit = {}) {
    val palette = LocalPalette.current
    Row(
        modifier.fillMaxWidth().heightIn(min = 48.dp).clip(ControlShape)
            .background(if (entry.active) palette.raised else palette.raised.copy(alpha = 0f))
            .clickable(enabled = onClick != null) { onClick?.invoke() }
            .padding(vertical = 2.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        if (entry.kind != "device") RemoteCover(entry.cover, colour, Modifier.size(44.dp))
        else Glyph(if (entry.sub.equals("smartphone", ignoreCase = true)) "phone" else "speaker")
        Column(Modifier.weight(1f)) {
            Line(entry.title, style = Type.strong)
            if (entry.sub.isNotEmpty()) Line(entry.sub, style = Type.small, color = palette.muted)
        }
        trailing()
    }
}

@Composable
fun LyricsWidget(tile: Tile) {
    val media by LocalSlate.current.link.topics.media.value.collectAsStateWithLifecycle()
    Card(detail = LyricsSheet()) {
        val playing = media?.takeIf { it.title.isNotEmpty() } ?: return@Card Hint("Nothing is playing on the PC")
        LyricsView(playing, Modifier.fillMaxSize(), tile[lyricSize] == "large")
    }
}

@Composable
fun LyricsView(media: Media, modifier: Modifier, large: Boolean) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val lyrics by slate.link.topics.lyrics.value.collectAsStateWithLifecycle()
    val known = lyrics?.takeIf { it.song == media.art } ?: return Hint("Looking up lyrics on lrclib.net", modifier)
    if (known.status != "ok") {
        return Hint(
            when (known.status) {
                "instrumental" -> "Instrumental track"
                "none" -> "No lyrics found"
                else -> "Lyrics unavailable. Slate will try again in a minute"
            },
            modifier,
        )
    }
    if (media.playing && known.synced) rememberTick(250)
    val current = known.lineAt(livePosition(media, slate.link.pcNow()))
    val list = rememberLazyListState()
    BoxWithConstraints(modifier) {
        val above = with(LocalDensity.current) { (maxHeight * 0.35f).roundToPx() }
        LaunchedEffect(current, known.song) { if (current >= 0) list.animateScrollToItem(current, -above) }
        LazyColumn(Modifier.fillMaxSize(), list) {
            itemsIndexed(known.lines) { index, line ->
                Text(
                    line.text.ifEmpty { "···" },
                    Modifier.fillMaxWidth()
                        .clickable(enabled = known.synced && media.canSeek) { slate.act("media.seek") { put("value", line.at) } }
                        .heightIn(min = if (known.synced) 48.dp else 0.dp)
                        .padding(vertical = if (known.synced) 10.dp else 3.dp),
                    color = if (!known.synced || index == current) palette.ink else palette.faint,
                    style = if (large) Type.title else Type.headline,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}
