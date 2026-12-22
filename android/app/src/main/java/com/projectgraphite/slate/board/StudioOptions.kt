package com.projectgraphite.slate.board

val OBS_SHOWS = Option("shows", "Shows", "all" to "Everything", "scenes" to "Scenes", "sources" to "Sources", "sound" to "Sound", "record" to "Recording and stream", "replay" to "Replay buffer", "transition" to "Transition", "camera" to "Virtual camera")
val OUTPUTS_WHICH = Option("which", "Devices", "both" to "Both", "outputs" to "Outputs", "inputs" to "Microphones")
val VOICE_DEVICE = typed("device", "Microphone", "Part of its name, empty for the default")
val VOICE_LOOK = Option("voice", "Shows", "full" to "Level and hold to talk", "mute" to "Mute only")
val SPECTRUM_BARS = Option("bars", "Bars", "32" to "32", "16" to "16", "24" to "24", "48" to "48")
val SPECTRUM_SPEED = Option("speed", "Fall", "normal" to "Normal", "slow" to "Slow", "fast" to "Fast")
val SPECTRUM_PEAKS = switch("peaks", "Falling peaks")
val CONSOLE_SHOWS = Option("shows", "Shows", "all" to "Strips and buses", "strips" to "Strips", "buses" to "Buses")
val AIR_LOOK = Option("air", "Look", "sign" to "One sign", "lights" to "Meeting, separate lights")
val AIR_PUSHED = typed("pushed", "Pushed value", "A name your scripts send")
