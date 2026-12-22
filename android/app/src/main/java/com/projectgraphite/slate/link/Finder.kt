package com.projectgraphite.slate.link

import android.content.Context
import android.net.ConnectivityManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.SocketException
import java.net.SocketTimeoutException

const val PROTOCOL = 2
const val PC_PORT = 47830
private const val FINDER_PORT = 47831

@Serializable
private data class Answer(val t: String, val v: Int, val pc: String, val port: Int, val id: String, val pairing: Boolean = false)

data class Found(val name: String, val host: String, val port: Int, val fingerprint: String, val pairing: Boolean)

class Finder(private val context: Context) {
    fun search(): Flow<Found> = callbackFlow {
        val socket = DatagramSocket().apply {
            broadcast = true
            soTimeout = 1_500
        }
        launch {
            val question = """{"t":"slate?","v":$PROTOCOL}""".toByteArray()
            val buffer = ByteArray(1_024)
            while (isActive) {
                targets().forEach { target ->
                    try {
                        socket.send(DatagramPacket(question, question.size, target, FINDER_PORT))
                    } catch (_: IOException) {
                    }
                }
                try {
                    while (isActive) {
                        val packet = DatagramPacket(buffer, buffer.size)
                        socket.receive(packet)
                        val answer = try {
                            wire.decodeFromString<Answer>(String(packet.data, 0, packet.length))
                        } catch (_: SerializationException) {
                            continue
                        }
                        if (answer.t == "slate" && answer.v == PROTOCOL) {
                            trySend(Found(answer.pc, packet.address.hostAddress ?: continue, answer.port, answer.id, answer.pairing))
                        }
                    }
                } catch (_: SocketTimeoutException) {
                } catch (_: SocketException) {
                    delay(1_500)
                }
            }
        }
        awaitClose { socket.close() }
    }.flowOn(Dispatchers.IO)

    private fun targets(): Set<InetAddress> {
        val broadcasts = NetworkInterface.getNetworkInterfaces().asSequence()
            .filter { it.isUp && !it.isLoopback }
            .flatMap { it.interfaceAddresses }
            .mapNotNull { it.broadcast }
        val gateways = context.getSystemService(ConnectivityManager::class.java).run { getLinkProperties(activeNetwork) }
            ?.routes.orEmpty()
            .filter { it.isDefaultRoute }
            .mapNotNull { it.gateway as? Inet4Address }
        return (broadcasts + InetAddress.getByName("255.255.255.255") + gateways).toSet()
    }
}
