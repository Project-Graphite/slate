package com.projectgraphite.slate.ui

import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.put

class Reach(val goTo: (String) -> Unit, val guarded: (() -> Unit) -> Unit, val rest: () -> Unit, val edit: () -> Unit)

private fun sheetNamed(name: String) = when (name) {
    "BatteriesSheet" -> BatteriesSheet()
    "ClipboardSheet" -> ClipboardSheet()
    "CommandsSheet" -> CommandsSheet()
    "ComputersSheet" -> ComputersSheet()
    "DoneSheet" -> DoneSheet()
    "FriendsSheet" -> FriendsSheet()
    "HabitsSheet" -> HabitsSheet()
    "LyricsSheet" -> LyricsSheet()
    "ModsSheet" -> ModsSheet()
    "MonitorsSheet" -> MonitorsSheet()
    "NetworkSheet" -> NetworkSheet()
    "NoticesSheet" -> NoticesSheet()
    "PcNoticesSheet" -> PcNoticesSheet()
    "PcSheet" -> PcSheet()
    "ProfilesSheet" -> ProfilesSheet()
    "RulesSheet" -> RulesSheet()
    "ShareSheet" -> ShareSheet()
    "SoundboardSheet" -> SoundboardSheet()
    "VoiceCommandsSheet" -> VoiceCommandsSheet()
    "VoiceSheet" -> VoiceSheet()
    else -> null
}

fun Slate.obey(step: JsonObject, reach: Reach) {
    val text = { key: String -> (step[key] as? JsonPrimitive)?.contentOrNull.orEmpty() }
    val on = (step["on"] as? JsonPrimitive)?.booleanOrNull
    val tool = { what: String, isOn: Boolean -> if (isOn != on) run(KeyAction.Tool(what), reach.goTo) }
    when (text("do")) {
        "openSheet" -> when (val name = text("sheet")) {
            "KioskSheet" -> reach.guarded { sheets.open(KioskSheet()) }
            "SettingsSheet" -> reach.guarded { sheets.open(SettingsSheet()) }
            "TileSheet" -> store.board.value.tileOf(text("id"))?.let { tile -> reach.guarded { sheets.open(TileSheet(tile.id, tile.kind)) } }
            "ScanSheet" -> sheets.open(ScanSheet(text("into")))
            else -> sheetNamed(name)?.let(sheets::open)
        }
        "toolSheet" -> sheets.open(toolSheet(text("what")))
        "key" -> when (val what = text("what")) {
            "listen" -> tool(what, tabletSound.listening.value)
        }
        "rest" -> reach.rest()
        "screenOff" -> run(KeyAction.Tool("dark"), reach.goTo)
        "editPage" -> reach.guarded(reach.edit)
        "wallpaper" -> reach.guarded {
            scope.launch {
                fetched("look.picture") { put("path", text("path")) }?.let { chosen ->
                    store.change { it.copy(preferences = it.preferences.copy(wallpaper = chosen)) }
                }
            }
        }
    }
}
