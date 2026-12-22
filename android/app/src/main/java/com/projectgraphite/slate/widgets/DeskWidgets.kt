package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile

val deskKeys = listOf(
    Ready("Device", "Add a glass of water", "check", KeyAction.Tool("water.add")),
    Ready("Device", "Focus history", "clock", KeyAction.Tool("focus")),
    Ready("Device", "Apps on this device", "phone", KeyAction.Tool("apps")),
    Ready("Device", "Computers", "monitor", KeyAction.Tool("computers")),
)

@Composable
fun DeskWidgets(tile: Tile, preferences: Preferences, tablet: Power) = when (tile.kind) {
    Kind.DIAL -> DialWidget(tile)
    Kind.WORDS -> WordsWidget(tile)
    Kind.PROGRESS -> ProgressWidget(tile)
    Kind.NEXT_UP -> NextUpWidget(tile)
    Kind.PRAYER -> PrayerWidget(tile)
    Kind.MOON -> MoonWidget(tile)
    Kind.FOCUS -> FocusWidget()
    Kind.WATER -> WaterWidget(tile)
    Kind.COUNTER -> CounterWidget(tile)
    Kind.HABITS -> HabitsWidget()
    Kind.BREATHE -> BreatheWidget(tile)
    Kind.QUOTE -> QuoteWidget(tile)
    Kind.PET -> PetWidget(tile)
    Kind.TITLE -> TitleWidget(tile)
    Kind.STACK -> StackWidget(tile, preferences, tablet)
    Kind.PAGES -> PagesWidget(tile)
    Kind.TABLET_APPS -> TabletAppsWidget(tile, preferences.colour)
    Kind.COMPUTERS -> ComputersWidget()
    else -> Unit
}
