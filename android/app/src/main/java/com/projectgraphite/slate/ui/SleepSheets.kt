package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.widgets.span
import kotlinx.serialization.json.put

class SleepSheet : Sheet("Sleep timer") {
    override val topics = listOf("sleeptimer", "film")

    @Composable
    override fun ColumnScope.Content() {
        val slate = LocalSlate.current
        val timer by slate.link.topics.library.sleep.value.collectAsStateWithLifecycle()
        val film = pcData(slate.link.topics.film)
        val now = rememberTick(1_000)
        val ends = timer?.ends
        Text(ends?.let { "The sound stops in ${span(it - now)}" } ?: "Fade the PC's sound and pause what plays after", color = LocalPalette.current.muted)
        Options(listOf(15, 30, 45, 60, 90, 120), 0, { "$it min" }) { minutes -> slate.act("sleeptimer.start") { put("minutes", minutes) } }
        if (film?.timed == true) Choice("When this ends", null, Modifier.fillMaxWidth(), film.title.ifEmpty { film.app }, "moon") { slate.act("film.sleep") }
        if (ends != null) TextButton("Turn the timer off", Modifier.fillMaxWidth(), "close") { slate.act("sleeptimer.cancel") }
    }
}
