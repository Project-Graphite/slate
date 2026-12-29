package com.projectgraphite.slate.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp
import java.util.concurrent.ConcurrentHashMap

private const val STROKE = "M4 4l16 16"
private const val BESIDE_THE_STROKE = "M3.4 0H24V20.6zM0 3.4V24H20.6z"
private const val TONE = 0.28f
private const val GRID = 24f
private const val MOTIONS = "*@^"
private val MARKS = "/$MOTIONS+=~".toCharArray()
private val INK = SolidColor(Color.Black)

class Moving(val picture: ImageVector, val pivot: TransformOrigin, val turns: Boolean, val tall: Boolean)

object Icons {
    private val drawn = ConcurrentHashMap<String, ImageVector>()
    private val moving = ConcurrentHashMap<String, List<Moving>>()
    private val paths = mapOf(
        "minus" to "M5 12h14",
        "centre" to "M12 4.5v15M2.5 12h4M21.5 12h-4|+M9.3 12 6 9.2v5.6zM14.7 12 18 9.2v5.6z",
        "eject" to "+M12 5.5l6.5 7.5h-13z|M5.5 17.5h13",
        "guide" to "=M12 6.5C9.8 5 7 4.5 3.5 4.7v13.2c3.5-.2 6.3.3 8.5 1.8z|=M12 6.5c2.2-1.5 5-2 8.5-1.8v13.2c-3.5-.2-6.3.3-8.5 1.8z|M6.3 8.7c1.2 0 2.2.2 3.2.6M6.3 12c1.2 0 2.2.2 3.2.6",
        "eye" to "=M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z|+M12 9.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z",
        "undo" to "M8 10h6a5.5 5.5 0 0 1 0 11h-3|+M8.5 6v8l-4-4z",
        "pull" to "M6 8.5v7M18 15.5V9a3 3 0 0 0-3-3h-1|=M6 3.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5zM6 15.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z|+M18 16.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z|+M14 3.8v4.4L11.5 6z",
        "bulb" to "=M12 3.5a6 6 0 0 0-3.5 10.9c.4.3.5.8.5 1.3V17h6v-1.3c0-.5.2-1 .5-1.3A6 6 0 0 0 12 3.5z|M10 20.5h4",
        "bulbOn" to "+M12 6.2a4.3 4.3 0 0 0-2.5 7.8c.4.3.6.7.6 1.2V17h3.8v-1.8c0-.5.2-.9.6-1.2A4.3 4.3 0 0 0 12 6.2z|M10.5 20.8h3M12 1.8v1M4.3 10.5h-1M20.7 10.5h-1M6.6 5.1l-.7-.7M17.4 5.1l.7-.7",
        "fan" to "=M12 10.5C9 8 9.5 3.5 12.5 3.5S15 8 12 10.5z|=M13.3 12.7c3.7-1.3 7.3 1.4 5.8 4s-5.8.8-5.8-4z|=M10.7 12.7c-.7 3.9-4.9 5.7-6.4 3.1s2.7-4.4 6.4-3.1z|+M12 11.2a.8 .8 0 1 0 0 1.6 .8 .8 0 0 0 0-1.6z",
        "thermometer" to "=M10 14V5.5a2 2 0 0 1 4 0V14a4 4 0 1 1-4 0z|+M12 16.4a1.1 1.1 0 1 0 0 2.2 1.1 1.1 0 0 0 0-2.2z|M12 9.5v7",
        "blinds" to "~M5 4h14v10.5H5z|M3.5 4h17M5 4v10.5M19 4v10.5M5 7.5h14M5 11h14M5 14.5h14M12 14.5v3|+M12 18.6a.9 .9 0 1 0 0 1.8 .9 .9 0 0 0 0-1.8z",
        "unlock" to "=M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1z|M8 11V7a4 4 0 0 1 7.5-2M12 15v2",
        "printer" to "M5 3.5v17M19 3.5v17M5 3.5h14M5 8.5h14M3.5 20.5h17|+M10.2 9h3.6v2.2l-1.2 1.3h-1.2l-1.2-1.3z|~M8 16h8v4.5H8z|M8 20.5V16h8v4.5",
        "home" to "=M4 11l8-7 8 7v8a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z|+M10.4 15.4h3.2v4.2h-3.2z",
        "docker" to "+M3.5 13h17c-.4 3.3-3.5 5.5-8.5 5.5S3.9 16.3 3.5 13z|=M5.5 7h3.3v3.2H5.5zM10.35 7h3.3v3.2h-3.3zM15.2 7h3.3v3.2h-3.3zM10.35 3.5h3.3V7h-3.3z",
        "windows" to "M9 8V5a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-3|=M5 9h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1z|+M4.7 9.8h9.6v2.4H4.7z",
        "maximise" to "=M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M4.8 5.8h14.4v2.7H4.8z",
        "snapLeft" to "=M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M4.8 5.8h6.4v12.4H4.8z",
        "snapRight" to "=M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M12.8 5.8h6.4v12.4h-6.4z",
        "windowPart" to "=M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M12.8 12.2h6.4v5.6h-6.4z",
        "clock" to "=M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17z|M12 7.5V12l3 2",
        "focus" to "M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3|=M12 7.6a4.4 4.4 0 1 0 0 8.8 4.4 4.4 0 0 0 0-8.8z|+M12 10.9a1.1 1.1 0 1 0 0 2.2 1.1 1.1 0 0 0 0-2.2z",
        "couch" to "=M5.5 11V8a2.5 2.5 0 0 1 2.5-2.5h8A2.5 2.5 0 0 1 18.5 8v3|+M4.6 10.4a1.6 1.6 0 0 1 1.6 1.6v2.1h11.6V12a1.6 1.6 0 1 1 3.2 0v4.4a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V12a1.6 1.6 0 0 1 1.6-1.6z|M6 18v1.8M18 18v1.8",
        "subtitles" to "=M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|M7 12h3.5M14 12h3M7 15.5h7M17 15.5h.01",
        "rewind" to "M12 5.5a7.5 7.5 0 1 1-7.5 7.5|+M12.3 3v5L9.2 5.5z",
        "ahead" to "M12 5.5a7.5 7.5 0 1 0 7.5 7.5|+M11.7 3v5l3.1-2.5z",
        "playPause" to "+M4.5 6.5v11l7.5-5.5z|+M15 6.6h1.4v10.8H15zM19 6.6h1.4v10.8H19z",
        "timer" to "=M12 6a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15z|M10 2.8h4M12 2.8V6M18.2 6.8l1-1|@M12 13.5v-4",
        "note" to "=M6 4h12a1 1 0 0 1 1 1v9l-5 6H6a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z|+M14.5 18.3V15a.5.5 0 0 1 .5-.5h2.7z|M8.5 8.5h7M8.5 12.5h3",
        "mixer" to "M6 4v16M12 4v16M18 4v16|+M4.7 13.7h2.6v1.6H4.7z|+M10.7 7.7h2.6v1.6h-2.6z|+M16.7 11.7h2.6v1.6h-2.6z",
        "folder" to "=M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z|+M3.9 11.9h16.2V17a1.1 1.1 0 0 1-1.1 1.1H5A1.1 1.1 0 0 1 3.9 17z",
        "screenOff" to "/=M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|M12 17v4M8.5 21h7",
        "monitor" to "=M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|M12 17v4M8.5 21h7",
        "sparkle" to "+M11 3.8l1.7 4.8 4.8 1.7-4.8 1.7L11 16.8 9.3 12l-4.8-1.7 4.8-1.7z|+M18.2 16.2l.5 1.3 1.3.5-1.3.5-.5 1.3-.5-1.3-1.3-.5 1.3-.5z",
        "settings" to "M4 7h16M4 17h16|+M15 5.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z|+M9 15.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z",
        "phone" to "=M8 3h8a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z|M11 17.8h2",
        "screen" to "~M3 9V6a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-8A9 9 0 0 0 3 10z|M3 9V6a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-6M3 12.5A6.5 6.5 0 0 1 9.5 19|+M3.9 16.7a1.7 1.7 0 0 1 1.4 1.4H3.9z",
        "speaker" to "+M2.9 9.3h2.7l4.6-3.7v12.8l-4.6-3.7H2.9z|M15 8.8a4.3 4.3 0 0 1 0 6.4M17.8 6a8.2 8.2 0 0 1 0 12",
        "camera" to "+M4.5 7.5h10a.6.6 0 0 1 .6.6v7.8a.6.6 0 0 1-.6.6h-10a.6.6 0 0 1-.6-.6V8.1a.6.6 0 0 1 .6-.6z|=M16 10.5l5-3v9l-5-3z",
        "cameraOff" to "/+M4.5 7.5h10a.6.6 0 0 1 .6.6v7.8a.6.6 0 0 1-.6.6h-10a.6.6 0 0 1-.6-.6V8.1a.6.6 0 0 1 .6-.6z|=M16 10.5l5-3v9l-5-3z",
        "photoCamera" to "=M4 7.5h3l1.5-2.5h7L17 7.5h3a1 1 0 0 1 1 1V18a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8.5a1 1 0 0 1 1-1z|+M12 10.5a2.3 2.3 0 1 0 0 4.6 2.3 2.3 0 0 0 0-4.6z",
        "webcam" to "=M12 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14z|+M12 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4z|M12 17v3.5M7.5 20.8h9",
        "clipboard" to "=M6 5h12a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M9.9 3.4h4.2v2.7H9.9z|M8.5 12h7M8.5 16h4",
        "bell" to "+M6.9 15.8V11a5.1 5.1 0 0 1 10.2 0v4.8l1 1H5.9z|M10 20.5a2 2 0 0 0 4 0",
        "leave" to "~M4.5 3.5h9v17h-9z|M13.5 8V4.5a1 1 0 0 0-1-1h-7a1 1 0 0 0-1 1v15a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1V16M9.5 12h7|+M16 8.7 20.6 12 16 15.3z",
        "lock" to "+M6.5 11.9h11a.6.6 0 0 1 .6.6v7a.6.6 0 0 1-.6.6h-11a.6.6 0 0 1-.6-.6v-7a.6.6 0 0 1 .6-.6zM12 13.7a2.3 2.3 0 1 0 0 4.6 2.3 2.3 0 0 0 0-4.6z|M8 11V8a4 4 0 0 1 8 0v3",
        "send" to "=M20 4 4 12l7 1z|+M20 4 11 13l3 7z",
        "back" to "M19 12H5M11 6l-6 6 6 6",
        "check" to "M5 12.5l4.5 4.5L19 7",
        "warning" to "M12 4 2.8 19.5h18.4zM12 10v4.5M12 17h.01",
        "question" to "M8.2 8.6A3.9 3.9 0 0 1 12 5.5c2.2 0 3.9 1.5 3.9 3.5 0 3-3.9 3.2-3.9 6M12 18.5h.01",
        "close" to "M6 6l12 12M18 6 6 18",
        "expand" to "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
        "plus" to "M12 5v14M5 12h14",
        "heart" to "=M12 20s-7.5-4.6-7.5-10a4 4 0 0 1 7.5-2 4 4 0 0 1 7.5 2c0 5.4-7.5 10-7.5 10z",
        "chip" to "=M7 6h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z|+M10.3 10.3h3.4v3.4h-3.4z|M9.5 6V3M14.5 6V3M9.5 21v-3M14.5 21v-3M6 9.5H3M6 14.5H3M21 9.5h-3M21 14.5h-3",
        "memory" to "=M3.5 7h17v7.5h-17z|+M7 9.9h2.2v1.7H7zM14.8 9.9H17v1.7h-2.2z|M6.5 14.5v3M10.2 14.5v3M13.8 14.5v3M17.5 14.5v3",
        "replay" to "M19.3 9A8 8 0 1 0 20 12.5|+M19.5 4.5V9H15z|+M10.7 9.9v4.9l4-2.45z",
        "swap" to "M4 8.5h11.5M20 15.5H8.5|+M15.8 5.7 19.7 8.5l-3.9 2.8z|+M8.2 12.7 4.3 15.5l3.9 2.8z",
        "keypad" to "+M4.9 4.9h2.2v2.2h-2.2zM10.9 4.9h2.2v2.2h-2.2zM16.9 4.9h2.2v2.2h-2.2zM4.9 10.9h2.2v2.2h-2.2zM10.9 10.9h2.2v2.2h-2.2zM16.9 10.9h2.2v2.2h-2.2zM4.9 16.9h2.2v2.2h-2.2zM10.9 16.9h2.2v2.2h-2.2zM16.9 16.9h2.2v2.2h-2.2z",
        "heartOn" to "+M12 20s-7.5-4.6-7.5-10a4 4 0 0 1 7.5-2 4 4 0 0 1 7.5 2c0 5.4-7.5 10-7.5 10z",
        "radio" to "=M5 9h14a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1z|*+M9 12.8a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z|M7 9l10-5M15 13h2M15 16h2",
        "lyrics" to "M4 6h16M4 11h8M4 16h4M17 17V9l4 1.5|+M15 15.8a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4z",
        "volumeDown" to "+M2.9 9.3h2.7l4.6-3.7v12.8l-4.6-3.7H2.9z|M15 12h6.2",
        "more" to "+M5.5 11.4a.6 .6 0 1 0 0 1.2 .6 .6 0 0 0 0-1.2zM12 11.4a.6 .6 0 1 0 0 1.2 .6 .6 0 0 0 0-1.2zM18.5 11.4a.6 .6 0 1 0 0 1.2 .6 .6 0 0 0 0-1.2z",
        "play" to "+M8.5 6v12l10-6z",
        "pause" to "^+M7.6 5.9h1.8v12.2H7.6z|^+M14.6 5.9h1.8v12.2h-1.8z",
        "next" to "+M6.5 7l7.5 5-7.5 5z|M18 6.5v11",
        "previous" to "+M17.5 7 10 12l7.5 5z|M6 6.5v11",
        "image" to "=M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M3.9 16.9 8 12.7l3.9 3.9 3-3 5.2 4.5H3.9z|+M15.7 8.5a.8 .8 0 1 0 0 1.6 .8 .8 0 0 0 0-1.6z",
        "message" to "=M5 5h14a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-9l-5 4v-4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|M8.5 11h.01M12 11h.01M15.5 11h.01",
        "pin" to "+M9.5 4.5h5l-.8 5.6 2.8 2.8v1.2h-9v-1.2l2.8-2.8z|M12 15v5.5",
        "calendar" to "=M5 5h14a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z|+M4.9 5.9h14.2v2.6H4.9z|M8 3v3M16 3v3|M8.5 13h.01M12 13h.01M15.5 13h.01M8.5 16.5h.01M12 16.5h.01",
        "download" to "M12 4v7M4 20h16|+M7.5 11h9L12 15.8z",
        "usb" to "M12 18V6M12 14.5 7 12V9.5M12 12l5-2.5V7.5|+M10.5 5 12 3l1.5 2z|+M12 18.5a1 1 0 1 0 0 2 1 1 0 0 0 0-2z|+M6 7h2v2H6z|+M17 5.3a.9 .9 0 1 0 0 1.8 .9 .9 0 0 0 0-1.8z",
        "wifi" to "~M3 9a13 13 0 0 1 18 0l-9 10.5z|M3 9a13 13 0 0 1 18 0M6 12.5a8.5 8.5 0 0 1 12 0M9 16a4 4 0 0 1 6 0|+M12 18.7a.6 .6 0 1 0 0 1.2 .6 .6 0 0 0 0-1.2z",
        "battery" to "=M4 8h14a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z|+M6.4 11.4h5.2v1.2H6.4z|M22 11v2",
        "moon" to "=M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z|+M17.5 4l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z",
        "arrowUp" to "M12 19V5M6 11l6-6 6 6",
        "arrowDown" to "M12 5v14M6 13l6 6 6-6",
        "refresh" to "M19.3 9A8 8 0 1 0 20 12.5|+M19.5 4.5V9H15z",
        "trash" to "=M6 7l1 13h10l1-13z|M4 7h16M9 7V4h6v3M10 11v5M14 11v5",
        "edit" to "=M4 20h4L19 9l-4-4L4 16z|+M13.8 7.5 15.2 6.1l2.7 2.7-1.4 1.4z",
        "info" to "=M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z|M12 11.5v5M12 7.8h.01",
        "link" to "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
        "power" to "~M6.3 6.8a8 8 0 1 0 11.4 0z|M12 3v8M6.3 6.8a8 8 0 1 0 11.4 0",
        "search" to "=M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z|M16.2 16.2 20.5 20.5",
        "copy" to "M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1|=M9 9h10a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V10a1 1 0 0 1 1-1z",
        "music" to "~M9 6l11-2v4L9 10z|M9 18V6l11-2v12M9 10l11-2|*+M6 15.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z|*+M17 13.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z",
        "scissors" to "M8.1 7.9 20 18M8.1 16.1 20 6|=M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
        "volumeMute" to "+M2.9 9.3h2.7l4.6-3.7v12.8l-4.6-3.7H2.9z|M15.4 9.2l5.6 5.6M21 9.2l-5.6 5.6",
        "sliders" to "M6 4v16M12 4v16M18 4v16|+M6 7.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z|+M12 13.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z|+M18 6.3a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4z",
        "star" to "=M12 3.5l2.6 5.3 5.9.9-4.2 4.1 1 5.8-5.3-2.8-5.3 2.8 1-5.8-4.2-4.1 5.9-.9z",
        "volumeUp" to "+M2.9 9.3h2.7l4.6-3.7v12.8l-4.6-3.7H2.9z|M15 12h6.2M18.1 8.9v6.2",
        "keyboard" to "=M4 6h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z|M7 10h.01M10.3 10h.01M13.7 10h.01M17 10h.01M8.5 14h7",
        "cursor" to "+M5.8 4l4.9 14.8 2.1-5.9 5.9-2.1z",
        "dock" to "=M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z|+M8.4 14.9h7.2a.8.8 0 0 1 .8.8v.8a.8.8 0 0 1-.8.8H8.4a.8.8 0 0 1-.8-.8v-.8a.8.8 0 0 1 .8-.8z",
        "grip" to "+M9 5.2a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z|+M15 5.2a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z|+M9 10.6a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z|+M15 10.6a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z|+M9 16a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z|+M15 16a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8z",
        "dashboard" to "+M5.6 4.9h2.8a.7.7 0 0 1 .7.7v4.8a.7.7 0 0 1-.7.7H5.6a.7.7 0 0 1-.7-.7V5.6a.7.7 0 0 1 .7-.7z|=M15 4h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z|+M15.6 12.9h2.8a.7.7 0 0 1 .7.7v4.8a.7.7 0 0 1-.7.7h-2.8a.7.7 0 0 1-.7-.7v-4.8a.7.7 0 0 1 .7-.7z|=M5 16h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z",
        "forward" to "M5 12h14M13 6l6 6-6 6",
        "record" to "=M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z|*+M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
        "mic" to "*+M12 3.9A2.1 2.1 0 0 1 14.1 6v5a2.1 2.1 0 0 1-4.2 0V6A2.1 2.1 0 0 1 12 3.9z|M6 11a6 6 0 0 0 12 0M12 17v4M9 21h6",
        "dictate" to "=M4 20.5V16C2.7 14.5 2 12.8 2 11c0-4.2 3-7.5 6.8-7.5 3.4 0 5.2 2.5 5.2 5.3l1.2 2.2c.2.4 0 .7-.4.7H14v2.7a1.5 1.5 0 0 1-1.5 1.5h-2v4.6|*+M19.5 11.9a1.1 1.1 0 0 1 1.1 1.1v2a1.1 1.1 0 0 1-2.2 0v-2a1.1 1.1 0 0 1 1.1-1.1z|M19.5 17v3.5",
        "game" to "=M8 8h8a5 5 0 0 1 5 5v2.5a2.5 2.5 0 0 1-4.6 1.3L15 15H9l-1.4 1.8A2.5 2.5 0 0 1 3 15.5V13a5 5 0 0 1 5-5z|M8.5 10v3M7 11.5h3M15 12.5h.01M17.5 10.7h.01",
        "headphones" to "M4 15v-3a8 8 0 0 1 16 0v3|+M4.9 14.5h1.8v4.8H4.9z|+M17.3 14.5h1.8v4.8h-1.8z",
        "micOff" to "/*+M12 3.9A2.1 2.1 0 0 1 14.1 6v5a2.1 2.1 0 0 1-4.2 0V6A2.1 2.1 0 0 1 12 3.9z|M6 11a6 6 0 0 0 12 0M12 17v4M9 21h6",
        "headphonesOff" to "/M4 15v-3a8 8 0 0 1 16 0v3|+M4.9 14.5h1.8v4.8H4.9z|+M17.3 14.5h1.8v4.8h-1.8z",
        "callEnd" to "+M2.9 16.9v-3.7c5.2-5.7 13-5.7 18.2 0v3.7l-4.5 1-1.1-4.1c-2.3-.7-4.7-.7-7 0l-1.1 4.1z",
        "mouse" to "=M12 3a6 6 0 0 1 6 6v6a6 6 0 0 1-12 0V9a6 6 0 0 1 6-6z|M12 7v3",
        "laptop" to "=M6 5h12a1 1 0 0 1 1 1v9H5V6a1 1 0 0 1 1-1z|+M3.5 18.4h17",
        "tablet" to "=M5 3h14a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z|M11 17.8h2",
        "bolt" to "+M12.8 3.8 6 13.2h5.5l-.9 6.5L18 10.8h-5.9z",
        "shuffle" to "M4 7h3l9 10h1.5M4 17h3l2.5-2.8M13.5 9.8 16 7h1.5|+M18 4.9 20.2 7 18 9.1z|+M18 14.9 20.2 17 18 19.1z",
        "repeat" to "M4 12V9a2 2 0 0 1 2-2h10.5M20 12v3a2 2 0 0 1-2 2H7.5|+M17 4.9 19.3 7 17 9.1z|+M7 14.9 4.7 17 7 19.1z",
        "repeatOne" to "M4 12V9a2 2 0 0 1 2-2h10.5M20 12v3a2 2 0 0 1-2 2H7.5M11 10.5l1.5-1V14|+M17 4.9 19.3 7 17 9.1z|+M7 14.9 4.7 17 7 19.1z",
        "sun" to "+M12 8.8a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4z|M12 2.8v1.7M12 19.5v1.7M2.8 12h1.7M19.5 12h1.7M5.5 5.5l1.2 1.2M17.3 17.3l1.2 1.2M18.5 5.5l-1.2 1.2M6.7 17.3l-1.2 1.2",
        "cloud" to "=M7 18h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.2 11 3.5 3.5 0 0 0 7 18z",
        "partCloud" to "+M6.6 10.6a2.3 2.3 0 0 1 3.5-1.5c-1.2.6-2 1.5-2.5 2.9z|M9 3.7v1.3M3.7 6l1 1M14.3 6l-1 1M2.3 11.3h1.3|=M9.5 19h7.5a3.5 3.5 0 0 0 .4-6.97 5 5 0 0 0-9.6 1.1A3 3 0 0 0 9.5 19z",
        "rain" to "=M7 14h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 7.8 3.2 3.2 0 0 0 7 14z|M8 17l-1 3M12.5 17l-1 3M17 17l-1 3",
        "snow" to "=M7 14h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 7.8 3.2 3.2 0 0 0 7 14z|M8 17.7h.01M12 20h.01M16 17.7h.01",
        "fog" to "=M7 13h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 6.8 3.2 3.2 0 0 0 7 13z|M5 16.5h14M8 20h8",
        "storm" to "=M7 13h10a3.6 3.6 0 0 0 .5-7.15A5.6 5.6 0 0 0 6.6 6.8 3.2 3.2 0 0 0 7 13z|+M12.7 15.4 10.6 18.2h2.3l-.7 2.3 2.2-3.1h-2.2z",
    )

    val names: List<String> = paths.keys.toList()

    fun path(name: String) = paths.getValue(name)

    operator fun get(name: String): ImageVector = drawn.getOrPut(name) { draw((paths[name] ?: paths.getValue("sparkle")).split('|')) }

    fun still(name: String): ImageVector = drawn.getOrPut("$name still") { draw(paths.getValue(name).split('|').filter { it[0] !in MOTIONS }) }

    fun moving(name: String): List<Moving> = moving.getOrPut(name) {
        paths[name].orEmpty().split('|').filter { it.isNotEmpty() && it[0] in MOTIONS }.map { part ->
            val bounds = PathParser().parsePathString(part.trimStart(*MARKS)).toPath().getBounds()
            val turns = part[0] == '@'
            Moving(draw(listOf(part)), TransformOrigin(bounds.center.x / GRID, (if (turns) bounds.bottom else bounds.center.y) / GRID), turns, part[0] == '^')
        }
    }

    private fun draw(parts: List<String>): ImageVector {
        val icon = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = GRID, viewportHeight = GRID)
        val struck = parts.any { it.startsWith('/') }
        if (struck) icon.addGroup(clipPathData = addPathNodes(BESIDE_THE_STROKE))
        parts.forEach { icon.addPart(it.trimStart('/', *MOTIONS.toCharArray())) }
        if (struck) icon.clearGroup().addPart(STROKE)
        return icon.build()
    }

    private fun ImageVector.Builder.addPart(part: String) = addPath(
        pathData = addPathNodes(part.trimStart(*MARKS)),
        pathFillType = PathFillType.EvenOdd,
        fill = INK.takeIf { part[0] in "+=~" },
        fillAlpha = if (part[0] == '+') 1f else TONE,
        stroke = INK.takeIf { part[0] != '~' },
        strokeLineWidth = 1.8f,
        strokeLineCap = StrokeCap.Round,
        strokeLineJoin = StrokeJoin.Round,
    )
}
