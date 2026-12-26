package com.projectgraphite.slate.ui

import android.Manifest
import android.text.format.DateUtils
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.VoiceCommand
import com.projectgraphite.slate.link.VoiceModel
import com.projectgraphite.slate.link.VoiceState
import com.projectgraphite.slate.link.wire
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray

@Composable
private fun voiceState(): VoiceState? {
    val state by LocalSlate.current.link.topics.voice.state.value.collectAsStateWithLifecycle()
    return state
}

private fun String.phrases() = lines().map { it.trim() }.filter { it.isNotEmpty() }

@Composable
private fun SlotHints() {
    val palette = LocalPalette.current
    Text("One way of saying it on each line. Parts that change go in braces:", color = palette.muted, style = Type.small)
    voiceState()?.slots?.forEach { Text("${it.slot}  ${it.about}", color = palette.muted, style = Type.small) }
}

@Composable
private fun KeywordRow(known: String) {
    val slate = LocalSlate.current
    var word by remember(known) { mutableStateOf(known) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        TextBox(word, "A word to start with, like “slate”", Modifier.weight(1f), draft = false) { word = it }
        TextButton(if (word.isBlank() && known.isNotEmpty()) "Remove" else "Save", enabled = word.trim() != known, strong = true) { slate.act("voice.keyword") { put("keyword", word) } }
    }
    Text(
        "Say “${known.ifEmpty { "slate" }}, open Files” in one go, or only the keyword and then the command. This keeps the microphone on while Slate is on the screen. The sound goes only to your PC, and nothing of it is kept.",
        color = LocalPalette.current.muted,
        style = Type.small,
    )
}

@Composable
private fun ModelRow(model: VoiceModel) {
    val slate = LocalSlate.current
    val palette = LocalPalette.current
    val megabytes = { bytes: Long -> "${bytes / 1_000_000} MB" }
    val done = model.done
    Text("Speech is understood on your PC by one speech model, ${megabytes(model.size)}. It is downloaded once and works without the internet after that.", color = palette.muted)
    if (done != null) {
        Bar(done.toFloat() / model.size.coerceAtLeast(1), Modifier.fillMaxWidth())
        Text("${megabytes(done)} of ${megabytes(model.size)}", color = palette.muted, style = Type.small)
        return
    }
    model.failed?.let { Text(it, color = palette.danger, style = Type.small) }
    TextButton(if (model.failed == null) "Download the speech model" else "Try again", Modifier.fillMaxWidth(), "download", strong = true) { slate.act("voice.model") }
}

class VoiceCommandsSheet : Sheet("Voice commands", wide = true) {
    override val topics = listOf("voice", "mods")
    private var which by mutableStateOf<String?>(null)

    @OptIn(ExperimentalLayoutApi::class)
    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val context = LocalContext.current
        val palette = LocalPalette.current
        val off by slate.link.topics.off.value.collectAsStateWithLifecycle()
        if (off?.topics?.contains("voice") == true) {
            Text("Voice commands are switched off: no device listens.", color = palette.muted)
            return TextButton("Switch voice commands on", Modifier.fillMaxWidth(), strong = true) {
                slate.act("mods.turn") {
                    put("id", "voice")
                    put("on", true)
                }
            }
        }
        val known = voiceState() ?: return Text("Waiting for the PC", color = palette.muted)
        if (!known.model.ready) ModelRow(known.model)
        Text("Hold ${known.shortcut?.let { "$it on the PC, or hold " }.orEmpty()}the Voice commands widget, and say one of these. A tap on a microphone works too. This device only listens: your PC does the rest, and the sound is not kept.", color = palette.muted)
        listOf(known.keys to known.trouble, known.dictation to known.dictationTrouble).forEach { (keys, why) -> if (why != null) Text("The shortcut $keys does not work: $why", color = palette.danger, style = Type.small) }
        if (allowed(Manifest.permission.RECORD_AUDIO, "Allow the microphone") && known.model.ready) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
            TextButton("Say a command", Modifier.weight(1f), "mic", strong = true) { slate.voice.listen() }
            TextButton("Dictate", Modifier.weight(1f), "keyboard") { slate.voice.listen(dictating = true) }
        }
        val mods by slate.link.topics.mods.value.collectAsStateWithLifecycle()
        mods?.of("assistant")?.let { assistant ->
            TextButton(assistant.name, Modifier.fillMaxWidth(), assistant.icon.ifEmpty { "sparkle" }) { sheets.open(ViewSheet(assistant.id, JsonObject(emptyMap()), assistant.name)) }
        }
        val suggestions by slate.voice.suggestions.collectAsStateWithLifecycle()
        LaunchedEffect(Unit) { slate.voice.suggest() }
        if (suggestions.isNotEmpty()) {
            Heading("What you can say right now")
            FlowRow(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) {
                suggestions.forEach { one -> Choice("“$one”", null) { slate.voice.say(one) } }
            }
        }
        Heading("Keyword")
        KeywordRow(known.keyword)
        Heading("Commands")
        TextButton("Add a command", Modifier.fillMaxWidth(), "plus") { sheets.open(VoiceCommandSheet(VoiceCommand())) }
        val groups = known.commands.groupBy { it.group } + mapOf("Changed" to known.commands.filter { it.changed }, "Off" to known.commands.filter { !it.on }).filterValues { it.isNotEmpty() }
        val group = which.takeIf(groups::containsKey) ?: groups.keys.first()
        Options(groups.keys.toList(), group, { "$it ${groups.getValue(it).size}" }) { which = it }
        groups.getValue(group).forEach { one ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                SwitchRow(one.name, one.quoted, one.on, Modifier.weight(1f)) { on ->
                    slate.act("voice.enable") {
                        put("id", one.id)
                        put("on", on)
                    }
                }
                GlyphButton("edit", "Change ${one.name}") { sheets.open(if (one.own) VoiceCommandSheet(one) else VoiceWordsSheet(one)) }
            }
        }
        Heading("While you speak")
        SwitchRow("Lower the apps on the PC", "So music does not drown you out. They go back up right after.", known.quiet, Modifier.fillMaxWidth()) { on -> slate.act("voice.quiet") { put("on", on) } }
        if (known.heard.isNotEmpty()) Heading("What was heard, until Slate closes on the PC")
        known.heard.forEach { one ->
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Line("${DateUtils.formatDateTime(context, one.at, DateUtils.FORMAT_SHOW_TIME)}  “${one.text}”")
                    Text(one.failed ?: one.did ?: "Not one of your commands", color = if (one.failed == null) palette.muted else palette.danger, style = Type.small)
                }
                if (one.did == null) GlyphButton("plus", "Make “${one.text}” a command") { sheets.open(VoiceCommandSheet(VoiceCommand(say = listOf(one.text)))) }
            }
        }
        if (known.heard.isNotEmpty()) TextButton("Clear what was heard", Modifier.fillMaxWidth(), "trash") { slate.act("voice.clear") }
    }
}

private class VoiceWordsSheet(private val one: VoiceCommand) : Sheet(one.name) {
    override val topics = listOf("voice")
    private val start = one.say.joinToString("\n")
    private var words by mutableStateOf(start)
    override val unsaved get() = words != start

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val save = { say: List<String> ->
            slate.scope.launch {
                val saved = slate.perform("voice.say") {
                    put("id", one.id)
                    putJsonArray("say") { say.forEach { add(it) } }
                }
                if (saved) sheets.back()
            }
        }
        TextBox(words, "What you say", lines = 5) { words = it }
        SlotHints()
        TextButton("Save", Modifier.fillMaxWidth(), strong = true, enabled = words.isNotBlank()) { save(words.phrases()) }
        if (one.changed) TextButton("Back to the usual words", Modifier.fillMaxWidth(), "undo") { save(emptyList()) }
    }
}

class VoiceCommandSheet(private val start: VoiceCommand) : Sheet(if (start.id.isEmpty()) "New command" else start.name, wide = true) {
    override val topics = listOf("voice", "rules")
    private var one by mutableStateOf(start)
    private var words by mutableStateOf(start.say.joinToString("\n"))
    override val unsaved get() = one != start || words.phrases() != start.say

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val rules by slate.link.topics.routines.rules.value.collectAsStateWithLifecycle()
        TextBox(words, "What you say, like “good night”", lines = 4) { words = it }
        SlotHints()
        TextBox(one.name, "Name (optional)") { one = one.copy(name = it) }
        Heading("Do")
        StepList(one.then, rules?.devices.orEmpty()) { one = one.copy(then = it) }
        SwitchRow("Ask before doing it", "Shows Yes and No first", one.ask, Modifier.fillMaxWidth()) { one = one.copy(ask = it) }
        TextButton("Save", Modifier.fillMaxWidth(), strong = true, enabled = words.isNotBlank() && one.then.isNotEmpty()) {
            slate.scope.launch {
                if (slate.perform("voice.save") { put("command", wire.encodeToJsonElement(VoiceCommand.serializer(), one.copy(say = words.phrases()))) }) sheets.back()
            }
        }
        if (one.id.isNotEmpty()) HoldButton("Hold to delete", Modifier.fillMaxWidth(), "trash") {
            slate.act("voice.remove") { put("id", one.id) }
            sheets.back()
        }
    }
}
