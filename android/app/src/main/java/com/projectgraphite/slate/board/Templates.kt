package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.PcApp

private val ANY_AGENT = setOf("agents", "lattice", "beacon")

fun needs(kind: Kind): Set<String> = when (kind) {
    Kind.SONAR, Kind.ROUTING -> setOf("sonar")
    Kind.DISCORD -> setOf("discord")
    Kind.DOCKER -> setOf("docker")
    Kind.AGENTS, Kind.LIMITS -> ANY_AGENT
    Kind.TOKENS -> setOf("lattice")
    Kind.OBS -> setOf("obs")
    Kind.HERMES -> setOf("hermes")
    else -> emptySet()
}

private fun needs(action: KeyAction): Set<String> = when {
    action is KeyAction.SonarMute || action is KeyAction.SonarSwap -> setOf("sonar")
    action is KeyAction.Do && action.act.startsWith("capture.") -> setOf("nvidia")
    action is KeyAction.Do && action.act.startsWith("discord.") -> setOf("discord")
    action is KeyAction.App && action.id == "Spotify" -> setOf("spotify")
    else -> emptySet()
}

private fun met(needs: Set<String>, has: Set<String>?) = has == null || needs.isEmpty() || needs.any(has::contains)

private fun installed(key: DeckKey, apps: List<PcApp>?): Boolean {
    val app = key.action as? KeyAction.App ?: return true
    return apps == null || apps.any { it.id.contains(app.id, ignoreCase = true) || it.name.equals(key.label, ignoreCase = true) }
}

fun Page.suitedTo(has: Set<String>?, apps: List<PcApp>? = null): Page? {
    val kept = tiles.filter { met(needs(it.kind), has) }.mapNotNull { tile ->
        if (tile.kind != Kind.KEYS) return@mapNotNull tile
        val keys = tile.keys.filter { met(needs(it.action), has) && installed(it, apps) }
        tile.copy(keys = keys).takeIf { keys.isNotEmpty() || tile.keys.isEmpty() }
    }
    return copy(tiles = kept).takeIf { kept.isNotEmpty() }
}

class Template(val id: String, val title: String, val about: String, val icon: String, val tiles: List<Tile>, val needs: Set<String> = emptySet()) {
    fun page(has: Set<String>?): Page? = if (!met(needs, has)) null
    else Page(name = title, icon = icon, tiles = tiles.map { it.copy(id = newId(), keys = it.keys.map { key -> key.copy(id = newId()) }) }).suitedTo(has)
}

private fun at(kind: Kind, x: Int, y: Int, w: Int, h: Int, reading: Reading = Reading.CPU, keys: List<DeckKey> = emptyList()) =
    Tile(kind = kind, x = x, y = y, w = w, h = h, reading = reading, keys = keys)

private fun does(label: String, icon: String, act: String) = DeckKey(label = label, icon = icon, action = KeyAction.Do(act))

private fun hotkey(label: String, icon: String, keys: String) = DeckKey(label = label, icon = icon, action = KeyAction.Hotkey(keys))

private fun media(label: String, icon: String, what: String) = DeckKey(label = label, icon = icon, action = KeyAction.Media(what))

private val everyday
    get() = listOf(
        hotkey("Snip", "scissors", "win+shift+s"),
        hotkey("Show desktop", "monitor", "win+d"),
        hotkey("Task view", "copy", "win+tab"),
        hotkey("Clipboard", "clipboard", "win+v"),
        media("Previous", "previous", "previous"),
        media("Play", "play", "toggle"),
        media("Next", "next", "next"),
        DeckKey(label = "Mute", icon = "volumeMute", action = KeyAction.WindowsMute("output")),
        DeckKey(label = "Lock", icon = "lock", action = KeyAction.System("lock")),
    )

val templates by lazy {
    listOf(
        Template("home", "Home", "Clock, weather, music and the PC at a glance", "home", listOf(at(Kind.CLOCK, 0, 0, 6, 4), at(Kind.MEDIA, 6, 0, 6, 6), at(Kind.WEATHER, 0, 4, 6, 4), at(Kind.STAT, 6, 6, 3, 2, Reading.CPU), at(Kind.STAT, 9, 6, 3, 2, Reading.RAM))),
        Template("dashboard", "Dashboard", "Readings, clock, music and a few keys", "dashboard", listOf(at(Kind.CLOCK, 0, 0, 4, 3), at(Kind.STAT, 4, 0, 2, 3, Reading.CPU), at(Kind.STAT, 6, 0, 2, 3, Reading.GPU), at(Kind.STAT, 8, 0, 2, 3, Reading.RAM), at(Kind.STAT, 10, 0, 2, 3, Reading.GPU_TEMP), at(Kind.MEDIA, 0, 3, 6, 5), at(Kind.KEYS, 6, 3, 6, 5, keys = everyday))),
        Template("system", "System", "Processor, graphics, memory and network over time", "dashboard", listOf(at(Kind.GRAPH, 0, 0, 6, 3, Reading.CPU), at(Kind.GRAPH, 6, 0, 6, 3, Reading.GPU), at(Kind.GRAPH, 0, 3, 6, 3, Reading.RAM), at(Kind.GRAPH, 6, 3, 6, 3, Reading.NETWORK), at(Kind.DRIVES, 0, 6, 8, 2), at(Kind.MACHINE, 8, 6, 4, 2))),
        Template("processes", "Processes", "What uses the PC, with a way to end it", "dashboard", listOf(at(Kind.PROCESSES, 0, 0, 8, 8), at(Kind.STARTUP, 8, 0, 4, 8))),
        Template("keys", "Shortcuts", "A page of keys", "keyboard", listOf(at(Kind.KEYS, 0, 0, 12, 8, keys = everyday))),
        Template("controls", "Computer controls", "Power, screens, trackpad and typing", "power", listOf(at(Kind.TRACKPAD, 0, 0, 7, 6), at(Kind.TYPING, 0, 6, 7, 2), at(Kind.MONITORS, 7, 0, 5, 4), at(Kind.POWER, 7, 4, 5, 4))),
        Template("extrascreen", "Extra screen", "This device as one more screen of the PC, with touch", "monitor", listOf(at(Kind.EXTRA_SCREEN, 0, 0, 12, 8))),
        Template("windows", "Windows and apps", "Open windows and what was copied", "windows", listOf(at(Kind.WINDOWS, 0, 0, 7, 8), at(Kind.CLIPBOARD, 7, 0, 5, 8))),
        Template("music", "Music", "Big now playing with lyrics", "music", listOf(at(Kind.MEDIA, 0, 0, 7, 6), at(Kind.SPECTRUM, 0, 6, 7, 2), at(Kind.LYRICS, 7, 0, 5, 8))),
        Template("sound", "Audio", "A fader for every app, devices and microphone", "mixer", listOf(at(Kind.MIXER, 0, 0, 7, 8), at(Kind.OUTPUTS, 7, 0, 5, 5), at(Kind.VOICE, 7, 5, 5, 3))),
        Template("sonar", "Sonar", "SteelSeries Sonar channels and routing", "headphones", listOf(at(Kind.SONAR, 0, 0, 8, 8), at(Kind.ROUTING, 8, 0, 4, 8)), setOf("sonar")),
        Template("stream", "Streaming", "OBS, the microphone and the on air light", "record", listOf(at(Kind.OBS, 0, 0, 7, 8), at(Kind.ON_AIR, 7, 0, 5, 2), at(Kind.MIXER, 7, 2, 5, 6)), setOf("obs")),
        Template("meeting", "Meeting", "Mute, camera watch, timer and the next event", "mic", listOf(at(Kind.VOICE, 0, 0, 4, 4), at(Kind.PRIVACY, 4, 0, 4, 4), at(Kind.TIMER, 8, 0, 4, 4), at(Kind.AGENDA, 0, 4, 6, 4), at(Kind.ON_AIR, 6, 4, 6, 4))),
        Template("capture", "Recording", "NVIDIA recording and clips", "record", listOf(at(Kind.KEYS, 0, 0, 12, 4, keys = listOf(does("Record", "record", "capture.record"), does("Save clip", "download", "capture.clip"), does("Instant replay", "refresh", "capture.replay"), does("Screenshot", "image", "capture.screenshot"))), at(Kind.MIXER, 0, 4, 12, 4)), setOf("nvidia")),
        Template("games", "Games", "Your games and who is online", "game", listOf(at(Kind.GAMES, 0, 0, 8, 8), at(Kind.FRIENDS, 8, 0, 4, 8))),
        Template("discord", "Discord", "Your call and channels", "message", listOf(at(Kind.DISCORD, 0, 0, 6, 8), at(Kind.VOICE, 6, 0, 6, 4), at(Kind.ON_AIR, 6, 4, 6, 4)), setOf("discord")),
        Template("sessions", "Sessions", "AI coding sessions and GitHub", "sparkle", listOf(at(Kind.AGENTS, 0, 0, 7, 8), at(Kind.GITHUB, 7, 0, 5, 8)), ANY_AGENT),
        Template("quotas", "AI quotas", "How much of each plan is used", "sparkle", listOf(at(Kind.LIMITS, 0, 0, 7, 8), at(Kind.TOKENS, 7, 0, 5, 8)), ANY_AGENT),
        Template("deepwork", "Deep work", "Focus timer, next event and agents", "clock", listOf(at(Kind.TIMER, 0, 0, 4, 5), at(Kind.NEXT_UP, 0, 5, 4, 3), at(Kind.AGENTS, 4, 0, 5, 8), at(Kind.FOCUS, 9, 0, 3, 4), at(Kind.LIMITS, 9, 4, 3, 4)), ANY_AGENT),
        Template("development", "Development", "Jobs, commands, containers and GitHub", "keyboard", listOf(at(Kind.JOBS, 0, 0, 4, 8), at(Kind.DOCKER, 4, 0, 4, 8), at(Kind.GITHUB, 8, 0, 4, 8))),
        Template("docker", "Docker", "Containers by project", "docker", listOf(at(Kind.DOCKER, 0, 0, 8, 8), at(Kind.GRAPH, 8, 0, 4, 4, Reading.CPU), at(Kind.GRAPH, 8, 4, 4, 4, Reading.RAM)), setOf("docker")),
        Template("devops", "DevOps", "Containers, websites, disks and sessions", "docker", listOf(at(Kind.DOCKER, 0, 0, 5, 5), at(Kind.WEBSITES, 5, 0, 4, 5), at(Kind.STAT, 9, 0, 3, 2, Reading.CPU), at(Kind.STAT, 9, 2, 3, 3, Reading.RAM), at(Kind.OUTPUT, 0, 5, 5, 3), at(Kind.GITHUB, 5, 5, 7, 3))),
        Template("hermes", "Hermes", "Hermes profiles, boards and cost", "sparkle", listOf(at(Kind.HERMES, 0, 0, 12, 8)), setOf("hermes")),
        Template("work", "Work", "Mail, Slack, Trello and reviews", "message", listOf(at(Kind.MAIL, 0, 0, 3, 4), at(Kind.SLACK, 0, 4, 3, 4), at(Kind.TRELLO, 3, 0, 4, 8), at(Kind.GITHUB, 7, 0, 5, 8))),
        Template("secondbrain", "Second brain", "Agenda, notes, mail and a timer", "note", listOf(at(Kind.AGENDA, 0, 0, 4, 8), at(Kind.NOTE, 4, 0, 4, 4), at(Kind.MAIL, 4, 4, 4, 4), at(Kind.TIMER, 8, 0, 4, 8))),
        Template("planner", "Planner", "Next event, the month and your agenda", "calendar", listOf(at(Kind.NEXT_UP, 0, 0, 4, 3), at(Kind.CALENDAR, 0, 3, 4, 5), at(Kind.AGENDA, 4, 0, 4, 8), at(Kind.NOTE, 8, 0, 4, 8))),
        Template("focus", "Focus", "Timer, note and clock", "clock", listOf(at(Kind.TIMER, 0, 0, 5, 8), at(Kind.NOTE, 5, 0, 7, 5), at(Kind.CLOCK, 5, 5, 7, 3))),
        Template("daily", "Daily", "Time gone, water, a timer and a counter", "check", listOf(at(Kind.NOTE, 0, 0, 4, 8), at(Kind.PROGRESS, 4, 0, 4, 4), at(Kind.TIMER, 8, 0, 4, 4), at(Kind.COUNTER, 4, 4, 4, 4), at(Kind.WATER, 8, 4, 4, 4))),
        Template("clock", "Clock", "A large clock with other cities", "clock", listOf(at(Kind.CLOCK, 0, 0, 12, 5), at(Kind.WORLD_CLOCK, 0, 5, 12, 3))),
        Template("world", "World", "Cities, weather and the month", "partCloud", listOf(at(Kind.WORLD_CLOCK, 0, 0, 12, 3), at(Kind.WEATHER, 0, 3, 7, 5), at(Kind.CALENDAR, 7, 3, 5, 5))),
        Template("ambient", "Ambient", "Clock face, moon, weather and a quote", "moon", listOf(at(Kind.DIAL, 0, 0, 4, 8), at(Kind.MOON, 4, 0, 4, 4), at(Kind.QUOTE, 4, 4, 4, 4), at(Kind.WEATHER, 8, 0, 4, 8))),
        Template("nightstand", "Nightstand", "The time in words, the moon and tomorrow", "moon", listOf(at(Kind.WORDS, 0, 0, 8, 5), at(Kind.MOON, 8, 0, 4, 3), at(Kind.BATTERIES, 8, 3, 4, 5), at(Kind.WEATHER, 0, 5, 8, 3))),
        Template("calm", "Calm", "Breathing, a clock face and a quote", "sparkle", listOf(at(Kind.BREATHE, 0, 0, 7, 8), at(Kind.DIAL, 7, 0, 5, 5), at(Kind.QUOTE, 7, 5, 5, 3))),
        Template("weekend", "Weekend", "Weather, music, the moon and a quote", "partCloud", listOf(at(Kind.WEATHER, 0, 0, 6, 5), at(Kind.MEDIA, 6, 0, 6, 5), at(Kind.MOON, 0, 5, 3, 3), at(Kind.DIAL, 3, 5, 3, 3), at(Kind.QUOTE, 6, 5, 6, 3))),
        Template("photos", "Photo frame", "Your pictures with a clock", "image", listOf(at(Kind.PHOTOS, 0, 0, 9, 8), at(Kind.CLOCK, 9, 0, 3, 4), at(Kind.WEATHER, 9, 4, 3, 4))),
        Template("markets", "Markets", "Stocks, crypto, rates and news", "dashboard", listOf(at(Kind.STOCKS, 0, 0, 4, 4), at(Kind.CRYPTO, 4, 0, 4, 4), at(Kind.RATES, 8, 0, 4, 4), at(Kind.NEWS, 0, 4, 12, 4))),
        Template("feeds", "Feeds", "What your own scripts send", "send", listOf(at(Kind.PUSHED, 0, 0, 3, 3), at(Kind.PUSHED, 3, 0, 3, 3), at(Kind.PUSHED, 0, 3, 3, 5), at(Kind.PUSHED, 3, 3, 3, 5), at(Kind.INBOX, 6, 0, 6, 8))),
        Template("automation", "Automation", "Rules, on air, messages and batteries", "refresh", listOf(at(Kind.RULES, 0, 0, 4, 8), at(Kind.ON_AIR, 4, 0, 4, 3), at(Kind.BATTERIES, 4, 3, 4, 5), at(Kind.PC_NOTICES, 8, 0, 4, 8))),
        Template("smarthome", "Smart home", "Home Assistant, printers, MQTT and a camera", "home", listOf(at(Kind.HOME_ASSISTANT, 0, 0, 6, 8), at(Kind.CAMERA, 6, 0, 6, 4), at(Kind.PRINTERS, 6, 4, 3, 4), at(Kind.MQTT, 9, 4, 3, 4))),
        Template("remote", "Phone as remote", "Voice typing, typing and keys that follow the app", "cursor", listOf(at(Kind.APP_KEYS, 0, 0, 8, 6), at(Kind.DICTATION, 8, 0, 4, 6), at(Kind.TYPING, 0, 6, 12, 2))),
        Template("launcher", "Device apps", "Open apps that are on this device", "phone", listOf(at(Kind.TABLET_APPS, 0, 0, 12, 8))),
    )
}
