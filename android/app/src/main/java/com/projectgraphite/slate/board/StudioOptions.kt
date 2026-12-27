package com.projectgraphite.slate.board

val OBS_SHOWS = Option("shows", "Shows", "all" to "Everything", "scenes" to "Scenes", "sources" to "Sources", "sound" to "Sound", "record" to "Recording and stream", "replay" to "Replay buffer", "transition" to "Transition", "camera" to "Virtual camera")
val OUTPUTS_WHICH = Option("which", "Devices", "both" to "Both", "outputs" to "Outputs", "inputs" to "Microphones")
val VOICE_DEVICE = typed("device", "Microphone", "Part of its name, empty for the default")
val VOICE_LOOK = Option("voice", "Shows", "full" to "Level and hold to talk", "mute" to "Mute only")
val SOUND_PRESS = Option("press", "Press a playing sound", "stop" to "Stop it", "again" to "Start it again")
