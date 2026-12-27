package com.projectgraphite.slate.widgets

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalContext
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.Page
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive

@Composable
fun WebEvents(pages: List<Page>, current: String, goTo: (String) -> Unit) {
    val slate = LocalSlate.current
    val context = LocalContext.current
    val known by rememberUpdatedState(pages)
    val here by rememberUpdatedState(current)
    LaunchedEffect(slate) {
        slate.link.calls.collect { call ->
            fun text(key: String) = call[key]?.jsonPrimitive?.contentOrNull.orEmpty()
            when (text("t")) {
                "page" -> pageFor(known, here, text("page"))?.let(goTo) ?: slate.notify("There is no page called ${text("page")}")
                "banner" -> {
                    val words = listOf(text("title"), text("text")).filter(String::isNotEmpty).joinToString("\n")
                    if (slate.waits(words)) return@collect
                    slate.notify(words)
                    if (call["sound"]?.jsonPrimitive?.booleanOrNull == true) slate.ding()
                }
            }
        }
    }
}
