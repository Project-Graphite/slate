package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.DictationSheet
import com.projectgraphite.slate.ui.PcNoticesSheet

val bridgeKeys = listOf(
    Ready("PC and tablet", "Dictate", "mic", KeyAction.Do("bridge.dictate"), sheet = DictationSheet()),
    Ready("PC and tablet", "PC notifications", "bell", KeyAction.Do("bridge.notices"), sheet = PcNoticesSheet()),
)

@Composable
fun BridgeWidgets(tile: Tile, preferences: Preferences) = when (tile.kind) {
    Kind.DICTATION -> DictationWidget(tile)
    Kind.APP_KEYS -> AppKeysWidget(tile, preferences.colour)
    else -> PcNoticesWidget(tile)
}
