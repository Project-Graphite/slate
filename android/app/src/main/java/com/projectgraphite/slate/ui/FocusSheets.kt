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

private const val LAST_PLAYED = "Last played"

@Composable
fun FocusContent(kept: Clocks) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val session = kept.pomodoro
    if (session.idle) FocusLengths(4, Modifier.fillMaxWidth().height(104.dp)) { minutes -> slate.pad("pomodoro.start") { put("work", minutes) } }
    else {
        Figure(session.reading(rememberPcNow(1_000)), Modifier.fillMaxWidth().height(110.dp), color = if (session.running) palette.ink else palette.muted)
        Text(session.words(), color = palette.muted)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton(if (session.running) "Pause" else "Resume", Modifier.weight(1f), if (session.running) "pause" else "play") { slate.pad("pomodoro.toggle") }
            if (session.breaks) TextButton("Skip", Modifier.weight(1f), "next") { slate.pad("pomodoro.skip") }
            TextButton("End", Modifier.weight(1f), "close", strong = true) { slate.pad("pomodoro.reset") }
        }
    }
}

@Composable
fun FocusSettings() {
    Watching(3_000) { listOf(discord) }
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val palette = LocalPalette.current
    val kept = clocks() ?: return Text("Waiting for the PC", color = palette.muted)
    val session = kept.pomodoro
    val quiet = kept.quiet
    Titled("While you focus") {
        val discord = discordState()
        val refused = quiet.why["discord"]
        val (deafens, expect) = expecting(quiet.discord)
        SwitchRow("Deafen Discord", refused ?: "Slate restores audio afterwards unless you changed the setting yourself", deafens, Modifier.fillMaxWidth(), trouble = refused != null) { on ->
            expect(on) {
                slate.pad("pomodoro.set") { put("discord", on) }
                true
            }
        }
        if (deafens && discord?.ready == false) discord.why?.let { MendRow(it, discord.fix) }
        Choice("Start music", null, Modifier.fillMaxWidth(), quiet.why["music"] ?: quiet.music ?: "None chosen", "music") { sheets.open(FocusMusicSheet()) }
        Text("Slate groups notifications into one card at the end. Alarms and questions still appear immediately.", color = palette.muted, style = Type.small)
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Text("Turn on Do not disturb in Windows Settings on the PC", Modifier.weight(1f), palette.muted, Type.small)
            TextButton("Open on the PC") { slate.act("system") { put("what", "notifications") } }
        }
    }
    val (paused, take) = expecting(session.breaks)
    Switched("Break intervals", paused) { on ->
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
    listOf(
        Triple("Short break", "pause", listOf(3, 5, 10) to session.pause),
        Triple("Long break", "rest", listOf(10, 15, 20, 30) to session.rest),
        Triple("Rounds before the long break", "rounds", listOf(2, 3, 4, 6) to session.rounds),
    ).forEach { (title, key, steps) ->
        val (all, now) = steps
        val said = { value: Int -> if (key == "rounds") "$value" else "$value min" }
        Titled(title, said(now)) { Steps(title, all.map { "$it" to said(it) }, all.indexOf(now)) { set(key, it.toInt()) } }
    }
    Titled("Your own sequence") { SavedText(session.sequence, "25 focus, 5 break, 25, 15 long") { typed -> slate.pad("pomodoro.set") { put("sequence", typed) } } }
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
        Choice(LAST_PLAYED, chosen == LAST_PLAYED, Modifier.fillMaxWidth(), "Resume playback in the active PC player") { choose(LAST_PLAYED, "media.play", null) }
        Heading("Spotify playlists")
        val spotify = pcData(slate.link.topics.spotify) ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        if (spotify.why != null) {
            if (chosen != null && chosen != LAST_PLAYED) Choice(chosen, true, Modifier.fillMaxWidth()) { sheets.back() }
            return MendRow(spotify.why, spotify.fix)
        }
        val board by slate.store.board.collectAsStateWithLifecycle()
        asked("No playlist yet") { wire.decodeFromJsonElement<Listing>(slate.link.act("spotify.playlists")).items }?.forEach { list ->
            EntryRow(list.copy(active = list.title == chosen), board.preferences.colour, onClick = { choose(list.title, "spotify.play", list.uri) })
        }
    }
}
