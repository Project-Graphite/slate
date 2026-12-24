package com.projectgraphite.slate.board

import com.projectgraphite.slate.link.PcApp
import java.util.TimeZone

private const val CONTROL_CENTRE = "Control centre"

private fun app(label: String, id: String) = DeckKey(label = label, icon = APP_ICON, action = KeyAction.App(id))

private fun hotkey(label: String, icon: String, keys: String) = DeckKey(label = label, icon = icon, action = KeyAction.Hotkey(keys))

fun defaultBoard(has: Set<String>? = null, apps: List<PcApp>? = null, phone: Boolean = false) =
    Board((if (phone) phonePages(firstPages()) else firstPages()).mapNotNull { it.suitedTo(has, apps) })

private fun firstPages() = listOf(
        Page(
            name = "Home",
            tiles = listOf(
                Tile(kind = Kind.CLOCK, x = 0, y = 0, w = 4, h = 3),
                Tile(kind = Kind.MEDIA, x = 4, y = 0, w = 5, h = 5),
                Tile(kind = Kind.BATTERIES, x = 9, y = 0, w = 3, h = 5),
                Tile(kind = Kind.WEATHER, x = 0, y = 3, w = 4, h = 5),
                Tile(kind = Kind.STAT, x = 4, y = 5, w = 2, h = 3, reading = Reading.CPU),
                Tile(kind = Kind.STAT, x = 6, y = 5, w = 2, h = 3, reading = Reading.GPU),
                Tile(kind = Kind.STAT, x = 8, y = 5, w = 2, h = 3, reading = Reading.RAM),
                Tile(kind = Kind.STAT, x = 10, y = 5, w = 2, h = 3, reading = Reading.NETWORK),
            ),
        ),
        Page(
            name = "Deck",
            tiles = listOf(
                Tile(
                    kind = Kind.KEYS, x = 0, y = 0, w = 12, h = 8,
                    keys = listOf(
                        app("Terminal", "Terminal"),
                        app("Files", "Microsoft.Windows.Explorer"),
                        app("VS Code", "Microsoft.VisualStudioCode"),
                        app("Spotify", "Spotify"),
                        hotkey("Task manager", "dashboard", "ctrl+shift+esc"),
                        hotkey("Show desktop", "monitor", "win+d"),
                        hotkey("Task view", "copy", "win+tab"),
                        hotkey("Desktop left", "back", "ctrl+win+left"),
                        hotkey("Desktop right", "forward", "ctrl+win+right"),
                        DeckKey(label = "Lock", icon = "lock", action = KeyAction.System("lock")),
                        DeckKey(label = "Previous", icon = "previous", action = KeyAction.Media("previous")),
                        DeckKey(label = "Play", icon = "play", action = KeyAction.Media("toggle")),
                        DeckKey(label = "Next", icon = "next", action = KeyAction.Media("next")),
                        DeckKey(label = "Everything", icon = "volumeMute", action = KeyAction.WindowsMute("output")),
                        DeckKey(label = "Swap output", icon = "speaker", action = KeyAction.SonarSwap("output")),
                        DeckKey(label = "Game", icon = "game", action = KeyAction.SonarMute("game")),
                        DeckKey(label = "Chat", icon = "message", action = KeyAction.SonarMute("chat")),
                        DeckKey(label = "Mic", icon = "mic", action = KeyAction.SonarMute("mic")),
                        DeckKey(label = "Swap mic", icon = "refresh", action = KeyAction.SonarSwap("mic")),
                        DeckKey(label = "Record", icon = "record", action = KeyAction.Do("capture.record")),
                        DeckKey(label = "Save clip", icon = "download", action = KeyAction.Do("capture.clip")),
                    ),
                ),
            ),
        ),
        Page(
            name = "Sonar",
            tiles = listOf(
                Tile(kind = Kind.SONAR, x = 0, y = 0, w = 8, h = 8),
                Tile(kind = Kind.ROUTING, x = 8, y = 0, w = 4, h = 8),
            ),
        ),
        Page(name = "Mixer", tiles = listOf(Tile(kind = Kind.MIXER, x = 0, y = 0, w = 12, h = 8))),
        Page(
            name = "System",
            tiles = listOf(
                Tile(kind = Kind.GRAPH, x = 0, y = 0, w = 4, h = 2, reading = Reading.CPU),
                Tile(kind = Kind.GRAPH, x = 4, y = 0, w = 4, h = 2, reading = Reading.GPU),
                Tile(kind = Kind.GRAPH, x = 0, y = 2, w = 4, h = 2, reading = Reading.RAM),
                Tile(kind = Kind.GRAPH, x = 4, y = 2, w = 4, h = 2, reading = Reading.DISK),
                Tile(kind = Kind.GRAPH, x = 0, y = 4, w = 4, h = 2, reading = Reading.NETWORK),
                Tile(kind = Kind.STAT, x = 4, y = 4, w = 2, h = 2, reading = Reading.GPU_TEMP),
                Tile(kind = Kind.STAT, x = 6, y = 4, w = 2, h = 2, reading = Reading.VRAM),
                Tile(kind = Kind.DRIVES, x = 0, y = 6, w = 8, h = 2),
                Tile(kind = Kind.PROCESSES, x = 8, y = 0, w = 4, h = 8),
            ),
        ),
        Page(
            name = "Agents",
            tiles = listOf(
                Tile(kind = Kind.AGENTS, x = 0, y = 0, w = 8, h = 8),
                Tile(kind = Kind.LIMITS, x = 8, y = 0, w = 4, h = 4),
                Tile(kind = Kind.TOKENS, x = 8, y = 4, w = 4, h = 4),
            ),
        ),
        Page(
            name = "Focus",
            tiles = listOf(
                Tile(kind = Kind.AGENDA, x = 0, y = 0, w = 4, h = 8),
                Tile(kind = Kind.CALENDAR, x = 4, y = 0, w = 4, h = 5),
                Tile(kind = Kind.TIMER, x = 8, y = 0, w = 4, h = 5),
                Tile(kind = Kind.NOTE, x = 4, y = 5, w = 4, h = 3),
                Tile(kind = Kind.WORLD_CLOCK, x = 8, y = 5, w = 4, h = 3, zones = listOf("UTC", "Europe/London", "America/New_York").filter { it != TimeZone.getDefault().id }),
            ),
        ),
    )

private val controls
    get() = listOf(
        DeckKey(label = "Lock", icon = "lock", action = KeyAction.System("lock")),
        DeckKey(label = "Displays off", icon = "monitor", action = KeyAction.System("displays-off")),
        DeckKey(label = "Sleep", icon = "moon", action = KeyAction.System("sleep")),
        DeckKey(label = "Mute", icon = "volumeMute", action = KeyAction.WindowsMute("output")),
        DeckKey(label = "Mic", icon = "mic", action = KeyAction.WindowsMute("input")),
        hotkey("Snip", "scissors", "win+shift+s"),
        hotkey("Show desktop", "windows", "win+d"),
        hotkey("Task view", "copy", "win+tab"),
    )

fun controlPage(phone: Boolean) =
    if (phone) phonePage(
        CONTROL_CENTRE,
        Tile(kind = Kind.KEYS, x = 0, y = 0, w = 4, h = 2, keys = controls),
        Tile(kind = Kind.MONITORS, x = 0, y = 2, w = 4, h = 2),
        Tile(kind = Kind.OUTPUTS, x = 0, y = 4, w = 4, h = 2),
        Tile(kind = Kind.MEDIA, x = 0, y = 6, w = 4, h = 2),
    ).copy(icon = "sliders")
    else Page(
        name = CONTROL_CENTRE,
        icon = "sliders",
        tiles = listOf(
            Tile(kind = Kind.KEYS, x = 0, y = 0, w = 12, h = 2, keys = controls),
            Tile(kind = Kind.MONITORS, x = 0, y = 2, w = 4, h = 4),
            Tile(kind = Kind.VOICE, x = 0, y = 6, w = 4, h = 2),
            Tile(kind = Kind.OUTPUTS, x = 4, y = 2, w = 4, h = 6, options = mapOf(OUTPUTS_WHICH.key to "outputs")),
            Tile(kind = Kind.MEDIA, x = 8, y = 2, w = 4, h = 6),
        ),
    )

private fun phonePage(name: String, vararg tiles: Tile) = Page(name = name, columns = 4, rows = 8, tiles = tiles.toList())

private fun phonePages(wide: List<Page>): List<Page> {
    val deck = wide.first { it.name == "Deck" }.tiles.single()
    return listOf(
        phonePage(
            "Home",
            Tile(kind = Kind.CLOCK, x = 0, y = 0, w = 4, h = 2),
            Tile(kind = Kind.MEDIA, x = 0, y = 2, w = 4, h = 3),
            Tile(kind = Kind.WEATHER, x = 0, y = 5, w = 4, h = 3),
        ),
        phonePage("Deck", deck.copy(w = 4, h = 8)),
        phonePage("Sonar", Tile(kind = Kind.SONAR, x = 0, y = 0, w = 4, h = 8)),
        phonePage("Mixer", Tile(kind = Kind.MIXER, x = 0, y = 0, w = 4, h = 8)),
        phonePage(
            "System",
            Tile(kind = Kind.STAT, x = 0, y = 0, w = 2, h = 2, reading = Reading.CPU),
            Tile(kind = Kind.STAT, x = 2, y = 0, w = 2, h = 2, reading = Reading.GPU),
            Tile(kind = Kind.STAT, x = 0, y = 2, w = 2, h = 2, reading = Reading.RAM),
            Tile(kind = Kind.STAT, x = 2, y = 2, w = 2, h = 2, reading = Reading.GPU_TEMP),
            Tile(kind = Kind.GRAPH, x = 0, y = 4, w = 4, h = 2, reading = Reading.NETWORK),
            Tile(kind = Kind.DRIVES, x = 0, y = 6, w = 4, h = 2),
        ),
        phonePage("Agents", Tile(kind = Kind.AGENTS, x = 0, y = 0, w = 4, h = 5), Tile(kind = Kind.LIMITS, x = 0, y = 5, w = 4, h = 3)),
        phonePage(
            "Focus",
            Tile(kind = Kind.AGENDA, x = 0, y = 0, w = 4, h = 5),
            Tile(kind = Kind.TIMER, x = 0, y = 5, w = 2, h = 3),
            Tile(kind = Kind.NOTE, x = 2, y = 5, w = 2, h = 3),
        ),
    )
}
