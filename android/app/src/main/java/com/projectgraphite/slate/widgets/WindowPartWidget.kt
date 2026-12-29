package com.projectgraphite.slate.widgets

import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toIntSize
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.WindowPin
import com.projectgraphite.slate.board.pin
import com.projectgraphite.slate.library.PartSeen
import com.projectgraphite.slate.library.PartState
import com.projectgraphite.slate.library.watchPart
import com.projectgraphite.slate.ui.AppIcon
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalStyle
import com.projectgraphite.slate.ui.PartPlace
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.WindowPartSheet
import com.projectgraphite.slate.ui.onScreen
import com.projectgraphite.slate.ui.ownsHold
import com.projectgraphite.slate.ui.pictureFilter
import com.projectgraphite.slate.ui.rememberPress
import kotlinx.serialization.json.put

@Composable
fun WindowPartWidget(tile: Tile, colour: Boolean) {
    val sheets = LocalSheets.current
    val choose = { sheets.open(WindowPartSheet(PartPlace.Known(tile.id))) }
    val pin = remember(tile.options) { tile.pin }
    Card(padding = 0.dp) {
        if (pin == null) Box(Modifier.padding(LocalStyle.current.inner)) { Invitation("Watch part of a PC window live, such as a build or chat", "Choose a window", choose, "windowPart") }
        else key(pin) { Pinned(pin, colour, choose) }
    }
}

@Composable
private fun Pinned(pin: WindowPin, colour: Boolean, choose: () -> Unit) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val slate = LocalSlate.current
    val active = onScreen()
    var seen by remember { mutableStateOf(PartSeen()) }
    LaunchedEffect(active, constraints) { if (active) slate.link.watchPart(pin, constraints.maxWidth, constraints.maxHeight, seen) { seen = it } }
    WindowPartView(pin, seen, colour, { slate.act("window.front") { put("window", seen.window) } }, choose)
}

@Composable
fun WindowPartView(pin: WindowPin, seen: PartSeen, colour: Boolean, front: () -> Unit, choose: () -> Unit) {
    val picture = seen.picture
    val tap = when (seen.state) {
        PartState.LIVE, PartState.MINIMISED, PartState.PROTECTED, PartState.FAILED -> "Bring it to the front on the PC" to front
        PartState.GONE -> "Choose another window" to choose
        PartState.WAITING, PartState.REFUSED -> null
    }
    val pressed = tap?.let { (label, act) -> Modifier.clickable(onClickLabel = label, onClick = rememberPress(act)) } ?: Modifier
    if (picture != null) Image(picture, pin.title, Modifier.fillMaxSize().ownsHold().then(pressed).drawBehind { goOn(picture, pictureFilter(colour)) }, contentScale = ContentScale.Fit, colorFilter = pictureFilter(colour), filterQuality = FilterQuality.Medium)
    else BoxWithConstraints(Modifier.fillMaxSize().then(pressed).padding(LocalStyle.current.inner)) {
        val palette = LocalPalette.current
        val (short, more) = seen.said()
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(4.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
            if (this@BoxWithConstraints.maxHeight >= 150.dp) AppIcon("program", pin.app, Modifier.padding(bottom = 8.dp).size(40.dp), colour)
            Line(pin.title.ifEmpty { pin.app }, style = Type.strong)
            Line(short, style = Type.small, color = palette.muted)
            if (more.isNotEmpty() && this@BoxWithConstraints.maxHeight >= 96.dp) Text(more, Modifier.widthIn(max = 360.dp), palette.muted, Type.small, textAlign = TextAlign.Center, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
    }
}

private fun PartSeen.said() = when (state) {
    PartState.WAITING, PartState.LIVE -> "Waiting for the PC" to ""
    PartState.GONE -> "Closed on the PC" to "The preview returns when the window reopens. Tap to choose another."
    PartState.MINIMISED -> "Minimised on the PC" to "Tap to open it and see it here."
    PartState.PROTECTED -> "Protected" to "Window preview blocked by the app"
    PartState.FAILED -> "No picture right now" to "Preview unavailable from Windows"
    PartState.REFUSED -> "Not shown" to say
}

private fun DrawScope.goOn(picture: ImageBitmap, filter: ColorFilter?) {
    val one = IntSize(1, 1)
    val wide = picture.width * size.height > picture.height * size.width
    val half = if (wide) Size(size.width, size.height / 2) else Size(size.width / 2, size.height)
    drawImage(picture, IntOffset.Zero, one, IntOffset.Zero, size.toIntSize(), colorFilter = filter, filterQuality = FilterQuality.None)
    drawImage(
        picture, IntOffset(picture.width - 1, picture.height - 1), one, IntOffset((size.width - half.width).toInt(), (size.height - half.height).toInt()), half.toIntSize(),
        colorFilter = filter, filterQuality = FilterQuality.None,
    )
}
