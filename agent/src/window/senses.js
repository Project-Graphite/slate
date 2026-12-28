import { tr } from "/lang.js";
import { store, h, redraw, pc } from "/app.js";

const run = (message) => pc({ do: "routine", message });
const EVERY = 2000;
const filters = [
  ["all", tr("All"), () => true],
  ["on", tr("On"), (one) => one.on],
  ["plain", tr("No camera"), (one) => !one.needs.includes("camera")],
  ["ran", tr("Has run"), (one) => one.ran],
  ["stuck", tr("Has a problem"), (one) => one.blocked || one.ran?.failed],
];
const levels = [tr("Least sensitive"), tr("Less sensitive"), tr("Normal"), tr("More sensitive"), tr("Most sensitive")];

const span = (seconds) => {
  const minutes = Math.floor(seconds / 60);
  return minutes < 60 ? tr("{minutes} min", { minutes }) : tr("{hours} h {minutes} min", { hours: Math.floor(minutes / 60), minutes: minutes % 60 });
};
const clock = (at) => new Date(at).toLocaleTimeString();
const date = (day) => new Date(Math.floor(day / 10000), (Math.floor(day / 100) % 100) - 1, day % 100).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });

export function senses() {
  let state = null;
  let query = "";
  let filter = "all";
  const drawn = new Map();
  const [top, first, live, looks, list, more] = [0, 1, 2, 3, 4, 5].map(() => h("div", { class: "part" }));
  const element = h("div", { class: "sheet" }, top, first, live, looks, list, more);

  const mod = () => store.pc?.mods.find((one) => one.id === "senses");
  const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
  const words = (title, ...lines) => h("div", { class: "words" }, h("strong", null, title), lines);
  const group = (title, ...rows) => (rows.flat().some(Boolean) ? h("section", { class: "group" }, h("h3", null, title), h("div", { class: "list" }, rows)) : null);
  const titled = (id) => tr(state.sensors.find((sensor) => sensor.id === id)?.title ?? id);

  function part(where, known, make) {
    const now = JSON.stringify(known);
    if (drawn.get(where) === now) return;
    drawn.set(where, now);
    redraw(where, [make()]);
  }

  async function refresh() {
    if (!mod()?.on) return;
    const reply = await run({ act: "senses.state" });
    if (reply.ok) state = { ...reply.v, automations: reply.v.automations.filter((one) => one.on || !one.covered) };
    draw();
  }

  async function send(message) {
    await run(message);
    await refresh();
  }

  function leaving() {
    const { on, after, times, parts, blocked } = state.leaving;
    const set = (change) => send({ act: "senses.leaving", ...change });
    return group(
      tr("When you leave"),
      h(
        "div",
        { class: "row" },
        words(
          tr("Leaving"),
          h("p", null, tr("When the camera detects you’ve left and the PC is idle, a five-second countdown starts. Touch the device or use the keyboard or mouse to cancel. Displays, music and lights return when you do. Sign in to unlock the PC.")),
          blocked ? h("p", { class: "bad" }, tr(blocked)) : null,
        ),
        h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": "leaving", "aria-label": tr("Leaving"), checked: on, onchange: (event) => set({ on: event.target.checked }) }),
      ),
      h(
        "div",
        { class: "row" },
        words(tr("After I leave"), after === 10 ? h("p", null, tr("The front camera stays on while Slate is on screen.")) : null),
        h("div", { class: "segments", role: "group", "aria-label": tr("After I leave") }, times.map((time) => h("button", { type: "button", "data-key": `after ${time.value}`, "aria-pressed": String(time.value === after), onclick: () => set({ after: time.value }) }, tr(time.title)))),
      ),
      h("div", { class: "entry chips", role: "group", "aria-label": tr("What happens") }, parts.map((part) => h("button", { type: "button", "data-key": `part ${part.id}`, "aria-pressed": String(part.on), onclick: () => set({ part: part.id, does: !part.on }) }, tr(part.title)))),
      h("div", { class: "row" }, words(tr("Preview"), h("p", null, tr("The device counts down and previews the actions without running them."))), button("rehearse", tr("Preview now"), () => send({ act: "senses.rehearse" }))),
    );
  }

  function now() {
    const { here, gone, seated, states } = state.now;
    const place = here === null ? tr("PC idle. No camera active") : here ? tr("Seated for {time}", { time: span(seated) }) : tr("Away from the desk for {time}", { time: span(gone) });
    const watching = (device) => {
      const missing = Object.entries(device.missing).map(([sensor, why]) => `${titled(sensor)}: ${tr(why)}`);
      return h("div", { class: "row" }, h("span", { class: missing.length ? "dot warn" : device.watching.length ? "dot on" : "dot" }), words(device.name, h("p", null, device.watching.length ? tr("Watching: {sensors}", { sensors: device.watching.map(titled).join(", ") }) : tr("No sensor is in use")), missing.map((why) => h("p", { class: "bad" }, why))));
    };
    return group(tr("Right now"), h("div", { class: "row" }, words(place, states.length ? h("p", null, states.map((one) => tr(one)).join(", ")) : null)), state.devices.length ? state.devices.map(watching) : h("p", { class: "empty" }, tr("No device is connected. Open Slate on one.")));
  }

  function look() {
    return group(
      tr("Test sensors"),
      h("div", { class: "row" }, words(tr("Monitor sensors for five minutes"), h("p", null, tr("Select sensors, then knock on the desk or lift the device. Detected activity appears below, even with automations off.")))),
      h(
        "div",
        { class: "entry chips", role: "group", "aria-label": tr("Sensors to watch") },
        state.sensors.map((sensor) => {
          const on = state.looking.includes(sensor.id);
          return h("button", { type: "button", "data-key": `look ${sensor.id}`, "aria-pressed": String(on), onclick: () => send({ act: "senses.look", sensors: on ? state.looking.filter((id) => id !== sensor.id) : [...state.looking, sensor.id] }) }, tr(sensor.title));
        }),
      ),
      state.heard.slice(0, 12).map((one) => h("div", { class: "row" }, words(tr(one.title)), h("span", { class: "hint" }, clock(one.at)))),
    );
  }

  const setting = (one, { id, title, value, choices }) =>
    h(
      "label",
      null,
      tr(title),
      h("select", { "data-key": `set ${one.id} ${id}`, value, onchange: (event) => send({ act: "senses.set", id: one.id, setting: id, value: event.target.value }) }, choices.map((choice) => h("option", { value: choice.value }, tr(choice.title)))),
    );

  function row(one) {
    const last = one.ran && `${tr("Last ran {when}", { when: new Date(one.ran.at).toLocaleString() })}${one.ran.why ? `: ${tr(one.ran.why)}` : ""}`;
    return h(
      "div",
      { class: "row" },
      words(
        one.held ? tr("{name}, on now", { name: tr(one.name) }) : tr(one.name),
        h("p", null, tr(one.about)),
        h("p", null, [one.needs.length ? tr("Uses: {sensors}", { sensors: one.needs.map(titled).join(", ") }) : tr("Uses no sensor"), last].filter(Boolean).join(". ")),
        [one.blocked, one.ran?.failed].filter(Boolean).map((why) => h("p", { class: "bad" }, tr(why))),
        one.settings.length ? h("div", { class: "settings" }, one.settings.map((each) => setting(one, each))) : null,
      ),
      h("button", { type: "button", "data-key": `try ${one.id}`, "aria-label": tr("Try {name}", { name: tr(one.name) }), onclick: () => send({ act: "senses.try", id: one.id }) }, tr("Try")),
      h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": `on ${one.id}`, "aria-label": tr(one.name), checked: one.on, onchange: (event) => send({ act: "senses.enable", id: one.id, on: event.target.checked }) }),
    );
  }

  function automations() {
    const text = query.trim().toLowerCase();
    const matches = filters.find(([id]) => id === filter)[2];
    const shown = state.automations.filter((one) => matches(one) && [tr(one.name), tr(one.about), tr(one.group), ...one.needs.map(titled)].some((word) => word.toLowerCase().includes(text)));
    return [
      h(
        "div",
        { class: "find" },
        h("input", { type: "search", "data-key": "find sense", "aria-label": tr("Search automations"), placeholder: tr("Search automations"), value: query, oninput: (event) => ((query = event.target.value), draw()) }),
        h(
          "div",
          { class: "chips", role: "group", "aria-label": tr("Which automations to show") },
          filters.map(([id, title, test]) => h("button", { type: "button", "data-key": `filter ${id}`, "aria-pressed": String(filter === id), onclick: () => ((filter = id), draw()) }, `${title} ${state.automations.filter(test).length}`)),
        ),
      ),
      [...new Set(shown.map((one) => one.group))].map((name) => group(tr(name), shown.filter((one) => one.group === name).map(row))),
      shown.length ? null : h("p", { class: "hint" }, tr("No automation matches.")),
      state.leaving.on || state.automations.some((one) => one.on) ? h("div", { class: "actions" }, button("none", tr("Turn off all automations"), () => send({ act: "senses.none" }), "danger")) : null,
    ];
  }

  function rest() {
    return [
      group(
        tr("Sensor sensitivity"),
        state.sensors.map((sensor) =>
          h(
            "div",
            { class: "row" },
            words(tr(sensor.title)),
            h("select", { "data-key": `tune ${sensor.id}`, "aria-label": tr(sensor.title), value: String(sensor.tuned), onchange: (event) => send({ act: "senses.tune", sensor: sensor.id, value: Number(event.target.value) }) }, levels.map((level, at) => h("option", { value: String(at + 1) }, level))),
          ),
        ),
      ),
      state.record === null
        ? null
        : group(
            tr("Data to improve Senses"),
            h(
              "div",
              { class: "row" },
              words(
                tr("Record sensor data"),
                h("p", null, tr("While Slate is on screen, all sensors and the front camera run continuously. Slate saves only a 16 × 12 grid of camera brightness values and no audio. Slate logs sensor readings, PC activity, lock status, full-screen use, games, playback and volume.")),
                h("p", null, tr("Data stays on this PC in the “sensed” subfolder of Slate’s settings folder. At 2 GB, Slate deletes the oldest days first.")),
              ),
              h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": "record", "aria-label": tr("Record sensor data"), checked: state.record, onchange: (event) => send({ act: "senses.record", on: event.target.checked }) }),
            ),
            state.recorded ? h("div", { class: "row" }, words(tr("Data saved"), h("p", null, `${Math.ceil(state.recorded / 1e6)} MB`)), button("forget", tr("Delete"), () => confirm(tr("Delete all recorded sensor data?")) && send({ act: "senses.forget" }), "danger")) : null,
          ),
      group(tr("Time at the desk"), state.desk.map((day) => h("div", { class: "row" }, words(date(day.day), h("p", null, tr("{time}, breaks: {count}", { time: span(day.seconds), count: day.stands })))))),
    ];
  }

  function draw() {
    const one = mod();
    if (!one) return;
    part(top, one.on, () => [
      h("header", null, h("h1", null, tr("Senses")), h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": "senses on", "aria-label": tr("Senses"), checked: one.on, onchange: (event) => pc({ do: "mod", id: "senses", on: event.target.checked }).then(refresh) })),
      h(
        "p",
        { class: "hint" },
        one.on
          ? tr("Device sensors can trigger actions on the PC while Slate is on screen. All automations are off by default. “Try” runs the action immediately.")
          : tr("Senses is off and uses no sensors or cameras. Turn it on to choose automations."),
      ),
    ]);
    const known = one.on ? state : null;
    part(first, known && known.leaving, () => (known ? leaving() : []));
    part(live, known && [known.now, known.devices], () => (known ? now() : []));
    part(looks, known && [known.looking, known.heard], () => (known ? look() : []));
    part(list, known && [known.automations, known.leaving.on, query, filter], () => (known ? automations() : []));
    part(more, known && [known.sensors, known.desk, known.record, known.recorded], () => (known ? rest() : []));
  }

  setInterval(() => element.isConnected && refresh(), EVERY);
  return { element, draw, enter: refresh };
}
