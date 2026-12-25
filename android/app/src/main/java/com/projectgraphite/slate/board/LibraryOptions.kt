package com.projectgraphite.slate.board

val SERVER_PLAYER = typed("player", "Show this player", "Whatever is playing")
val SERVER_LISTS = switch("lists", "Continue watching and new")
val PHOTO_INTERVAL = Option("interval", "Change every", "30" to "30 seconds", "10" to "10 seconds", "60" to "1 minute", "300" to "5 minutes", "900" to "15 minutes", "3600" to "1 hour")
val PHOTO_FIT = Option("fit", "Pictures", "fit" to "Show whole", "fill" to "Fill the widget")
val PHOTO_ORDER = Option("order", "Order", "shuffle" to "Shuffled", "name" to "In order")
val CAMERA_NAME = typed("camera", "Camera name", "The first one")
val CAMERA_RATE = Option("rate", "Pictures", "500" to "Twice a second", "200" to "Five a second", "2000" to "Every 2 seconds", "10000" to "Every 10 seconds")
val LISTEN_PC = Option("mute", "PC speakers while listening", "no" to "Keep playing", "yes" to "Mute")
val MIC_GAIN = Option("gain", "Gain", "100" to "Normal", "200" to "Double", "400" to "Four times", "50" to "Half")
val MIC_DELAY = Option("delay", "Delay", "60" to "Normal", "30" to "Shortest", "150" to "Steadiest")
val MIC_MUTED = switch("muted", "Start muted", on = false)
