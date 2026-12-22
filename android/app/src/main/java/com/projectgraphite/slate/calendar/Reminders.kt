package com.projectgraphite.slate.calendar

import android.content.Context
import android.media.RingtoneManager
import com.projectgraphite.slate.link.ReminderRing
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import java.time.ZoneId

class Reminders(context: Context, scope: CoroutineScope, rings: Flow<ReminderRing>, say: (String, Boolean) -> Unit) {
    private val current = MutableStateFlow<Event?>(null)
    val ringing: StateFlow<Event?> = current

    init {
        scope.launch {
            rings.collect { ring ->
                ring.text?.let {
                    say("${ring.title}: $it", ring.sound)
                    return@collect
                }
                val zone = ZoneId.systemDefault()
                current.value = ring.entry?.toEvent(zone) ?: ring.feed?.toEvent(zone) ?: return@collect
                if (ring.sound) RingtoneManager.getRingtone(context, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION))?.play()
            }
        }
    }

    fun dismiss() {
        current.value = null
    }
}
