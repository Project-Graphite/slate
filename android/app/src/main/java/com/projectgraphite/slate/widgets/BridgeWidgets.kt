package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.PcNoticesSheet

val bridgeKeys = listOf(
    Ready("PC and tablet", "Voice typing", "mic", does("dictation.toggle"), topics = { listOf(bridge.dictation) }) {
        val dictation by link.topics.bridge.dictation.value.collectAsStateWithLifecycle()
        Face(on = dictation?.running == true)
    },
    Ready("PC and tablet", "PC notifications", "bell", KeyAction.Do("bridge.notices"), sheet = PcNoticesSheet()),
)

@Composable
fun BridgeWidgets(tile: Tile, preferences: Preferences) = when (tile.kind) {
    Kind.DICTATION -> DictationWidget()
    Kind.APP_KEYS -> AppKeysWidget(tile, preferences.colour)
    else -> PcNoticesWidget(tile)
}
