package com.projectgraphite.slate.ui

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Found
import com.projectgraphite.slate.link.PC_PORT
import com.projectgraphite.slate.link.PairState
import kotlinx.coroutines.delay

private const val CLOSED = "Press “Pair a device” in Slate on the PC first, under Devices"

@Composable
fun PairScreen() {
    val link = LocalSlate.current.link
    val pairing by link.pairing.collectAsStateWithLifecycle()
    Box(Modifier.fillMaxSize().imePadding(), Alignment.Center) {
        Column(
            Modifier.widthIn(max = 520.dp).fillMaxWidth().verticalScroll(rememberScrollState()).padding(24.dp),
            Arrangement.spacedBy(16.dp),
        ) {
            when (val now = pairing) {
                is PairState.Compare -> {
                    Text("Does ${now.pc} show this code?", style = Type.title)
                    Figure(now.code, Modifier.fillMaxWidth().height(120.dp))
                    Text("Slate on the PC is asking whether to pair. If both codes match, choose OK or Pair there.", color = LocalPalette.current.muted)
                    TextButton("Cancel", onClick = link::cancelPairing)
                }
                is PairState.Working -> {
                    Text("Contacting ${now.pc}", style = Type.title)
                    TextButton("Cancel", onClick = link::cancelPairing)
                }
                is PairState.Failed -> {
                    Text("Not paired", style = Type.title)
                    Text(now.reason, color = LocalPalette.current.muted)
                    TextButton("Back", strong = true, onClick = link::cancelPairing)
                }
                PairState.Idle -> {
                    Search()
                    if (link.adding.collectAsStateWithLifecycle().value) TextButton("Back to the board") { link.addAnother(false) }
                }
            }
        }
    }
}

@Composable
private fun Search() {
    val link = LocalSlate.current.link
    val context = LocalContext.current
    val palette = LocalPalette.current
    val found = remember { mutableStateMapOf<String, Found>() }
    var address by rememberSaveable { mutableStateOf("") }
    var allowed by remember { mutableIntStateOf(0) }
    var refused by remember { mutableStateOf(false) }
    val activity = LocalActivity.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        if (!it && refused && activity?.shouldShowRequestPermissionRationale(Manifest.permission.ACCESS_LOCAL_NETWORK) == false) {
            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
        }
        refused = !it
        allowed++
    }
    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 37 && context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) != PackageManager.PERMISSION_GRANTED) ask.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
    }
    LifecycleResumeEffect(Unit) {
        if (refused && context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED) {
            refused = false
            allowed++
        }
        onPauseOrDispose {}
    }
    LaunchedEffect(allowed) { link.finder.search().collect { found[it.fingerprint] = it } }
    Text("Pair with your PC", style = Type.title)
    if (refused) {
        Text("Slate may not reach devices on your network, so it cannot find the PC. Allow it here, or in Android's settings under Apps, Slate, Permissions.", color = palette.danger)
        TextButton("Allow") { ask.launch(Manifest.permission.ACCESS_LOCAL_NETWORK) }
    }
    Text("Start Slate on the PC. Use the same Wi-Fi, or a USB cable with USB cable switched on in Slate's window.", color = palette.muted)
    val cable by produceState<Found?>(null) {
        while (true) {
            value = link.onCable()
            delay(2_000)
        }
    }
    val late by produceState(false) {
        delay(10_000)
        value = true
    }
    if (found.isEmpty() && cable == null) {
        Line("Looking for a PC", color = palette.muted)
        if (late) Text("No PC has answered yet. Open Slate on the PC and look under Devices: it shows the address to type below, and says so when Windows keeps this device out.")
    }
    cable?.let { pc ->
        val known = found[pc.fingerprint]
        Choice(known?.name ?: pc.name, null, Modifier.fillMaxWidth(), if (known?.pairing != false) "USB cable" else CLOSED) { link.pair(pc.copy(name = known?.name ?: pc.name)) }
    }
    found.values.filter { it.fingerprint != cable?.fingerprint }.sortedBy { it.name }.forEach { pc ->
        Choice(pc.name, null, Modifier.fillMaxWidth(), if (pc.pairing) "Wi-Fi, ${pc.host}" else CLOSED) { link.pair(pc) }
    }
    Heading("Or enter the PC's address")
    TextBox(address, "192.168.1.20", keyboard = KeyboardType.Uri) { address = it }
    TextButton("Connect", enabled = address.isNotBlank()) { link.pair(Found(address.trim(), address.trim(), PC_PORT, "", true)) }
}
