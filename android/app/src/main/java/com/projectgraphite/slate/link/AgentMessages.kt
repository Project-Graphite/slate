package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement

@Serializable
data class AgentSession(
    val id: String,
    val title: String? = null,
    val provider: String? = null,
    val account: String? = null,
    val project: String? = null,
    val folder: String? = null,
    val branch: String? = null,
    val model: String? = null,
    val state: String = "idle",
    val doing: String? = null,
    val at: Long = 0,
    val since: Long? = null,
    val done: Int = 0,
    val tasks: Int = 0,
    val current: String? = null,
    val context: Long? = null,
    val queued: Int = 0,
    val prompt: Boolean = false,
    val snoozedUntil: Long? = null,
)

@Serializable
data class Question(val text: String, val multi: Boolean = false, val options: List<String> = emptyList(), val hints: List<String> = emptyList())

@Serializable
data class AgentRequest(
    val id: Long,
    val session: String,
    val kind: String = "tool",
    val tool: String = "",
    val preview: String? = null,
    val plan: String? = null,
    val questions: List<Question> = emptyList(),
    val always: String? = null,
    val folder: String? = null,
    val created: Long = 0,
    val expires: Long = 0,
    val provider: String? = null,
    val own: Boolean = false,
    val stop: Boolean = true,
)

private val dangerous = Regex(
    """\b(rm|rmdir|del|erase|format|shutdown|sudo|mkfs|dd|kubectl)\b|remove-item|git\s+(push|reset|clean)|drop\s+(table|database)|delete\s+from|\|\s*(sh|bash|iex)\b""",
    RegexOption.IGNORE_CASE,
)

fun AgentRequest.risky() = preview?.let(dangerous::containsMatchIn) != false

@Serializable
data class Approvals(val on: Boolean = false, val requests: List<AgentRequest> = emptyList())

@Serializable
data class Agents(
    val running: Boolean = false,
    val sessions: List<AgentSession> = emptyList(),
    val requests: List<AgentRequest> = emptyList(),
    val hidden: List<AgentSession> = emptyList(),
    val snoozedUntil: Long? = null,
    val stallMinutes: Int? = null,
    val clearMinutes: Int? = null,
    val unattended: Boolean? = null,
)

@Serializable
data class RequestBlock(val title: String, val text: String, val diff: Boolean = false)

@Serializable
data class RequestBody(val blocks: List<RequestBlock> = emptyList(), val always: String? = null)

@Serializable
data class SessionUsage(
    val input_tokens: Long = 0,
    val output_tokens: Long = 0,
    val cache_creation_tokens: Long = 0,
    val cache_read_tokens: Long = 0,
    val context_tokens: Long = 0,
    val subagent_tokens: Long = 0,
    val reported_cost_usd: Double? = null,
)

@Serializable
data class AgentTask(val subject: String = "", val done: Boolean = false)

@Serializable
data class AgentStep(val kind: String = "", val label: String = "", val status: String = "done", val at: Long = 0)

@Serializable
data class SaidMessage(val mine: Boolean = false, val text: String = "")

@Serializable
data class QueuedPrompt(val id: Long, val text: String = "", val status: String = "", val reason: String? = null)

@Serializable
data class SessionDetail(
    val mode: String? = null,
    val cannot: String? = null,
    val usage: SessionUsage? = null,
    val tasks: List<AgentTask> = emptyList(),
    val steps: List<AgentStep> = emptyList(),
    val messages: List<SaidMessage> = emptyList(),
    val prompts: List<QueuedPrompt> = emptyList(),
)

inline fun <reified T> JsonElement.read(): T = wire.decodeFromJsonElement(kotlinx.serialization.serializer<T>(), this)
