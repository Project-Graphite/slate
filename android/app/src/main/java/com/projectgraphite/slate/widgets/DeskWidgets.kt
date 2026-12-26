package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile

val deskKeys = listOf(
    Ready("Device", "Add a glass of water", "check", KeyAction.Tool("water.add")),
    Ready("Device", "Computers", "monitor", KeyAction.Tool("computers")),
)

@Composable
fun DeskWidgets(tile: Tile, preferences: Preferences, tablet: Power) = when (tile.kind) {
    Kind.DIAL -> DialWidget(tile)
    Kind.NEXT_UP -> NextUpWidget(tile)
    Kind.PRAYER -> PrayerWidget(tile)
    Kind.WATER -> WaterWidget(tile)
    Kind.HABITS -> HabitsWidget()
    Kind.PET -> PetWidget(tile)
    Kind.TITLE -> TitleWidget(tile)
    Kind.STACK -> StackWidget(tile, preferences, tablet)
    Kind.IN_USE -> InUseWidget(tile, preferences, tablet)
    Kind.PAGES -> PagesWidget(tile)
    Kind.COMPUTERS -> ComputersWidget()
    else -> Unit
}
