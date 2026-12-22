package com.projectgraphite.slate.link

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import com.projectgraphite.slate.LocalSlate

@Composable
fun Watching(every: Int, topics: Topics.() -> List<Topic<*>>) {
    val link = LocalSlate.current.link
    DisposableEffect(link) {
        val holder = Any()
        link.hold(holder, link.topics.topics().associate { it.key to every })
        onDispose { link.hold(holder, null) }
    }
}
