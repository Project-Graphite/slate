package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class DiscordPerson(
    val id: String,
    val name: String = "Someone",
    val avatar: String? = null,
    val mute: Boolean = false,
    val deaf: Boolean = false,
    val volume: Int = 100,
    val silenced: Boolean = false,
    val speaking: Boolean = false,
    val me: Boolean = false,
)

@Serializable
data class DiscordCall(val id: String, val name: String = "Call", val server: String? = null, val place: String? = null, val people: List<DiscordPerson> = emptyList())

@Serializable
data class DiscordDevice(val id: String, val name: String = "Device")

@Serializable
data class DiscordSide(val volume: Int = 0, val device: String = "", val devices: List<DiscordDevice> = emptyList())

@Serializable
data class DiscordRoom(val id: String, val name: String = "Channel", val server: String? = null, val place: String? = null)

@Serializable
data class DiscordNotice(val at: Long = 0, val channel: String = "", val title: String = "", val body: String = "")

@Serializable
data class Discord(
    val state: String = "off",
    val app: Boolean = false,
    val why: String? = null,
    val fix: Fix? = null,
    val user: String = "",
    val mute: Boolean = false,
    val deaf: Boolean = false,
    val mode: String = "",
    val input: DiscordSide = DiscordSide(),
    val output: DiscordSide = DiscordSide(),
    val toggles: Map<String, Boolean> = emptyMap(),
    val talking: Boolean = false,
    val call: DiscordCall? = null,
    val canShare: Boolean = false,
    val sharing: Boolean = false,
    val canChat: Boolean = false,
    val noKey: Boolean = false,
    val notifications: List<DiscordNotice> = emptyList(),
    val favourites: List<DiscordRoom> = emptyList(),
    val recent: List<DiscordRoom> = emptyList(),
) {
    val ready get() = state == "ready"
}

@Serializable
data class DiscordServer(val id: String, val name: String = "Server")

@Serializable
data class DiscordSound(val id: String, val name: String = "Sound", val server: String = "0", val emoji: String? = null)

@Serializable
data class DiscordLists(val servers: List<DiscordServer> = emptyList(), val sounds: List<DiscordSound> = emptyList())

@Serializable
data class DiscordVoiceRoom(val id: String, val name: String = "Channel", val people: List<String> = emptyList())

@Serializable
data class DiscordTextRoom(val id: String, val name: String = "channel")

@Serializable
data class DiscordRooms(val voice: List<DiscordVoiceRoom> = emptyList(), val text: List<DiscordTextRoom> = emptyList())

@Serializable
data class DiscordKeys(val rooms: List<DiscordRoom> = emptyList(), val sounds: List<DiscordSound> = emptyList())

@Serializable
data class DiscordMessage(val id: String, val user: String = "", val avatar: String? = null, val author: String? = null, val text: String = "", val at: String? = null, val mine: Boolean = false, val files: Int = 0)

@Serializable
data class DiscordChat(val channel: String = "", val name: String? = null, val messages: List<DiscordMessage> = emptyList(), val problem: String? = null)

@Serializable
data class SharedWindow(val pid: Long, val name: String, val app: String)

@Serializable
data class SharedScreen(val screen: Int, val name: String, val detail: String)
