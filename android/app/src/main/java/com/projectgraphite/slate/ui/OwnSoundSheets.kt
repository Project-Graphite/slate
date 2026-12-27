package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import kotlinx.serialization.json.put

@Composable
private fun soundboard() = pcData(LocalSlate.current.link.topics.studio.players)

class OwnSoundsSheet : Sheet("Soundboard") {
    override val topics = listOf("players")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val players = soundboard() ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        val call = players.call
        Heading("Who hears the sounds")
        if (call != null) {
            val (on, expect) = expecting(call.on)
            Options(listOf(false, true), on, { if (it) "You and the call" else "You" }) { chosen -> expect(chosen) { slate.perform("sound.call") { put("on", chosen) } } }
        }
        Text(
            if (call != null) "The call hears them when it uses “${call.microphone}” as its microphone."
            else "Only you. For a call to hear them, the PC needs a virtual microphone, such as the one of SteelSeries Sonar, VoiceMeeter or VB-Cable.",
            color = LocalPalette.current.muted,
            style = Type.small,
        )
        Heading("Sounds")
        Text("Every sound file in the folder on the PC is a key here, and a folder inside it is a group. Hold a key to change it.", color = LocalPalette.current.muted, style = Type.small)
        TextButton("Open the folder on the PC", Modifier.fillMaxWidth(), "folder") { slate.act("sound.folder") }
    }
}

class OwnSoundSheet(private val id: String, name: String) : Sheet(name) {
    override val topics = listOf("players")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val players = soundboard() ?: return Text("Waiting for the PC", color = LocalPalette.current.muted)
        val sound = players.sounds.firstOrNull { it.id == id } ?: return Text("This sound is gone.", color = LocalPalette.current.muted)
        val near = players.sounds.filter { sound.group.isEmpty() || it.group == sound.group }
        val earlier = near.getOrNull(near.indexOf(sound) - 1)
        val later = near.getOrNull(near.indexOf(sound) + 1)
        var group by remember { mutableStateOf("") }
        fun change(key: String, value: String) = slate.act("sound.change") {
            put("id", id)
            put(key, value)
        }
        fun before(other: String?) = slate.act("sound.before") {
            put("id", id)
            put("other", other.orEmpty())
        }
        fun join(name: String) = slate.act("sound.group") {
            put("id", id)
            put("group", name)
        }
        Heading("Volume")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Slide(sound.volume, false, "Volume of ${sound.name}", Modifier.weight(1f)) { value ->
                slate.link.send("sound.volume") {
                    put("id", id)
                    put("value", value)
                }
            }
            Line("${sound.volume}", Modifier.width(36.dp), Type.strong)
        }
        Heading("Name")
        SavedText(sound.name, "Name of the sound") { change("name", it) }
        Heading("Icon")
        IconPicker(sound.icon.ifEmpty { "music" }) { change("icon", it) }
        Heading("Place")
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Earlier", Modifier.weight(1f), "back", enabled = earlier != null) { before(earlier?.id) }
            TextButton("Later", Modifier.weight(1f), "forward", enabled = later != null) { before(players.sounds.getOrNull(players.sounds.indexOf(later) + 1)?.id) }
        }
        if (!sound.linked) {
            Heading("Group")
            if (players.groups.isNotEmpty()) Options(listOf("") + players.groups, sound.group, { it.ifEmpty { "None" } }) { join(it) }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                TextBox(group, "Name of a new group", Modifier.weight(1f)) { group = it }
                TextButton("Add", enabled = group.isNotBlank()) {
                    join(group)
                    group = ""
                }
            }
        }
        Heading(if (sound.linked) "Its file stays on the PC" else "The file goes to the recycle bin of the PC")
        HoldButton(if (sound.linked) "Hold to remove" else "Hold to delete", Modifier.fillMaxWidth(), "trash", danger = true) {
            slate.act("sound.delete") { put("id", id) }
            sheets.close()
        }
    }
}
