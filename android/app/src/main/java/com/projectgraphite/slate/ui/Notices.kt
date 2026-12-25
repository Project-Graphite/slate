package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Notice
import com.projectgraphite.slate.board.newId

private const val LONGEST_FRAME = 100L

class Countdown(private val lasts: Long) {
    private var left by mutableLongStateOf(lasts)
    val share get() = left.toFloat() / lasts

    suspend fun run() {
        var before = withFrameMillis { it }
        while (left > 0) withFrameMillis {
            left -= (it - before).coerceAtMost(LONGEST_FRAME)
            before = it
        }
    }
}

class Banner(val notice: Notice, lasts: Long) {
    val id = newId()
    val countdown = Countdown(lasts)
}

@Composable
fun Floating(countdown: Countdown, tint: Color, back: Color, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val palette = LocalPalette.current
    Column(modifier.shadow(12.dp, CardShape).background(palette.background).background(back).border(1.dp, palette.outline, CardShape)) {
        content()
        Bar(countdown::share, Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 10.dp).height(3.dp), tint)
    }
}

@Composable
fun NoticeBanners() {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val banners by slate.banners.collectAsStateWithLifecycle()
    LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.CenterHorizontally, userScrollEnabled = false) {
        items(banners, Banner::id) { banner ->
            val worked = banner.notice.worked
            val tint = if (worked == false) palette.danger else palette.accent
            LaunchedEffect(banner) {
                banner.countdown.run()
                slate.putAway(banner)
            }
            SwipeToDismissBox(rememberSwipeToDismissBoxState(), {}, Modifier.animateItem(), onDismiss = { slate.putAway(banner) }) {
                Floating(
                    banner.countdown,
                    tint,
                    palette.raised,
                    Modifier.widthIn(max = 440.dp).width(IntrinsicSize.Max).clickable(onClickLabel = "What was done") {
                        slate.putAway(banner)
                        slate.sheets.open(DoneSheet())
                    },
                ) {
                    Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                        Glyph(if (worked == true) "check" else "info", tint = tint, size = 20.dp)
                        Text(banner.notice.text, style = Type.strong, maxLines = 4, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}
