package com.projectgraphite.slate.widgets

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.Slate
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.Call
import com.projectgraphite.slate.link.SoundSide
import com.projectgraphite.slate.ui.GlyphButton
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.MuteButton
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.Text
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.expecting
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.put

const val CALLS_AND_CAMERA = "Calls and camera"

private class CallsSheet : Sheet("Leave a call") {
    override val topics = listOf("call")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val calls by slate.link.topics.calls.going.value.collectAsStateWithLifecycle()
        if (calls.isNullOrEmpty()) Text("No call is going on.", color = LocalPalette.current.muted)
        calls?.forEach { call ->
            TextButton(listOfNotNull(call.name, call.place).joinToString(" · "), Modifier.fillMaxWidth(), "callEnd") { slate.act("call.leave") { put("call", call.id) } }
        }
    }
}

fun leaveFace(calls: List<Call>?): Face {
    val only = calls?.singleOrNull()
    return when {
        calls.isNullOrEmpty() -> Face(off = true, note = "No call".takeIf { calls != null })
        only != null -> Face(on = only.sure, note = only.place ?: only.name, tap = does("call.leave", "call" to JsonPrimitive(only.id)))
        else -> Face(on = true, note = "${calls.size} calls", sheet = CallsSheet())
    }
}

@Composable
fun MicrophoneButton(input: SoundSide) {
    val slate = LocalSlate.current
    val (muted, expect) = expecting(input.muted)
    MuteButton("the microphone", muted, true) { expect(!muted) { slate.muteMicrophone(!muted) } }
}

suspend fun Slate.muteMicrophone(on: Boolean) = perform("audio.mute") {
    put("side", "input")
    put("on", on)
}

@Composable
fun LeaveCallButton() {
    val slate = LocalSlate.current
    val sheets = LocalSheets.current
    val calls by slate.link.topics.calls.going.value.collectAsStateWithLifecycle()
    val face = leaveFace(calls)
    val (left, expect) = expecting(face.off)
    GlyphButton("callEnd", listOfNotNull("Leave the call", face.note).joinToString(": "), enabled = !left, active = face.on && !left) {
        val tap = face.tap as? KeyAction.Do
        if (tap == null) face.sheet?.let(sheets::open)
        else expect(true) { slate.perform(tap.act) { tap.with.forEach(::put) } }
    }
}

val callKeys = listOf(
    Ready(CALLS_AND_CAMERA, "Leave the call", "callEnd", does("call.leave"), topics = { listOf(calls.going, discord) }) {
        val calls by link.topics.calls.going.value.collectAsStateWithLifecycle()
        leaveFace(calls)
    },
    Ready(CALLS_AND_CAMERA, "Camera on this device", "photoCamera", KeyAction.Tool("camera")) {
        val board by store.board.collectAsStateWithLifecycle()
        Face(note = "Locked to Slate".takeIf { board.preferences.kiosk })
    },
    Ready(CALLS_AND_CAMERA, "Camera on the PC", "webcam", KeyAction.App("Microsoft.WindowsCamera_8wekyb3d8bbwe!App")),
)
