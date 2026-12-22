package com.projectgraphite.slate.board

val HOUSE_ENTITIES = typed("entities", "Entities", "light.kitchen=Kitchen, switch.desk")
val HOUSE_TAP = Option("tap", "Tap a tile", "use" to "Switches things", "view" to "Opens details")
val HOUSE_LAYOUT = Option("layout", "Layout", "tiles" to "Tiles", "list" to "List")
val HOME_ADDRESS = typed("address", "Address", "Only if different from the PC")
val HOME_VIEW = typed("view", "Dashboard and view", "lovelace/0")
val HOME_BARS = switch("bars", "Header and sidebar", on = false)
val VOICE_LANGUAGE = typed("language", "Language", "en-GB. Empty for the tablet's language")
val VOICE_SPOKEN = Option("spoken", "Answer", "yes" to "Spoken and shown", "no" to "Shown only")
val VOICE_OFFLINE = Option("offline", "Speech recognition", "no" to "Android's choice", "yes" to "On the tablet")
val PRINTER_NAME = typed("printer", "Printer", "Its name. Empty shows all")
val PRINTER_CAMERA = switch("camera", "Camera", on = false)
val PRINTER_FILE = switch("file", "File name")
val PRINTER_HEATS = switch("heats", "Temperatures")
val MQTT_VALUES = typed("values", "Values shown", "Names with commas. Empty shows all")
val MQTT_ACTIONS = typed("actions", "Actions shown", "Names with commas. Empty shows all")
val MQTT_CONNECTION = switch("connection", "Connection line")

data class Chosen(val id: String, val name: String = "")

fun chosenEntities(text: String) = text.split(',', '\n').mapNotNull { entry ->
    val id = entry.substringBefore('=').trim()
    Chosen(id, entry.substringAfter('=', "").trim()).takeIf { '.' in id }
}.distinctBy { it.id }

fun written(entities: List<Chosen>) = entities.joinToString(", ") { entity ->
    val name = entity.name.replace(",", " ").trim()
    if (name.isEmpty()) entity.id else "${entity.id}=$name"
}

fun named(filter: String): (String) -> Boolean {
    val wanted = filter.split(',').map { it.trim().lowercase() }.filter(String::isNotEmpty)
    return { name -> wanted.isEmpty() || name.lowercase() in wanted }
}
