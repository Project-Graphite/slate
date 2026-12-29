package com.projectgraphite.slate.board

val PAGE_ADDRESS = typed("url", "Address", "https://example.com")
val PAGE_ZOOM = Option("zoom", "Zoom", "100" to "100%", "50" to "50%", "75" to "75%", "125" to "125%", "150" to "150%", "200" to "200%", way = Way.STEPS)
val PAGE_VERSION = Option("version", "Version", "mobile" to "Mobile", "desktop" to "Desktop")
val PAGE_RELOAD = Option("reload", "Reload", "0" to "Never", "60" to "Every minute", "300" to "5 minutes", "900" to "15 minutes", "3600" to "Every hour", way = Way.STEPS)
val PAGE_SCROLL = typed("scroll", "Scroll offset", "Pixels, such as 400")

val PAGE_OPTIONS = listOf(PAGE_ADDRESS, PAGE_ZOOM, PAGE_VERSION, PAGE_RELOAD, PAGE_SCROLL)
