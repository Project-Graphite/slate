package com.projectgraphite.slate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.ONE_APP
import com.projectgraphite.slate.board.TIMER_SHOWS
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.Traffic
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.nearest
import com.projectgraphite.slate.link.SavedPlace
import com.projectgraphite.slate.link.title
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.widgets.CalendarSources
import com.projectgraphite.slate.widgets.glyph
import com.projectgraphite.slate.widgets.hiddenApps
import com.projectgraphite.slate.widgets.hiding
import com.projectgraphite.slate.widgets.title
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.put

class SharedSheet(private val of: Kind) : Sheet(of.title) {
    override val tiles = listOf(Tile("shared-$of", of, 0, 0))

    @Composable
    override fun ColumnScope.Content() = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(18.dp)) { SharedSettings(of) }
}

@Composable
fun SharedSettings(kind: Kind, tile: Tile? = null) = when (kind) {
    Kind.BATTERIES -> BatterySettings()
    Kind.NETWORK -> NetworkSettings()
    Kind.WEATHER -> WeatherPlaces()
    Kind.CALENDAR, Kind.AGENDA -> CalendarSources()
    Kind.PRIVACY -> MicrophoneApps()
    Kind.OUTPUTS -> Ducking()
    Kind.SOUNDBOARD -> OwnSoundsSettings()
    Kind.EXTRA_SCREEN -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        One("extraAlways")
        One("extraFollows")
    }
    Kind.PRAYER -> PrayerSettings()
    Kind.FOCUS -> FocusSettings()
    Kind.TIMER -> if (tile == null || tile[TIMER_SHOWS] == "alarm") AlarmSettings() else Unit
    else -> Unit
}

@Composable
fun SettingRow(name: String, icon: String?, onClick: (() -> Unit)?, detail: String = "", tools: @Composable RowScope.() -> Unit) = Row(
    Modifier.fillMaxWidth().clip(ControlShape).background(LocalPalette.current.raised), Arrangement.spacedBy(2.dp), Alignment.CenterVertically,
) {
    val palette = LocalPalette.current
    Row(
        Modifier.weight(1f).then(if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = rememberPress(onClick))).heightIn(min = 52.dp).padding(horizontal = 14.dp, vertical = 6.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        if (icon != null) Glyph(icon, tint = palette.muted, size = 20.dp)
        Column(Modifier.weight(1f)) {
            Line(name, style = Type.label)
            if (detail.isNotEmpty()) Line(detail, style = Type.small, color = palette.muted)
        }
    }
    tools()
}

@Composable
private fun Rows(title: String, content: @Composable () -> Unit) = Titled(title) { Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { content() } }

@Composable
private fun BatterySettings() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val batteries by slate.link.topics.batteries.value.collectAsStateWithLifecycle()
    val board by slate.store.board.collectAsStateWithLifecycle()
    Titled("Low battery") {
        Segments(listOf(10, 20, 30).map { "$it" to "$it%" }, "${nearest(listOf(10, 20, 30), board.preferences.lowBattery)}") { level -> slate.store.change { it.copy(preferences = it.preferences.copy(lowBattery = level.toInt())) } }
    }
    Rows("Devices") {
        if (batteries.isNullOrEmpty()) Text("No battery levels reported yet", color = LocalPalette.current.muted, style = Type.small)
        batteries.orEmpty().forEach { battery ->
            val set = { change: JsonObjectBuilder.() -> Unit ->
                slate.act("batteries.set") {
                    put("name", battery.name)
                    change()
                }
            }
            SettingRow(battery.title, battery.glyph, { sheets.open(BatterySetupSheet(battery.name)) }) {
                GlyphButton("pin", if (battery.pinned) "Unpin ${battery.title}" else "Pin ${battery.title}", active = battery.pinned) { set { put("pinned", !battery.pinned) } }
                GlyphButton("eye", if (battery.hidden) "Show ${battery.title}" else "Hide ${battery.title}", active = !battery.hidden) { set { put("hidden", !battery.hidden) } }
            }
        }
    }
}

@Composable
private fun NetworkSettings() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val board by slate.store.board.collectAsStateWithLifecycle()
    Titled("Speed units") {
        Picks(Traffic.entries.map { it.name to it.title }, board.preferences.units.network.name) { chosen -> slate.store.change { it.copy(preferences = it.preferences.run { copy(units = units.copy(network = Traffic.valueOf(chosen))) }) } }
    }
    val network by slate.link.topics.network.value.collectAsStateWithLifecycle()
    val known = network ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
    var target by remember { mutableStateOf("") }
    Rows("Watched hosts") {
        known.targets.forEach { watched ->
            SettingRow(watched.title(), null, null) { GlyphButton("trash", "Stop watching ${watched.title()}") { slate.act("network.remove") { put("target", watched.name) } } }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            TextBox(target, "Host, IP address or web address", Modifier.weight(1f), keyboard = KeyboardType.Uri, draft = false) { target = it }
            GlyphButton("plus", "Watch it", enabled = target.isNotBlank()) {
                slate.scope.launch { if (slate.perform("network.add") { put("target", target.trim()) }) target = "" }
            }
        }
    }
    Rows("Wake a device") {
        known.wake.forEach { device -> SettingRow(device.name, "power", { sheets.open(WakeDeviceSheet(device.mac)) }, device.mac) {} }
        TextButton("Add a device", Modifier.fillMaxWidth(), "plus") { sheets.open(WakeDeviceSheet()) }
    }
}

@Composable
private fun WeatherPlaces() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val weather by slate.link.topics.weather.value.collectAsStateWithLifecycle()
    val place = { act: String, saved: SavedPlace -> slate.act(act) { put("place", wire.encodeToJsonElement(SavedPlace.serializer(), saved.copy(temp = null, code = null, day = null))) } }
    Rows("Places") {
        weather?.places.orEmpty().forEach { saved ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Choice(saved.name, saved.name == weather?.place, Modifier.weight(1f)) { place("place", saved) }
                GlyphButton("trash", "Remove ${saved.name}") { place("place.forget", saved) }
            }
        }
        TextButton("Add a place", Modifier.fillMaxWidth(), "plus") { sheets.open(PlacesSheet()) }
    }
}

@Composable
private fun MicrophoneApps() {
    val slate = LocalSlate.current
    val privacy by slate.link.topics.privacy.value.collectAsStateWithLifecycle()
    val quiet = slate.store.board.collectAsStateWithLifecycle().value.preferences.quietApps
    val apps = (privacy?.mic.orEmpty() + quiet).distinct().sorted()
    Titled("Microphone apps") {
        if (apps.isEmpty()) Text("No app is using the microphone.", color = LocalPalette.current.muted, style = Type.small)
        Chips {
            apps.forEach { app ->
                Choice(app, app !in quiet) { slate.store.change { it.copy(preferences = it.preferences.copy(quietApps = if (app in quiet) quiet - app else quiet + app)) } }
            }
        }
    }
}

@Composable
private fun Ducking() {
    val slate = LocalSlate.current
    val devices by slate.link.topics.studio.devices.value.collectAsStateWithLifecycle()
    val duck = devices?.duck ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
    Switched("Lower app volume while you talk", duck.on) { on -> slate.act("device.duck") { put("on", on) } }
    if (!duck.on) return
    val levels = (listOf(0, 10, 20, 30, 50, 70) + duck.percent).distinct().sorted()
    Stepped("Lowered to", levels.map { "$it" to "$it%" }, "${duck.percent}") { level -> slate.act("device.duck") { put("percent", level.toInt()) } }
    Titled("Lowered apps") {
        val apps = asked("No app is playing sound") { slate.listed<String>("audio.apps") }
        Chips {
            Choice("Every other app", duck.apps.isEmpty()) { slate.act("device.duck") { put("every", true) } }
            (apps.orEmpty() + duck.apps).distinct().forEach { app -> Choice(app, app in duck.apps) { slate.act("device.duck") { put("app", app) } } }
        }
    }
}

@Composable
private fun AlarmSettings() {
    val slate = LocalSlate.current
    val kept = clocks() ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
    Switched("Wake this PC for alarms", kept.wake) { wake -> slate.pad("alarm.wake") { put("on", wake) } }
    kept.wakeProblem?.let { Text(it, color = LocalPalette.current.danger) }
}

@Composable
fun MixerApps(tile: Tile) {
    val slate = LocalSlate.current
    val sound by slate.link.topics.sound.value.collectAsStateWithLifecycle()
    val hidden = tile.hiddenApps
    val apps = (sound?.apps.orEmpty().map { it.name } + hidden).distinct().filter { it != "System sounds" || it in hidden }
    if (apps.isNotEmpty() && tile[ONE_APP].isBlank()) Titled("Apps") {
        Chips { apps.forEach { app -> Choice(app, app !in hidden) { slate.store.changeTile(tile.id) { it.hiding(if (app in hidden) hidden - app else hidden + app) } } } }
    }
}
