package com.projectgraphite.slate.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Traffic
import com.projectgraphite.slate.widgets.PingGraph
import com.projectgraphite.slate.widgets.linkSpeed
import com.projectgraphite.slate.widgets.reading
import com.projectgraphite.slate.widgets.status
import com.projectgraphite.slate.widgets.title
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

fun isMac(text: String): Boolean = text.trim().let { mac ->
    mac.all { it.isDigit() || it.lowercaseChar() in 'a'..'f' || it in ":-." } && mac.filterNot { it in ":-." }.length == 12
}

@Composable
private fun Fact(name: String, value: String) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    Line(name, Modifier.weight(1f), color = LocalPalette.current.muted)
    Line(value, style = Type.strong)
}

class NetworkSheet : Sheet("Network", wide = true) {
    override val topics = listOf("network")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val scope = rememberCoroutineScope()
        val network by slate.link.topics.network.value.collectAsStateWithLifecycle()
        var target by remember { mutableStateOf("") }
        val known = network ?: return Text("Waiting for the PC", color = palette.muted)
        Heading("Connection")
        Fact("State", known.status())
        known.link?.let { link ->
            Fact(if (link.kind == "wifi") "Wi-Fi" else "Ethernet", link.name)
            link.signal?.let { Fact("Signal", "$it%") }
            linkSpeed(link.speed).ifEmpty { null }?.let { Fact("Speed", it) }
            Fact("Address of the PC", link.ip)
            link.router?.let { router ->
                Fact("Router", listOfNotNull(router, link.ms?.let { "$it ms" }).joinToString(", "))
                TextButton("Open the router page on the PC", Modifier.fillMaxWidth(), "link") { slate.act("link") { put("url", "http://$router") } }
            }
        } ?: Text("The PC has no home or office network.", color = palette.muted)
        val board by slate.store.board.collectAsStateWithLifecycle()
        Heading("Speeds in")
        Options(Traffic.entries, board.preferences.units.network, { it.title }) { chosen -> slate.store.change { it.copy(preferences = it.preferences.run { copy(units = units.copy(network = chosen)) }) } }
        Heading("Watched hosts")
        known.targets.forEach { watched ->
            Row(
                Modifier.fillMaxWidth().clip(ControlShape).clickable { sheets.open(TargetSheet(watched.name)) }.heightIn(min = 56.dp),
                Arrangement.spacedBy(12.dp),
                Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Line(watched.title())
                    Line(watched.loss?.let { "$it% lost" } ?: "Checking", style = Type.small, color = if ((watched.loss ?: 0) > 0) palette.danger else palette.muted)
                }
                PingGraph(watched.history, Modifier.weight(1f).height(36.dp))
                Line(watched.reading(), style = Type.strong)
                Glyph("more", tint = palette.faint, size = 16.dp)
            }
        }
        TextBox(target, "Host, IP address or web address", keyboard = KeyboardType.Uri) { target = it }
        TextButton("Watch it", Modifier.fillMaxWidth(), "plus", enabled = target.isNotBlank()) {
            scope.launch { if (slate.perform("network.add") { put("target", target.trim()) }) target = "" }
        }
        Heading("Wake a device")
        known.wake.forEach { device ->
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f).clickable { sheets.open(WakeDeviceSheet(device.mac)) }.padding(vertical = 6.dp)) {
                    Line(device.name)
                    Line(device.mac, style = Type.small, color = palette.muted)
                }
                TextButton("Wake", icon = "power", strong = true) { slate.act("network.wake") { put("mac", device.mac) } }
                GlyphButton("edit", "Change ${device.name}") { sheets.open(WakeDeviceSheet(device.mac)) }
            }
        }
        TextButton("Add a device", Modifier.fillMaxWidth(), "plus") { sheets.open(WakeDeviceSheet()) }
    }
}

class TargetSheet(private val name: String) : Sheet("Watched host") {
    override val topics = listOf("network")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val palette = LocalPalette.current
        val network by slate.link.topics.network.value.collectAsStateWithLifecycle()
        val target = network?.targets?.firstOrNull { it.name == name } ?: return Text("Waiting for the PC", color = palette.muted)
        Line(target.title(), style = Type.headline)
        PingGraph(target.history, Modifier.fillMaxWidth().height(140.dp))
        Fact("Now", target.reading())
        target.avg?.let { Fact("Average", "$it ms") }
        target.loss?.let { Fact("Lost", "$it%") }
        target.code?.let { Fact("Web status", "$it") }
        if (target.web) TextButton("Open it on the PC", Modifier.fillMaxWidth(), "link") { slate.act("link") { put("url", target.name) } }
        HoldButton("Hold to stop watching", Modifier.fillMaxWidth(), "trash") {
            scope.launch { if (slate.perform("network.remove") { put("target", target.name) }) sheets.back() }
        }
    }
}

class WakeDeviceSheet(private val mac: String? = null) : Sheet(if (mac == null) "Add a device" else "Device") {
    override val topics = listOf("network")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val scope = rememberCoroutineScope()
        val palette = LocalPalette.current
        val saved = slate.link.topics.network.value.value?.wake?.firstOrNull { it.mac == mac }
        var name by remember { mutableStateOf(saved?.name.orEmpty()) }
        var address by remember { mutableStateOf(mac.orEmpty()) }
        TextBox(name, "Name") { name = it.take(40) }
        if (mac == null) TextBox(address, "MAC address, like AA:BB:CC:DD:EE:FF") { address = it.take(17) }
        else Fact("MAC address", mac)
        TextButton("Save", Modifier.fillMaxWidth(), "check", strong = true, enabled = name.isNotBlank() && isMac(address)) {
            scope.launch {
                if (slate.perform("network.save") {
                        put("name", name.trim())
                        put("mac", address.trim())
                    }
                ) sheets.back()
            }
        }
        TextButton("Wake it", Modifier.fillMaxWidth(), "power", enabled = isMac(address)) { slate.act("network.wake") { put("mac", address.trim()) } }
        Text("The device must have wake-on-LAN switched on and be on the same network as the PC.", color = palette.muted, style = Type.small)
        if (mac != null) HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            scope.launch { if (slate.perform("network.forget") { put("mac", mac) }) sheets.back() }
        }
    }
}
