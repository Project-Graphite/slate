package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.Clocks
import com.projectgraphite.slate.link.Listing
import com.projectgraphite.slate.link.Watching
import com.projectgraphite.slate.link.wire
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.widgets.EntryRow
import com.projectgraphite.slate.widgets.FocusLengths
import com.projectgraphite.slate.widgets.words
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject

private const val LAST_PLAYED = "What played last"

@Composable
fun FocusContent(kept: Clocks) {
    Watching(3_000) { listOf(discord) }
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val session = kept.pomodoro
    val quiet = kept.quiet
    if (session.idle) FocusLengths(4, Modifier.fillMaxWidth().height(104.dp)) { minutes -> slate.pad("pomodoro.start") { put("work", minutes) } }
    else {
        Figure(session.reading(rememberPcNow(1_000)), Modifier.fillMaxWidth().height(110.dp), color = if (session.running) palette.ink else palette.muted)
        Text(session.words(), color = palette.muted)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton(if (session.running) "Pause" else "Carry on", Modifier.weight(1f), if (session.running) "pause" else "play") { slate.pad("pomodoro.toggle") }
            if (session.breaks) TextButton("Skip", Modifier.weight(1f), "next") { slate.pad("pomodoro.skip") }
            TextButton("End", Modifier.weight(1f), "close", strong = true) { slate.pad("pomodoro.reset") }
        }
    }
    Heading("While you focus")
    val discord = discordState()
    val refused = quiet.why["discord"]
    val (deafens, expect) = expecting(quiet.discord)
    SwitchRow("Deafen Discord", refused ?: "And undeafen it at the end, unless you did that yourself", deafens, Modifier.fillMaxWidth(), trouble = refused != null) { on ->
        expect(on) {
            slate.pad("pomodoro.set") { put("discord", on) }
            true
        }
    }
    if (deafens && discord?.ready == false) discord.why?.let { MendRow(it, discord.fix) }
    Choice("Start music", null, Modifier.fillMaxWidth(), quiet.why["music"] ?: quiet.music ?: "None chosen", "music") { sheets.open(FocusMusicSheet()) }
    Text("Slate's messages wait and come as one card at the end. Alarms and questions still come through.", color = palette.muted, style = Type.small)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Text("Windows lets no other program switch on its own do not disturb", Modifier.weight(1f), palette.muted, Type.small)
        TextButton("Open on the PC") { slate.act("system") { put("what", "notifications") } }
    }
    Heading("Rounds")
    val (paused, take) = expecting(session.breaks)
    SwitchRow("Breaks in between", if (session.sequence.isBlank()) "${session.pause} minutes, and ${session.rest} after ${session.rounds} rounds" else "In your own sequence", paused, Modifier.fillMaxWidth()) { on ->
        take(on) {
            slate.pad("pomodoro.set") { put("breaks", on) }
            true
        }
    }
    if (paused) Breaks(session)
}

@Composable
private fun Breaks(session: Pomodoro) {
    val slate = LocalSlate.current
    val set = { key: String, value: Int -> slate.pad("pomodoro.set") { put(key, value) } }
    Heading("Short break")
    Options(listOf(3, 5, 10), session.pause, { "$it min" }) { set("pause", it) }
    Heading("Long break")
    Options(listOf(10, 15, 20, 30), session.rest, { "$it min" }) { set("rest", it) }
    Heading("Rounds before the long break")
    Options(listOf(2, 3, 4, 6), session.rounds, { "$it" }) { set("rounds", it) }
    Heading("Your own sequence, used instead of these lengths")
    SavedText(session.sequence, "25 focus, 5 break, 25, 15 long") { typed -> slate.pad("pomodoro.set") { put("sequence", typed) } }
}

class FocusMusicSheet : Sheet("Music for focus") {
    override val topics = listOf("spotify")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val chosen = clocks()?.quiet?.music
        val choose = { title: String?, act: String, uri: String? ->
            slate.pad("pomodoro.set") {
                if (title == null) put("music", JsonNull)
                else putJsonObject("music") {
                    put("title", title)
                    put("act", act)
                    putJsonObject("with") { uri?.let { put("uri", it) } }
                }
            }
            sheets.back()
        }
        Choice("None", chosen == null, Modifier.fillMaxWidth()) { choose(null, "", null) }
        Choice(LAST_PLAYED, chosen == LAST_PLAYED, Modifier.fillMaxWidth(), "Carries on in the player that is open on the PC") { choose(LAST_PLAYED, "media.play", null) }
        Heading("Spotify playlists")
        val spotify = pcData(slate.link.topics.spotify) ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        if (spotify.why != null) {
            if (chosen != null && chosen != LAST_PLAYED) Choice(chosen, true, Modifier.fillMaxWidth()) { sheets.back() }
            return MendRow(spotify.why, spotify.fix)
        }
        val board by slate.store.board.collectAsStateWithLifecycle()
        asked("There is no playlist yet") { wire.decodeFromJsonElement<Listing>(slate.link.act("spotify.playlists")).items }?.forEach { list ->
            EntryRow(list.copy(active = list.title == chosen), board.preferences.colour, onClick = { choose(list.title, "spotify.play", list.uri) })
        }
    }
}
