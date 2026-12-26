package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import java.util.Locale

private fun clock(millis: Long): String {
    val seconds = millis / 1_000
    return if (seconds >= 3_600) "%d:%02d:%02d".format(Locale.ROOT, seconds / 3_600, seconds / 60 % 60, seconds % 60)
    else "%d:%02d".format(Locale.ROOT, seconds / 60, seconds % 60)
}

@Composable
fun SoundSigns() {
    val sound = LocalSlate.current.tabletSound
    val listening by sound.listening.collectAsStateWithLifecycle()
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
        if (listening) TextButton("Listening to the PC. Stop", icon = "headphones", strong = true, onClick = sound::stopListening)
    }
}
