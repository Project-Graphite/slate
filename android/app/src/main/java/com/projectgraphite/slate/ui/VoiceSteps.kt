package com.projectgraphite.slate.ui

import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Section
import com.projectgraphite.slate.tools.hangCover
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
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
    "LyricsSheet" -> LyricsSheet()
    "ModsSheet" -> SettingsSheet(Section.MODS)
    "MonitorsSheet" -> MonitorsSheet()
    "NetworkSheet" -> NetworkSheet()
    "NoticesSheet" -> NoticesSheet()
    "PcSheet" -> SettingsSheet(Section.PC)
    "ProfilesSheet" -> SettingsSheet(Section.PC)
    "RulesSheet" -> SettingsSheet(Section.RULES)
    "ShareSheet" -> ShareSheet()
    "SoundboardSheet" -> SoundboardSheet()
    "VoiceCommandsSheet" -> SettingsSheet(Section.VOICE)
    "VoiceSheet" -> VoiceSheet()
    else -> null
}

fun Slate.obey(step: JsonObject, reach: Reach) {
    val text = { key: String -> (step[key] as? JsonPrimitive)?.contentOrNull.orEmpty() }
    when (text("do")) {
        "openSheet" -> when (val name = text("sheet")) {
            "KioskSheet" -> reach.guarded { sheets.open(KioskSheet()) }
            "SettingsSheet" -> reach.guarded { sheets.open(SettingsSheet()) }
            "TileSheet" -> store.board.value.tileOf(text("id"))?.let { tile -> reach.guarded { sheets.open(TileSheet(tile.id, tile.kind)) } }
            "ScanSheet" -> sheets.open(ScanSheet(text("into")))
            else -> sheetNamed(name)?.let(sheets::open)
        }
        "modSheet" -> sheets.open(ViewSheet(text("mod"), step["with"], ""))
        "toolSheet" -> sheets.open(toolSheet(text("what")))
        "rest" -> reach.rest()
        "screenOff" -> run(KeyAction.Tool("dark"), reach.goTo)
        "couch" -> run(KeyAction.Tool("couch"), reach.goTo)
        "camera" -> run(KeyAction.Tool("camera"), reach.goTo)
        "wall" -> hangCover()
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
