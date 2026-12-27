package com.projectgraphite.slate.widgets

import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle

val bridgeKeys = listOf(
    Ready("PC and device", "Voice typing", "dictate", does("dictation.toggle"), topics = { listOf(bridge.dictation) }) {
        val dictation by link.topics.bridge.dictation.value.collectAsStateWithLifecycle()
        Face(on = dictation?.running == true)
    },
)
