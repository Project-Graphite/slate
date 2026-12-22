package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile

@Composable
fun StudioWidgets(tile: Tile, preferences: Preferences) = when (tile.kind) {
    Kind.OBS -> ObsWidget(tile)
    Kind.OUTPUTS -> OutputsWidget(tile)
    Kind.VOICE -> VoiceWidget(tile)
    Kind.SPECTRUM -> SpectrumWidget(tile)
    Kind.SOUNDBOARD -> SoundboardWidget()
    Kind.RADIO -> RadioWidget()
    Kind.CONSOLE -> ConsoleWidget(tile)
    else -> OnAirWidget(tile, preferences.quietApps)
}
