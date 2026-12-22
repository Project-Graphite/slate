package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind

class LibraryTopics : TopicFamily() {
    override val all = emptyList<Topic<*>>()
    override val shownBy = emptyMap<Kind, List<Topic<*>>>()
}
