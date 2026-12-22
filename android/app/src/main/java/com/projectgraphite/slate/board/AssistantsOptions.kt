package com.projectgraphite.slate.board

val AGENT_SHOWN = Option(
    AGENT_FILTER.key, AGENT_FILTER.title,
    "all" to "All", "claude" to "Claude Code", "codex" to "Codex", "antigravity" to "Antigravity", "grok" to "Grok", "cursor" to "Cursor",
    "opencode" to "OpenCode", "copilot" to "Copilot", "pi" to "Pi", "gentle" to "Gentle Shell", "workbuddy" to "WorkBuddy", "vibe" to "Vibe",
    "zcode" to "Zcode", "minimax" to "MiniMax Code", "commandcode" to "Command Code", "hermes" to "Hermes", "cline" to "Cline",
)
val UNLOADED_MODELS = switch("unloaded", "Unloaded models")
val MODEL_FIGURES = switch("figures", "Figures for today")
val HERMES_SHOWS = Option("shows", "Shows", "both" to "Profiles and boards", "profiles" to "Profiles", "boards" to "Boards")
val HERMES_BOARDS = typed("boards", "Only these boards", "names, with commas")

val MODEL_WIDGET_OPTIONS = listOf(UNLOADED_MODELS, MODEL_FIGURES)
val HERMES_WIDGET_OPTIONS = listOf(HERMES_SHOWS, HERMES_BOARDS)
