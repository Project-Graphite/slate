package com.projectgraphite.slate.tools

import com.projectgraphite.slate.link.Film
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.update

private const val LEAVES_AFTER = 4_000L

data class Couch(val open: Boolean = false, val itself: Boolean = false, val offered: Boolean = false) {
    fun starts() = if (offered) this else Couch(true, !open, true)

    fun ends() = Couch(open && !itself)

    fun turned(on: Boolean) = copy(open = on, itself = false)
}

fun Film?.fills(): Boolean? = if (this?.full != true) false else true.takeIf { playing != false }

suspend fun MutableStateFlow<Couch>.follow(films: Flow<Film?>) = films.mapNotNull { it.fills() }.distinctUntilChanged().collectLatest { fills ->
    if (fills) return@collectLatest update(Couch::starts)
    delay(LEAVES_AFTER)
    update(Couch::ends)
}
