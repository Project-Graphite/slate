package com.projectgraphite.slate.board

val AGENT_FILTER = Option("agent", "Agents", "all" to "All", "claude" to "Claude Code", "codex" to "Codex", "antigravity" to "Antigravity")
val AGENT_SHOWN = Option(
    AGENT_FILTER.key, AGENT_FILTER.title,
    "all" to "All", "claude" to "Claude Code", "codex" to "Codex", "antigravity" to "Antigravity", "grok" to "Grok", "cursor" to "Cursor",
    "opencode" to "OpenCode", "copilot" to "Copilot", "pi" to "Pi", "gentle" to "Gentle Shell", "workbuddy" to "WorkBuddy", "vibe" to "Vibe",
    "zcode" to "Zcode", "minimax" to "MiniMax Code", "commandcode" to "Command Code", "hermes" to "Hermes", "cline" to "Cline",
)
val RECENT = Option("recent", "Finished and idle", "24" to "Last day", "1" to "Last hour", "168" to "Last week", "0" to "Hide", "87600" to "All")
val AGENT_ROWS = Option("rows", "Rows", "full" to "Full", "compact" to "Compact")
val FORECAST = switch("forecast", "Forecast")
val LIMIT_PROVIDER = Option(
    AGENT_FILTER.key, "Provider",
    "all" to "All", "claude" to "Claude", "codex" to "Codex", "antigravity" to "Antigravity", "grok" to "Grok", "cursor" to "Cursor",
    "copilot" to "Copilot", "vibe" to "Mistral Vibe", "cline" to "Cline", "ollama" to "Ollama", "zai" to "Z.ai", "minimax" to "MiniMax", "commandcode" to "Command Code",
)
val LIMIT_ONLY = typed("only", "Or only these", "claude, codex")
val LIMIT_LOOK = Option("look_of_limits", "Show as", "bars" to "Bars", "rings" to "Rings")
val LIMIT_WINDOW = Option("window", "Limits of each", "all" to "All", "1" to "First only", "2" to "Second only", "3" to "Third only")
val LIMIT_CARDS = Option("cards", "Providers at once", "0" to "All", "1" to "1", "2" to "2", "3" to "3", "4" to "4", "6" to "6")
val LIMIT_ROTATE = Option("rotate", "Move to the next", "8" to "Every 8 s", "4" to "Every 4 s", "15" to "Every 15 s", "30" to "Every 30 s", "60" to "Every minute", "0" to "Only when tapped")
val LIMIT_DETAILS = switch("details", "Extra details", on = false)
val PERIOD = Option("period", "Period", "30" to "30 days", "7" to "7 days")
val MODELS = switch("models", "Models")

val AGENT_WIDGET_OPTIONS = listOf(AGENT_SHOWN, RECENT, AGENT_ROWS)
val LIMIT_WIDGET_OPTIONS = listOf(LIMIT_PROVIDER, LIMIT_ONLY, LIMIT_LOOK, LIMIT_WINDOW, LIMIT_CARDS, LIMIT_ROTATE, FORECAST, LIMIT_DETAILS)
val TOKEN_WIDGET_OPTIONS = listOf(AGENT_FILTER, PERIOD, MODELS)
