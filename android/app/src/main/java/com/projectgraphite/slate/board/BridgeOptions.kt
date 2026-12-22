package com.projectgraphite.slate.board

enum class NoticeAlert(val title: String) {
    NONE("List only"),
    BANNER("Banner"),
    SOUND("Banner and sound"),
}

val DICTATION_LANGUAGE = Option(
    "language", "Language",
    "" to "Tablet's own", "en-US" to "English (US)", "en-GB" to "English (UK)", "ar" to "Arabic", "de-DE" to "German", "el-GR" to "Greek",
    "es-ES" to "Spanish", "fr-FR" to "French", "hi-IN" to "Hindi", "it-IT" to "Italian", "ja-JP" to "Japanese", "ko-KR" to "Korean",
    "nl-NL" to "Dutch", "pl-PL" to "Polish", "pt-BR" to "Portuguese", "ru-RU" to "Russian", "tr-TR" to "Turkish", "uk-UA" to "Ukrainian",
    "zh-CN" to "Chinese",
)
val DICTATION_WORDS = Option("words", "Say “comma” or “new line”", "yes" to "Types the mark", "no" to "Types the words")
val DICTATION_AFTER = Option("after", "After the text", "space" to "A space", "enter" to "Press Enter", "nothing" to "Nothing")
val DICTATION_OFFLINE = Option("offline", "Speech is turned into text", "no" to "By Android's recogniser", "yes" to "On this tablet only")
val APP_DIAL = switch("dial", "Dial")
val NOTICE_TEXT = switch("body", "Text of each")
