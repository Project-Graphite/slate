package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint

val bridgeKeys = emptyList<Ready>()

@Composable
fun BridgeWidgets(tile: Tile, preferences: Preferences) = Card { Hint(tile.kind.about) }
