package com.projectgraphite.slate.widgets

import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.link.isLow
import com.projectgraphite.slate.link.title

val batteryKeys = listOf(
    Ready("Batteries", "Lowest battery", "battery", KeyAction.Do("batteries.report"), topics = { listOf(batteries) }) {
        val known by link.topics.batteries.value.collectAsStateWithLifecycle()
        val board by store.board.collectAsStateWithLifecycle()
        known.orEmpty().filter { !it.hidden && !it.away }.minByOrNull { it.level }?.let {
            Face(on = it.isLow(board.preferences.lowBattery), label = "${it.level}% ${it.title}", icon = it.glyph)
        }
    },
)
