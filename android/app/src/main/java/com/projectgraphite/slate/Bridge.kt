package com.projectgraphite.slate

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.PowerManager
import android.os.SystemClock
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.ScreenOff
import com.projectgraphite.slate.library.Extra
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.PcState
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

private const val UNTOUCHED = 60_000L

fun ScreenOff.follows(away: Boolean, pc: PcState?, dark: Boolean = false) = dark || when (this) {
    ScreenOff.NEVER -> false
    ScreenOff.SLEEPS -> away || pc?.asleep == true
    ScreenOff.LOCKS -> away || pc?.locked == true || pc?.asleep == true
}

class Bridge(private val context: Context, private val slate: Slate) {
    private val clipboard = context.getSystemService(ClipboardManager::class.java)
    private val screen = context.getSystemService(PowerManager::class.java)
    private val awake = screen.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "slate:waiting")
    private var windows = 0
    val inView = MutableStateFlow(false)
    private val kept = MutableStateFlow(false)
    private var slept = false
    private var dozing = false

    private val preferences get() = slate.store.board.value.preferences

    private fun <T> preference(pick: (Preferences) -> T) = slate.store.board.map { pick(it.preferences) }.distinctUntilChanged()

    private val gone
        get() = preferences.screenOff.follows(slate.link.state.value is LinkState.Away, slate.link.topics.pc.value.value, slate.link.topics.personal.value.value?.dark == true)

    fun start() {
        val link = slate.link
        link.hold(this, mapOf(link.topics.pc.key to 1_000, link.topics.personal.key to 1_000))
        slate.scope.launch {
            link.topics.pc.value.filterNotNull().collect { if (it.macs.isNotEmpty()) link.trust.macs = it.macs }
        }
        slate.scope.launch { preference { it.screenOff }.collectLatest { followScreen() } }
        slate.scope.launch { link.topics.pc.value.map { it?.inUse == true }.distinctUntilChanged().collect { if (it && dozing && !gone) light() } }
        slate.scope.launch { stayUp() }
    }

    fun shown() {
        if (windows++ > 0) return
        inView.value = true
        slate.link.hold(kept, null)
        if (kept.value) context.stopService(Intent(context, Waiting::class.java)) else slate.link.start()
        kept.value = false
        slept = false
        dozing = false
        slate.touchedAt = SystemClock.uptimeMillis()
        slate.link.quiet(false)
        slate.link.retry()
        slate.extraScreen.resume()
    }

    fun hidden() {
        if (--windows > 0) return
        inView.value = false
        slate.link.quiet(true)
        val screening = preferences.extraAlways && slate.extraScreen.state.value != Extra.Off
        if (((preferences.turnsOff || gone) && !screen.isInteractive || screening) && runCatching { context.startService(Intent(context, Waiting::class.java)) }.isSuccess) {
            slate.link.hold(kept, mapOf(slate.link.topics.pad.timers.key to 1_000))
            kept.value = true
            slept = gone
        } else slate.link.stop()
        if (!kept.value || !screening) slate.extraScreen.pause()
    }

    fun copyHere(text: String) = clipboard.setPrimaryClip(ClipData.newPlainText("From the PC", text))

    fun wakeThePc() {
        val pc = slate.link.trust.load() ?: return
        slate.tell { wakePc(slate.link.trust.macs, pc.host) }
    }

    private suspend fun followScreen() = combine(slate.link.state, slate.link.topics.pc.value, slate.link.topics.personal.value) { _, _, _ -> gone }.distinctUntilChanged().collectLatest { if (it) darken() else if (slept) light() }

    private suspend fun stayUp(): Nothing = kept.collectLatest { dark ->
        if (dark) context.power().map { it.plugged }.distinctUntilChanged().collectLatest { plugged ->
            if (!plugged) return@collectLatest
            awake.acquire()
            try {
                awaitCancellation()
            } finally {
                awake.release()
            }
        }
    }

    private suspend fun darken() {
        if (slate.link.state.value !is LinkState.Away) {
            slept = kept.value
            off()
        }
        while (true) {
            val left = slate.touchedAt + UNTOUCHED - SystemClock.uptimeMillis()
            if (left <= 0) off()
            delay(if (left > 0) left else UNTOUCHED)
        }
    }

    fun doze() {
        dozing = slate.kiosk.darken()
    }

    private fun off() {
        if (windows > 0) slate.kiosk.darken()
    }

    @Suppress("DEPRECATION")
    fun light() {
        slept = false
        if (screen.isInteractive) return
        screen.newWakeLock(PowerManager.SCREEN_BRIGHT_WAKE_LOCK or PowerManager.ACQUIRE_CAUSES_WAKEUP, "slate:pc").acquire(3_000)
    }
}
