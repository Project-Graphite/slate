package com.projectgraphite.slate.widgets

import android.annotation.SuppressLint
import android.view.MotionEvent
import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.library.Extra
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Fitted
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.LocalInView
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.ownsHold
import com.projectgraphite.slate.ui.tr

@Composable
fun ExtraScreenWidget() {
    val extra = LocalSlate.current.extraScreen
    val state by extra.state.collectAsStateWithLifecycle()
    val full by extra.full.collectAsStateWithLifecycle()
    Card(padding = 8.dp) {
        when (val now = state) {
            Extra.Off -> Invitation("This device becomes one more screen of the PC. Drag windows onto it and use them by touch.", "Start", extra::start)
            Extra.Waiting -> Invitation("Waiting for the PC", "Stop", extra::stop)
            is Extra.On -> BoxWithConstraints(Modifier.fillMaxSize(), Alignment.Center) {
                val shape = now.width.toFloat() / now.height
                val picture = @Composable { modifier: Modifier ->
                    Box(modifier.aspectRatio(shape, matchHeightConstraintsFirst = maxWidth / maxHeight > shape).background(Color.Black), Alignment.Center) {
                        if (LocalInView.current && !full) ExtraPicture(Modifier.fillMaxSize())
                    }
                }
                val buttons = @Composable {
                    GlyphButton("expand", "Full screen", active = full) { extra.full(true) }
                    GlyphButton("close", "Stop the extra screen", onClick = extra::stop)
                }
                if (maxWidth / maxHeight > shape) Row(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
                    picture(Modifier.weight(1f, fill = false))
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { buttons() }
                } else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                    picture(Modifier.weight(1f, fill = false))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { buttons() }
                }
            }
        }
    }
}

@Composable
fun Invitation(text: String, button: String, onClick: () -> Unit, icon: String = "monitor") = BoxWithConstraints(Modifier.fillMaxSize()) {
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(16.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        val scale = LocalDensity.current.fontScale
        if (this@BoxWithConstraints.maxHeight >= 200.dp * scale) Glyph(icon, tint = LocalPalette.current.muted, size = 56.dp)
        if (this@BoxWithConstraints.maxHeight >= 120.dp * scale) Fitted(text, Modifier.weight(1f, fill = false).widthIn(max = 420.dp), LocalPalette.current.muted, Type.body, TextAlign.Center, Int.MAX_VALUE)
        TextButton(button, strong = true, onClick = onClick)
    }
}

@SuppressLint("ClickableViewAccessibility")
@Composable
private fun ExtraPicture(modifier: Modifier) {
    val extra = LocalSlate.current.extraScreen
    val configuration = LocalConfiguration.current
    LaunchedEffect(configuration.orientation) { extra.turned() }
    AndroidView(
        { context ->
            SurfaceView(context).apply {
                holder.addCallback(extra)
                setOnTouchListener { view, event ->
                    view.parent.requestDisallowInterceptTouchEvent(true)
                    if (event.actionMasked == MotionEvent.ACTION_DOWN) view.requestUnbufferedDispatch(event)
                    extra.touch(event, view.width, view.height)
                    true
                }
            }
        },
        modifier.ownsHold(),
    )
}

@Composable
fun FullExtraScreen() {
    val slate = LocalSlate.current
    val extra = slate.extraScreen
    val state by extra.state.collectAsStateWithLifecycle()
    val pinned by extra.pinned.collectAsStateWithLifecycle()
    val board by slate.store.board.collectAsStateWithLifecycle()
    BackHandler { extra.full(false) }
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black).pointerInput(Unit) {}, Alignment.Center) {
        val now = state
        if (now is Extra.On) {
            val shape = now.width.toFloat() / now.height
            ExtraPicture(Modifier.aspectRatio(shape, matchHeightConstraintsFirst = maxWidth / maxHeight > shape))
        } else Text("Waiting for the PC", color = Color.White, style = Type.body)
        Column(Modifier.align(Alignment.CenterStart), Arrangement.spacedBy(8.dp)) {
            EdgeTab("back", "Leave full screen") { extra.full(false) }
            if (board.preferences.extraFollows) EdgeTab("pin", if (pinned) "Unpin the extra screen" else "Pin the extra screen", pinned) { extra.pin(!pinned) }
            EdgeTab("close", "Stop the extra screen", onClick = extra::stop)
        }
    }
}

@Composable
private fun EdgeTab(icon: String, name: String, active: Boolean = false, onClick: () -> Unit) = Box(
    Modifier.size(24.dp, 72.dp).clip(RoundedCornerShape(topEnd = 12.dp, bottomEnd = 12.dp)).background(if (active) LocalPalette.current.accent else Color.Black.copy(alpha = 0.45f)).clickable(onClickLabel = tr(name), onClick = onClick),
    Alignment.Center,
) { Glyph(icon, tint = if (active) LocalPalette.current.onInk else Color.White, size = 16.dp, description = tr(name)) }
