package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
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
import com.projectgraphite.slate.ui.LocalHold
import com.projectgraphite.slate.ui.LocalSetUp
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.LocalStill
import com.projectgraphite.slate.ui.Looked
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.offers
import com.projectgraphite.slate.board.uses
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.Mend
import com.projectgraphite.slate.ui.LocalTile
import com.projectgraphite.slate.ui.Starter
import com.projectgraphite.slate.ui.heldFor
import com.projectgraphite.slate.ui.WidgetHold
import com.projectgraphite.slate.ui.starters
import com.projectgraphite.slate.ui.switchOn

@Composable
fun Widget(tile: Tile, preferences: Preferences, tablet: Power) {
    val own = remember(tile.options) { WIDGET_LOOKS.associate { it.key to tile[it] }.filterValues(String::isNotEmpty) }
    val shown = remember(preferences, own) { preferences.over(own) }
    val sheets = LocalSheets.current
    val setUp = LocalSetUp.current
    val around = LocalTile.current
    val still = LocalStill.current
    val slate = LocalSlate.current
    val held = remember(tile.id) { WidgetHold().takeIf { slate.store.board.value.tileOf(tile.id) != null } }?.takeUnless { still }
    val holding = held?.let { Modifier.heldFor(it, setUp?.let { open -> { open(tile, around) } }) } ?: Modifier
    val body = @Composable {
        val density = LocalDensity.current
        CompositionLocalProvider(LocalTile provides tile, LocalSheets provides remember(sheets, tile.id) { sheets.of(tile.id) }, LocalHold provides (held ?: LocalHold.current), LocalDensity provides Density(density.density, density.fontScale * tile[TEXT_SIZE].toInt() / 100)) {
            val topics = slate.link.topics
            val off by topics.off.value.collectAsStateWithLifecycle()
            if (still && tile.kind in starters) Starter(tile.kind.icon, tile.name.ifEmpty { tile.kind.title })
            else if (topics.offers(tile.kind, off)) Content(tile, shown, tablet)
            else Card(title = tile.kind.title) {
                val mod = off?.behind(topics.uses(tile.kind))
                Mend(if (mod == null || mod.name == tile.kind.title) "Switched off" else "${mod.name} is off", mod?.let(::switchOn))
            }
        }
    }
    Box(Modifier.fillMaxSize().then(holding)) { if (own.isEmpty()) body() else Looked(shown, body) }
}

@Composable
private fun Content(tile: Tile, preferences: Preferences, tablet: Power) = when (tile.kind) {
    Kind.CLOCK -> ClockWidget(tile, tablet)
    Kind.CALENDAR -> CalendarWidget(tile)
    Kind.AGENDA -> AgendaWidget(tile)
    Kind.TIMER -> TimerWidget(tile)
    Kind.FOCUS -> FocusWidget()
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
    Kind.WINDOWS -> WindowsWidget(tile)
    Kind.MONITORS -> MonitorsWidget(tile)
    Kind.NETWORK -> NetworkWidget(tile)
    Kind.PRIVACY -> PrivacyWidget(tile)
    Kind.CLIPBOARD -> ClipboardWidget(tile)
    Kind.GAMES -> GamesWidget(tile)
    Kind.DOWNLOADS -> DownloadsWidget()
    Kind.DISCORD -> DiscordWidget(tile, preferences.colour)
    Kind.CHAT -> ChatWidget(tile, preferences.colour)
    Kind.TRACKPAD -> TrackpadWidget(tile)
    Kind.COUCH -> CouchWidget()
    Kind.TYPING -> TypingWidget()
    Kind.EXTRA_SCREEN -> ExtraScreenWidget()
    Kind.WINDOW_PART -> WindowPartWidget(tile, preferences.colour)
    Kind.POWER -> PowerWidget(tile)
    Kind.OBS, Kind.OUTPUTS, Kind.VOICE, Kind.SOUNDBOARD -> StudioWidgets(tile)
    Kind.PHOTOS -> PhotosWidget(tile, preferences.colour)
    Kind.WEB_PAGE -> WebPageWidget(tile)
    Kind.FRIENDS -> FriendsWidget(tile)
    Kind.MOD -> ModWidget(tile)
    Kind.RULES -> RulesWidget()
    Kind.SENSES -> SensesWidget()
    Kind.VOICE_COMMANDS -> VoiceCommandsWidget()
    Kind.DICTATION -> DictationWidget()
    Kind.APP_KEYS -> AppKeysWidget(tile, preferences.colour)
    Kind.PRAYER, Kind.PET, Kind.TITLE, Kind.STACK, Kind.IN_USE, Kind.PAGES -> DeskWidgets(tile, preferences, tablet)
}
