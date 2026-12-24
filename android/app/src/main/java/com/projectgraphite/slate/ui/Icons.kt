package com.projectgraphite.slate.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp
import java.util.concurrent.ConcurrentHashMap

object Icons {
    private val drawn = ConcurrentHashMap<String, ImageVector>()
    private val paths = mapOf(
        "minus" to "M5 12h14",
        "eye" to "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
        "undo" to "M9 5 4 10l5 5M4 10h10a5.5 5.5 0 0 1 0 11h-3",
        "pull" to "M6 3.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM6 15.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM18 15.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM6 8.5v7M18 15.5V9a3 3 0 0 0-3-3h-3M14 3.5 11.5 6 14 8.5",
        "bulb" to "M9 17h6M10 20.5h4M12 3.5a6 6 0 0 0-3.5 10.9c.4.3.5.8.5 1.3V17h6v-1.3c0-.5.2-1 .5-1.3A6 6 0 0 0 12 3.5z",
        "fan" to "M12 10.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zM12 10.5C9 8 9.5 3.5 12.5 3.5S15 8 12 10.5zM13.3 12.7c3.7-1.3 7.3 1.4 5.8 4s-5.8.8-5.8-4zM10.7 12.7c-.7 3.9-4.9 5.7-6.4 3.1s2.7-4.4 6.4-3.1z",
        "thermometer" to "M10 14V5.5a2 2 0 0 1 4 0V14a4 4 0 1 1-4 0zM12 9v7",
        "blinds" to "M4 4h16M5 4v14M19 4v14M5 8h14M5 12h14M12 12v7",
        "unlock" to "M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM8 11V7a4 4 0 0 1 7.5-2",
        "printer" to "M5 3.5h14M5 3.5v17M19 3.5v17M3.5 20.5h17M5 9h14M10 9v3h4V9M12 12v2M8 17.5h8",
        "home" to "M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1z",
        "docker" to "M3 12.5h18c0 4-3.5 6.5-9 6.5s-9-2.5-9-6.5zM5.5 9.5h3v3h-3zM10.5 9.5h3v3h-3zM15.5 9.5h3v3h-3zM10.5 5h3v3h-3z",
        "windows" to "M4 9h11v11H4zM4 12.5h11M9 9V4h11v11h-5",
        "maximise" to "M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM4 9h16",
        "snapLeft" to "M4 5h16v14H4zM12 5v14M6.5 9h3M6.5 12h3",
        "snapRight" to "M4 5h16v14H4zM12 5v14M14.5 9h3M14.5 12h3",
        "clock" to "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM12 7.5V12l3 2",
        "note" to "M6 4h12a1 1 0 0 1 1 1v9l-5 6H6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM14 20v-6h5",
        "mixer" to "M6 4v6M6 14v6M12 4v2M12 10v10M18 4v9M18 17v3M4 12h4M10 8h4M16 15h4",
        "folder" to "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
        "screenOff" to "M8 5h12a1 1 0 0 1 1 1v10a1 1 0 0 1-.4.8M16 17H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1M9 21h6M12 17v4M4 4l16 16",
        "monitor" to "M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM9 21h6M12 17v4",
        "sparkle" to "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8zM18.5 15.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z",
        "settings" to "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
        "phone" to "M8 3h8a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM11 18h2",
        "screen" to "M3 9V6a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-6M3 13a6 6 0 0 1 6 6M3 16.5A2.5 2.5 0 0 1 5.5 19M3 19h.01",
        "speaker" to "M4 9h3l5-4v14l-5-4H4zM16 9a4 4 0 0 1 0 6M18.5 6.5a7.5 7.5 0 0 1 0 11",
        "camera" to "M4 7h11a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1zM16 10.5l5-3v9l-5-3z",
        "clipboard" to "M9 3.5h6v3H9zM8 5H6a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-2",
        "bell" to "M6 16v-5a6 6 0 0 1 12 0v5l2 2H4zM10 20.5a2 2 0 0 0 4 0",
        "lock" to "M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM8 11V8a4 4 0 0 1 8 0v3",
        "send" to "M4 12 20 4l-6 16-3-7zM11 13l9-9",
        "back" to "M19 12H5M11 6l-6 6 6 6",
        "check" to "M5 12.5l4.5 4.5L19 7",
        "close" to "M6 6l12 12M18 6 6 18",
    "expand" to "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
        "plus" to "M12 5v14M5 12h14",
        "heart" to "M12 20s-7.5-4.6-7.5-10a4 4 0 0 1 7.5-2 4 4 0 0 1 7.5 2c0 5.4-7.5 10-7.5 10z",
        "radio" to "M5 9h14a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1zM7 9l10-5M9 12.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM15 13h2M15 16h2",
        "lyrics" to "M4 6h16M4 11h10M4 16h5M17 17V9l4 1.5M17 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0z",
        "volumeDown" to "M3 9h3l5-4v14l-5-4H3zM15 12h6",
        "more" to "M6 11a1 1 0 1 0 0 2 1 1 0 0 0 0-2zM12 11a1 1 0 1 0 0 2 1 1 0 0 0 0-2zM18 11a1 1 0 1 0 0 2 1 1 0 0 0 0-2z",
        "play" to "M8 5.5v13l11-6.5z",
        "pause" to "M8 5v14M16 5v14",
        "next" to "M6 6l9 6-9 6zM18 6v12",
        "previous" to "M18 6l-9 6 9 6zM6 6v12",
        "image" to "M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM3 16l5-5 4 4 3-3 6 6M15.5 8a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3z",
        "message" to "M5 5h14a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-9l-5 4v-4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z",
        "pin" to "M9 4h6l-1 6 3 3v2H7v-2l3-3zM12 15v5",
        "calendar" to "M5 5h14a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM4 10h16M8 3v4M16 3v4",
        "download" to "M12 4v12M7 11l5 5 5-5M4 20h16",
        "usb" to "M12 17.5V3M9.5 6 12 3l2.5 3M12 17.5a1.75 1.75 0 1 0 0 3.5 1.75 1.75 0 0 0 0-3.5zM12 14.5 7 12V9.5M5.5 6.5h3v3h-3zM12 12l5-2.5V7.5M17 4.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3z",
        "wifi" to "M3 9a13 13 0 0 1 18 0M6 12.5a8.5 8.5 0 0 1 12 0M9 16a4 4 0 0 1 6 0M12 19.5h.01",
        "battery" to "M4 8h14a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM22 11v2",
        "moon" to "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z",
        "arrowUp" to "M12 19V5M6 11l6-6 6 6",
        "arrowDown" to "M12 5v14M6 13l6 6 6-6",
        "refresh" to "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7",
        "trash" to "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3",
        "edit" to "M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4",
        "info" to "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 11v5M12 8h.01",
        "link" to "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
        "power" to "M12 3v8M6.3 6.8a8 8 0 1 0 11.4 0",
        "search" to "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16.2 16.2 20 20",
        "copy" to "M9 9h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V10a1 1 0 0 1 1-1zM5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1",
        "music" to "M9 18V6l11-2v12M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
        "scissors" to "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.1 7.9 20 18M8.1 16.1 20 6",
        "volumeMute" to "M3 9h3l5-4v14l-5-4H3zM15 9l6 6M21 9l-6 6",
        "sliders" to "M6 4v16M12 4v16M18 4v16M4 9h4M10 15h4M16 8h4",
        "star" to "M12 3.5l2.6 5.3 5.9.9-4.2 4.1 1 5.8-5.3-2.8-5.3 2.8 1-5.8-4.2-4.1 5.9-.9z",
        "volumeUp" to "M3 9h3l5-4v14l-5-4H3zM15 12h6M18 9v6",
        "keyboard" to "M4 6h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1zM7 10h1M11.5 10h1M16 10h1M8 14h8",
        "cursor" to "M5 3l5.5 17 2.5-7 7-2.5z",
        "dashboard" to "M5 4h4a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM15 4h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM15 12h4a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zM5 16h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z",
        "forward" to "M5 12h14M13 6l6 6-6 6",
        "record" to "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
        "mic" to "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3zM6 11a6 6 0 0 0 12 0M12 17v4M9 21h6",
        "game" to "M8 8h8a5 5 0 0 1 5 5v2.5a2.5 2.5 0 0 1-4.6 1.3L15 15H9l-1.4 1.8A2.5 2.5 0 0 1 3 15.5V13a5 5 0 0 1 5-5zM8 10.5v3M6.5 12h3M15.5 11h.01M17.5 13h.01",
        "headphones" to "M4 15v-3a8 8 0 0 1 16 0v3M4 14h2a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM20 14h-2a1 1 0 0 0-1 1v4a1 1 0 0 0 1 1h1a1 1 0 0 0 1-1z",
        "micOff" to "M9 9v2a3 3 0 0 0 4.5 2.6M15 10.5V6a3 3 0 0 0-5.7-1.3M6 11a6 6 0 0 0 9.5 4.9M18 11a6 6 0 0 1-.3 1.9M12 17v4M9 21h6M4 4l16 16",
        "headphonesOff" to "M4 15v-3a8 8 0 0 1 2.3-5.6M9.5 4.4A8 8 0 0 1 20 12v3M4 14h2a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM20 18v1a1 1 0 0 1-1 1h-1a1 1 0 0 1-1-1v-2M4 4l16 16",
        "callEnd" to "M3 15.5v-2c5-5 13-5 18 0v2l-4 1-1-3c-2.6-1-5.400-1-8 0l-1 3z",
        "mouse" to "M12 3a6 6 0 0 1 6 6v6a6 6 0 0 1-12 0V9a6 6 0 0 1 6-6zM12 7v3",
        "laptop" to "M6 5h12a1 1 0 0 1 1 1v9H5V6a1 1 0 0 1 1-1zM2.5 19h19",
        "tablet" to "M5 3h14a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11 18h2",
        "bolt" to "M13 3 5 14h6l-1 7 8-11h-6z",
        "shuffle" to "M4 7h3l9 10h4M4 17h3l2.5-2.8M13.5 9.8 16 7h4M17.5 4.5 20 7l-2.5 2.5M17.5 14.5 20 17l-2.5 2.5",
        "repeat" to "M4 12V9a2 2 0 0 1 2-2h13M16.5 4.5 19 7l-2.5 2.5M20 12v3a2 2 0 0 1-2 2H5M7.5 19.5 5 17l2.5-2.5",
        "repeatOne" to "M4 12V9a2 2 0 0 1 2-2h13M16.5 4.5 19 7l-2.5 2.5M20 12v3a2 2 0 0 1-2 2H5M7.5 19.5 5 17l2.5-2.5M11 10.5l1.5-1V14",
        "sun" to "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M18.4 5.6 17 7M7 17l-1.4 1.4",
        "cloud" to "M7 18h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.2 11 3.5 3.5 0 0 0 7 18z",
        "partCloud" to "M9 4v1.5M3.8 6.3 5 7.4M14.2 6.3 13 7.4M2.5 11.5H4M6 11a3.2 3.2 0 0 1 5.6-1.7M9.5 19h7.5a3.5 3.5 0 0 0 .4-6.97 5 5 0 0 0-9.6 1.1A3 3 0 0 0 9.5 19z",
        "rain" to "M7 14h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 7.8 3.2 3.2 0 0 0 7 14zM8 17l-1 3M12.5 17l-1 3M17 17l-1 3",
        "snow" to "M7 14h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 7.8 3.2 3.2 0 0 0 7 14zM8 18h.01M12 20h.01M16 18h.01",
        "fog" to "M7 13h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 6.8 3.2 3.2 0 0 0 7 13zM5 16.5h14M8 20h8",
        "storm" to "M7 13h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 6.8 3.2 3.2 0 0 0 7 13zM12.5 14.5 10 18h3.5L11 21.5",
    )

    val names: List<String> = paths.keys.toList()

    fun path(name: String) = paths.getValue(name)

    operator fun get(name: String): ImageVector = drawn.getOrPut(name) {
        ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
            .addPath(
                pathData = addPathNodes(paths[name] ?: paths.getValue("sparkle")),
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 1.6f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
            .build()
    }
}
