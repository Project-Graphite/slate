package com.projectgraphite.slate

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.PowerManager
import android.os.PersistableBundle
import android.os.SystemClock
import com.projectgraphite.slate.board.NoticeAlert
import com.projectgraphite.slate.board.Preferences
import com.projectgraphite.slate.board.ScreenOff
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.PcState
import com.projectgraphite.slate.link.arrivals
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put

private const val PLUG_EVERY = 300_000L
private const val UNTOUCHED = 60_000L

fun reminder(level: Int, plugged: Boolean, low: Int, high: Int): String? = when {
    plugged && level >= high -> "Unplug the device, it is at $level%"
    !plugged && level <= low -> "Plug the device in, it is at $level%"
    else -> null
}

fun ScreenOff.follows(away: Boolean, pc: PcState?, everythingOff: Boolean = false) = everythingOff || when (this) {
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
    private val paused = MutableStateFlow(false)
    val chargerOff: StateFlow<Boolean> = paused

    private val preferences get() = slate.store.board.value.preferences

    private fun <T> preference(pick: (Preferences) -> T) = slate.store.board.map { pick(it.preferences) }.distinctUntilChanged()

    private val gone
        get() = preferences.screenOff.follows(slate.link.state.value is LinkState.Away, slate.link.topics.pc.value.value, slate.link.topics.stagehand.value.value?.everythingOff == true)

    fun start() {
        val link = slate.link
        link.hold(this, mapOf(link.topics.pc.key to 1_000, link.topics.stagehand.key to 1_000))
        slate.scope.launch {
            link.topics.pc.value.filterNotNull().collect { if (it.macs.isNotEmpty()) link.trust.macs = it.macs }
        }
        slate.scope.launch { preference { it.screenOff }.collectLatest { followScreen() } }
        slate.scope.launch { link.topics.pc.value.map { it?.inUse == true }.distinctUntilChanged().collect { if (it && dozing && !gone) light() } }
        slate.scope.launch { stayUp() }
        slate.scope.launch { preference { it.noticeAlert }.collectLatest { if (it != NoticeAlert.NONE) alert() } }
        slate.scope.launch { preference { Triple(it.chargeCare, it.chargeLow, it.chargeHigh) }.collectLatest { (on, low, high) -> if (on) care(low, high) else paused.value = false } }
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
        slate.tabletSound.stop()
        slate.extraScreen.pause()
        slate.link.quiet(true)
        if ((preferences.turnsOff || gone) && !screen.isInteractive && runCatching { context.startService(Intent(context, Waiting::class.java)) }.isSuccess) {
            slate.link.hold(kept, mapOf(slate.link.topics.pad.timers.key to 1_000))
            kept.value = true
            slept = gone
        } else slate.link.stop()
    }

    private fun switchedOff(action: String) = slate.link.topics.off.value.value?.actions?.contains(action) == true

    fun copyHere(text: String, private: Boolean = false) {
        clipboard.setPrimaryClip(
            ClipData.newPlainText("From the PC", text).apply {
                if (private) description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
            },
        )
    }

    fun wakeThePc() {
        val pc = slate.link.trust.load() ?: return
        slate.tell { wakePc(slate.link.trust.macs, pc.host) }
    }

    private suspend fun followScreen() = combine(slate.link.state, slate.link.topics.pc.value, slate.link.topics.stagehand.value) { _, _, _ -> gone }.distinctUntilChanged().collectLatest { if (it) darken() else if (slept) light() }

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

    private suspend fun alert() {
        val topic = slate.link.topics.bridge.notices
        val holder = Any()
        slate.link.hold(holder, mapOf(topic.key to 3_000))
        try {
            var known: Set<Long>? = null
            topic.value.filterNotNull().collect { notices ->
                if (!notices.on || notices.why != null) {
                    known = null
                    return@collect
                }
                arrivals(known, notices.items).takeLast(3).forEach { notice ->
                    slate.notify(listOf(notice.app, notice.title).filter(String::isNotBlank).joinToString(": "))
                    if (preferences.noticeAlert == NoticeAlert.SOUND) slate.ding()
                }
                known = known.orEmpty() + notices.items.map { it.id }
            }
        } finally {
            slate.link.hold(holder, null)
        }
    }

    private suspend fun care(low: Int, high: Int) {
        var reminded: String? = null
        val beat = flow {
            while (true) {
                emit(Unit)
                delay(PLUG_EVERY)
            }
        }
        val connected = slate.link.state.map { it is LinkState.Connected }.distinctUntilChanged()
        combine(context.power(), connected, beat) { power, _, _ -> power }.conflate().collect { power ->
            val plug = try {
                val answer = if (switchedOff("tablet.battery")) null else slate.link.act("tablet.battery") {
                    put("level", power.level)
                    put("plugged", power.plugged)
                    put("low", low)
                    put("high", high)
                }.jsonObject
                answer?.get("did")?.jsonPrimitive?.contentOrNull?.let {
                    paused.value = power.plugged
                    slate.notify(it, true)
                }
                answer?.get("plug")?.jsonPrimitive?.booleanOrNull == true
            } catch (error: ActionFailed) {
                if (slate.link.state.value is LinkState.Connected) slate.notify(error.message.orEmpty(), false)
                false
            }
            val say = if (plug) null else reminder(power.level, power.plugged, low, high)
            if (say != null && say.substringBefore(',') != reminded) slate.notify(say, false)
            reminded = say?.substringBefore(',')
        }
    }
}
