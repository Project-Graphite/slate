package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile

@Composable
fun StudioWidgets(tile: Tile) = when (tile.kind) {
    Kind.OBS -> ObsWidget(tile)
    Kind.OUTPUTS -> OutputsWidget(tile)
    Kind.VOICE -> VoiceWidget(tile)
    else -> SoundboardWidget(tile)
}
