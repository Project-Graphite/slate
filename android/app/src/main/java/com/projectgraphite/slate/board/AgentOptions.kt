package com.projectgraphite.slate.board

val AGENT_FILTER = Option("agent", "Agents", "all" to "All", "claude" to "Claude Code", "codex" to "Codex", "antigravity" to "Antigravity")
val RECENT = Option("recent", "Finished and idle", "24" to "Last day", "1" to "Last hour", "168" to "Last week", "0" to "Hide", "87600" to "All")
val AGENT_ROWS = Option("rows", "Rows", "full" to "Full", "compact" to "Compact")
val FORECAST = switch("forecast", "Forecast")
val PERIOD = Option("period", "Period", "30" to "30 days", "7" to "7 days")
val MODELS = switch("models", "Models")

val AGENT_WIDGET_OPTIONS = listOf(AGENT_FILTER, RECENT, AGENT_ROWS)
val LIMIT_WIDGET_OPTIONS = listOf(AGENT_FILTER, FORECAST)
val TOKEN_WIDGET_OPTIONS = listOf(AGENT_FILTER, PERIOD, MODELS)
