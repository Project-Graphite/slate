import { tr } from "/lang.js";
import { store, h, redraw, field, arrow, toggle, pc } from "/app.js";

const DAY = 86400000;
const WEEKDAYS = [["MONDAY", tr("Mon")], ["TUESDAY", tr("Tue")], ["WEDNESDAY", tr("Wed")], ["THURSDAY", tr("Thu")], ["FRIDAY", tr("Fri")], ["SATURDAY", tr("Sat")], ["SUNDAY", tr("Sun")]];

const two = (value) => String(value).padStart(2, "0");
const clock = (seconds) => `${seconds >= 3600 ? `${Math.floor(seconds / 3600)}:` : ""}${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
const left = (millis) => clock(Math.ceil(millis / 1000));
const passed = (millis) => clock(Math.floor(millis / 1000));
const moment = (at) => new Date(at).toLocaleString(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" });
const short = (at) => new Date(at).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

export function pad() {
  let state = null;
  let drawn;
  let ticking;
  const drafts = {};
  const element = h("div", { class: "sheet" });

  async function load() {
    const reply = await pc({ do: "pad", message: { act: "pad.state" } });
    if (reply.ok) state = reply.v;
  }

  async function refresh() {
    await load();
    const typing = element.contains(document.activeElement) && document.activeElement.matches("input:not([type=checkbox]), textarea, select");
    if (!typing && JSON.stringify(state) !== drawn) draw();
  }

  async function send(act, fields) {
    const reply = await pc({ do: "pad", message: { act, ...fields } });
    await load();
    draw();
    return reply.ok;
  }

  function tick() {
    for (const one of element.querySelectorAll("[data-until]")) one.textContent = left(Math.max(0, one.dataset.until - Date.now()));
    for (const one of element.querySelectorAll("[data-from]")) one.textContent = passed(Date.now() - one.dataset.from);
  }

  const group = (title, ...rows) => h("section", { class: "group" }, h("h3", null, title), h("div", { class: "list" }, rows));
  const row = (title, detail, ...controls) => h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), detail ? h("p", null, detail) : null), controls);
  const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
  const select = (key, label, value, options, change) =>
    h("select", { "data-key": key, "aria-label": label, value, onchange: (event) => change(event.target.value) }, options.map(([id, name]) => h("option", { value: id }, name)));
  const input = (key, label, value, change, type) =>
    h("input", { type: type ?? "text", "data-key": key, "aria-label": label, placeholder: label, title: label, value: value ?? "", onchange: (event) => change(event.target.value) });
  const number = (key, label, value, change) => input(key, label, value, (text) => text.trim() && change(Number(text)), "number");
  const remove = (name, act, id) => confirm(tr('Delete "{name}"?', { name })) && send(act, { id });

  function adder(key, controls, submit) {
    return h(
      "form",
      {
        class: "row",
        onsubmit: async (event) => {
          event.preventDefault();
          if (!(await submit(Object.fromEntries(new FormData(event.target))))) return;
          for (const [name] of controls) delete drafts[`${key} ${name}`];
          draw();
        },
      },
      controls.map(([name, label, type]) =>
        h("input", {
          type: type ?? "text",
          name,
          "data-key": `${key} ${name}`,
          "aria-label": label,
          placeholder: label,
          title: label,
          required: type === "time" || type === "date",
          value: drafts[`${key} ${name}`] ?? "",
          oninput: (event) => (drafts[`${key} ${name}`] = event.target.value),
        }),
      ),
      h("button", { type: "submit", "data-key": `${key} add` }, tr("Add")),
    );
  }

  function rings({ ringing, missed }) {
    return [
      ringing.length
        ? group(
            tr("Ringing now"),
            ringing.map((ring) =>
              row(
                ring.title,
                tr(ring.text),
                button(`stop ${ring.id}`, tr("Stop"), () => send("pad.ring.stop", { id: ring.id }), "strong"),
                ring.from === "alarm" ? button(`snooze ${ring.id}`, tr("Snooze"), () => send("pad.ring.snooze", { id: ring.id })) : null,
                ring.from === "timer" ? button(`again ${ring.id}`, tr("Start again"), () => send("pad.ring.again", { id: ring.id })) : null,
              ),
            ),
          )
        : null,
      missed.length
        ? group(
            tr("Missed"),
            missed.map((ring) => row(ring.title, `${moment(ring.at)}. ${tr(ring.text)}`, button(`clear ${ring.id}`, tr("Clear"), () => send("pad.ring.stop", { id: ring.id }), "quiet"))),
          )
        : null,
    ];
  }

  function alarms({ alarms, wake, wakeProblem }) {
    const save = (alarm, fields) => send("pad.alarm.save", { id: alarm.id, ...fields });
    return group(
      tr("Alarms"),
      alarms.map((alarm) =>
        h(
          "div",
          { class: "row" },
          h("input", {
            type: "time",
            "data-key": `alarm ${alarm.id} time`,
            "aria-label": tr("Time"),
            value: `${two(alarm.hour)}:${two(alarm.minute)}`,
            onchange: (event) => {
              const [hour, minute] = event.target.value.split(":").map(Number);
              if (event.target.value) save(alarm, { hour, minute });
            },
          }),
          h(
            "div",
            { class: "words" },
            input(`alarm ${alarm.id} name`, tr("Name"), alarm.name, (name) => save(alarm, { name })),
            h(
              "div",
              { class: "chips" },
              WEEKDAYS.map(([day, label]) => {
                const on = alarm.days.includes(day);
                return h("button", { type: "button", "data-key": `alarm ${alarm.id} ${day}`, class: on ? "strong" : "quiet", "aria-pressed": String(on), onclick: () => save(alarm, { days: on ? alarm.days.filter((other) => other !== day) : [...alarm.days, day] }) }, label);
              }),
            ),
          ),
          toggle(`alarm ${alarm.id} on`, tr("On"), alarm.at > 0, (on) => send("pad.alarm.on", { id: alarm.id, on })),
          button(`alarm ${alarm.id} remove`, tr("Delete"), () => remove(alarm.name || `${two(alarm.hour)}:${two(alarm.minute)}`, "pad.alarm.remove", alarm.id), "danger"),
        ),
      ),
      adder("alarm", [["time", tr("Time"), "time"], ["name", tr("Name")]], ({ time, name }) => {
        const [hour, minute] = time.split(":").map(Number);
        return send("pad.alarm.save", { hour, minute, name });
      }),
      row(tr("Wake this PC for alarms"), tr(wakeProblem), toggle("wake", tr("Wake this PC for alarms"), wake, (on) => send("pad.alarm.wake", { on }))),
    );
  }

  function timers({ timers }) {
    return group(
      tr("Timers"),
      timers.map((timer) => {
        const running = timer.endsAt > 0;
        return h(
          "div",
          { class: "row" },
          h("div", { class: "words" }, input(`timer ${timer.id} name`, tr("Name"), timer.name, (name) => send("pad.timer.save", { id: timer.id, name }))),
          h("strong", { "data-until": running ? timer.endsAt : null }, left(running ? Math.max(0, timer.endsAt - Date.now()) : timer.left || timer.millis)),
          number(`timer ${timer.id} minutes`, tr("Minutes"), timer.millis / 60000, (minutes) => send("pad.timer.save", { id: timer.id, millis: Math.round(minutes * 60000) })),
          button(`timer ${timer.id} run`, running ? tr("Pause") : tr("Start"), () => send(running ? "pad.timer.pause" : "pad.timer.start", { id: timer.id }), "strong"),
          button(`timer ${timer.id} reset`, tr("Reset"), () => send("pad.timer.reset", { id: timer.id })),
          button(`timer ${timer.id} remove`, tr("Delete"), () => remove(timer.name || left(timer.millis), "pad.timer.remove", timer.id), "danger"),
        );
      }),
      adder("timer", [["name", tr("Name")], ["minutes", tr("Minutes"), "number"]], ({ name, minutes }) =>
        send("pad.timer.save", { name, millis: Math.round(Number(minutes || 25) * 60000) }),
      ),
    );
  }

  function clocks({ pomodoro, stopwatch, meetings }) {
    const running = pomodoro.endsAt > 0;
    const total = (watch) => watch.before + (watch.since > 0 ? Date.now() - watch.since : 0);
    const set = (key, value) => send("pad.pomodoro.set", { [key]: value });
    return group(
      tr("Pomodoro, stopwatch and meetings"),
      row(
        [tr(pomodoro.title), ", ", h("span", { "data-until": running ? pomodoro.endsAt : null }, left(running ? Math.max(0, pomodoro.endsAt - Date.now()) : pomodoro.left || pomodoro.length))],
        null,
        button("pomodoro toggle", running ? tr("Pause") : tr("Start"), () => send("pad.pomodoro.toggle"), "strong"),
        button("pomodoro skip", tr("Skip"), () => send("pad.pomodoro.skip")),
        button("pomodoro reset", tr("Reset"), () => send("pad.pomodoro.reset")),
      ),
      row(
        tr("Focus and breaks"),
        tr("Minutes, then how many rounds"),
        [["work", tr("Focus")], ["pause", tr("Short break")], ["rest", tr("Long break")], ["rounds", tr("Rounds")]].map(([key, label]) =>
          field(label, number(`pomodoro ${key}`, label, pomodoro[key], (value) => set(key, value))),
        ),
      ),
      row(tr("Own sequence"), tr("Like 25, 5, 50, 10"), input("pomodoro sequence", tr("Sequence"), pomodoro.sequence, (sequence) => set("sequence", sequence))),
      row(
        [tr("Stopwatch"), ", ", h("span", { "data-from": stopwatch.since > 0 ? stopwatch.since - stopwatch.before : null }, passed(total(stopwatch)))],
        stopwatch.laps.length ? stopwatch.laps.map(passed).join(", ") : null,
        button("stopwatch toggle", stopwatch.since > 0 ? tr("Stop") : tr("Start"), () => send("pad.stopwatch.toggle"), "strong"),
        button("stopwatch lap", tr("Lap"), () => send("pad.stopwatch.lap")),
        button("stopwatch reset", tr("Reset"), () => send("pad.stopwatch.reset")),
      ),
      Object.entries(meetings).map(([id, meeting]) =>
        row(
          [
            meeting.name || tr("Meeting"),
            ", ",
            h("span", { "data-from": meeting.since > 0 ? meeting.since - meeting.before : null }, passed(total(meeting))),
            " / ",
            tr("{minutes} min", { minutes: meeting.minutes }),
          ],
          null,
          number(`meeting ${id}`, tr("Minutes"), meeting.minutes, (minutes) => send("pad.meeting.set", { id, minutes })),
          button(`meeting ${id} toggle`, meeting.since > 0 ? tr("Pause") : tr("Start"), () => send("pad.meeting.toggle", { id }), "strong"),
          button(`meeting ${id} reset`, tr("Reset"), () => send("pad.meeting.reset", { id })),
        ),
      ),
    );
  }

  function dates({ dates }) {
    const day = (text) => Date.parse(text) / DAY;
    return group(
      tr("Days until"),
      dates.map((date) =>
        h(
          "div",
          { class: "row" },
          h("div", { class: "words" }, input(`date ${date.id} name`, tr("Name"), date.name, (name) => send("pad.date.save", { id: date.id, name }))),
          input(`date ${date.id} day`, tr("Day"), new Date(date.day * DAY).toISOString().slice(0, 10), (text) => text && send("pad.date.save", { id: date.id, day: day(text) }), "date"),
          button(`date ${date.id} remove`, tr("Delete"), () => remove(date.name || tr("Days until"), "pad.date.remove", date.id), "danger"),
        ),
      ),
      adder("date", [["name", tr("Name")], ["day", tr("Day"), "date"]], (values) => send("pad.date.save", { name: values.name, day: day(values.day) || null })),
    );
  }

  function note(one, synced) {
    const save = (fields) => send("pad.note.save", { id: one.id, ...fields });
    const item = (act, known, fields) => send(`pad.note.item.${act}`, { id: one.id, item: known, ...fields });
    return h(
      "section",
      { class: "group" },
      h(
        "div",
        { class: "actions" },
        input(`note ${one.id} name`, tr("Name"), one.name, (name) => save({ name })),
        one.checklist ? h("label", null, toggle(`note ${one.id} daily`, tr("Untick every day"), one.daily, (daily) => save({ daily })), " ", tr("Untick every day")) : null,
        one.checklist ? button(`note ${one.id} untick`, tr("Untick all"), () => send("pad.note.untick", { id: one.id })) : null,
        button(`note ${one.id} remove`, tr("Delete"), () => remove(one.name, "pad.note.remove", one.id), "danger"),
      ),
      one.checklist
        ? h(
            "div",
            { class: "list" },
            one.items.map((known) =>
              h(
                "div",
                { class: "row" },
                h("input", { type: "checkbox", "data-key": `item ${known.id} done`, "aria-label": tr("Done"), checked: known.done, onchange: (event) => item("set", known.id, { done: event.target.checked }) }),
                h("div", { class: "words" }, input(`item ${known.id} text`, tr("Item"), known.text, (text) => item("set", known.id, { text }))),
                arrow(`item ${known.id} up`, tr("Move up"), true, () => item("move", known.id, { by: -1 })),
                arrow(`item ${known.id} down`, tr("Move down"), false, () => item("move", known.id, { by: 1 })),
                button(`item ${known.id} remove`, tr("Remove"), () => item("remove", known.id), "quiet"),
              ),
            ),
            adder(`note ${one.id}`, [["text", tr("New item")]], ({ text }) => item("add", crypto.randomUUID(), { text })),
          )
        : h("textarea", { "data-key": `note ${one.id} text`, "aria-label": tr("Text"), value: one.text, onchange: (event) => save({ text: event.target.value }) }),
      !one.checklist && synced ? h("p", null, tr("Editing a Strata note here saves it as plain text, without its formatting.")) : null,
    );
  }

  async function start(fields) {
    const had = new Set(state.notes.notes.map((one) => one.id));
    if (!(await send("pad.note.save", fields))) return;
    element.querySelector(`[data-key="note ${state.notes.notes.find((one) => !had.has(one.id)).id} name"]`).select();
  }

  function notes({ notes, strata }) {
    return h(
      "section",
      { class: "group notes" },
      h("h3", null, tr("Notes and checklists")),
      strata && h(
        "div",
        { class: "list" },
        row(
          tr("Keep notes and habits in Strata too"),
          strata.problem ? tr(strata.problem) : strata.connected ? null : tr("Add your Strata access token under Mods first"),
          toggle("strata", tr("Keep notes and habits in Strata too"), strata.on, (on) => send("pad.strata", { on })),
        ),
      ),
      notes.map((one) => note(one, strata?.on)),
      h(
        "div",
        { class: "actions" },
        button("note new", tr("New note"), () => start({ name: tr("Note") })),
        button("list new", tr("New checklist"), () => start({ name: tr("List"), checklist: true })),
      ),
    );
  }

  function habits({ water, habits, counts }) {
    const set = (key, value) => send("pad.water.set", { [key]: value });
    return [
      group(
        tr("Water"),
        row(
          tr("{today} of {goal} ml today", { today: water.today, goal: water.goal }),
          null,
          button("water glass", tr("Drink {glass} ml", { glass: water.glass }), () => send("pad.water.drink"), "strong"),
          button("water back", tr("Take back"), () => send("pad.water.drink", { amount: -water.glass }), "quiet"),
        ),
        row(tr("Daily goal"), "ml", number("water goal", tr("Goal"), water.goal, (value) => set("goal", value))),
        row(tr("Glass"), "ml", number("water glass size", tr("Glass"), water.glass, (value) => set("glass", value))),
        row(tr("Remind after"), tr("Minutes without drinking, 0 for never"), number("water remind", tr("Minutes"), water.remind, (value) => set("remind", value))),
        row(tr("Sound with the reminder"), null, toggle("water sound", tr("Sound with the reminder"), water.sound, (on) => set("sound", on))),
      ),
      group(
        tr("Habits"),
        habits.map((habit) =>
          h(
            "div",
            { class: "row" },
            toggle(`habit ${habit.id} done`, tr("Done today"), habit.done, (done) => send("pad.habit.check", { id: habit.id, done })),
            h("div", { class: "words" }, input(`habit ${habit.id} name`, tr("Name"), habit.name, (name) => send("pad.habit.save", { id: habit.id, name })), h("p", null, tr("{done} of {wanted} this week, streak {streak}", { done: habit.thisWeek, wanted: habit.perWeek, streak: habit.streak }))),
            number(`habit ${habit.id} per week`, tr("Days a week"), habit.perWeek, (perWeek) => send("pad.habit.save", { id: habit.id, perWeek })),
            button(`habit ${habit.id} remove`, tr("Delete"), () => remove(habit.name, "pad.habit.remove", habit.id), "danger"),
          ),
        ),
        adder("habit", [["name", tr("New habit")]], ({ name }) => send("pad.habit.save", { name })),
      ),
      Object.keys(counts).length
        ? group(
            tr("Counters"),
            Object.entries(counts).map(([id, count], at) =>
              row(
                tr("Counter {number}: {count}", { number: at + 1, count: count.n }),
                tr("Starts again every day"),
                toggle(`count ${id} daily`, tr("Starts again every day"), count.daily, (daily) => send("pad.count.set", { id, daily })),
                button(`count ${id} less`, "-1", () => send("pad.count", { id, by: -1 })),
                button(`count ${id} more`, "+1", () => send("pad.count", { id, by: 1 }), "strong"),
                button(`count ${id} reset`, tr("Reset"), () => send("pad.count.reset", { id }), "quiet"),
              ),
            ),
          )
        : null,
    ];
  }

  function prayers(known) {
    const set = (key, value) => send("pad.prayer", { [key]: value });
    return group(
      tr("Prayer times"),
      row(tr("Method"), null, select("prayer method", tr("Method"), known.method, known.methods.map(([id, name]) => [id, tr(name)]), (value) => set("method", value))),
      row(tr("Asr"), null, select("prayer asr", tr("Asr"), known.asr, [["standard", tr("Standard")], ["hanafi", tr("Hanafi")]], (value) => set("asr", value))),
      row(tr("High latitudes"), null, select("prayer high", tr("High latitudes"), known.high, [["angle", tr("By the angle")], ["midnight", tr("Middle of the night")]], (value) => set("high", value))),
      row(tr("Notice at each time"), null, select("prayer notice", tr("Notice at each time"), known.notice, [["off", tr("Off")], ["quiet", tr("Without sound")], ["sound", tr("With sound")]], (value) => set("notice", value))),
      row(tr("Place"), known.place ? tr("Now used: {place}", { place: known.place }) : tr("Choose a weather place, or type one here"), input("prayer place", tr("30.04, 31.24, Home"), known.typed, (value) => set("place", value))),
      known.today.length ? row(known.today.map((time) => `${tr(time.name)} ${short(time.at)}`).join(", "), known.estimated ? tr("Estimated for this latitude") : null) : null,
    );
  }

  function draw() {
    if (!state) return;
    drawn = JSON.stringify(state);
    const off = (feature) => store.pc.mods.some((known) => known.id === feature && !known.on);
    const kept = state.timers;
    redraw(
      element,
      h("header", null, h("h1", null, tr("Time and notes"))),
      off("timers") ? null : [rings(kept), alarms(kept), timers(kept), clocks(kept), dates(kept)],
      off("notes") ? null : notes(state.notes),
      off("habits") ? null : habits(state.habits),
      off("prayer") ? null : prayers(state.prayers),
    );
  }

  function enter() {
    let beats = 0;
    refresh();
    clearInterval(ticking);
    ticking = setInterval(() => {
      if (!element.isConnected) return clearInterval(ticking);
      tick();
      if (++beats % 4 === 0) refresh();
    }, 500);
  }

  return { element, draw, enter };
}
