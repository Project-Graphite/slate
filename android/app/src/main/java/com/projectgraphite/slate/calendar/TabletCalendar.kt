package com.projectgraphite.slate.calendar

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.provider.CalendarContract
import android.provider.CalendarContract.Instances
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transform
import java.time.Duration
import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset

class TabletCalendar(private val context: Context, scope: CoroutineScope) {
    private val allowed = MutableStateFlow(isAllowed())

    @OptIn(ExperimentalCoroutinesApi::class)
    val events: StateFlow<List<Event>?> = allowed
        .flatMapLatest { if (it) changes().conflate().transform { emit(read()); delay(2_000) }.flowOn(Dispatchers.IO) else flowOf(null) }
        .stateIn(scope, SharingStarted.WhileSubscribed(5_000), emptyList<Event>().takeIf { allowed.value })

    fun recheck() {
        allowed.value = isAllowed()
    }

    private fun isAllowed() = context.checkSelfPermission(Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED

    private fun changes(): Flow<Unit> = callbackFlow {
        val observer = object : ContentObserver(null) {
            override fun onChange(selfChange: Boolean) {
                trySend(Unit)
            }
        }
        context.contentResolver.registerContentObserver(CalendarContract.CONTENT_URI, true, observer)
        trySend(Unit)
        awaitClose { context.contentResolver.unregisterContentObserver(observer) }
    }

    private fun read(): List<Event> {
        val zone = ZoneId.systemDefault()
        val now = Instant.now()
        val columns = arrayOf(Instances.TITLE, Instances.BEGIN, Instances.END, Instances.ALL_DAY, Instances.EVENT_LOCATION, Instances.SELF_ATTENDEE_STATUS)
        return Instances.query(context.contentResolver, columns, now.minus(Duration.ofDays(37)).toEpochMilli(), now.plus(Duration.ofDays(45)).toEpochMilli())?.use { rows ->
            generateSequence { rows.takeIf { it.moveToNext() } }
                .filter { it.getInt(5) != CalendarContract.Attendees.ATTENDEE_STATUS_DECLINED }
                .map { row ->
                    val allDay = row.getInt(3) == 1
                    val time = { column: Int ->
                        val at = Instant.ofEpochMilli(row.getLong(column))
                        if (allDay) at.atZone(ZoneOffset.UTC).toLocalDate().atStartOfDay(zone) else at.atZone(zone)
                    }
                    Event(row.getString(0) ?: "Busy", time(1), time(2), allDay, row.getString(4)?.takeIf(String::isNotBlank))
                }
                .toList()
        }.orEmpty()
    }
}
