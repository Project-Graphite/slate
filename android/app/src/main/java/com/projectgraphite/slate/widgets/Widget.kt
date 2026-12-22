package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Tile

@Composable
fun Widget(tile: Tile, preferences: Preferences, tablet: Power, goTo: (String) -> Unit) = when (tile.kind) {
    Kind.CLOCK -> ClockWidget()
    Kind.WORLD_CLOCK -> WorldClockWidget(tile)
    Kind.CALENDAR -> CalendarWidget()
    Kind.AGENDA -> AgendaWidget()
    Kind.TIMER -> TimerWidget(tile)
    Kind.NOTE -> NoteWidget(tile)
    Kind.WEATHER -> WeatherWidget()
    Kind.MEDIA -> MediaWidget(preferences.colour)
    Kind.STAT -> StatWidget(tile)
    Kind.GRAPH -> GraphWidget(tile)
    Kind.PROCESSES -> ProcessesWidget()
    Kind.DRIVES -> DrivesWidget()
    Kind.MIXER -> MixerWidget(preferences.colour)
    Kind.SONAR -> SonarWidget()
    Kind.ROUTING -> RoutingWidget()
    Kind.KEYS -> KeysWidget(tile, preferences.colour, goTo)
    Kind.BATTERIES -> BatteriesWidget(tablet, preferences.lowBattery)
    Kind.AGENTS -> AgentsWidget()
    Kind.LIMITS -> LimitsWidget()
    Kind.TOKENS -> TokensWidget()
}
