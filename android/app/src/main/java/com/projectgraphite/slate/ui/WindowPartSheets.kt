package com.projectgraphite.slate.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Cut
import com.projectgraphite.slate.board.Grip
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.WindowPin
import com.projectgraphite.slate.board.cellsFor
import com.projectgraphite.slate.board.drawnCut
import com.projectgraphite.slate.board.pinning
import com.projectgraphite.slate.library.WindowPicture
import com.projectgraphite.slate.library.windowPicture
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.OpenWindow
import kotlinx.serialization.json.put
import kotlin.math.roundToInt

private val REACH = 28.dp
private val AROUND = 14.dp
private val LEAST = 24.dp
private val CORNER = 18.dp

sealed interface PartPlace {
    data class New(val page: String) : PartPlace
    data class Known(val tile: String) : PartPlace
}

private class Shot(val picture: WindowPicture? = null, val trouble: String? = null)

@Composable
private fun rememberShot(window: Long, width: Int, height: Int): Shot {
    val link = LocalSlate.current.link
    val shot by produceState(Shot(), window, width, height) {
        value = try {
            Shot(link.windowPicture(window, width, height))
        } catch (error: ActionFailed) {
            Shot(trouble = error.message)
        }
    }
    return shot
}

class WindowPartSheet(private val place: PartPlace) : Sheet("Choose a window", wide = true, scrolls = false) {
    override val topics = listOf("windows")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val open by slate.link.topics.openWindows.value.collectAsStateWithLifecycle()
        val colour = slate.store.board.collectAsStateWithLifecycle().value.preferences.colour
        val state = open ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        if (state.windows.isEmpty()) return Text("No windows are open", color = LocalPalette.current.muted)
        LazyVerticalGrid(GridCells.Adaptive(200.dp), Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
            items(state.windows.sortedBy { it.minimised }, { it.id }) { window ->
                SmallWindow(window, colour) {
                    if (window.minimised) slate.act("window.restore") { put("window", window.id) }
                    else sheets.open(FrameSheet(window, state.alone(window), place))
                }
            }
        }
    }
}

@Composable
private fun SmallWindow(window: OpenWindow, colour: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Column(Modifier.clip(ControlShape).clickable(onClick = rememberPress(onClick)), Arrangement.spacedBy(8.dp)) {
        var trouble by remember { mutableStateOf<String?>(null) }
        BoxWithConstraints(Modifier.fillMaxWidth().aspectRatio(1.6f).clip(ControlShape).background(palette.raised), Alignment.Center) {
            val shot = if (window.minimised) null else rememberShot(window.id, constraints.maxWidth, constraints.maxHeight)
            trouble = shot?.trouble
            val picture = shot?.picture
            if (picture == null) AppIcon("program", window.app, Modifier.size(44.dp), colour)
            else Image(picture.image, null, Modifier.fillMaxSize(), colorFilter = pictureFilter(colour), filterQuality = FilterQuality.Medium)
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            AppIcon("program", window.app, Modifier.size(20.dp), colour)
            Column(Modifier.weight(1f)) {
                Line(window.title, style = Type.strong)
                Text(if (window.minimised) "Minimised. Tap to open it." else trouble ?: window.app, color = palette.muted, style = Type.small, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

class FrameSheet(private val window: OpenWindow, private val alone: Boolean, private val place: PartPlace) : Sheet("Drag to select an area", wide = true) {
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val goTo = LocalGoTo.current
        val palette = LocalPalette.current
        val screen = LocalConfiguration.current
        val board by slate.store.board.collectAsStateWithLifecycle()
        var cut by remember { mutableStateOf(Cut()) }
        BoxWithConstraints(Modifier.fillMaxWidth(), Alignment.Center) {
            val most = (screen.screenHeightDp * 0.56f).dp
            val shot = rememberShot(window.id, constraints.maxWidth, constraints.maxWidth)
            val picture = shot.picture ?: return@BoxWithConstraints Box(Modifier.fillMaxWidth().aspectRatio(1.6f), Alignment.Center) {
                Text(shot.trouble ?: "Waiting for the PC", color = palette.muted)
            }
            val shape = picture.width / picture.height
            val wide = minOf(maxWidth - AROUND * 2, (most - AROUND * 2) * shape)
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                PartFrame(picture.image, cut, wide, wide / shape, board.preferences.colour) { cut = it }
                val part = cut.part(picture.width, picture.height)
                val shown = (part[2] - part[0]) / (part[3] - part[1])
                Row(Modifier.fillMaxWidth().padding(horizontal = AROUND), Arrangement.spacedBy(20.dp), Alignment.CenterVertically) {
                    BoxWithConstraints(Modifier.weight(1f).aspectRatio(2f).clip(ControlShape).background(palette.raised), Alignment.Center) {
                        CutPicture(picture.image, cut, Modifier.size(minOf(maxWidth, maxHeight * shown), minOf(maxHeight, maxWidth / shown)), board.preferences.colour)
                    }
                    Column(Modifier.weight(1f), Arrangement.spacedBy(10.dp)) {
                        Line(window.title, style = Type.strong)
                        TextButton("Whole window", Modifier.fillMaxWidth(), enabled = !cut.whole) { cut = Cut() }
                        TextButton("Done", Modifier.fillMaxWidth(), strong = true) {
                            val pin = WindowPin(window.app, window.title, window.id, alone, part)
                            val added = when (place) {
                                is PartPlace.Known -> null.also { slate.store.changeTile(place.tile) { it.pinning(pin) } }
                                is PartPlace.New -> {
                                    val page = board.pages.first { it.id == place.page }
                                    val (columns, rows) = cellsFor(shown, screen.screenWidthDp.toFloat() / page.columns * page.rows / screen.screenHeightDp)
                                    slate.place(page.id, Kind.WINDOW_PART, columns, rows, Kind.WINDOW_PART.title, goTo) { it.pinning(pin) }
                                }
                            }
                            sheets.close()
                            if (added != null) sheets.open(TileSheet(added.id, added.kind))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CutPicture(image: ImageBitmap, cut: Cut, modifier: Modifier, colour: Boolean) = Canvas(modifier) {
    drawImage(
        image,
        IntOffset((cut.left * image.width).roundToInt(), (cut.top * image.height).roundToInt()),
        IntSize(((cut.right - cut.left) * image.width).roundToInt().coerceAtLeast(1), ((cut.bottom - cut.top) * image.height).roundToInt().coerceAtLeast(1)),
        dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
        colorFilter = pictureFilter(colour),
        filterQuality = FilterQuality.Medium,
    )
}

@Composable
fun PartFrame(image: ImageBitmap, cut: Cut, width: Dp, height: Dp, colour: Boolean, onCut: (Cut) -> Unit) {
    val now by rememberUpdatedState(cut)
    Box(
        Modifier.size(width + AROUND * 2, height + AROUND * 2).pointerInput(image) {
            val across = width.toPx()
            val down = height.toPx()
            val leastX = LEAST.toPx() / across
            val leastY = LEAST.toPx() / down
            var from = Offset.Zero
            var at = Offset.Zero
            var held = now
            var grip: Grip? = null
            detectDragGestures(
                { start ->
                    from = Offset((start.x - AROUND.toPx()) / across, (start.y - AROUND.toPx()) / down)
                    at = from
                    held = now
                    grip = now.grip(from.x, from.y, REACH.toPx() / across, REACH.toPx() / down)
                },
            ) { change, moved ->
                change.consume()
                at += Offset(moved.x / across, moved.y / down)
                onCut(grip?.let { held.pulled(it, at.x - from.x, at.y - from.y, leastX, leastY) } ?: drawnCut(from.x, from.y, at.x, at.y, leastX, leastY))
            }
        },
        Alignment.Center,
    ) {
        Image(image, null, Modifier.size(width, height), colorFilter = pictureFilter(colour), filterQuality = FilterQuality.Medium)
        Canvas(Modifier.size(width, height)) {
            val frame = Rect(cut.left * size.width, cut.top * size.height, cut.right * size.width, cut.bottom * size.height)
            clipRect(frame.left, frame.top, frame.right, frame.bottom, ClipOp.Difference) { drawRect(Color.Black.copy(alpha = 0.62f)) }
            outline(frame)
        }
    }
}

private fun DrawScope.outline(frame: Rect) {
    val thin = 1.5.dp.toPx()
    val thick = 5.dp.toPx()
    drawRect(Color.Black.copy(alpha = 0.5f), frame.topLeft, frame.size, style = Stroke(thin * 2.4f))
    drawRect(Color.White, frame.topLeft, frame.size, style = Stroke(thin))
    val long = minOf(CORNER.toPx(), frame.width / 3, frame.height / 3)
    listOf(frame.left to 1, frame.right to -1).forEach { (x, right) ->
        listOf(frame.top to 1, frame.bottom to -1).forEach { (y, down) ->
            listOf(Size(long, thick), Size(thick, long)).forEach { arm ->
                val left = if (right > 0) x - thick / 2 else x + thick / 2 - arm.width
                val top = if (down > 0) y - thick / 2 else y + thick / 2 - arm.height
                drawRoundRect(Color.White, Offset(left, top), arm, CornerRadius(thick / 2))
            }
        }
    }
}
