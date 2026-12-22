package com.projectgraphite.slate.board

val OUTPUT_COMMAND = typed("command", "Command", "Its name in Slate on the PC")
val TIME_SPAN = Option("span", "Shows", "today" to "Today", "week" to "Last 7 days")
val TIME_CHART = switch("chart", "Day chart")
