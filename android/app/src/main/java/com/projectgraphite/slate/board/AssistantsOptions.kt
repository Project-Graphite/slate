package com.projectgraphite.slate.board

val UNLOADED_MODELS = switch("unloaded", "Unloaded models")
val MODEL_FIGURES = switch("figures", "Figures for today")
val HERMES_SHOWS = Option("shows", "Shows", "both" to "Profiles and boards", "profiles" to "Profiles", "boards" to "Boards")
val HERMES_BOARDS = typed("boards", "Only these boards", "names, with commas")

val MODEL_WIDGET_OPTIONS = listOf(UNLOADED_MODELS, MODEL_FIGURES)
val HERMES_WIDGET_OPTIONS = listOf(HERMES_SHOWS, HERMES_BOARDS)
