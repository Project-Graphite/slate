package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.Reading
import com.projectgraphite.slate.board.graphSpan
import com.projectgraphite.slate.ui.ProcessesSheet
import com.projectgraphite.slate.ui.ReadingSheet
import com.projectgraphite.slate.board.Tile

@Composable
fun Widget(tile: Tile, preferences: Preferences, tablet: Power, goTo: (String) -> Unit) = when (tile.kind) {
    Kind.CLOCK -> ClockWidget()
    Kind.WORLD_CLOCK -> WorldClockWidget(tile)
    Kind.CALENDAR -> CalendarWidget(tile)
    Kind.AGENDA -> AgendaWidget(tile)
    Kind.TIMER -> TimerWidget(tile)
    Kind.NOTE -> NoteWidget(tile)
    Kind.WEATHER -> WeatherWidget()
    Kind.MEDIA -> MediaWidget(preferences.colour)
    Kind.STAT -> Deeper(ReadingSheet(tile.reading, tile[graphSpan])) { StatWidget(tile) }
    Kind.GRAPH -> Deeper(ReadingSheet(tile.reading, tile[graphSpan])) { GraphWidget(tile) }
    Kind.PROCESSES -> Deeper(ProcessesSheet()) { ProcessesWidget() }
    Kind.DRIVES -> Deeper(ReadingSheet(Reading.DISK)) { DrivesWidget() }
    Kind.MIXER -> MixerWidget(preferences.colour)
    Kind.SONAR -> SonarWidget()
    Kind.ROUTING -> RoutingWidget()
    Kind.KEYS -> KeysWidget(tile, preferences.colour, goTo)
    Kind.BATTERIES -> BatteriesWidget(tile, tablet, preferences.lowBattery)
    Kind.AGENTS -> AgentsWidget()
    Kind.LIMITS -> LimitsWidget()
    Kind.TOKENS -> TokensWidget()
    Kind.STARTUP -> StartupWidget(tile)
    Kind.MACHINE -> MachineWidget()
}
