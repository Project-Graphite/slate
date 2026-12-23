package com.projectgraphite.slate.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.floatOrNull
import kotlinx.serialization.json.put
import java.util.Locale
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.log10
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

private const val LOWEST = 20f
private const val DECADES = 3f
private const val LIMIT = 12f
private const val PLOTTED = 15f

data class Band(val key: String, val on: Boolean, val type: String, val frequency: Float, val gain: Float, val q: Float) {
    val tilts get() = type in listOf("peakingEQ", "lowShelving", "highShelving")

    fun response(at: Float): Float {
        val turn = 2 * PI * frequency / 48_000
        val c = cos(turn)
        val alpha = sin(turn) / (2 * q)
        val a = 10.0.pow(gain / 40.0)
        val slope = 2 * sqrt(a) * alpha
        val (top, bottom) = when (type) {
            "peakingEQ" -> Triple(1 + alpha * a, -2 * c, 1 - alpha * a) to Triple(1 + alpha / a, -2 * c, 1 - alpha / a)
            "lowPass" -> Triple((1 - c) / 2, 1 - c, (1 - c) / 2) to Triple(1 + alpha, -2 * c, 1 - alpha)
            "highPass" -> Triple((1 + c) / 2, -(1 + c), (1 + c) / 2) to Triple(1 + alpha, -2 * c, 1 - alpha)
            "notchFilter" -> Triple(1.0, -2 * c, 1.0) to Triple(1 + alpha, -2 * c, 1 - alpha)
            "lowShelving" -> Triple(a * ((a + 1) - (a - 1) * c + slope), 2 * a * ((a - 1) - (a + 1) * c), a * ((a + 1) - (a - 1) * c - slope)) to
                Triple((a + 1) + (a - 1) * c + slope, -2 * ((a - 1) + (a + 1) * c), (a + 1) + (a - 1) * c - slope)
            "highShelving" -> Triple(a * ((a + 1) + (a - 1) * c + slope), -2 * a * ((a - 1) + (a + 1) * c), a * ((a + 1) + (a - 1) * c - slope)) to
                Triple((a + 1) - (a - 1) * c + slope, 2 * ((a - 1) - (a + 1) * c), (a + 1) - (a - 1) * c - slope)
            else -> return 0f
        }
        val w = 2 * PI * at / 48_000
        val power = { k: Triple<Double, Double, Double> ->
            val real = k.first + k.second * cos(w) + k.third * cos(2 * w)
            val imaginary = k.second * sin(w) + k.third * sin(2 * w)
            real * real + imaginary * imaginary
        }
        return (10 * log10(maxOf(power(top), 1e-12) / power(bottom))).toFloat()
    }
}

private fun JsonElement?.field(key: String) = (this as? JsonObject)?.get(key)

private fun JsonElement?.number() = (this as? JsonPrimitive)?.floatOrNull

private fun JsonElement?.flag() = (this as? JsonPrimitive)?.booleanOrNull

private fun JsonElement?.word() = (this as? JsonPrimitive)?.contentOrNull

fun bandsOf(effects: JsonObject?): List<Band> = (1..10).mapNotNull { index ->
    val filter = effects.field("parametricEQ").field("filter$index") ?: return@mapNotNull null
    Band(
        key = "filter$index",
        on = filter.field("enabled").flag() == true,
        type = filter.field("type").word() ?: "peakingEQ",
        frequency = filter.field("frequency").number() ?: return@mapNotNull null,
        gain = filter.field("gain").number() ?: 0f,
        q = filter.field("qFactor").number() ?: 0.707f,
    )
}

private fun patch(path: List<String>, value: JsonElement): JsonObject =
    JsonObject(mapOf(path.first() to if (path.size == 1) value else patch(path.drop(1), value)))

private fun Slate.effect(channel: String, value: JsonElement, vararg path: String) =
    act("sonar.effect") { put("channel", channel); put("set", patch(path.toList(), value)) }

private fun hertz(value: Float) = if (value < 1_000) "${value.roundToInt()} Hz" else "%.1f kHz".format(Locale.ROOT, value / 1_000)

private fun decibels(value: Float) = "%+.1f dB".format(Locale.ROOT, value)

private fun rounded(value: Float) = JsonPrimitive((value * 100).roundToInt() / 100.0)

@Composable
private fun Setting(label: String, value: Float, from: Float, to: Float, text: (Float) -> String, onChange: (Float) -> Unit) {
    var wanted by remember(value) { mutableStateOf<Int?>(null) }
    val send by rememberUpdatedState(onChange)
    val at = { percent: Int -> from + (to - from) * percent / 100 }
    val shown = ((value - from) / (to - from) * 100).roundToInt().coerceIn(0, 100)
    LaunchedEffect(wanted) {
        wanted?.let {
            delay(250)
            send(at(it))
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
        Line(label)
        Line(text(wanted?.let(at) ?: value), style = Type.strong)
    }
    Slide(shown, false, label) { wanted = it }
}

@Composable
private fun Curve(bands: List<Band>, on: Boolean, picked: Int, onPick: (Int) -> Unit, onDrag: (Float, Float) -> Unit, onDrop: () -> Unit) {
    val palette = LocalPalette.current
    val latest by rememberUpdatedState(bands)
    val pick by rememberUpdatedState(onPick)
    val move by rememberUpdatedState(onDrag)
    val drop by rememberUpdatedState(onDrop)
    Canvas(
        Modifier.fillMaxWidth().height(280.dp).clip(ControlShape).background(palette.raised).pointerInput(Unit) {
            val across = { frequency: Float -> log10(frequency / LOWEST) / DECADES * size.width }
            val upward = { gain: Float -> size.height / 2 * (1 - gain / PLOTTED) }
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                val nearest = latest.indices.filter { latest[it].on }.minByOrNull {
                    val band = latest[it]
                    (Offset(across(band.frequency), upward(if (band.tilts) band.gain else 0f)) - down.position).getDistance()
                } ?: return@awaitEachGesture
                pick(nearest)
                var moved = false
                drag(down.id) { change ->
                    change.consume()
                    moved = moved || (change.position - down.position).getDistance() > viewConfiguration.touchSlop
                    if (moved) {
                        move(
                            LOWEST * 10f.pow(change.position.x.coerceIn(0f, size.width.toFloat()) / size.width * DECADES),
                            ((1 - change.position.y / (size.height / 2)) * PLOTTED).coerceIn(-LIMIT, LIMIT),
                        )
                    }
                }
                if (moved) drop()
            }
        },
    ) {
        val across = { frequency: Float -> log10(frequency / LOWEST) / DECADES * size.width }
        val upward = { gain: Float -> size.height / 2 * (1 - gain / PLOTTED) }
        listOf(-12f, -6f, 0f, 6f, 12f).forEach { gain -> drawLine(if (gain == 0f) palette.faint else palette.outline, Offset(0f, upward(gain)), Offset(size.width, upward(gain))) }
        listOf(100f, 1_000f, 10_000f).forEach { frequency -> drawLine(palette.outline, Offset(across(frequency), 0f), Offset(across(frequency), size.height)) }
        val curve = Path()
        for (step in 0..160) {
            val frequency = LOWEST * 10f.pow(step / 160f * DECADES)
            val gain = bands.filter { it.on }.map { it.response(frequency) }.sum().coerceIn(-PLOTTED, PLOTTED)
            if (step == 0) curve.moveTo(0f, upward(gain)) else curve.lineTo(across(frequency), upward(gain))
        }
        drawPath(curve, if (on) palette.accent else palette.faint, style = Stroke(3.dp.toPx()))
        bands.forEachIndexed { index, band ->
            if (!band.on) return@forEachIndexed
            val centre = Offset(across(band.frequency), upward(if (band.tilts) band.gain else 0f))
            drawCircle(palette.surface, 11.dp.toPx(), centre)
            drawCircle(if (index == picked) palette.accent else palette.muted, if (index == picked) 10.dp.toPx() else 7.dp.toPx(), centre)
        }
    }
}

private val TYPES = listOf("peakingEQ" to "Bell", "lowShelving" to "Low shelf", "highShelving" to "High shelf", "lowPass" to "Low pass", "highPass" to "High pass", "notchFilter" to "Notch")

class EqualiserSheet(private val id: String, name: String) : Sheet("$name equaliser", wide = true) {
    override val topics = listOf("sonar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
        val channel = sonar?.channels?.firstOrNull { it.id == id }
        val effects = channel?.effects ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
        var bands by remember { mutableStateOf(bandsOf(effects)) }
        var picked by remember { mutableIntStateOf(0) }
        LaunchedEffect(effects) { bands = bandsOf(effects) }
        val on = effects.field("parametricEQ").field("enabled").flag() == true
        val change = { edit: Band.() -> Band -> bands = bands.mapIndexed { index, band -> if (index == picked) band.edit() else band } }
        val save = { key: String, value: JsonElement, field: String -> slate.effect(id, value, "parametricEQ", key, field) }
        Line(channel.preset.orEmpty(), color = LocalPalette.current.muted)
        Options(listOf(false, true), on, { if (it) "Equaliser on" else "Equaliser off" }) { slate.effect(id, JsonPrimitive(it), "parametricEQ", "enabled") }
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
            Curve(bands, on, picked, { picked = it }, { frequency, gain -> change { copy(frequency = frequency, gain = if (tilts) gain else this.gain) } }) {
                val band = bands.getOrNull(picked) ?: return@Curve
                slate.act("sonar.effect") {
                    put("channel", id)
                    put("set", patch(listOf("parametricEQ", band.key), JsonObject(mapOf("frequency" to rounded(band.frequency), "gain" to rounded(band.gain)))))
                }
            }
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                listOf("20 Hz", "100 Hz", "1 kHz", "10 kHz", "20 kHz").forEach { Line(it, style = Type.small, color = LocalPalette.current.muted) }
            }
        }
        Heading("Band")
        Options(bands.indices.toList(), picked, { "${it + 1}" }) { picked = it }
        val band = bands.getOrNull(picked) ?: return
        Line("${hertz(band.frequency)}, ${decibels(band.gain)}", style = Type.strong)
        Options(listOf(false, true), band.on, { if (it) "Band on" else "Band off" }) { save(band.key, JsonPrimitive(it), "enabled") }
        Options(TYPES, TYPES.firstOrNull { it.first == band.type } ?: TYPES.first(), { it.second }) { (type, _) -> save(band.key, JsonPrimitive(type), "type") }
        if (band.tilts) Setting("Gain", band.gain, -LIMIT, LIMIT, ::decibels) { save(band.key, rounded(it), "gain") }
        Setting("Frequency", log10(band.frequency), log10(LOWEST), log10(LOWEST) + DECADES, { hertz(10f.pow(it)) }) { save(band.key, rounded(10f.pow(it).coerceIn(LOWEST, 20_000f)), "frequency") }
        Setting("Width (Q)", log10(band.q), log10(0.5f), 1f, { "%.2f".format(Locale.ROOT, 10f.pow(it)) }) { save(band.key, rounded(10f.pow(it).coerceIn(0.5f, 10f)), "qFactor") }
        HoldButton("Hold to go back to the preset", Modifier.fillMaxWidth(), "refresh") { slate.act("sonar.reset") { put("channel", id) } }
    }
}

private class Effect(val key: String, val title: String, val field: String? = "value", val from: Float = 0f, val to: Float = 1f, val boost: Boolean = false)

private val EFFECTS = listOf(
    Effect("bassBoostState", "Bass boost", from = -LIMIT, to = LIMIT, boost = true),
    Effect("trebleBoostState", "Treble boost", from = -LIMIT, to = LIMIT, boost = true),
    Effect("voiceClarityState", "Voice clarity", from = -LIMIT, to = LIMIT, boost = true),
    Effect("smartVolume", "Smart volume", field = "volumeLevel"),
    Effect("noiseCancelingState", "Noise cancelling"),
    Effect("noiseReductionState", "Noise reduction"),
    Effect("impactNoiseReductionState", "Impact noise reduction"),
    Effect("noiseGateState", "Noise gate", from = -60f, to = -10f, boost = true),
    Effect("automaticNoiseGateState", "Automatic noise gate", field = null),
    Effect("volumeStabilizerState", "Compressor"),
)

class EffectsSheet(private val id: String, name: String) : Sheet("$name effects") {
    override val topics = listOf("sonar")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sonar by slate.link.topics.sonar.value.collectAsStateWithLifecycle()
        val channel = sonar?.channels?.firstOrNull { it.id == id }
        val effects = channel?.effects ?: return Line("Waiting for the PC", color = LocalPalette.current.muted)
        val toggle = @Composable { title: String, on: Boolean, send: (Boolean) -> Unit ->
            Heading(title)
            Options(listOf(false, true), on, { if (it) "On" else "Off" }, onChoose = send)
        }
        Line(channel.preset.orEmpty(), color = LocalPalette.current.muted)
        effects.field("generalGain").number()?.let { gain -> Setting("Gain", gain, -LIMIT, LIMIT, ::decibels) { slate.effect(id, rounded(it), "generalGain") } }
        EFFECTS.forEach { effect ->
            val state = effects.field(effect.key) ?: return@forEach
            val on = state.field("enabled").flag() == true
            toggle(effect.title, on) { slate.effect(id, JsonPrimitive(it), effect.key, "enabled") }
            val value = effect.field?.let { state.field(it).number() }
            if (on && effect.field != null && value != null) {
                val text = { now: Float -> if (effect.boost) "%+.0f dB".format(Locale.ROOT, now) else "${(abs(now) * 100).roundToInt()}%" }
                Setting("Amount", value, effect.from, effect.to, text) { slate.effect(id, rounded(it), effect.key, effect.field) }
            }
        }
        effects.field("smartVolume").field("loudness").word()?.let { loudness ->
            Heading("Smart volume loudness")
            Options(listOf("soft" to "Quiet", "balanced" to "Balanced", "extreme" to "Loud"), when (loudness) { "soft" -> "soft" to "Quiet"; "extreme" -> "extreme" to "Loud"; else -> "balanced" to "Balanced" }, { it.second }) { (value, _) ->
                slate.effect(id, JsonPrimitive(value), "smartVolume", "loudness")
            }
        }
        effects.field("acousticEchoCancelingState").flag()?.let { on -> toggle("Echo cancelling", on) { slate.effect(id, JsonPrimitive(it), "acousticEchoCancelingState") } }
        effects.field("virtualSurroundState").flag()?.let { on -> toggle("Spatial audio", on) { slate.effect(id, JsonPrimitive(it), "virtualSurroundState") } }
        effects.field("formFactor").word()?.let { factor ->
            Heading("Listening on")
            Options(listOf("headphones", "speakers"), factor, { it.replaceFirstChar(Char::uppercase) }) { slate.effect(id, JsonPrimitive(it), "formFactor") }
        }
        HoldButton("Hold to go back to the preset", Modifier.fillMaxWidth(), "refresh") { slate.act("sonar.reset") { put("channel", id) } }
    }
}
