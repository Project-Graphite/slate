package com.projectgraphite.slate.widgets

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import com.projectgraphite.slate.ui.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.NumbersSheet
import com.projectgraphite.slate.ui.TextButton
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.TypingSheet
import com.projectgraphite.slate.ui.ownsHold
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put

@Composable
fun SendKey(label: String, modifier: Modifier = Modifier, icon: String? = null, repeats: Boolean = false, on: Boolean = false, onPress: () -> Unit) {
    val palette = LocalPalette.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val press by rememberUpdatedState(onPress)
    val ink = if (on) palette.onInk else palette.ink
    Box(
        modifier.height(52.dp).clip(ControlShape).background(if (on) palette.accent else palette.raised)
            .semantics(mergeDescendants = true) {
                role = Role.Button
                contentDescription = label
                onClick { press(); true }
            }
            .then(if (repeats) Modifier.ownsHold() else Modifier).pointerInput(repeats) {
                awaitEachGesture {
                    awaitFirstDown()
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    if (!repeats) {
                        if (waitForUpOrCancellation() != null) press()
                        return@awaitEachGesture
                    }
                    press()
                    val repeating = scope.launch {
                        delay(400)
                        while (true) {
                            press()
                            delay(60)
                        }
                    }
                    try {
                        waitForUpOrCancellation()
                    } finally {
                        repeating.cancel()
                    }
                }
            },
        Alignment.Center,
    ) {
        if (icon != null) Glyph(icon, tint = ink) else Text(label, color = ink, style = Type.strong, maxLines = 1)
    }
}

@Composable
fun PressKey(label: String, keys: String, modifier: Modifier = Modifier, icon: String? = null, repeats: Boolean = false) {
    val link = LocalSlate.current.link
    SendKey(label, modifier, icon, repeats) { link.send("input.press") { put("keys", keys) } }
}

@Composable
fun MediaKeys() = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
    PressKey("Previous track", "prevtrack", Modifier.weight(1f), "previous")
    PressKey("Play or pause", "playpause", Modifier.weight(1f), "play")
    PressKey("Next track", "nexttrack", Modifier.weight(1f), "next")
    PressKey("Mute", "volumemute", Modifier.weight(1f), "volumeMute")
    PressKey("Volume down", "volumedown", Modifier.weight(1f), "arrowDown", repeats = true)
    PressKey("Volume up", "volumeup", Modifier.weight(1f), "arrowUp", repeats = true)
}

@Composable
fun TypingWidget() = Card(title = "Typing", detail = TypingSheet()) {
    val sheets = LocalSheets.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth > 260.dp
        val keys = maxHeight > 150.dp && wide
        val media = maxHeight > 220.dp && maxWidth > 340.dp
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(8.dp, Alignment.CenterVertically)) {
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                TextButton("Keyboard", Modifier.weight(1f), "keyboard") { sheets.open(TypingSheet()) }
                if (wide) TextButton("Numbers", Modifier.weight(1f)) { sheets.open(NumbersSheet()) }
            }
            if (keys) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp)) {
                PressKey("Esc", "esc", Modifier.weight(1f))
                PressKey("Tab", "tab", Modifier.weight(1f))
                PressKey("Enter", "enter", Modifier.weight(1f))
                PressKey("Delete", "backspace", Modifier.weight(1f), repeats = true)
            }
            if (media) MediaKeys()
        }
    }
}
