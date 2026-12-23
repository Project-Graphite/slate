package com.projectgraphite.slate.widgets
import androidx.compose.runtime.remember
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.MQTT_ACTIONS
import com.projectgraphite.slate.board.MQTT_CONNECTION
import com.projectgraphite.slate.board.MQTT_VALUES
import com.projectgraphite.slate.board.PRINTER_CAMERA
import com.projectgraphite.slate.board.PRINTER_FILE
import com.projectgraphite.slate.board.PRINTER_HEATS
import com.projectgraphite.slate.board.PRINTER_NAME
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.named
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.PrinterState
import com.projectgraphite.slate.link.duration
import com.projectgraphite.slate.ui.Bar
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MqttActions
import com.projectgraphite.slate.ui.MqttSheet
import com.projectgraphite.slate.ui.MqttStatus
import com.projectgraphite.slate.ui.MqttValues
import com.projectgraphite.slate.ui.PrinterSheet
import com.projectgraphite.slate.ui.PrintersSheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.decodeImage
import com.projectgraphite.slate.ui.onScreen
import com.projectgraphite.slate.ui.rememberTick
import kotlinx.coroutines.delay
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

@Composable
fun Camera(printer: String, every: Long, modifier: Modifier = Modifier) {
    val link = LocalSlate.current.link
    val shown = onScreen()
    val picture by produceState<ImageBitmap?>(null, printer, shown) {
        while (shown) {
            value = try {
                decodeImage(Base64.decode(link.act("printer.picture") { put("id", printer) }.jsonPrimitive.content, Base64.DEFAULT))
            } catch (_: ActionFailed) {
                null
            }
            delay(every)
        }
    }
    picture?.let { Image(it, "Camera picture", modifier.clip(ControlShape), contentScale = ContentScale.Fit) }
}

@Composable
fun PrinterSummary(printer: PrinterState, tile: Tile?) {
    val palette = LocalPalette.current
    val link = LocalSlate.current.link
    rememberTick(if (printer.printing) 1_000 else 60_000)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Line(printer.name, Modifier.weight(1f), Type.strong)
        Line(printer.summary(), style = Type.small, color = palette.muted)
    }
    if (!printer.connected) return Line(printer.why, style = Type.small, color = palette.muted)
    if (printer.busy) printer.progress?.let { Bar(it / 100f, Modifier.fillMaxWidth().height(8.dp)) }
    val now = link.pcNow()
    printer.secondsLeft(now)?.let { left ->
        Line("${duration(left)} left, done at ${clockTime(System.currentTimeMillis() + left * 1_000)}", style = Type.small)
    }
    val details = listOfNotNull(
        printer.layer?.let { "Layer $it" + printer.layers?.let { all -> " of $all" }.orEmpty() },
        printer.file.takeIf { tile?.shows(PRINTER_FILE) != false },
    ).joinToString(", ")
    if (details.isNotEmpty()) Line(details, style = Type.small, color = palette.muted)
    if (tile?.shows(PRINTER_HEATS) != false && printer.heats.isNotEmpty()) Line(printer.heats.joinToString("  ") { "${it.name} ${it.reading()}" }, style = Type.small, color = palette.muted)
    printer.message?.let { Line(it, style = Type.small, color = palette.danger) }
}

@Composable
fun PrintersWidget(tile: Tile) {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val known by slate.link.topics.house.printers.value.collectAsStateWithLifecycle()
    val wanted = tile[PRINTER_NAME].trim()
    val printers = remember(known, wanted) { known?.printers.orEmpty().filter { wanted.isEmpty() || it.name.equals(wanted, ignoreCase = true) } }
    Card(title = "Printers", detail = printers.singleOrNull()?.let { PrinterSheet(it.id, it.name) } ?: PrintersSheet()) {
        if (known == null) return@Card Hint("Waiting for the PC")
        if (printers.isEmpty()) return@Card Hint(if (wanted.isEmpty()) "Add a printer in Slate on the PC, under Mods" else "No printer is called $wanted")
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            printers.forEach { printer ->
                Column(
                    Modifier.fillMaxWidth().clip(ControlShape).clickable { sheets.open(PrinterSheet(printer.id, printer.name)) }.heightIn(min = 48.dp),
                    Arrangement.spacedBy(6.dp),
                ) {
                    PrinterSummary(printer, tile)
                    if (tile.shows(PRINTER_CAMERA) && printer.connected) Camera(printer.id, 10_000, Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
fun MqttWidget(tile: Tile) {
    val known by LocalSlate.current.link.topics.house.mqtt.value.collectAsStateWithLifecycle()
    val value = named(tile[MQTT_VALUES])
    val action = named(tile[MQTT_ACTIONS])
    Card(title = "MQTT", detail = MqttSheet()) {
        val mqtt = known ?: return@Card Hint("Waiting for the PC")
        if (mqtt.state == "setup" || mqtt.values.isEmpty() && mqtt.actions.isEmpty()) return@Card Hint(mqtt.why.ifEmpty { "Add values and actions in Slate on the PC, under Mods" })
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            if (tile.shows(MQTT_CONNECTION)) MqttStatus(mqtt)
            MqttValues(mqtt.values.filter { value(it.name) })
            MqttActions(mqtt.actions.filter { action(it.name) })
        }
    }
}
