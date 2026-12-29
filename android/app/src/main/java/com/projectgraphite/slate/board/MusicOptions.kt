package com.projectgraphite.slate.board

val playerVolume = switch("volume", "Player volume")
val playerQueue = switch("queue", "Queue")
val playerLike = switch("like", "Like button")
val playerSaved = switch("saved", "Playlists button")
val playerName = switch("player", "Player name and picker")
val playerBars = switch("bars", "Moving sound bars")
val coverSize = Option("cover", "Cover", "fit" to "Fit", "large" to "Large", "small" to "Small", "none" to "Hide", way = Way.STYLE)
val lyricSize = Option("size", "Lyric size", "normal" to "Normal", "large" to "Large")
