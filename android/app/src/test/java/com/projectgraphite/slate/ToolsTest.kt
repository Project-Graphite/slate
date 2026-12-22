package com.projectgraphite.slate

import com.projectgraphite.slate.board.DeckKey
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Step
import com.projectgraphite.slate.board.decodeBoard
import com.projectgraphite.slate.board.defaultBoard
import com.projectgraphite.slate.board.encodeBoard
import com.projectgraphite.slate.tools.ANY_FULL_SCREEN
import com.projectgraphite.slate.tools.Alarm
import com.projectgraphite.slate.tools.Countdown
import com.projectgraphite.slate.tools.Item
import com.projectgraphite.slate.tools.Note
import com.projectgraphite.slate.tools.Phase
import com.projectgraphite.slate.tools.Pomodoro
import com.projectgraphite.slate.tools.Rule
import com.projectgraphite.slate.tools.Shown
import com.projectgraphite.slate.tools.Stopwatch
import com.projectgraphite.slate.tools.Tools
import com.projectgraphite.slate.tools.Turn
import com.projectgraphite.slate.tools.due
import com.projectgraphite.slate.tools.span
import com.projectgraphite.slate.tools.turn
import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalDateTime
import java.time.ZoneOffset

class ToolsTest {
    private val tuesday = LocalDateTime.of(2026, 12, 22, 9, 0).toInstant(ZoneOffset.UTC).toEpochMilli()

    private fun at(day: Int, hour: Int, minute: Int = 0) = LocalDateTime.of(2026, 12, day, hour, minute).toInstant(ZoneOffset.UTC).toEpochMilli()

    @Test
    fun anAlarmRingsAtTheNextFittingTime() {
        assertEquals(at(23, 7), Alarm("a", 7, 0).after(tuesday, ZoneOffset.UTC))
        assertEquals(at(22, 9, 30), Alarm("a", 9, 30).after(tuesday, ZoneOffset.UTC))
        assertEquals(at(25, 7), Alarm("a", 7, 0, setOf(DayOfWeek.FRIDAY)).after(tuesday, ZoneOffset.UTC))
        assertEquals(at(29, 9), Alarm("a", 9, 0, setOf(DayOfWeek.TUESDAY)).after(tuesday, ZoneOffset.UTC))
    }

    @Test
    fun whatIsDueRingsAndMovesOn() {
        val tools = Tools(
            timers = listOf(Countdown("t", "Tea", 60_000).start(tuesday - 60_000), Countdown("u").start(tuesday)),
            alarms = listOf(Alarm("once", 9, 0, at = tuesday), Alarm("daily", 9, 0, DayOfWeek.entries.toSet(), at = tuesday)),
        )
        val (next, rings) = tools.due(tuesday, ZoneOffset.UTC)
        assertEquals(listOf("Tea", "Alarm", "Alarm"), rings.map { it.title })
        assertEquals(true, next.timers[0].idle)
        assertEquals(true, next.timers[1].running)
        assertEquals(listOf(0L, at(23, 9)), next.alarms.map { it.at })
        assertEquals(tuesday + 25 * 60_000, next.next())
    }

    @Test
    fun aTimerKeepsWhatIsLeftWhenPaused() {
        val timer = Countdown("t", millis = 60_000).start(1_000).pause(21_000)
        assertEquals(40_000, timer.remaining(90_000))
        assertEquals(90_000 + 40_000, timer.start(90_000).endsAt)
        assertEquals(60_000, timer.reset().remaining(0))
    }

    @Test
    fun pomodoroTakesItsOwnBreaksAndEnds() {
        var session = Pomodoro(rounds = 2).start(0)
        val seen = generateSequence(session) { if (it.running) it.next(it.endsAt) else null }.map { it.phase to it.round }.toList()
        assertEquals(listOf(Phase.WORK to 1, Phase.BREAK to 1, Phase.WORK to 2, Phase.REST to 2, Phase.WORK to 1), seen)
        session = Pomodoro(endsAt = 1_000)
        val (next, rings) = Tools(pomodoro = session).due(2_000, ZoneOffset.UTC)
        assertEquals(Phase.BREAK, next.pomodoro.phase)
        assertEquals("Short break now", rings.single().text)
    }

    @Test
    fun theStopwatchAddsItsRuns() {
        val watch = Stopwatch().start(1_000).lap(2_500).stop(3_000).start(10_000)
        assertEquals(listOf(1_500L), watch.laps)
        assertEquals(2_500, watch.total(10_500))
        assertEquals("1:05", span(65_900))
        assertEquals("1:00:01", span(3_601_000))
    }

    @Test
    fun aDailyChecklistClearsOnANewDay() {
        val note = Note("n", "Morning", checklist = true, items = listOf(Item("1", "Water", done = true)), daily = true, day = 5)
        assertEquals(true, note.on(5).items[0].done)
        assertEquals(false, note.on(6).items[0].done)
        assertEquals(true, note.copy(daily = false).on(6).items[0].done)
    }

    @Test
    fun aRuleShowsItsPageAndGoesBack() {
        val rules = listOf(Rule("code.exe", "VS Code", "deck"), Rule(ANY_FULL_SCREEN, "Games", "game"))
        val shown = turn(rules, "code.exe", false, "home", null, true)
        assertEquals(Turn("deck", Shown("home", "deck")), shown)
        assertEquals(Turn("game", Shown("home", "game")), turn(rules, "doom.exe", true, "deck", shown.shown, true))
        assertEquals(Turn("home", null), turn(rules, "chrome.exe", false, "deck", shown.shown, true))
        assertEquals(Turn(null, null), turn(rules, "chrome.exe", false, "mixer", shown.shown, true))
        assertEquals(Turn(null, null), turn(rules, "chrome.exe", false, "deck", shown.shown, false))
    }

    @Test
    fun everyNewKeyAndToolSurvivesSaving() {
        val folder = KeyAction.Folder(
            listOf(
                DeckKey("k", "Steps", action = KeyAction.Steps(listOf(Step(KeyAction.Text("hi"), 500), Step(KeyAction.Tool("power"))))),
                DeckKey("t", "Toggle", action = KeyAction.Toggle(KeyAction.Hold("ctrl+m"), KeyAction.System("lock"))),
            ),
        )
        val board = defaultBoard().copy(
            tools = Tools(
                timers = listOf(Countdown("t", then = folder)),
                alarms = listOf(Alarm("a", days = setOf(DayOfWeek.MONDAY), at = 5)),
                notes = listOf(Note("n", "List", checklist = true, items = listOf(Item("i", "Milk")))),
                on = listOf(KeyAction.Toggle(KeyAction.Hotkey("a"), KeyAction.Hotkey("b"))),
            ),
        )
        assertEquals(board, decodeBoard(encodeBoard(board)))
    }
}
