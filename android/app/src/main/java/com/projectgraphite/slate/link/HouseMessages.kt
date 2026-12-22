package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable
import java.util.Locale
import kotlin.math.roundToInt

class HouseTopics : TopicFamily() {
    val home = Topic("home", HomeStates.serializer())
    val printers = Topic("printers", Printers.serializer())
    val mqtt = Topic("mqtt", Mqtt.serializer())
    override val all = listOf(home, printers, mqtt)
    override val shownBy = mapOf(
        Kind.HOME_ASSISTANT to listOf<Topic<*>>(home),
        Kind.PRINTERS to listOf(printers),
        Kind.MQTT to listOf(mqtt),
    )
}

fun plain(number: Double): String = if (number == number.roundToInt().toDouble()) "${number.roundToInt()}" else "%.1f".format(Locale.ROOT, number)

private fun words(state: String) = state.replace('_', ' ').replaceFirstChar(Char::uppercase)

@Serializable
data class HomeStates(val state: String = "", val why: String = "", val entities: Map<String, HaEntity> = emptyMap())

@Serializable
data class HaEntity(
    val name: String = "",
    val state: String = "",
    val kind: String? = null,
    val unit: String? = null,
    val brightness: Double? = null,
    val kelvin: Double? = null,
    val minKelvin: Double? = null,
    val maxKelvin: Double? = null,
    val hue: Double? = null,
    val position: Double? = null,
    val tilt: Double? = null,
    val current: Double? = null,
    val target: Double? = null,
    val low: Double? = null,
    val high: Double? = null,
    val min: Double? = null,
    val max: Double? = null,
    val step: Double? = null,
    val modes: List<String> = emptyList(),
    val preset: String? = null,
    val presets: List<String> = emptyList(),
    val fan: String? = null,
    val fans: List<String> = emptyList(),
    val speed: Double? = null,
    val oscillating: Boolean = false,
    val direction: String? = null,
    val volume: Double? = null,
    val muted: Boolean = false,
    val title: String? = null,
    val artist: String? = null,
    val source: String? = null,
    val sources: List<String> = emptyList(),
    val options: List<String> = emptyList(),
    val features: Long = 0,
    val humidity: Double? = null,
    val wanted: Double? = null,
    val battery: Double? = null,
    val dims: Boolean = false,
    val whites: Boolean = false,
    val colours: Boolean = false,
    val code: Boolean = false,
) {
    val gone get() = state == "missing" || state == "unavailable"
}

fun domain(id: String) = id.substringBefore('.')

private val SWITCHABLE = setOf("light", "switch", "fan", "input_boolean", "automation", "siren", "humidifier", "group", "remote", "cover", "valve", "climate", "water_heater", "lock", "vacuum", "media_player", "scene", "script", "button", "input_button")

fun switchable(id: String) = domain(id) in SWITCHABLE

fun HaEntity.risky(id: String) = domain(id) == "lock" || domain(id) == "valve" || domain(id) == "cover" && kind in setOf("garage", "gate", "door")

fun HaEntity.lit(id: String): Boolean = when (domain(id)) {
    "climate", "water_heater" -> state != "off" && !gone
    "lock" -> state == "unlocked" || state == "open"
    "alarm_control_panel" -> state != "disarmed" && !gone
    "scene", "button", "input_button", "sensor", "number", "input_number", "select", "input_select" -> false
    else -> state in setOf("on", "open", "opening", "playing", "cleaning", "home")
}

fun HaEntity.says(id: String): String {
    if (state == "missing") return "Not found"
    if (state == "unavailable") return "Not available"
    return when (domain(id)) {
        "light" -> if (state == "on" && brightness != null) "${brightness.roundToInt()}%" else words(state)
        "sensor", "number", "input_number" -> state.toDoubleOrNull()?.let { plain(it) + unit?.let { unit -> " $unit" }.orEmpty() } ?: words(state)
        "climate", "water_heater" -> listOfNotNull(current?.let { "${plain(it)}°" }, if (state == "off") "off" else target?.let { "to ${plain(it)}°" }).joinToString(", ").replaceFirstChar(Char::uppercase).ifEmpty { words(state) }
        "cover", "valve" -> if (state == "open" && position != null && position < 100) "${position.roundToInt()}% open" else words(state)
        "media_player" -> if (state == "playing") title ?: "Playing" else words(state)
        "scene", "button", "input_button" -> ""
        "binary_sensor" -> when (kind) {
            "door", "window", "opening", "garage_door" -> if (state == "on") "Open" else "Closed"
            "motion", "occupancy", "presence" -> if (state == "on") "Detected" else "Clear"
            "moisture", "smoke", "gas", "problem" -> if (state == "on") "Alert" else "Clear"
            else -> words(state)
        }
        else -> words(state)
    }
}

fun entityIcon(id: String, state: String = "") = when (domain(id)) {
    "light" -> "bulb"
    "switch", "input_boolean", "group" -> "power"
    "fan" -> "fan"
    "climate", "water_heater" -> "thermometer"
    "cover", "valve" -> "blinds"
    "lock" -> if (state == "unlocked") "unlock" else "lock"
    "scene" -> "sparkle"
    "script", "automation" -> "play"
    "button", "input_button" -> "bolt"
    "media_player" -> "speaker"
    "vacuum" -> "refresh"
    "alarm_control_panel", "siren" -> "bell"
    "camera" -> "camera"
    "weather" -> "partCloud"
    "person", "device_tracker" -> "phone"
    "number", "input_number", "select", "input_select" -> "sliders"
    else -> "info"
}

@Serializable
data class HaListed(val id: String, val name: String = "", val area: String? = null, val guarded: Boolean = false)

@Serializable
data class HaHistory(val points: List<Double> = emptyList())

@Serializable
data class HaDashboards(val address: String = "", val print: String? = null, val views: List<HaView> = emptyList(), val problem: String? = null)

@Serializable
data class HaView(val path: String, val name: String = "")

@Serializable
data class HaReply(
    val reply: String? = null,
    val conversation: String? = null,
    val heard: String? = null,
    val sound: String? = null,
    val silent: String? = null,
    val why: String? = null,
)

fun dashboardUrl(address: String, view: String, bars: Boolean) =
    address.trim().trimEnd('/').let { if ("://" in it) it else "http://$it" } + "/" + view.trim().trim('/') + if (bars) "" else "?kiosk"

@Serializable
data class Printers(val printers: List<PrinterState> = emptyList())

@Serializable
data class PrinterState(
    val id: String,
    val name: String = "",
    val maker: String = "",
    val link: String = "",
    val why: String = "",
    val status: String = "",
    val progress: Int? = null,
    val left: Long? = null,
    val at: Long = 0,
    val layer: Int? = null,
    val layers: Int? = null,
    val file: String? = null,
    val message: String? = null,
    val heats: List<PrinterHeat> = emptyList(),
    val filaments: List<Filament> = emptyList(),
    val light: Boolean? = null,
    val speed: Int? = null,
) {
    val connected get() = link == "ok"
    val printing get() = status == "printing"
    val paused get() = status == "paused"
    val busy get() = printing || paused || status == "preparing"

    fun secondsLeft(pcNow: Long): Long? = left?.takeIf { busy }?.let { if (printing) (it - (pcNow - at) / 1_000).coerceAtLeast(0) else it }

    fun summary(): String = when {
        link == "connecting" -> "Connecting"
        !connected -> "Offline"
        busy && progress != null -> "${words(status)}, $progress%"
        else -> words(status)
    }
}

fun duration(seconds: Long): String = if (seconds < 3_600) "${(seconds + 59) / 60} min" else "${seconds / 3_600} h ${seconds / 60 % 60} min"

@Serializable
data class PrinterHeat(val id: String, val name: String = "", val temp: Double = 0.0, val target: Double? = null, val set: Boolean = false, val colour: String? = null, val material: String? = null, val active: Boolean = false) {
    fun reading() = "${temp.roundToInt()}" + target?.takeIf { it > 0 }?.let { "/${it.roundToInt()}" }.orEmpty() + "°"
}

@Serializable
data class Filament(val colour: String? = null, val material: String = "", val active: Boolean = false)

@Serializable
data class PrinterChoice(val id: String, val name: String = "", val maker: String = "")

@Serializable
data class Mqtt(val state: String = "", val why: String = "", val last: Long? = null, val values: List<MqttValue> = emptyList(), val actions: List<MqttAction> = emptyList()) {
    fun summary() = when (state) {
        "connected" -> why.ifEmpty { "Connected" }
        "connecting" -> "Connecting"
        else -> why.ifEmpty { "Off" }
    }
}

@Serializable
data class MqttValue(val id: String, val name: String = "", val unit: String = "", val value: String? = null, val at: Long? = null)

@Serializable
data class MqttAction(val id: String, val name: String = "", val kind: String = "button", val on: Boolean? = null, val value: Double? = null, val min: Double = 0.0, val max: Double = 100.0, val step: Double = 1.0, val tap: Boolean = false) {
    fun percent() = (((value ?: min) - min) / (max - min) * 100).roundToInt().coerceIn(0, 100)
    fun at(percent: Int) = min + (max - min) * percent / 100.0
}
