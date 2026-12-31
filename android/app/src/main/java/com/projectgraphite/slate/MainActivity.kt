package com.projectgraphite.slate

import android.content.pm.ActivityInfo
import android.net.wifi.WifiManager
import android.os.SystemClock
import android.view.KeyEvent
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalView
import com.projectgraphite.slate.board.Hold
import com.projectgraphite.slate.board.OPEN_EXTRA_SCREEN
import com.projectgraphite.slate.board.ScreenOff
import com.projectgraphite.slate.board.nightNow
import com.projectgraphite.slate.board.roomBrightness
import com.projectgraphite.slate.ui.Spoken
import java.time.LocalTime
import android.os.Build
import android.os.Bundle
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.compose.ui.geometry.Offset
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.projectgraphite.slate.board.Awake
import com.projectgraphite.slate.library.Hearing
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.ui.EDGE
import com.projectgraphite.slate.ui.Root
import com.projectgraphite.slate.ui.ScanSheet
import com.projectgraphite.slate.ui.SlateTheme
import com.projectgraphite.slate.widgets.run
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.roundToInt

private const val WOKEN_FOR = 30_000L
private const val MOUSE_STAYS = 150L
private const val MOUSE_GONE = 1_000L
private const val HAND_LEFT = 1_000L

class MainActivity : ComponentActivity() {
    private val slate by lazy { (application as App).slate }
    private var touched by mutableLongStateOf(0L)
    private var dimmed by mutableStateOf(false)
    private var resting by mutableStateOf(false)
    private var watched by mutableStateOf(false)
    private val held = mutableListOf<MotionEvent>()
    private var covered = false
    private var fromEdge: Float? = null
    private var hushed = false
    private var woke by mutableLongStateOf(0L)
    private var night by mutableStateOf(false)
    private val dark get() = dimmed && !watched
    private val asleep get() = night && !watched
    private var lux by mutableStateOf<Float?>(null)
    private val fastWifi by lazy {
        if (Build.VERSION.SDK_INT < 29) null
        else applicationContext.getSystemService(WifiManager::class.java)?.createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "slate:link")?.apply { setReferenceCounted(false) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setBackgroundDrawable(null)
        enableEdgeToEdge()
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
        val powers = power()
        setContent {
            val board by slate.store.board.collectAsStateWithLifecycle()
            val power by powers.collectAsStateWithLifecycle(Power())
            val state by slate.link.state.collectAsStateWithLifecycle()
            val pc by slate.link.topics.pc.value.collectAsStateWithLifecycle()
            val preferences = board.preferences
            val pcResting = pc?.resting == true || state is LinkState.Away
            val picturing by slate.extraScreen.inSight.collectAsStateWithLifecycle()
            val screening = picturing && !pcResting
            val couching by slate.couching.collectAsStateWithLifecycle()
            LaunchedEffect(couching) { if (couching) wake(SystemClock.uptimeMillis()) }
            LaunchedEffect(Unit) {
                slate.link.calls.collect {
                    val kind = it["t"]?.jsonPrimitive?.contentOrNull
                    if (kind == "rest") resting = true
                    if (kind == "extrascreen") showExtraScreen()
                    if (kind == "page" && it["wake"]?.jsonPrimitive?.booleanOrNull == true) showPages()
                    if (kind == "voice") slate.voice.receive(it)
                    if (kind == "sense" && it["do"]?.jsonPrimitive?.contentOrNull == "wake") {
                        val on = it["on"]?.jsonPrimitive?.booleanOrNull
                        if (on == null) wake(SystemClock.uptimeMillis()) else watched = on
                    }
                }
            }
            LaunchedEffect(Unit) {
                slate.extraScreen.full.collect { if (!it) slate.extraScreen.pin(true) }
            }
            LaunchedEffect(Unit) {
                slate.extraScreen.mouse.collectLatest { here ->
                    if (!here) return@collectLatest
                    delay(MOUSE_STAYS)
                    if (slate.couch.value.open || touching() || slate.extraScreen.inSight.value) return@collectLatest
                    if (!slate.extraScreen.full.value) slate.extraScreen.pin(false)
                    showExtraScreen()
                }
            }
            LaunchedEffect(Unit) {
                combine(slate.extraScreen.mouse, slate.extraScreen.pinned) { here, pinned -> here || pinned }.distinctUntilChanged().collectLatest { stays ->
                    if (stays) return@collectLatest
                    delay(MOUSE_GONE)
                    while (touching()) delay(HAND_LEFT)
                    if (slate.store.board.value.preferences.extraFollows) slate.extraScreen.full(false)
                }
            }
            val darkening = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { slate.kiosk.darken() }
            LaunchedEffect(Unit) {
                slate.wishes.collect { if (it == Wish.REST) rest() else darkening.launch(slate.kiosk.asking()) }
            }
            LaunchedEffect(Unit) {
                for (question in slate.appUpdate.asking) {
                    wake(SystemClock.uptimeMillis())
                    slate.kiosk.stepAside(this@MainActivity)
                    startActivity(question)
                }
            }
            LaunchedEffect(Unit) {
                repeatOnLifecycle(Lifecycle.State.STARTED) {
                    launch { slate.senses.follow(this) }
                    slate.senses.run({ ContextCompat.getDisplayOrDefault(this@MainActivity).rotation }) {
                        !hasWindowFocus() || ViewCompat.getRootWindowInsets(window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == true
                    }
                }
            }

            LaunchedEffect(night || dimmed) { slate.senses.unlit.value = night || dimmed }
            LaunchedEffect(asleep || dark) {
                if (asleep || dark) covered = true
                else window.decorView.post {
                    covered = false
                    handOver()
                }
            }
            val away = state is LinkState.Away
            LaunchedEffect(state is LinkState.Connected) { watched = false }
            val hearing by slate.voice.hearing.collectAsStateWithLifecycle()
            val spokenTo = hearing != Hearing.Quiet
            LaunchedEffect(spokenTo) { if (spokenTo) wake(SystemClock.uptimeMillis()) }
            val playing = slate.playing && !pcResting
            LaunchedEffect(touched, preferences.dimAfter, pcResting, resting, screening, playing, spokenTo, couching) {
                if (resting || !pcResting) dimmed = resting
                if (!resting && !screening && !playing && !spokenTo && preferences.dimAfter != 0) {
                    delay(if (pcResting || couching) minOf(20_000L, preferences.dimMillis) else preferences.dimMillis)
                    slate.cards.stack.first { stack -> stack.shown.all { it.card.lasts } }
                    dimmed = true
                }
            }
            val rings by slate.rings.collectAsStateWithLifecycle()
            val ringing = rings.isNotEmpty()
            LaunchedEffect(ringing) { if (ringing) wake(SystemClock.uptimeMillis()) }
            val lapsing = (slate.sheets.stack.lastOrNull() as? ScanSheet)?.lapsing == true
            val busy = watched || ringing || screening || couching || playing || lapsing || spokenTo || pc?.inUse == true && !pcResting
            LaunchedEffect(touched, busy, preferences.offAfter) {
                if (busy || preferences.offAfter == 0) return@LaunchedEffect
                repeatOnLifecycle(Lifecycle.State.RESUMED) {
                    delay(preferences.offAfter * 60_000L)
                    slate.bridge.doze()
                }
            }
            val awaySince = remember(away) { if (away) SystemClock.elapsedRealtime() else null }
            LaunchedEffect(preferences, lux, awaySince, woke, ringing, screening, couching) {
                val wanted = { preferences.nightNow(LocalTime.now().let { it.hour * 60 + it.minute }, lux, awaySince?.let { SystemClock.elapsedRealtime() - it } ?: 0) }
                if (!preferences.nightAt && !preferences.nightDark && preferences.nightAway == 0) {
                    night = false
                    return@LaunchedEffect
                }
                while (true) {
                    night = !ringing && !screening && !couching && SystemClock.uptimeMillis() - woke > WOKEN_FOR && wanted()
                    delay(5_000)
                }
            }
            LaunchedEffect(preferences.nightDark, preferences.autoBrightness) {
                if (!preferences.nightDark && !preferences.autoBrightness) lux = null
                else repeatOnLifecycle(Lifecycle.State.RESUMED) { watchLight { lux = it.roundToInt().toFloat() } }
            }
            LaunchedEffect(asleep) {
                if (asleep) repeatOnLifecycle(Lifecycle.State.RESUMED) { watchHand { wake(SystemClock.uptimeMillis()) } }
            }
            val cards by slate.cards.stack.collectAsStateWithLifecycle()
            val loud = remember(cards) { cards.all.filter { it.card.wakes }.map { it.card.tag }.toSet() }
            var known by remember { mutableStateOf(emptySet<String>()) }
            LaunchedEffect(loud) {
                if ((night || dimmed) && !known.containsAll(loud)) wake(SystemClock.uptimeMillis())
                known = loud
            }
            val brightness = when {
                asleep && slate.lamp -> 1f
                asleep -> preferences.nightBrightness / 100f
                dark -> preferences.dimTo / 100f
                slate.lit != null -> slate.lit?.let { it / 100f }
                preferences.autoBrightness -> lux?.let { (roomBrightness(it) * 50).roundToInt() / 50f }
                preferences.brightness > 0 -> preferences.brightness / 100f
                else -> null
            }
            LaunchedEffect(brightness) {
                window.attributes = window.attributes.apply { screenBrightness = brightness ?: WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE }
            }
            LaunchedEffect(preferences.fullScreen, preferences.orientation, preferences.vibrate) {
                WindowCompat.getInsetsController(window, window.decorView).run {
                    if (preferences.fullScreen) hide(WindowInsetsCompat.Type.systemBars()) else show(WindowInsetsCompat.Type.systemBars())
                }
                requestedOrientation = when (preferences.orientation) {
                    Hold.AUTO -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                    Hold.LANDSCAPE -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                    Hold.PORTRAIT -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
                }
            }
            LaunchedEffect(preferences, power, resting, screening, couching) {
                val wanted = when {
                    screening || couching -> true
                    resting -> power.plugged || power.level > preferences.lowBattery
                    else -> when (preferences.awake) {
                        Awake.ALWAYS -> true
                        Awake.CHARGING -> power.plugged
                        Awake.NEVER -> false
                    }
                }
                if (wanted) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            val keeper = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
                if (!slate.kiosk.mayDarken) lifecycleScope.launch {
                    while (!slate.link.synced) delay(500)
                    slate.store.change { it.copy(preferences = it.preferences.copy(screenOff = ScreenOff.NEVER, offAfter = 0)) }
                }
            }
            LaunchedEffect(preferences.turnsOff) {
                if (preferences.turnsOff && !slate.kiosk.mayDarken) keeper.launch(slate.kiosk.asking())
            }
            LaunchedEffect(preferences.kiosk) {
                repeatOnLifecycle(Lifecycle.State.RESUMED) {
                    do {
                        if (hasWindowFocus()) slate.kiosk.apply(this@MainActivity, preferences.kiosk)
                        delay(1_000)
                    } while (preferences.kiosk)
                }
            }
            LaunchedEffect(power.plugged, dark) {
                if (power.plugged && !dark) fastWifi?.acquire() else fastWifi?.release()
            }
            CompositionLocalProvider(LocalSlate provides slate) {
                Spoken(slate.region.collectAsStateWithLifecycle().value) {
                    SlateTheme(preferences) {
                        LocalView.current.isHapticFeedbackEnabled = preferences.vibrate
                        Root(board, power, dark, asleep, ::rest)
                    }
                }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        wake(SystemClock.uptimeMillis())
        slate.bridge.shown()
    }

    override fun onResume() {
        super.onResume()
        slate.voice.refresh()
        slate.appUpdate.returned()
    }

    override fun onStop() {
        slate.bridge.hidden()
        super.onStop()
    }

    override fun onDestroy() {
        fastWifi?.release()
        super.onDestroy()
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        slate.pressedAt = event.eventTime
        keepBarsAway(event)
        if (asleep && (slate.lamp || slate.lampButton.contains(Offset(event.x, event.y)))) return super.dispatchTouchEvent(event)
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            val speaks = !asleep && slate.sheets.stack.isEmpty() && listOf(slate.voice.button, slate.voice.typingButton).any { it.contains(Offset(event.x, event.y)) }
            val clock = asleep || dark && slate.store.board.value.preferences.aod
            held.clear()
            if (clock && !speaks && !slate.couching.value && slate.rings.value.isEmpty()) held += MotionEvent.obtain(event)
            wake(event.eventTime)
        } else if (held.isNotEmpty()) held += MotionEvent.obtain(event)
        slate.touchedAt = event.eventTime
        if (held.isEmpty()) return super.dispatchTouchEvent(event)
        handOver()
        return true
    }

    private fun handOver() {
        val slop = ViewConfiguration.get(this).scaledTouchSlop
        if (covered || held.none { it.pointerCount > 1 || hypot(it.x - held[0].x, it.y - held[0].y) > slop }) return
        val swipe = held.toList()
        held.clear()
        swipe.forEach {
            super.dispatchTouchEvent(it)
            it.recycle()
        }
    }

    private fun keepBarsAway(event: MotionEvent) {
        val edge = EDGE.value * resources.displayMetrics.density
        if (event.actionMasked == MotionEvent.ACTION_DOWN) fromEdge = event.y.takeIf { it < edge || it > window.decorView.height - edge }
        val from = fromEdge ?: return
        val over = event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL
        if (!over && (hushed || abs(event.y - from) <= 2 * edge)) return
        hushed = !over
        if (over) fromEdge = null
        val preferences = slate.store.board.value.preferences
        if (preferences.kiosk && preferences.fullScreen) WindowCompat.getInsetsController(window, window.decorView).run {
            show(WindowInsetsCompat.Type.systemBars())
            hide(WindowInsetsCompat.Type.systemBars())
        }
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        slate.pressedAt = event.eventTime
        return super.dispatchKeyEvent(event)
    }

    private fun rest() {
        resting = true
        watched = false
    }

    private fun touching() = SystemClock.uptimeMillis() - slate.pressedAt < HAND_LEFT

    private fun showExtraScreen() {
        if (slate.extraScreen.full.value && slate.extraScreen.inSight.value && !slate.couch.value.open) return slate.extraScreen.full(false)
        slate.bridge.light()
        wake(SystemClock.uptimeMillis())
        slate.run(OPEN_EXTRA_SCREEN) {}
    }

    private fun showPages() {
        slate.extraScreen.full(false)
        slate.couch.update { it.turned(false) }
        slate.sheets.close()
        slate.bridge.light()
        wake(SystemClock.uptimeMillis())
    }

    private fun wake(at: Long) {
        woke = at
        night = false
        resting = false
        dimmed = false
        touched = at
    }
}
