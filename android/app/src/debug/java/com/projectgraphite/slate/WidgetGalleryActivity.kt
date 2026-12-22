package com.projectgraphite.slate

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.plan
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.SlateTheme
import com.projectgraphite.slate.widgets.Widget

class WidgetGalleryActivity : ComponentActivity() {
    @OptIn(ExperimentalLayoutApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val slate = (application as App).slate
        val width = intent.getIntExtra("w", 160).dp
        val height = intent.getIntExtra("h", 160).dp
        setContent {
            val preferences = Preferences()
            CompositionLocalProvider(LocalSlate provides slate, LocalSheets provides slate.sheets) {
                SlateTheme(preferences) {
                    val tiles = remember { Kind.entries.map { Tile(kind = it, x = 0, y = 0) } }
                    LaunchedEffect(Unit) { slate.link.watch(slate.link.topics.plan(tiles, false, emptyList())) }
                    FlowRow(
                        Modifier.fillMaxSize().background(LocalPalette.current.background).safeDrawingPadding().verticalScroll(rememberScrollState()),
                        Arrangement.spacedBy(10.dp),
                        Arrangement.spacedBy(10.dp),
                    ) { tiles.forEach { Box(Modifier.size(width, height)) { Widget(it, preferences, Power()) } } }
                }
            }
        }
    }
}
