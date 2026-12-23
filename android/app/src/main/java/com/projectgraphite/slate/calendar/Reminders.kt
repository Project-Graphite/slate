package com.projectgraphite.slate.calendar

import com.projectgraphite.slate.link.ReminderRing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.time.ZoneId

class Reminders(scope: CoroutineScope, rings: Flow<ReminderRing>, say: (String, Boolean) -> Unit, chime: () -> Unit) {
    private val current = MutableStateFlow(emptyList<Event>())
    val ringing: StateFlow<List<Event>> = current

    init {
        scope.launch {
            rings.collect { ring ->
                ring.text?.let {
                    say("${ring.title}: $it", ring.sound)
                    return@collect
                }
                val zone = ZoneId.systemDefault()
                val event = ring.entry?.toEvent(zone) ?: ring.feed?.toEvent(zone) ?: return@collect
                current.update { it + event }
                if (ring.sound) chime()
            }
        }
    }

    fun dismiss() {
        current.update { it.drop(1) }
    }
}
