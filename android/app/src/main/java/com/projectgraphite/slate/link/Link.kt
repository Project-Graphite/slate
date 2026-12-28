package com.projectgraphite.slate.link

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.util.Log
import com.projectgraphite.slate.BuildConfig
import com.projectgraphite.slate.power
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import java.io.BufferedReader
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.ConnectException
import java.net.InetSocketAddress
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import java.security.cert.CertificateException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicLong
import javax.net.ssl.SSLException
import javax.net.ssl.SSLSocket

private const val CABLE = "127.0.0.1"

enum class Route(val title: String, val how: String, val icon: String) {
    WIFI("Wi-Fi", "over Wi-Fi", "wifi"),
    USB("USB cable", "by USB cable", "usb"),
    ADB("adb", "through adb", "link"),
}

fun unreached(error: IOException, online: Boolean): String = when {
    error.javaClass == IOException::class.java -> error.message.orEmpty()
    error.cause is CertificateException -> "Another PC answered at that address"
    error is SSLException -> "Check the address. The service that responded isn’t Slate"
    !online -> "This device has no network"
    error is UnknownHostException -> "Address not found. Check the PC address"
    error is SocketTimeoutException || error is NoRouteToHostException -> "The PC did not answer. It may be off, asleep or on another network"
    error is ConnectException -> "Slate is not running on the PC"
    else -> "The connection was lost"
}

sealed interface LinkState {
    data object Unpaired : LinkState
    data class Connecting(val pc: String) : LinkState
    data class Connected(val pc: String, val route: Route) : LinkState
    data class Away(val pc: String, val reason: String) : LinkState
}

sealed interface PairState {
    data object Idle : PairState
    data class Working(val pc: String) : PairState
    data class Compare(val pc: String, val code: String) : PairState
    data class Failed(val reason: String) : PairState
}

class ActionFailed(message: String) : Exception(message)

class Streamed(private val socket: SSLSocket, val reply: JsonObject, val say: String) : Closeable {
    val input: InputStream = socket.inputStream
    val output: OutputStream = socket.outputStream
    fun waitLong() {
        socket.soTimeout = 0
    }
    override fun close() = socket.close()
}

class Link(context: Context, private val scope: CoroutineScope) {
    val topics = Topics()
    private val another = MutableStateFlow(false)
    val adding: StateFlow<Boolean> = another
    private val asked = MutableStateFlow(false)
    val sharing: StateFlow<Boolean> = asked
    private val news = Channel<JsonObject>(Channel.UNLIMITED)
    val boardNews: ReceiveChannel<JsonObject> = news
    @Volatile var synced = false
    private val called = MutableSharedFlow<JsonObject>(extraBufferCapacity = 16)
    val calls: SharedFlow<JsonObject> = called
    private val due = MutableSharedFlow<ReminderRing>(extraBufferCapacity = 16)
    val reminders: SharedFlow<ReminderRing> = due
    val trust = Trust(context)
    val finder = Finder(context)
    private val networks = context.getSystemService(ConnectivityManager::class.java)
    private val plugged = context.power().map { it.plugged }.distinctUntilChanged()

    private val currentState = MutableStateFlow(unlinked())
    val state: StateFlow<LinkState> = currentState
    private val opened = MutableStateFlow(0)
    val connections: StateFlow<Int> = opened
    private val currentPairing = MutableStateFlow<PairState>(PairState.Idle)
    val pairing: StateFlow<PairState> = currentPairing

    private val waiting = ConcurrentHashMap<Long, CompletableDeferred<JsonElement>>()
    private val nextId = AtomicLong()
    private val wake = Channel<Unit>(Channel.CONFLATED)
    private var running: Job? = null
    private var pairJob: Job? = null
    private var users = 0
    private var unseen = false
    private var switching = false

    @Volatile private var session: Session? = null
    @Volatile private var clockSkew = 0L
    @Volatile private var watched: Map<String, Int> = emptyMap()
    private var shown: Map<String, Int> = emptyMap()
    private val held = mutableMapOf<Any, Map<String, Int>>()

    private val networkBack = object : ConnectivityManager.NetworkCallback() {
        private var last: Network? = null

        override fun onAvailable(network: Network) {
            if (last != null && networks.getNetworkCapabilities(last) == null) lost()
            last = network
            wake.trySend(Unit)
        }

        override fun onLost(network: Network) = lost()
    }

    private fun lost() {
        session?.takeIf { !it.wired }?.close()
    }

    private fun unlinked(): LinkState = trust.name?.let(LinkState::Connecting) ?: LinkState.Unpaired

    fun start() {
        users++
        if (running != null) return
        networks.registerDefaultNetworkCallback(networkBack)
        running = scope.launch(Dispatchers.IO) { keepConnected() }
    }

    fun stop() {
        if (--users > 0) return
        val job = running ?: return
        running = null
        networks.unregisterNetworkCallback(networkBack)
        job.cancel()
        session?.close()
        currentState.value = unlinked()
    }

    fun send(message: JsonObject) {
        session?.send(message)
    }

    fun watch(topics: Map<String, Int>) {
        shown = topics
        ask()
    }

    fun hold(holder: Any, topics: Map<String, Int>?) {
        if (topics == null) held.remove(holder) else held[holder] = topics
        ask()
    }

    fun quiet(on: Boolean) {
        unseen = on
        ask()
    }

    private fun ask() {
        val topics = held.values.fold(if (unseen) emptyMap() else shown) { all, more -> all + more.mapValues { (key, every) -> minOf(every, all[key] ?: every) } }
        if (topics == watched) return
        watched = topics
        this.topics.live.filter { it.key !in topics }.forEach { it.clear() }
        session?.watch(topics)
    }

    fun pcNow(): Long = System.currentTimeMillis() - clockSkew

    fun retry() {
        wake.trySend(Unit)
    }

    fun why(error: IOException): String {
        Log.i("Slate", "no connection: $error")
        return unreached(error, networks.activeNetwork != null)
    }

    suspend fun act(action: String, build: JsonObjectBuilder.() -> Unit = {}): JsonElement {
        val open = session ?: throw ActionFailed("The PC is not connected")
        val id = nextId.incrementAndGet()
        val answer = CompletableDeferred<JsonElement>()
        waiting[id] = answer
        try {
            open.send(buildJsonObject {
                build()
                put("t", "do")
                put("ask", id)
                put("act", action)
            })
            return withTimeoutOrNull(15_000) { answer.await() } ?: throw ActionFailed("The PC did not answer")
        } finally {
            waiting.remove(id)
        }
    }

    suspend fun stream(of: String, build: JsonObjectBuilder.() -> Unit = {}): Streamed {
        val pc = trust.load() ?: throw ActionFailed("The PC is not connected")
        val socket = overCable(pc) ?: connect(pc.host, pc.port, Pin(pc.fingerprint))
        try {
            return withContext(Dispatchers.IO) {
                val hello = buildJsonObject {
                    build()
                    put("t", "stream")
                    put("of", of)
                    put("v", PROTOCOL)
                    put("device", trust.deviceId)
                    put("token", pc.token)
                }
                socket.outputStream.write("$hello\n".toByteArray())
                val line = ByteArrayOutputStream()
                generateSequence { socket.inputStream.read().takeIf { it >= 0 } ?: throw IOException("The PC closed the connection") }
                    .takeWhile { it != '\n'.code }
                    .forEach(line::write)
                val reply = wire.parseToJsonElement(line.toString()).jsonObject
                val say = reply["say"]?.jsonPrimitive?.contentOrNull ?: "The PC refused"
                if (reply["ok"]?.jsonPrimitive?.booleanOrNull != true) throw ActionFailed(say)
                Streamed(socket, reply, say)
            }
        } catch (error: Exception) {
            socket.close()
            throw error
        }
    }

    fun send(action: String, build: JsonObjectBuilder.() -> Unit = {}) {
        session?.send(buildJsonObject {
            put("t", "do")
            put("act", action)
            build()
        })
    }

    fun addAnother(on: Boolean) {
        cancelPairing()
        another.value = on
    }

    fun forget() {
        trust.forget()
        dropped()
    }

    fun forget(fingerprint: String) {
        val current = trust.load()?.fingerprint == fingerprint
        trust.forget(fingerprint)
        if (current) dropped()
    }

    fun switchTo(fingerprint: String) {
        trust.switch(fingerprint)
        dropped()
    }

    private fun dropped() {
        topics.reset()
        currentState.value = unlinked()
        session?.close()
        wake.trySend(Unit)
    }

    fun pair(found: Found) {
        val before = pairJob
        pairJob = scope.launch(Dispatchers.IO) {
            before?.cancelAndJoin()
            currentPairing.value = PairState.Working(found.name)
            val outcome = try {
                val pc = exchange(found)
                trust.save(pc)
                another.value = false
                dropped()
                PairState.Idle
            } catch (error: IOException) {
                PairState.Failed(why(error))
            } catch (error: ActionFailed) {
                PairState.Failed(error.message.orEmpty())
            } catch (_: SerializationException) {
                PairState.Failed("Slate could not read the PC’s response")
            }
            ensureActive()
            currentPairing.value = outcome
        }
    }

    fun cancelPairing() {
        pairJob?.cancel()
        currentPairing.value = PairState.Idle
    }

    private suspend fun exchange(found: Found): Pc = coroutineScope {
        val pin = Pin(null)
        val open = Session(connect(found.host, found.port, pin))
        val closer = launch { try { delay(Long.MAX_VALUE) } finally { open.close() } }
        try {
            val nonce = randomBytes(16)
            open.send(buildJsonObject {
                put("t", "pair")
                put("v", PROTOCOL)
                put("device", trust.deviceId)
                put("name", trust.deviceName)
                put("commit", hex(sha256(nonce)))
            })
            val theirs = unhex(expect(open.read(10_000), "nonce")["nonce"]?.jsonPrimitive?.contentOrNull.orEmpty())
            open.send(buildJsonObject {
                put("t", "reveal")
                put("nonce", hex(nonce))
            })
            currentPairing.value = PairState.Compare(found.name, pairingCode(pin.seen, nonce, theirs))
            val token = expect(open.read(120_000), "paired")["token"]?.jsonPrimitive?.contentOrNull ?: throw IOException("The PC sent no token")
            Pc(found.name, found.host, found.port, hex(pin.seen), token)
        } finally {
            closer.cancel()
        }
    }

    private fun expect(message: JsonObject, type: String): JsonObject {
        if (message["t"]?.jsonPrimitive?.contentOrNull == type) return message
        throw ActionFailed(
            when (message["why"]?.jsonPrimitive?.contentOrNull) {
                "closed" -> "Pairing is closed. Press “Pair a device” in Slate on the PC, under Devices."
                "declined" -> "The PC declined."
                "busy" -> "The PC is already pairing another device."
                "version" -> "Update Slate so both devices run the same version."
                else -> "The PC refused."
            },
        )
    }

    private suspend fun keepConnected() {
        var failures = 0
        while (currentCoroutineContext().isActive) {
            val pc = trust.load()
            if (pc == null) {
                currentState.value = LinkState.Unpaired
                wake.receive()
                continue
            }
            if (failures == 0 && !switching) currentState.value = LinkState.Connecting(pc.name)
            switching = false
            val reason = try {
                converse(pc) { failures = 0 }
                "The PC closed the connection"
            } catch (_: NotKnown) {
                trust.forget()
                topics.reset()
                continue
            } catch (error: IOException) {
                why(error)
            } catch (_: SerializationException) {
                "Slate could not read the PC’s response"
            } catch (error: ActionFailed) {
                error.message.orEmpty()
            }
            currentCoroutineContext().ensureActive()
            if (switching) continue
            Log.i("Slate", "disconnected: $reason")
            if (trust.load()?.fingerprint != pc.fingerprint) {
                failures = 0
                continue
            }
            failures++
            if (failures > 1) currentState.value = LinkState.Away(pc.name, reason)
            var seen = withTimeoutOrNull(2_500) { finder.search().first { it.fingerprint == pc.fingerprint } }
            if (seen == null && trust.follow) {
                val others = trust.paired().others.map { it.fingerprint }
                seen = if (others.isEmpty()) null else withTimeoutOrNull(2_500) { finder.search().first { it.fingerprint in others } }
                if (seen != null && trust.load()?.fingerprint == pc.fingerprint) {
                    trust.switch(seen.fingerprint)
                    topics.reset()
                    failures = 0
                }
            }
            if (seen != null && trust.load()?.fingerprint == seen.fingerprint) trust.moved(seen.host, seen.port)
            withTimeoutOrNull(if (seen != null) 1_000 else minOf(10_000, 1_000L * failures)) { wake.receive() }
        }
    }

    private suspend fun converse(pc: Pc, connected: () -> Unit) = coroutineScope {
        val cable = overCable(pc)
        val open = Session(cable ?: connect(pc.host, pc.port, Pin(pc.fingerprint)))
        val closer = launch { try { delay(Long.MAX_VALUE) } finally { open.close() } }
        try {
            open.send(buildJsonObject {
                put("t", "hello")
                put("v", PROTOCOL)
                put("app", BuildConfig.VERSION_CODE)
                put("device", trust.deviceId)
                put("token", pc.token)
            })
            val welcome = open.read(10_000)
            if (welcome["why"]?.jsonPrimitive?.contentOrNull == "unpaired") throw NotKnown()
            clockSkew = expect(welcome, "welcome")["now"]?.jsonPrimitive?.longOrNull?.let { System.currentTimeMillis() - it } ?: 0
            val name = welcome["pc"]?.jsonPrimitive?.contentOrNull ?: pc.name
            if (name != pc.name) trust.named(name)
            connected()
            welcome["newer"]?.jsonPrimitive?.contentOrNull?.let {
                called.tryEmit(buildJsonObject {
                    put("t", "update")
                    put("newer", it)
                })
            }
            open.watch(watched)
            session = open
            if (open.asked != watched) open.watch(watched)
            opened.value++
            currentState.value = LinkState.Connected(
                name,
                when {
                    cable == null -> Route.WIFI
                    welcome["by"]?.jsonPrimitive?.contentOrNull == "adb" -> Route.ADB
                    else -> Route.USB
                },
            )
            launch {
                while (isActive) {
                    delay(20_000)
                    open.send(buildJsonObject { put("t", "ping") })
                }
            }
            if (cable == null) launch {
                plugged.collectLatest { on ->
                    while (on) {
                        overCable(pc)?.let {
                            it.close()
                            switching = true
                            open.close()
                        }
                        delay(2_000)
                    }
                }
            }
            while (isActive) receive(open.read(50_000))
        } finally {
            session = null
            synced = false
            asked.value = false
            closer.cancel()
            waiting.values.forEach { it.completeExceptionally(ActionFailed("The PC disconnected")) }
        }
    }

    private fun receive(message: JsonObject) {
        when (message["t"]?.jsonPrimitive?.contentOrNull) {
            "topic" -> message["k"]?.jsonPrimitive?.contentOrNull.orEmpty().let { if (it in watched || topics.live.none { one -> one.key == it }) topics.accept(it, message["v"] ?: JsonNull) }
            "share" -> asked.value = message["on"]?.jsonPrimitive?.booleanOrNull == true
            "board.hello", "board", "board.kept", "file.need", "file" -> news.trySend(message)
            "page", "banner", "rest", "sense", "voice", "update" -> called.tryEmit(message)
            "reminder" -> message.understood<ReminderRing>()?.let(due::tryEmit)
            "done" -> {
                val answer = message["ask"]?.jsonPrimitive?.longOrNull?.let(waiting::get) ?: return
                if (message["ok"]?.jsonPrimitive?.booleanOrNull == true) answer.complete(message["v"] ?: JsonNull)
                else answer.completeExceptionally(ActionFailed(message["error"]?.jsonPrimitive?.contentOrNull ?: "The PC refused"))
            }
        }
    }

    private suspend fun connect(host: String, port: Int, pin: Pin): SSLSocket = withContext(Dispatchers.IO) {
        val socket = pin.sockets.createSocket() as SSLSocket
        try {
            socket.tcpNoDelay = true
            socket.connect(InetSocketAddress(host, port), 4_000)
            socket.soTimeout = 8_000
            socket.startHandshake()
            socket
        } catch (error: IOException) {
            socket.close()
            throw error
        }
    }

    private suspend fun overCable(pc: Pc): SSLSocket? = try {
        connect(CABLE, pc.port, Pin(pc.fingerprint))
    } catch (_: IOException) {
        null
    }

    suspend fun onCable(): Found? = withContext(Dispatchers.IO) {
        try {
            val pin = Pin(null)
            connect(CABLE, PC_PORT, pin).close()
            Found("This PC", CABLE, PC_PORT, hex(pin.seen), true)
        } catch (_: IOException) {
            null
        }
    }

    private class NotKnown : Exception()

    private class Session(private val socket: SSLSocket) {
        private val reader: BufferedReader = socket.inputStream.bufferedReader()
        val wired = socket.inetAddress.isLoopbackAddress

        @Volatile
        var asked: Map<String, Int> = emptyMap()
            private set

        private val outbox = LinkedBlockingQueue<ByteArray>()

        init {
            Thread({
                try {
                    generateSequence { outbox.take().takeIf { it.isNotEmpty() } }.forEach(socket.outputStream::write)
                } catch (_: IOException) {
                    close()
                }
            }, "slate-writer").start()
        }

        fun send(message: JsonObject) {
            outbox.put("$message\n".toByteArray())
        }

        fun watch(topics: Map<String, Int>) {
            asked = topics
            send(buildJsonObject {
                put("t", "watch")
                putJsonObject("topics") { topics.forEach { (key, interval) -> put(key, interval) } }
            })
        }

        suspend fun read(patience: Int): JsonObject = runInterruptible(Dispatchers.IO) {
            socket.soTimeout = patience
            wire.parseToJsonElement(reader.readLine() ?: throw IOException("The PC closed the connection")).jsonObject
        }

        fun close() {
            outbox.put(ByteArray(0))
            Thread({ try { socket.close() } catch (_: IOException) { } }, "slate-close").start()
        }
    }
}
