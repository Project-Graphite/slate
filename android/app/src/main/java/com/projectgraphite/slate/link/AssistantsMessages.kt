package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class OwnSession(
    val id: String,
    val provider: String = "",
    val title: String? = null,
    val project: String? = null,
    val folder: String? = null,
    val branch: String? = null,
    val model: String? = null,
    val state: String = "idle",
    val doing: String? = null,
    val at: Long = 0,
    val since: Long? = null,
    val tokens: Long? = null,
    val where: String? = null,
)

@Serializable
data class OwnSessions(val sessions: List<OwnSession> = emptyList())

@Serializable
data class LocalModel(val id: String, val state: String = "unloaded", val note: String? = null) {
    val loaded get() = state != "unloaded"
}

@Serializable
data class RunningRequest(val model: String = "", val ms: Long = 0)

@Serializable
data class ModelDay(val requests: Long = 0, val input: Long = 0, val output: Long = 0, val tps: Double? = null, val last: Long? = null)

@Serializable
data class ModelServer(
    val kind: String,
    val online: Boolean = false,
    val why: String? = null,
    val models: List<LocalModel> = emptyList(),
    val inflight: List<RunningRequest> = emptyList(),
    val today: ModelDay? = null,
)

@Serializable
data class ModelServers(val servers: List<ModelServer> = emptyList())

@Serializable
data class HermesProfile(
    val name: String,
    val state: String = "offline",
    val sessions: Long = 0,
    val tokens: Long = 0,
    val cost: Double = 0.0,
    val at: Long? = null,
    val model: String? = null,
)

@Serializable
data class HermesTask(val id: String = "", val status: String = "", val title: String? = null, val assignee: String? = null)

@Serializable
data class HermesBoard(val name: String, val counts: Map<String, Long> = emptyMap(), val tasks: List<HermesTask> = emptyList())

@Serializable
data class Hermes(
    val installed: Boolean = false,
    val gateway: Boolean = false,
    val titles: Boolean = false,
    val profiles: List<HermesProfile> = emptyList(),
    val boards: List<HermesBoard> = emptyList(),
)

class AssistantsTopics : TopicFamily() {
    val sessions = Topic("sessions", OwnSessions.serializer())
    val models = Topic("models", ModelServers.serializer())
    val hermes = Topic("hermes", Hermes.serializer())

    override val all = listOf(sessions, models, hermes)
    override val shownBy = mapOf(Kind.AGENTS to listOf(sessions), Kind.MODELS to listOf(models), Kind.HERMES to listOf(hermes))
    override val pace = mapOf<Topic<*>, Int>(sessions to 3_000, models to 3_000, hermes to 10_000)
}
