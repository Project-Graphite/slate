package com.projectgraphite.slate.library

import android.content.Context
import android.hardware.display.DisplayManager
import android.media.MediaCodec
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.util.DisplayMetrics
import android.view.Display
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import com.projectgraphite.slate.link.ActionFailed
import com.projectgraphite.slate.link.Link
import com.projectgraphite.slate.link.LinkState
import com.projectgraphite.slate.link.Streamed
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.add
import kotlinx.serialization.json.addJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import java.io.DataInputStream
import java.io.IOException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

private const val VIDEO = MediaFormat.MIMETYPE_VIDEO_AVC
private const val TRIES = 5
private const val SETTLED = 5_000L
private const val AGAIN = 30_000L
private const val SETUP_WITHIN = 256
private const val PICTURE = 1_000_000_000L / 60
private const val USUAL_WAIT = 2
private const val MOST_SKIPPED = 4
private const val REST = 500_000_000L
private const val FOLLOWED = 60

sealed interface Extra {
    data object Off : Extra
    data object Waiting : Extra
    data class On(val width: Int, val height: Int) : Extra
}

class Finger(val id: Int, val x: Float, val y: Float)

fun startsAfresh(packet: ByteArray): Boolean =
    (0 until minOf(packet.size - 3, SETUP_WITHIN)).any { packet[it] == 0.toByte() && packet[it + 1] == 0.toByte() && packet[it + 2] == 1.toByte() && packet[it + 3].toInt() and 0x1f == 7 }

class Backlog {
    private val waiting = ArrayDeque<Pair<Long, Long>>()
    private var skips = 0
    private var judgedFrom = Long.MIN_VALUE

    fun shows(picture: Long, now: Long): Boolean {
        if (skips > 0) {
            if (--skips == 0) judgedFrom = now + REST
            return false
        }
        if (waiting.size == FOLLOWED) waiting.removeFirst()
        waiting.addLast(picture to now)
        return true
    }

    fun shown(picture: Long, at: Long) {
        while (waiting.isNotEmpty() && waiting.first().first < picture) waiting.removeFirst()
        val since = waiting.firstOrNull()?.takeIf { it.first == picture }?.second ?: return
        if (skips == 0 && since >= judgedFrom) skips = ((at - since) / PICTURE - USUAL_WAIT).toInt().coerceIn(0, MOST_SKIPPED)
    }
}

fun touching(fingers: List<Finger>, width: Int, height: Int): JsonObject = buildJsonObject {
    putJsonArray("touch") {
        fingers.forEach {
            addJsonArray {
                add(it.id)
                add(it.x / width)
                add(it.y / height)
            }
        }
    }
}

class ExtraScreen(private val context: Context, private val scope: CoroutineScope, private val link: Link, private val notify: (String, Boolean?) -> Unit) : SurfaceHolder.Callback {
    private val now = MutableStateFlow<Extra>(Extra.Off)
    val state: StateFlow<Extra> = now
    private val whole = MutableStateFlow(false)
    val full: StateFlow<Boolean> = whole
    private val staying = MutableStateFlow(true)
    val pinned: StateFlow<Boolean> = staying
    private val sight = MutableStateFlow(false)
    val inSight: StateFlow<Boolean> = sight
    private val pointed = MutableStateFlow(false)
    val mouse: StateFlow<Boolean> = pointed

    private var wanted = false
    @Volatile private var lasting = false
    private var running: Job? = null
    private var described: Pair<Int, Int>? = null
    @Volatile private var surface: Surface? = null
    @Volatile private var player: Player? = null
    @Volatile private var out: Channel<JsonObject>? = null

    fun start() {
        wanted = true
        resume()
    }

    fun open() {
        whole.value = true
        start()
    }

    fun always(on: Boolean) {
        lasting = on
        if (on) start()
    }

    fun stop() {
        val job = running
        wanted = false
        running = null
        whole.value = false
        when (val open = out) {
            null -> job?.cancel()
            else -> {
                open.trySend(buildJsonObject { put("stop", true) })
                scope.launch {
                    withTimeoutOrNull(500) { job?.join() }
                    job?.cancel()
                }
            }
        }
        now.value = Extra.Off
    }

    fun pause() {
        running?.cancel()
        running = null
        if (wanted) now.value = Extra.Waiting
    }

    fun resume() {
        if (wanted && running == null) running = keep()
    }

    fun turned() {
        if (running == null || described == null || described == metrics().let { it.widthPixels to it.heightPixels }) return
        pause()
        resume()
    }

    fun full(on: Boolean) {
        whole.value = on
    }

    fun pin(on: Boolean) {
        staying.value = on
    }

    fun touch(event: MotionEvent, width: Int, height: Int) {
        val lifted = when (event.actionMasked) {
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> 0 until event.pointerCount
            MotionEvent.ACTION_POINTER_UP -> event.actionIndex..event.actionIndex
            else -> IntRange.EMPTY
        }
        val fingers = (0 until event.pointerCount).filter { it !in lifted }.map { Finger(event.getPointerId(it), event.getX(it), event.getY(it)) }
        out?.trySend(touching(fingers, width, height))
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        surface = holder.surface
        sight.value = true
        scope.launch(Dispatchers.IO) { player?.show(holder.surface) }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        player?.hide(holder.surface)
        if (surface != holder.surface) return
        surface = null
        sight.value = false
    }

    @Suppress("DEPRECATION")
    private fun metrics() = DisplayMetrics().also { context.getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(it) }

    private fun JsonObjectBuilder.describe() {
        val metrics = metrics()
        described = metrics.widthPixels to metrics.heightPixels
        val decoder = MediaCodecList(MediaCodecList.REGULAR_CODECS).run {
            val name = findDecoderForFormat(MediaFormat.createVideoFormat(VIDEO, 1280, 720)) ?: throw ActionFailed("Cannot display PC’s video stream")
            codecInfos.first { it.name == name }.getCapabilitiesForType(VIDEO).videoCapabilities!!
        }
        val most = decoder.supportedWidths.upper
        put("width", metrics.widthPixels)
        put("height", metrics.heightPixels)
        put("density", metrics.density)
        putJsonArray("decodes") {
            add(most)
            add(decoder.getSupportedHeightsFor(most).upper)
        }
    }

    private fun keep() = scope.launch(Dispatchers.IO) {
        var failures = 0
        var told = ""
        while (true) {
            now.value = Extra.Waiting
            link.state.first { it is LinkState.Connected }
            val began = SystemClock.elapsedRealtime()
            val problem = try {
                link.stream("extrascreen") { describe() }.use { open ->
                    val size = Extra.On(open.reply.getValue("width").jsonPrimitive.int, open.reply.getValue("height").jsonPrimitive.int)
                    now.value = size
                    told = ""
                    watch(open, size)
                }
                null
            } catch (error: IOException) {
                ensureActive()
                if (SystemClock.elapsedRealtime() - began > SETTLED) failures = 0
                if (++failures < TRIES) null else link.why(error)
            } catch (error: ActionFailed) {
                error.message.orEmpty()
            }
            if (problem != null) {
                if (problem != told) notify(problem, false)
                whole.value = false
                if (!lasting) break
                told = problem
                now.value = Extra.Waiting
            }
            delay(if (problem == null) 1_000 else AGAIN)
        }
        wanted = false
        running = null
        now.value = Extra.Off
    }

    private suspend fun watch(open: Streamed, size: Extra.On): Unit = coroutineScope {
        val lines = Channel<JsonObject>(Channel.UNLIMITED)
        val playing = Player(size) { lines.trySend(it) }
        val closer = launch { try { awaitCancellation() } finally { open.close() } }
        val writer = launch {
            for (line in lines) {
                open.output.write("$line\n".toByteArray())
                open.output.flush()
            }
        }
        out = lines
        player = playing
        try {
            playing.show(surface)
            val input = DataInputStream(open.input.buffered(1 shl 18))
            while (true) {
                val length = input.readInt()
                playing.check()
                if (length > 0) playing.play(ByteArray(length).also(input::readFully))
                else if (length < 0) pointed.value = length and 1 == 1
            }
        } catch (_: IOException) {
            ensureActive()
        } finally {
            out = null
            player = null
            pointed.value = false
            playing.close()
            writer.cancel()
            closer.cancel()
        }
    }

    private inner class Player(private val size: Extra.On, private val tell: (JsonObject) -> Unit) : MediaCodec.Callback() {
        private val thread = HandlerThread("extra screen").apply { start() }
        private val free = LinkedBlockingQueue<Pair<MediaCodec, Int>>()
        private var codec: MediaCodec? = null
        private var on: Surface? = null
        private var backlog = Backlog()
        private var fresh = false
        private var broken = false
        private var received = 0L
        private var seen = 0L

        @Synchronized
        fun show(wanted: Surface?) {
            if (wanted == null || wanted != surface || wanted == on) {
                if (wanted == null) tell(buildJsonObject { put("visible", false) })
                return
            }
            drop()
            on = wanted
            fresh = true
            seen = received
            backlog = Backlog()
            codec = MediaCodec.createDecoderByType(VIDEO).apply {
                val handler = Handler(thread.looper)
                setCallback(this@Player, handler)
                setOnFrameRenderedListener({ owner, picture, at -> rendered(owner, picture, at) }, handler)
                configure(format(), wanted, null, 0)
                start()
            }
            tell(buildJsonObject {
                put("visible", true)
                put("seen", seen)
                put("key", true)
            })
        }

        @Synchronized
        fun hide(gone: Surface) {
            if (gone != on) return
            drop()
            tell(buildJsonObject { put("visible", false) })
        }

        @Synchronized
        fun close() {
            drop()
            thread.quitSafely()
        }

        @Synchronized
        fun check() {
            if (broken) throw IOException("The video decoder stopped")
        }

        fun play(packet: ByteArray) {
            val playing = synchronized(this) {
                received++
                if (codec == null || fresh && !startsAfresh(packet)) return done()
                fresh = false
                codec
            }
            while (true) {
                val (owner, index) = free.poll(1, TimeUnit.SECONDS) ?: throw IOException("Video decoder not responding")
                synchronized(this) {
                    if (codec !== playing) return done()
                    if (owner !== playing) return@synchronized
                    owner.getInputBuffer(index)!!.put(packet)
                    owner.queueInputBuffer(index, 0, packet.size, SystemClock.elapsedRealtimeNanos() / 1_000, 0)
                    return
                }
            }
        }

        private fun done() {
            seen++
            tell(buildJsonObject { put("seen", seen) })
        }

        private fun drop() {
            codec?.release()
            codec = null
            on = null
            free.clear()
        }

        private fun format() = MediaFormat.createVideoFormat(VIDEO, size.width, size.height).apply {
            setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, size.width * size.height)
            setInteger(MediaFormat.KEY_PRIORITY, 0)
            setInteger(MediaFormat.KEY_OPERATING_RATE, 120)
            if (Build.VERSION.SDK_INT >= 30) setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
            setInteger("vendor.qti-ext-dec-low-latency.enable", 1)
        }

        override fun onInputBufferAvailable(owner: MediaCodec, index: Int) {
            free.put(owner to index)
        }

        @Synchronized
        override fun onOutputBufferAvailable(owner: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
            if (owner !== codec) return
            val now = System.nanoTime()
            if (backlog.shows(info.presentationTimeUs, now)) owner.releaseOutputBuffer(index, now) else owner.releaseOutputBuffer(index, false)
            done()
        }

        @Synchronized
        private fun rendered(owner: MediaCodec, picture: Long, at: Long) {
            if (owner === codec) backlog.shown(picture, at)
        }

        @Synchronized
        override fun onError(owner: MediaCodec, error: MediaCodec.CodecException) {
            if (owner === codec) broken = true
        }

        override fun onOutputFormatChanged(owner: MediaCodec, format: MediaFormat) = Unit
    }
}
