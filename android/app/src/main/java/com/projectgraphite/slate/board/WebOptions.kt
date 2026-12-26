package com.projectgraphite.slate.board

val NEWS_KIND = Option("kind", "Sources", "all" to "Everything", "feed" to "Feeds", "hn" to "Hacker News")
val NEWS_ONLY = typed("only", "Only one source or group", "Its name")
val NEWS_UNREAD = Option("show", "Items", "all" to "All", "unread" to "Unread only")
val NEWS_META = switch("meta", "Source and time")
val NEWS_PICTURES = switch("pictures", "Pictures")
val PAGE_ADDRESS = typed("url", "Address", "https://example.com")
val PAGE_ZOOM = Option("zoom", "Zoom", "100" to "100%", "50" to "50%", "75" to "75%", "125" to "125%", "150" to "150%", "200" to "200%")
val PAGE_VERSION = Option("version", "Version", "mobile" to "Mobile", "desktop" to "Desktop")
val PAGE_RELOAD = Option("reload", "Reload", "0" to "Never", "60" to "Every minute", "300" to "5 minutes", "900" to "15 minutes", "3600" to "Hour")
val PAGE_SCROLL = typed("scroll", "Start this far down", "Pixels, such as 400")

val NEWS_OPTIONS = listOf(NEWS_KIND, NEWS_ONLY, NEWS_UNREAD, NEWS_META, NEWS_PICTURES)
val PAGE_OPTIONS = listOf(PAGE_ADDRESS, PAGE_ZOOM, PAGE_VERSION, PAGE_RELOAD, PAGE_SCROLL)
