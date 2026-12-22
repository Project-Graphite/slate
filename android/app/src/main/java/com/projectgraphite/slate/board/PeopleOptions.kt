package com.projectgraphite.slate.board

val MAIL_ACCOUNT = typed("account", "Account", "All accounts")
val TRELLO_BOARD = typed("board", "Board", "All boards")
val TRELLO_SHOWS = Option("show", "Cards", "all" to "All", "due" to "Only with a due date")
val GITEA_LIST = Option("list", "List", "all" to "Everything", "REVIEWS" to "Review requests", "PULLS" to "My pull requests", "NOTIFICATIONS" to "Notifications", "ISSUES" to "Assigned issues")
val STAR_LINE = switch("line", "Lines")
val FRIENDS_OFFLINE = switch("offline", "Offline friends", on = false)
val FRIENDS_PICTURES = switch("pictures", "Pictures")
