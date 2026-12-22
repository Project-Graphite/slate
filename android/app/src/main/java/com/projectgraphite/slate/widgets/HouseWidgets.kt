package com.projectgraphite.slate.widgets

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.Chosen
import com.projectgraphite.slate.board.HOUSE_ENTITIES
import com.projectgraphite.slate.board.HOUSE_LAYOUT
import com.projectgraphite.slate.board.HOUSE_TAP
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Kind
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.chosenEntities
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.HaEntity
import com.projectgraphite.slate.link.HaListed
import com.projectgraphite.slate.link.MqttAction
import com.projectgraphite.slate.link.PrinterChoice
import com.projectgraphite.slate.link.domain
import com.projectgraphite.slate.link.entityIcon
import com.projectgraphite.slate.link.lit
import com.projectgraphite.slate.link.risky
import com.projectgraphite.slate.link.says
import com.projectgraphite.slate.link.switchable
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.HaPickSheet
import com.projectgraphite.slate.ui.HaSheet
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberHome
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

val houseKeys = emptyList<Ready>()

private fun held(yes: Boolean) = if (yes) arrayOf("held" to JsonPrimitive(true)) else emptyArray()

private fun entityKey(label: String, id: String, careful: Boolean) = Ready(
    "Home Assistant",
    label,
    entityIcon(id),
    does("ha.toggle", "entity" to JsonPrimitive(id), *held(careful)),
    careful = careful,
    topics = { listOf(house.home) },
) {
    rememberHome(listOf(id))?.entities?.get(id)?.let { Face(on = it.lit(id), icon = entityIcon(id, it.state), note = it.says(id).ifEmpty { null }) }
}

private fun printerKey(label: String, printer: String, act: String, icon: String, careful: Boolean) = Ready(
    "Printers",
    label,
    icon,
    does(act, "id" to JsonPrimitive(printer), *held(careful)),
    careful = careful,
    topics = { listOf(house.printers) },
) {
    val printers by link.topics.house.printers.value.collectAsStateWithLifecycle()
    printers?.printers?.firstOrNull { it.id == printer }?.let { Face(on = act == "printer.light" && it.light == true, note = it.summary()) }
}

private fun mqttKey(label: String, id: String, careful: Boolean) = Ready(
    "MQTT",
    label,
    "wifi",
    does("mqtt.send", "id" to JsonPrimitive(id), *held(careful)),
    careful = careful,
    topics = { listOf(house.mqtt) },
) {
    val mqtt by link.topics.house.mqtt.value.collectAsStateWithLifecycle()
    mqtt?.let { known ->
        val action = known.actions.firstOrNull { it.id == id }
        if (known.state == "connected") Face(on = action?.on == true, note = action?.on?.let { if (it) "On" else "Off" }) else Face(note = known.summary())
    }
}

fun houseReady(action: KeyAction): Ready? {
    if (action !is KeyAction.Do) return null
    val with = { key: String -> (action.with[key] as? JsonPrimitive)?.contentOrNull.orEmpty() }
    val careful = (action.with["held"] as? JsonPrimitive)?.booleanOrNull == true
    return when (action.act) {
        "ha.toggle" -> entityKey("", with("entity"), careful)
        "printer.pause" -> printerKey("", with("id"), action.act, "pause", careful)
        "printer.resume" -> printerKey("", with("id"), action.act, "play", careful)
        "printer.stop" -> printerKey("", with("id"), action.act, "close", careful)
        "printer.light" -> printerKey("", with("id"), action.act, "bulb", careful)
        "mqtt.send" -> mqttKey("", with("id"), careful)
        else -> null
    }
}

private suspend inline fun <reified T> Slate.offered(action: String): List<T> = try {
    wire.decodeFromJsonElement(link.act(action))
} catch (_: ActionFailed) {
    emptyList()
}

suspend fun Slate.houseChoices(): List<Ready> =
    offered<HaListed>("ha.entities").filter { switchable(it.id) }.map { entityKey(it.name.ifEmpty { it.id }, it.id, it.guarded) } +
        offered<PrinterChoice>("printer.list").flatMap {
            listOf(
                printerKey("Pause ${it.name}", it.id, "printer.pause", "pause", false),
                printerKey("Resume ${it.name}", it.id, "printer.resume", "play", true),
                printerKey("Stop ${it.name}", it.id, "printer.stop", "close", true),
                printerKey("Light on ${it.name}", it.id, "printer.light", "bulb", false),
            )
        } +
        offered<MqttAction>("mqtt.actions").filter { it.kind != "slider" }.map { mqttKey(it.name, it.id, !it.tap) }

@Composable
fun HouseWidgets(tile: Tile) {
    when (tile.kind) {
        Kind.HOME_ASSISTANT -> EntitiesWidget(tile)
        Kind.HOME_DASHBOARD -> DashboardWidget(tile)
        Kind.HOME_VOICE -> VoiceWidget(tile)
        Kind.PRINTERS -> PrintersWidget(tile)
        else -> MqttWidget(tile)
    }
}

@Composable
private fun EntitiesWidget(tile: Tile) {
    val chosen = chosenEntities(tile[HOUSE_ENTITIES])
    val home = rememberHome(chosen.map { it.id })
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    Card(title = "Home Assistant", detail = HaPickSheet(tile.id)) {
        if (home?.state == "setup") return@Card Hint(home.why)
        if (chosen.isEmpty()) return@Card Hint("Tap to choose what to show")
        if (home == null) return@Card Hint("Waiting for the PC")
        if (home.state == "error") return@Card Hint(home.why)
        val press = { entry: Chosen, entity: HaEntity? ->
            if (entity != null && !entity.gone && tile[HOUSE_TAP] == "use" && switchable(entry.id) && !entity.risky(entry.id)) slate.act("ha.toggle") { put("entity", entry.id) }
            else sheets.open(HaSheet(entry.id, entry.name.ifEmpty { entity?.name ?: entry.id }))
        }
        val open = { entry: Chosen, entity: HaEntity? -> sheets.open(HaSheet(entry.id, entry.name.ifEmpty { entity?.name ?: entry.id })) }
        if (tile[HOUSE_LAYOUT] == "list") LazyColumn(Modifier.fillMaxSize()) {
            items(chosen, { it.id }) { entry -> Entity(entry, home.entities[entry.id], true, press, open) }
        }
        else LazyVerticalGrid(GridCells.Adaptive(112.dp), Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(chosen, { it.id }) { entry -> Entity(entry, home.entities[entry.id], false, press, open) }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Entity(entry: Chosen, entity: HaEntity?, row: Boolean, press: (Chosen, HaEntity?) -> Unit, open: (Chosen, HaEntity?) -> Unit) {
    val palette = LocalPalette.current
    val on = entity?.lit(entry.id) == true
    val ink = if (on && !row) palette.onInk else palette.ink
    val quiet = if (on && !row) palette.onInk else palette.muted
    val name = entry.name.ifEmpty { entity?.name ?: entry.id }
    val says = entity?.says(entry.id) ?: ""
    val touch = Modifier.clip(ControlShape).combinedClickable(onLongClickLabel = "Controls", onLongClick = { open(entry, entity) }) { press(entry, entity) }
    val icon = entityIcon(entry.id, entity?.state.orEmpty())
    if (row) Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).then(touch), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Glyph(icon, tint = if (on) palette.accent else palette.muted)
        Line(name, Modifier.weight(1f))
        Line(says, style = Type.small, color = palette.muted)
    }
    else Column(Modifier.fillMaxWidth().then(touch).background(if (on) palette.accent else palette.raised).padding(12.dp), Arrangement.spacedBy(4.dp)) {
        Glyph(icon, tint = ink)
        Line(name, style = Type.label, color = ink)
        Line(says, style = Type.small, color = quiet)
    }
}
