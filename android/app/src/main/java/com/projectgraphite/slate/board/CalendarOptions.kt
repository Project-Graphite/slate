package com.projectgraphite.slate.board

val weekNumbers = Option("weeks", "Week numbers", "off" to "Hidden", "on" to "Shown", way = Way.CHIP, on = "on")
val agendaShows = Option("shows", "Shows", "list" to "All upcoming", "next" to "Next event, large")
val agendaDays = Option("days", "Days ahead", "45" to "Six weeks", "7" to "One week", "1" to "Today", way = Way.STEPS)
val agendaTasks = Option("tasks", "Tasks", "shown" to "Shown", "hidden" to "Hidden", way = Way.CHIP, on = "shown")
