package com.projectgraphite.slate.board

enum class NoticeAlert(val title: String) {
    NONE("List only"),
    BANNER("Banner"),
    SOUND("Banner and sound"),
}

val APP_DIAL = switch("dial", "Dial")
val NOTICE_TEXT = switch("body", "Text of each")
