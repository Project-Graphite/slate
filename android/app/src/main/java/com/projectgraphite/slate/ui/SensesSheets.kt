package com.projectgraphite.slate.ui

import android.Manifest
import android.content.pm.PackageManager
import android.hardware.Sensor
import android.provider.Settings
import android.text.format.DateUtils
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.Waiting
import com.projectgraphite.slate.board.Hold
import com.projectgraphite.slate.board.needs
import com.projectgraphite.slate.library.Understanding
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Automation
import com.projectgraphite.slate.link.Monitor
import com.projectgraphite.slate.link.Off
import com.projectgraphite.slate.sense.backCamera
import com.projectgraphite.slate.sense.upright
import com.projectgraphite.slate.tools.at
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.add
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.util.Base64
import kotlinx.coroutines.flow.filter

private enum class Which(val title: String, val fits: (Automation) -> Boolean) {
    ALL("All", { true }),
    ON("On", { it.on }),
    PLAIN("No camera", { "camera" !in it.needs }),
    RAN("Has run", { it.ran != null }),
    STUCK("Has a problem", { it.blocked != null || it.ran?.failed != null }),
}

@Composable
fun rememberAllowed(permission: String): Pair<Boolean, () -> Unit> {
    val slate = LocalSlate.current
    val context = LocalContext.current
    var granted by remember { mutableStateOf(context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        granted = it
        if (it) slate.senses.allowed() else slate.notify("Permission denied. Allow it in Android Settings under Apps > Slate > Permissions", false)
    }
    return granted to { ask.launch(permission) }
}

@Composable
fun allowed(permission: String, asking: String): Boolean {
    val (granted, ask) = rememberAllowed(permission)
    if (!granted) TextButton(asking, Modifier.fillMaxWidth(), onClick = ask)
    return granted
}

@Composable
private fun sensesAreOff(): Boolean {
    val slate = LocalSlate.current
    val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
    if (off?.topics?.contains("senses") != true) return false
    Titled("Senses is off") {
        Text("It uses no sensors or cameras.", color = LocalPalette.current.muted)
        TextButton("Switch Senses on", Modifier.fillMaxWidth(), strong = true) {
            slate.act("mods.turn") {
                put("id", "senses")
                put("on", true)
            }
        }
    }
    return true
}
@Composable
fun SensesArea() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val context = LocalContext.current
    val palette = LocalPalette.current
    val state by slate.link.topics.senses.state.value.collectAsStateWithLifecycle()
    var which by remember { mutableStateOf(Which.ALL) }
    var diagnosing by remember { mutableStateOf(false) }
    if (sensesAreOff()) return
    val known = state ?: return Text("Waiting for the PC", color = palette.muted)
    val automations = known.automations.filter { it.on || !it.covered }
    Halves(
        {
            LeavingCard(known.leaving)
            Titled("Automations") {
                Options(Which.entries, which, { "${it.title} ${automations.count(it.fits)}" }) { which = it }
                automations.filter(which.fits).groupBy { it.group }.forEach { (group, all) ->
                    Heading(group)
                    all.forEach { one ->
                        val trouble = one.blocked ?: one.ran?.failed
                        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                            SwitchRow(if (one.held) "${one.name}, on now" else one.name, trouble ?: one.about, one.on, Modifier.weight(1f), trouble != null) { on ->
                                slate.act("senses.enable") {
                                    put("id", one.id)
                                    put("on", on)
                                }
                            }
                            if (one.settings.isNotEmpty()) GlyphButton("settings", "Settings of ${one.name}") { sheets.open(AutomationSheet(one.id, one.name)) }
                            GlyphButton("play", "Try ${one.name}") { slate.act("senses.try") { put("id", one.id) } }
                        }
                    }
                }
            }
            if (known.leaving.on || automations.any { it.on }) HoldButton("Hold to turn off all automations", Modifier.fillMaxWidth()) { slate.act("senses.none") }
        },
    ) {
        Titled("Sensors") {
            Text((listOf(known.now.words) + known.now.states).joinToString(", "), color = palette.muted, style = Type.small)
            allowed(Manifest.permission.CAMERA, "Allow the camera")
        }
        Titled("Sensitivity") {
            known.sensors.forEach { sensor ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Text(sensor.title, Modifier.weight(0.7f), style = Type.label)
                    Box(Modifier.weight(1f)) {
                        Segments((1..5).map { "$it" to "$it" }, "${sensor.tuned}") { value ->
                            slate.act("senses.tune") {
                                put("sensor", sensor.id)
                                put("value", value.toInt())
                            }
                        }
                    }
                }
            }
        }
        if (context.backCamera() != null || slate.understanding.here) Titled("Camera") {
            if (context.backCamera() != null) TextButton("Scan text, a receipt or a cover", Modifier.fillMaxWidth(), "camera") { sheets.open(ScanSheet()) }
            if (slate.understanding.here) TextButton("Teach the camera what you do", Modifier.fillMaxWidth(), "eye") { sheets.open(SituationsSheet()) }
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Fold("Diagnostics", diagnosing) { diagnosing = !diagnosing }
            if (!diagnosing) return@Column
            Text("Monitor sensors for five minutes without running actions", color = palette.muted, style = Type.small)
            Chips {
                known.sensors.forEach { sensor ->
                    Choice(sensor.title, sensor.id in known.looking) {
                        slate.act("senses.look") {
                            putJsonArray("sensors") { (if (sensor.id in known.looking) known.looking - sensor.id else known.looking + sensor.id).forEach { add(it) } }
                        }
                    }
                }
            }
            known.heard.take(8).forEach { one ->
                Line("${DateUtils.formatDateTime(context, one.at, DateUtils.FORMAT_SHOW_TIME)}  ${one.title}", color = palette.muted, style = Type.small)
            }
            known.record?.let { recording ->
                SwitchRow("Record sensor data", "While Slate is on screen, all sensors and the front camera run continuously. Slate saves only a 16 × 12 grid of camera brightness values and no audio. Sensor data stays on your PC, where you can delete it.", recording, Modifier.fillMaxWidth()) { on ->
                    slate.act("senses.record") { put("on", on) }
                }
            }
        }
    }
}
private class AutomationSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("senses")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val state by slate.link.topics.senses.state.value.collectAsStateWithLifecycle()
        val one = state?.automations?.firstOrNull { it.id == id } ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        Text(one.about, color = LocalPalette.current.muted)
        one.settings.forEach { setting ->
            Heading(setting.title)
            Options(setting.choices, setting.choices.firstOrNull { it.value == setting.value }, { it?.title.orEmpty() }) { choice ->
                if (choice != null) slate.act("senses.set") {
                    put("id", id)
                    put("setting", setting.id)
                    put("value", choice.value)
                }
            }
        }
    }
}

private class SituationsSheet : Sheet("Teach the camera what you do", wide = true) {
    private var known by mutableStateOf<Map<String, Int>?>(null)
    private var fresh by mutableStateOf("")
    private var teaching by mutableStateOf<String?>(null)

    private fun Slate.change(name: String?, work: suspend () -> Unit) {
        scope.launch {
            teaching = name
            try {
                work()
                known = understanding.situations()
            } catch (error: ActionFailed) {
                notify(error.message.orEmpty(), false)
            } finally {
                teaching = null
            }
        }
    }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        LaunchedEffect(Unit) { slate.change(null) {} }
        Text("Name something, such as “reading” or “headphones on”, do it in front of the device and press Show it. Ten pictures are taken in ten seconds. The device learns from them and keeps none. Rules can then use “sees reading”.", color = palette.muted)
        val shown = known ?: return Text("Waiting for Understanding", color = palette.muted)
        shown.forEach { (name, pictures) ->
            val usual = name == shown.keys.last()
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Line(if (teaching == name) "Looking…" else "${if (usual) "None of these" else name}, $pictures pictures", Modifier.weight(1f))
                TextButton("Show it", icon = "camera", enabled = teaching == null && shown.size > 1) { slate.change(name) { slate.senses.teach(name) } }
                if (!usual) GlyphButton("trash", "Forget $name", enabled = teaching == null) { slate.change(null) { slate.understanding.forget(name) } }
            }
        }
        TextBox(fresh, "Something new", Modifier.fillMaxWidth()) { fresh = it }
        TextButton("Add it", Modifier.fillMaxWidth(), enabled = fresh.isNotBlank() && teaching == null) {
            val name = fresh.trim().lowercase()
            slate.change(null) {
                slate.understanding.know(shown.keys.toList().dropLast(1).toSet() + name)
                fresh = ""
            }
        }
    }
}

private enum class Scan(val id: String, val title: String) {
    CLIPBOARD("clipboard", "Text to the clipboard"),
    NOTE("note", "Text as a note"),
    RECEIPT("receipt", "Receipt with its total"),
    TITLE("title", "Look up a book or film"),
    PICTURE("", "Keep the picture"),
}

class ScanSheet(into: String = "") : Sheet("Scan with the camera", wide = true) {
    private var into by mutableStateOf(Scan.entries.find { it.id == into && it != Scan.PICTURE } ?: Scan.CLIPBOARD)
    private var language by mutableStateOf("")
    private var every by mutableIntStateOf(0)
    val lapsing get() = every != 0
    private var taken by mutableIntStateOf(0)
    private var surface by mutableStateOf<Surface?>(null)
    private val shots = Channel<CompletableDeferred<ByteArray>>()

    private suspend fun shoot(): String {
        val picture = CompletableDeferred<ByteArray>()
        val bytes = withTimeoutOrNull(8_000) {
            shots.send(picture)
            picture.await()
        } ?: throw ActionFailed("No image from the camera. Try again")
        return Base64.getEncoder().encodeToString(bytes)
    }

    private suspend fun Slate.keep(series: String): JsonElement {
        val jpeg = shoot()
        return link.act("senses.frame") {
            put("jpeg", jpeg)
            put("series", series)
        }
    }

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val context = LocalContext.current
        val palette = LocalPalette.current
        if (!allowed(Manifest.permission.CAMERA, "Allow the camera")) return Text("Only your PC receives the picture and recognises the text.", color = palette.muted)
        val (size, sensor) = remember { context.backCamera() } ?: return Text("No rear camera", color = palette.muted)
        LocalConfiguration.current
        val tall = upright(sensor, ContextCompat.getDisplayOrDefault(context).rotation, front = false) % 180 != 0
        AndroidView(
            {
                SurfaceView(it).apply {
                    holder.setFixedSize(size.width, size.height)
                    holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) = Unit

                        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                            surface = holder.surface
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            surface = null
                        }
                    })
                }
            },
            Modifier.align(Alignment.CenterHorizontally).heightIn(max = 420.dp).aspectRatio(if (tall) size.height / size.width.toFloat() else size.width / size.height.toFloat()),
        )
        LaunchedEffect(surface) {
            try {
                surface?.let { slate.senses.scan(it, shots) }
            } catch (error: ActionFailed) {
                slate.notify(error.message.orEmpty(), false)
            }
        }
        Options(Scan.entries, into, { it.title }) { into = it }
        if (into != Scan.PICTURE) {
            Heading("Text language")
            Options(listOf("", "en-us", "ar-sa"), language, { if (it.isEmpty()) "As on the PC" else if (it == "ar-sa") "Arabic" else "English" }) { language = it }
        }
        TextButton(if (into == Scan.PICTURE) "Take the picture" else "Scan", Modifier.fillMaxWidth(), "camera", strong = true, enabled = surface != null) {
            slate.tell {
                if (into == Scan.PICTURE) return@tell slate.keep("").jsonPrimitive.content
                val jpeg = shoot()
                slate.link.act("senses.scan") {
                    put("jpeg", jpeg)
                    put("into", into.id)
                    put("language", language)
                }.jsonPrimitive.content
            }
        }
        Heading(if (every == 0) "Time-lapse while this page is open" else "Time-lapse, $taken taken")
        Options(listOf(0, 5, 15, 60, 300), every, { if (it == 0) "Off" else if (it < 60) "Every $it s" else "Every ${it / 60} min" }) { every = it }
        LaunchedEffect(every, surface != null) {
            taken = 0
            if (every == 0 || surface == null) return@LaunchedEffect
            val series = "${slate.link.pcNow() / 1_000}"
            while (true) {
                try {
                    slate.keep(series)
                    taken++
                } catch (error: ActionFailed) {
                    every = 0
                    slate.notify("The time-lapse stopped. ${error.message}", false)
                }
                delay(every * 1_000L)
            }
        }
    }
}
