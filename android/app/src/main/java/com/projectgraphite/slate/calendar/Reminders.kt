package com.projectgraphite.slate.calendar

import android.content.Context
import android.media.RingtoneManager
import com.projectgraphite.slate.link.StrataCalendar
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import java.time.Instant

class Reminders(context: Context, scope: CoroutineScope, calendar: TabletCalendar, strata: StateFlow<StrataCalendar?>) {
    private val current = MutableStateFlow<Event?>(null)
    val ringing: StateFlow<Event?> = current
    private val rung = mutableSetOf<String>()

    init {
        scope.launch {
            combine(strata, calendar.events, calendar.lead, ::Triple).collectLatest { (entries, tablet, lead) ->
                if (lead < 0) return@collectLatest
                val events = agenda(entries, tablet)
                while (true) {
                    due(events, Instant.now(), lead, rung)?.let {
                        rung += it.ringKey
                        current.value = it
                        if (calendar.sound.value) RingtoneManager.getRingtone(context, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION))?.play()
                    }
                    delay(10_000)
                }
            }
        }
    }

    fun dismiss() {
        current.value = null
    }
}
