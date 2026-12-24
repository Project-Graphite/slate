package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Power
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.TEXT_SIZE
import com.projectgraphite.slate.board.WIDGET_LOOKS
import com.projectgraphite.slate.board.over
import com.projectgraphite.slate.ui.Looked
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.LocalTile

@Composable
fun Widget(tile: Tile, preferences: Preferences, tablet: Power) {
    val own = remember(tile.options) { WIDGET_LOOKS.associate { it.key to tile[it] }.filterValues(String::isNotEmpty) }
    val shown = remember(preferences, own) { preferences.over(own) }
    val body = @Composable {
        val density = LocalDensity.current
        CompositionLocalProvider(LocalTile provides tile, LocalDensity provides Density(density.density, density.fontScale * tile[TEXT_SIZE].toInt() / 100)) {
            val topics = LocalSlate.current.link.topics
            val off by topics.off.value.collectAsStateWithLifecycle()
            if (topics.offers(tile.kind, off)) Content(tile, shown, tablet)
            else Card(title = tile.kind.title) { Hint("Switched off in Slate on the PC") }
        }
    }
    if (own.isEmpty()) body() else Looked(shown, body)
}

@Composable
private fun Content(tile: Tile, preferences: Preferences, tablet: Power) = when (tile.kind) {
    Kind.CLOCK -> ClockWidget(tile, tablet)
    Kind.WORLD_CLOCK -> WorldClockWidget(tile)
    Kind.CALENDAR -> CalendarWidget(tile)
    Kind.AGENDA -> AgendaWidget(tile)
    Kind.TIMER -> TimerWidget(tile)
    Kind.NOTE -> NoteWidget(tile)
    Kind.WEATHER -> WeatherWidget(tile)
    Kind.MEDIA -> MediaWidget(tile, preferences.colour)
    Kind.LYRICS -> LyricsWidget(tile)
    Kind.STAT -> StatWidget(tile)
    Kind.GRAPH -> GraphWidget(tile)
    Kind.PROCESSES -> ProcessesWidget()
    Kind.DRIVES -> DrivesWidget()
    Kind.MIXER -> MixerWidget(preferences.colour)
    Kind.SONAR -> SonarWidget(preferences.colour)
    Kind.ROUTING -> RoutingWidget()
    Kind.KEYS -> KeysWidget(tile, preferences.colour)
    Kind.BATTERIES -> BatteriesWidget(tile, tablet, preferences.lowBattery)
    Kind.AGENTS -> AgentsWidget()
    Kind.LIMITS -> LimitsWidget()
    Kind.TOKENS -> TokensWidget()
    Kind.WINDOWS -> WindowsWidget(tile)
    Kind.DOCKER -> DockerWidget(tile)
    Kind.GITHUB -> GitHubWidget(tile)
    Kind.MONITORS -> MonitorsWidget(tile)
    Kind.NETWORK -> NetworkWidget(tile)
    Kind.PRIVACY -> PrivacyWidget(tile)
    Kind.CLIPBOARD -> ClipboardWidget(tile)
    Kind.GAMES -> GamesWidget(tile)
    Kind.DISCORD -> DiscordWidget(tile, preferences.colour)
    Kind.STARTUP -> StartupWidget(tile)
    Kind.MACHINE -> MachineWidget()
    Kind.TRACKPAD -> TrackpadWidget(tile)
    Kind.TYPING -> TypingWidget()
    Kind.EXTRA_SCREEN -> ExtraScreenWidget()
    Kind.POWER -> PowerWidget()
    Kind.HOME_ASSISTANT, Kind.HOME_DASHBOARD, Kind.HOME_VOICE, Kind.PRINTERS, Kind.MQTT -> HouseWidgets(tile)
    Kind.OBS, Kind.OUTPUTS, Kind.VOICE, Kind.SPECTRUM, Kind.SOUNDBOARD, Kind.RADIO, Kind.CONSOLE, Kind.ON_AIR -> StudioWidgets(tile, preferences)
    Kind.PLEX, Kind.JELLYFIN, Kind.PHOTOS, Kind.CAMERA, Kind.LISTEN, Kind.TABLET_MIC -> LibraryWidgets(tile, preferences)
    Kind.STOCKS, Kind.CRYPTO, Kind.RATES, Kind.NEWS, Kind.WEBSITES, Kind.PUSHED, Kind.INBOX, Kind.PICTURE, Kind.WEB_PAGE -> WebWidgets(tile, preferences)
    Kind.MAIL, Kind.SLACK, Kind.TRELLO, Kind.GITEA, Kind.STARS, Kind.FRIENDS -> PeopleWidgets(tile, preferences)
    Kind.MODELS, Kind.HERMES -> AssistantsWidgets(tile, preferences)
    Kind.RULES, Kind.OUTPUT, Kind.SCREEN_TIME, Kind.JOBS -> RoutinesWidgets(tile, preferences)
    Kind.SENSES -> SensesWidget()
    Kind.VOICE_COMMANDS -> VoiceCommandsWidget()
    Kind.DICTATION, Kind.APP_KEYS, Kind.PC_NOTICES -> BridgeWidgets(tile, preferences)
    Kind.DIAL, Kind.WORDS, Kind.PROGRESS, Kind.NEXT_UP, Kind.PRAYER, Kind.MOON, Kind.FOCUS, Kind.WATER, Kind.COUNTER, Kind.HABITS, Kind.BREATHE, Kind.QUOTE, Kind.PET, Kind.TITLE, Kind.STACK, Kind.PAGES, Kind.TABLET_APPS, Kind.COMPUTERS -> DeskWidgets(tile, preferences, tablet)
}
