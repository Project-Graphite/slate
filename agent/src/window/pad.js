import { store, h, redraw, pc } from "/app.js";

const DAY = 86400000;
const WEEKDAYS = ["MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY", "SUNDAY"];

const span = (millis) => {
  const seconds = Math.ceil(millis / 1000);
  const two = (value) => String(value).padStart(2, "0");
  return `${seconds >= 3600 ? `${Math.floor(seconds / 3600)}:` : ""}${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
};
const two = (value) => String(value).padStart(2, "0");
const moment = (at) => new Date(at).toLocaleString(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" });
const short = (at) => new Date(at).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

export function pad() {
  let state = null;
  const element = h("div", { class: "sheet" });

  async function refresh() {
    const reply = await pc({ do: "pad", message: { act: "pad.state" } });
    if (reply.ok) state = reply.v;
    const typing = element.contains(document.activeElement) && document.activeElement.matches("input:not([type=checkbox]), textarea, select");
    if (!typing) draw();
  }

  async function send(act, fields) {
    await pc({ do: "pad", message: { act, ...fields } });
    await refresh();
  }

  const group = (title, ...rows) => h("section", { class: "group" }, h("h3", null, title), h("div", { class: "list" }, rows));
  const row = (title, detail, ...controls) => h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), detail ? h("p", null, detail) : null), controls);
  const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
  const toggle = (key, label, on, change) => h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": key, "aria-label": label, checked: on, onchange: (event) => change(event.target.checked) });
  const select = (key, label, value, options, change) =>
    h("select", { "data-key": key, "aria-label": label, value, onchange: (event) => change(event.target.value) }, options.map(([id, name]) => h("option", { value: id }, name)));
  const input = (key, label, value, change, type) =>
    h("input", { type: type ?? "text", "data-key": key, "aria-label": label, placeholder: label, title: label, value: value ?? "", onchange: (event) => change(event.target.value) });
  const number = (key, label, value, change) => input(key, label, value, (text) => text.trim() && change(Number(text)), "number");

  function adder(key, controls, submit) {
    return h(
      "form",
      {
        class: "row",
        onsubmit: (event) => {
          event.preventDefault();
          const values = Object.fromEntries(new FormData(event.target));
          event.target.reset();
          document.activeElement.blur();
          submit(values);
        },
      },
      controls.map(([name, label, type]) => h("input", { type: type ?? "text", name, "data-key": `${key} ${name}`, "aria-label": label, placeholder: label, title: label })),
      h("button", { type: "submit", "data-key": `${key} add` }, "Add"),
    );
  }

  function rings({ ringing, missed }) {
    return [
      ringing.length
        ? group(
            "Ringing now",
            ringing.map((ring) =>
              row(
                ring.title,
                ring.text,
                button(`stop ${ring.id}`, "Stop", () => send("pad.ring.stop", { id: ring.id }), "strong"),
                ring.from === "alarm" ? button(`snooze ${ring.id}`, "Snooze", () => send("pad.ring.snooze", { id: ring.id })) : null,
                ring.from === "timer" ? button(`again ${ring.id}`, "Start again", () => send("pad.ring.again", { id: ring.id })) : null,
              ),
            ),
          )
        : null,
      missed.length
        ? group(
            "Missed",
            missed.map((ring) => row(ring.title, `${moment(ring.at)}. ${ring.text}`, button(`clear ${ring.id}`, "Clear", () => send("pad.ring.stop", { id: ring.id }), "quiet"))),
          )
        : null,
    ];
  }

  function alarms({ alarms, wake, wakeProblem }) {
    const save = (alarm, fields) => send("pad.alarm.save", { id: alarm.id, ...fields });
    return group(
      "Alarms",
      alarms.map((alarm) =>
        h(
          "div",
          { class: "row" },
          h("input", {
            type: "time",
            "data-key": `alarm ${alarm.id} time`,
            "aria-label": "Time",
            value: `${two(alarm.hour)}:${two(alarm.minute)}`,
            onchange: (event) => {
              const [hour, minute] = event.target.value.split(":").map(Number);
              if (event.target.value) save(alarm, { hour, minute });
            },
          }),
          h(
            "div",
            { class: "words" },
            input(`alarm ${alarm.id} name`, "Name", alarm.name, (name) => save(alarm, { name })),
            h(
              "div",
              { class: "chips" },
              WEEKDAYS.map((day) => {
                const on = alarm.days.includes(day);
                return button(`alarm ${alarm.id} ${day}`, day[0] + day.slice(1, 3).toLowerCase(), () => save(alarm, { days: on ? alarm.days.filter((other) => other !== day) : [...alarm.days, day] }), on ? "strong" : "quiet");
              }),
            ),
          ),
          toggle(`alarm ${alarm.id} on`, "On", alarm.at > 0, (on) => send("pad.alarm.on", { id: alarm.id, on })),
          button(`alarm ${alarm.id} remove`, "Delete", () => send("pad.alarm.remove", { id: alarm.id }), "danger"),
        ),
      ),
      adder("alarm", [["time", "Time", "time"], ["name", "Name"]], ({ time, name }) => {
        const [hour, minute] = time.split(":").map(Number);
        if (time) send("pad.alarm.save", { hour, minute, name });
      }),
      row("Wake this PC for alarms", wakeProblem, toggle("wake", "Wake this PC for alarms", wake, (on) => send("pad.alarm.wake", { on }))),
    );
  }

  function timers({ timers }) {
    return group(
      "Timers",
      timers.map((timer) => {
        const running = timer.endsAt > 0;
        const left = running ? Math.max(0, timer.endsAt - Date.now()) : timer.left || timer.millis;
        return h(
          "div",
          { class: "row" },
          h("div", { class: "words" }, input(`timer ${timer.id} name`, "Name", timer.name, (name) => send("pad.timer.save", { id: timer.id, name }))),
          h("strong", null, span(left)),
          number(`timer ${timer.id} minutes`, "Minutes", timer.millis / 60000, (minutes) => send("pad.timer.save", { id: timer.id, millis: Math.round(minutes * 60000) })),
          button(`timer ${timer.id} run`, running ? "Pause" : "Start", () => send(running ? "pad.timer.pause" : "pad.timer.start", { id: timer.id }), "strong"),
          button(`timer ${timer.id} reset`, "Reset", () => send("pad.timer.reset", { id: timer.id })),
          button(`timer ${timer.id} remove`, "Delete", () => send("pad.timer.remove", { id: timer.id }), "danger"),
        );
      }),
      adder("timer", [["name", "Name"], ["minutes", "Minutes", "number"]], ({ name, minutes }) =>
        send("pad.timer.save", { name, millis: Math.round(Number(minutes || 25) * 60000) }),
      ),
    );
  }

  function clocks({ pomodoro, stopwatch, meetings }) {
    const running = pomodoro.endsAt > 0;
    const left = running ? Math.max(0, pomodoro.endsAt - Date.now()) : pomodoro.left || pomodoro.length;
    const total = (watch) => watch.before + (watch.since > 0 ? Date.now() - watch.since : 0);
    const set = (key, value) => send("pad.pomodoro.set", { [key]: value });
    return group(
      "Pomodoro, stopwatch and meetings",
      row(
        `${pomodoro.title}, ${span(left)}`,
        null,
        button("pomodoro toggle", running ? "Pause" : "Start", () => send("pad.pomodoro.toggle"), "strong"),
        button("pomodoro skip", "Skip", () => send("pad.pomodoro.skip")),
        button("pomodoro reset", "Reset", () => send("pad.pomodoro.reset")),
      ),
      row(
        "Focus, short break, long break, rounds",
        "Minutes",
        ["work", "pause", "rest", "rounds"].map((key) => number(`pomodoro ${key}`, key, pomodoro[key], (value) => set(key, value))),
      ),
      row("Own sequence", "Like 25, 5, 50, 10", input("pomodoro sequence", "Sequence", pomodoro.sequence, (sequence) => set("sequence", sequence))),
      row(
        `Stopwatch, ${span(total(stopwatch))}`,
        stopwatch.laps.length ? stopwatch.laps.map(span).join(", ") : null,
        button("stopwatch toggle", stopwatch.since > 0 ? "Stop" : "Start", () => send("pad.stopwatch.toggle"), "strong"),
        button("stopwatch lap", "Lap", () => send("pad.stopwatch.lap")),
        button("stopwatch reset", "Reset", () => send("pad.stopwatch.reset")),
      ),
      Object.entries(meetings).map(([id, meeting]) =>
        row(
          `${meeting.name || "Meeting"}, ${span(total(meeting))} of ${meeting.minutes} min`,
          null,
          number(`meeting ${id}`, "Minutes", meeting.minutes, (minutes) => send("pad.meeting.set", { id, minutes })),
          button(`meeting ${id} toggle`, meeting.since > 0 ? "Pause" : "Start", () => send("pad.meeting.toggle", { id }), "strong"),
          button(`meeting ${id} reset`, "Reset", () => send("pad.meeting.reset", { id })),
        ),
      ),
    );
  }

  function dates({ dates }) {
    const day = (text) => Date.parse(text) / DAY;
    return group(
      "Days until",
      dates.map((date) =>
        h(
          "div",
          { class: "row" },
          h("div", { class: "words" }, input(`date ${date.id} name`, "Name", date.name, (name) => send("pad.date.save", { id: date.id, name }))),
          input(`date ${date.id} day`, "Day", new Date(date.day * DAY).toISOString().slice(0, 10), (text) => text && send("pad.date.save", { id: date.id, day: day(text) }), "date"),
          button(`date ${date.id} remove`, "Delete", () => send("pad.date.remove", { id: date.id }), "danger"),
        ),
      ),
      adder("date", [["name", "Name"], ["day", "Day", "date"]], (values) => send("pad.date.save", { name: values.name, day: day(values.day) || null })),
    );
  }

  function note(one) {
    const save = (fields) => send("pad.note.save", { id: one.id, ...fields });
    const item = (act, known, fields) => send(`pad.note.item.${act}`, { id: one.id, item: known, ...fields });
    return h(
      "section",
      { class: "group" },
      h(
        "div",
        { class: "actions" },
        input(`note ${one.id} name`, "Name", one.name, (name) => save({ name })),
        one.checklist ? h("label", null, toggle(`note ${one.id} daily`, "Untick every day", one.daily, (daily) => save({ daily })), " Untick every day") : null,
        one.checklist ? button(`note ${one.id} untick`, "Untick all", () => send("pad.note.untick", { id: one.id })) : null,
        button(`note ${one.id} remove`, "Delete", () => confirm(`Delete "${one.name}"?`) && send("pad.note.remove", { id: one.id }), "danger"),
      ),
      one.checklist
        ? h(
            "div",
            { class: "list" },
            one.items.map((known) =>
              h(
                "div",
                { class: "row" },
                h("input", { type: "checkbox", "data-key": `item ${known.id} done`, "aria-label": "Done", checked: known.done, onchange: (event) => item("set", known.id, { done: event.target.checked }) }),
                h("div", { class: "words" }, input(`item ${known.id} text`, "Item", known.text, (text) => item("set", known.id, { text }))),
                button(`item ${known.id} up`, "Up", () => item("move", known.id, { by: -1 }), "quiet"),
                button(`item ${known.id} down`, "Down", () => item("move", known.id, { by: 1 }), "quiet"),
                button(`item ${known.id} remove`, "Remove", () => item("remove", known.id), "quiet"),
              ),
            ),
            adder(`note ${one.id}`, [["text", "New item"]], ({ text }) => item("add", crypto.randomUUID(), { text })),
          )
        : h("textarea", { "data-key": `note ${one.id} text`, "aria-label": "Text", value: one.text, onchange: (event) => save({ text: event.target.value }) }),
    );
  }

  function notes({ notes, strata }) {
    return [
      h("h2", null, "Notes and checklists"),
      group(
        "Where they are kept",
        row(
          "Keep notes and habits in Strata too",
          strata.problem || (strata.connected ? null : "Add your Strata access token under Connections first"),
          toggle("strata", "Keep notes and habits in Strata too", strata.on, (on) => send("pad.strata", { on })),
        ),
      ),
      notes.map(note),
      h(
        "div",
        { class: "actions" },
        button("note new", "New note", () => send("pad.note.save", { name: "Note" })),
        button("list new", "New checklist", () => send("pad.note.save", { name: "List", checklist: true })),
      ),
    ];
  }

  function habits({ water, habits, counts }) {
    const set = (key, value) => send("pad.water.set", { [key]: value });
    return [
      group(
        "Water",
        row(
          `${water.today} of ${water.goal} ml today`,
          null,
          button("water glass", `Drink ${water.glass} ml`, () => send("pad.water.drink"), "strong"),
          button("water back", "Take back", () => send("pad.water.drink", { amount: -water.glass }), "quiet"),
        ),
        row("Daily goal", "ml", number("water goal", "Goal", water.goal, (value) => set("goal", value))),
        row("Glass", "ml", number("water glass size", "Glass", water.glass, (value) => set("glass", value))),
        row("Remind after", "Minutes without drinking, 0 for never", number("water remind", "Minutes", water.remind, (value) => set("remind", value))),
        row("Sound with the reminder", null, toggle("water sound", "Sound with the reminder", water.sound, (on) => set("sound", on))),
      ),
      group(
        "Habits",
        habits.map((habit) =>
          h(
            "div",
            { class: "row" },
            toggle(`habit ${habit.id} done`, "Done today", habit.done, (done) => send("pad.habit.check", { id: habit.id, done })),
            h("div", { class: "words" }, input(`habit ${habit.id} name`, "Name", habit.name, (name) => send("pad.habit.save", { id: habit.id, name })), h("p", null, `${habit.thisWeek} of ${habit.perWeek} this week, streak ${habit.streak}`)),
            number(`habit ${habit.id} per week`, "Days a week", habit.perWeek, (perWeek) => send("pad.habit.save", { id: habit.id, perWeek })),
            button(`habit ${habit.id} remove`, "Delete", () => confirm(`Delete "${habit.name}"?`) && send("pad.habit.remove", { id: habit.id }), "danger"),
          ),
        ),
        adder("habit", [["name", "New habit"]], ({ name }) => send("pad.habit.save", { name })),
      ),
      Object.keys(counts).length
        ? group(
            "Counters",
            Object.entries(counts).map(([id, count], at) =>
              row(
                `Counter ${at + 1}: ${count.n}`,
                "Starts again every day",
                toggle(`count ${id} daily`, "Starts again every day", count.daily, (daily) => send("pad.count.set", { id, daily })),
                button(`count ${id} less`, "-1", () => send("pad.count", { id, by: -1 })),
                button(`count ${id} more`, "+1", () => send("pad.count", { id, by: 1 }), "strong"),
                button(`count ${id} reset`, "Reset", () => send("pad.count.reset", { id }), "quiet"),
              ),
            ),
          )
        : null,
    ];
  }

  function prayers(known) {
    const set = (key, value) => send("pad.prayer", { [key]: value });
    return group(
      "Prayer times",
      row("Method", null, select("prayer method", "Method", known.method, known.methods, (value) => set("method", value))),
      row("Asr", null, select("prayer asr", "Asr", known.asr, [["standard", "Standard"], ["hanafi", "Hanafi"]], (value) => set("asr", value))),
      row("High latitudes", null, select("prayer high", "High latitudes", known.high, [["angle", "By the angle"], ["midnight", "Middle of the night"]], (value) => set("high", value))),
      row("Notice at each time", null, select("prayer notice", "Notice at each time", known.notice, [["off", "Off"], ["quiet", "Without sound"], ["sound", "With sound"]], (value) => set("notice", value))),
      row("Place", known.place ? `Now used: ${known.place}` : "Choose a weather place, or type one here", input("prayer place", "30.04, 31.24, Home", known.typed, (value) => set("place", value))),
      known.today.length ? row(known.today.map((time) => `${time.name} ${short(time.at)}`).join(", "), known.estimated ? "Estimated for this latitude" : null) : null,
    );
  }

  function draw() {
    if (!state) return;
    const off = (feature) => store.pc.features.some((known) => known.id === feature && !known.on);
    const kept = state.timers;
    redraw(
      element,
      h("header", null, h("h1", null, "Time and notes")),
      off("timers") ? null : [rings(kept), alarms(kept), timers(kept), clocks(kept), dates(kept)],
      off("notes") ? null : notes(state.notes),
      off("habits") ? null : habits(state.habits),
      off("prayer") ? null : prayers(state.prayers),
    );
  }

  refresh();
  const tick = setInterval(() => (element.isConnected ? refresh() : clearInterval(tick)), 2000);
  return { element, draw };
}
