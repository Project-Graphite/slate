package com.projectgraphite.slate.link

import android.os.SystemClock
import com.projectgraphite.slate.Sample
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.runningFold
import kotlinx.coroutines.flow.stateIn

const val TREND_MILLIS = 3_600_000L

fun StateFlow<Stats?>.trend(scope: CoroutineScope): StateFlow<List<Sample>> = filterNotNull()
    .runningFold(emptyList<Sample>()) { known, stats ->
        val now = SystemClock.elapsedRealtime()
        known.dropWhile { now - it.at > TREND_MILLIS } + Sample(now, stats)
    }
    .stateIn(scope, SharingStarted.Eagerly, emptyList())
