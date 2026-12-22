package com.projectgraphite.slate

import com.projectgraphite.slate.link.ActionFailed
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface

fun macBytes(text: String): ByteArray? = text.split(':', '-')
    .takeIf { parts -> parts.size == 6 && parts.all { it.length == 2 && it.all { digit -> digit.digitToIntOrNull(16) != null } } }
    ?.let { parts -> ByteArray(6) { parts[it].toInt(16).toByte() } }

fun magicPacket(mac: ByteArray) = ByteArray(6) { 0xff.toByte() } + ByteArray(96) { mac[it % 6] }

fun sameSubnet(one: ByteArray, other: ByteArray, prefix: Int) =
    one.size == other.size && (0 until prefix).all { bit -> (one[bit / 8].toInt() xor other[bit / 8].toInt()) and (0x80 shr bit % 8) == 0 }

suspend fun wakePc(macs: List<String>, host: String): String = withContext(Dispatchers.IO) {
    val packets = macs.mapNotNull(::macBytes).map(::magicPacket)
    if (packets.isEmpty()) throw ActionFailed("Connect to the PC once so the device learns how to wake it")
    try {
        val pc = InetAddress.getByName(host).address
        val link = NetworkInterface.getNetworkInterfaces().toList()
            .filter { it.isUp && !it.isLoopback }
            .flatMap { it.interfaceAddresses }
            .firstOrNull { it.address is Inet4Address && it.broadcast != null && sameSubnet(it.address.address, pc, it.networkPrefixLength.toInt()) }
            ?: throw ActionFailed("The device is not on the PC's network")
        DatagramSocket(0, link.address).use { socket ->
            socket.broadcast = true
            repeat(3) {
                packets.forEach { packet ->
                    listOf(link.broadcast, InetAddress.getByName("255.255.255.255")).forEach { socket.send(DatagramPacket(packet, packet.size, it, 9)) }
                }
                delay(100)
            }
        }
        "Sent the wake signal to the PC"
    } catch (error: IOException) {
        throw ActionFailed("The wake signal was not sent: ${error.message}")
    }
}
