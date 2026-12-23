import { store, h, glyph, redraw, pc, current } from "/app.js";
import { serviceForms, approvalsPanel, calendarPanel, discordPanel, placePanel, sensorsPanel, usbPanel } from "/pc.js";
import { scriptsPanel, widgetsPanel } from "/web.js";

const filters = [
  ["all", "All", () => true],
  ["on", "On", (one) => one.on],
  ["off", "Off", (one) => !one.on],
  ["setup", "Needs setting up", (one) => one.state === "setup" || one.state === "trouble"],
];

const dots = { ready: "dot on", trouble: "dot bad", setup: "dot warn", off: "dot" };

const elsewhere = (title, about, hash) => () => () =>
  h("div", { class: "list" }, h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), h("p", null, about)), h("button", { type: "button", "data-key": `go ${hash}`, onclick: () => (location.hash = hash) }, "Open")));

const extras = {
  weather: placePanel,
  calendar: calendarPanel,
  discord: discordPanel,
  readings: sensorsPanel,
  usb: usbPanel,
  approvals: approvalsPanel,
  webhooks: scriptsPanel,
  pages: widgetsPanel,
  commands: elsewhere("Commands", "The programs and scripts a key can run.", "commands"),
  rules: elsewhere("Routines", "Rules, what starts them and what they do.", "routines"),
  timers: elsewhere("Time and notes", "Timers, alarms and what is ringing.", "time"),
  notes: elsewhere("Time and notes", "Notes and checklists, and where they are kept.", "time"),
  habits: elsewhere("Time and notes", "Habits, water and counters.", "time"),
  prayer: elsewhere("Time and notes", "How prayer times are worked out.", "time"),
  screentime: elsewhere("Routines", "Switch computer time on and choose what it leaves out.", "routines"),
};

const addressed = () => location.hash.split("/")[1] ?? null;

function provided(one) {
  const desk = current()?.desk ?? store.desks.find((known) => known.desk)?.desk;
  const mine = (uses) => uses?.some((used) => one.topics.includes(used) || one.actions.includes(used));
  const listed = (entries, label) => [...new Set(entries.filter((entry) => mine(entry.uses)).map(label))];
  const lines = [
    ["Widgets", listed(desk?.kinds ?? [], (kind) => kind.title)],
    ["Keys", listed(desk?.catalogue ?? [], (ready) => ready.label)],
    ["Values for rules", one.rules],
  ].filter(([, names]) => names.length);
  return [
    lines.map(([title, names]) => h("div", { class: "field" }, h("span", null, title), h("p", null, names.join(", ")))),
    !desk && (one.topics.length || one.actions.length) ? h("p", { class: "hint" }, "Connect a device to see the widgets and keys it adds.") : null,
  ];
}

export function mods() {
  let query = "";
  let filter = "all";
  let open = null;
  let panel = null;
  let services = null;
  let wanted = addressed();
  let checking = false;
  const element = h("div", { class: "sheet" });

  function show(id) {
    open = id;
    const one = store.pc.mods.find((known) => known.id === id);
    services = one?.services.length ? serviceForms(one.services) : null;
    panel = null;
  }

  function choose(id) {
    history.replaceState(null, "", id ? `#mods/${id}` : "#mods");
    wanted = null;
    show(id);
    draw();
  }

  async function check(id) {
    checking = id;
    draw();
    await pc({ do: "mods.check", id });
    checking = false;
    draw();
  }

  function details(one) {
    if (one.on && extras[one.id]) panel ||= extras[one.id](draw);
    return h(
      "div",
      { class: "opened", id: `mod-${one.id}` },
      one.on
        ? h("div", { class: "actions" }, h("button", { type: "button", "data-key": `check ${one.id}`, disabled: checking === one.id, onclick: () => check(one.id) }, checking === one.id ? "Checking" : "Check"))
        : h("p", { class: "hint" }, "Switched off. Nothing of it runs on the PC or on your devices. What you set here is kept."),
      one.on && panel ? panel() : null,
      one.link && one.state !== "ready"
        ? h("div", { class: "actions" }, h("button", { type: "button", "data-key": `get ${one.id}`, onclick: () => pc({ do: "mods.get", id: one.id }) }, `Get ${one.name}`))
        : null,
      services ? services(draw) : null,
      provided(one),
    );
  }

  function line(one) {
    const expanded = open === one.id;
    return h(
      "div",
      { class: expanded ? "mod open" : "mod" },
      h(
        "div",
        { class: "row" },
        h(
          "button",
          { type: "button", class: "name", "data-key": `open ${one.id}`, "aria-expanded": String(expanded), "aria-controls": expanded ? `mod-${one.id}` : null, onclick: () => choose(expanded ? null : one.id) },
          glyph(one.icon),
          h("span", { class: "words" }, h("strong", null, one.name), h("span", null, one.about)),
          h("span", { class: `state ${one.state}` }, h("span", { class: dots[one.state] }), h("span", null, one.words)),
        ),
        h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": `mod ${one.id}`, "aria-label": one.name, checked: one.on, onchange: (event) => pc({ do: "mod", id: one.id, on: event.target.checked }) }),
      ),
      expanded ? details(one) : null,
    );
  }

  function draw() {
    if (!store.pc) return;
    const all = store.pc.mods;
    const jump = wanted && all.some((one) => one.id === wanted) ? wanted : null;
    if (jump) {
      wanted = null;
      show(jump);
    }
    if (open && !panel && !services) show(open);
    const text = query.trim().toLowerCase();
    const matches = filters.find(([id]) => id === filter)[2];
    const shown = all.filter((one) => one.id === open || (matches(one) && [one.name, one.about, one.group, one.words].some((words) => words.toLowerCase().includes(text))));
    redraw(
      element,
      h("header", null, h("h1", null, "Mods")),
      h(
        "div",
        { class: "find" },
        h("input", { type: "search", "data-key": "find mod", "aria-label": "Search mods", placeholder: "Search mods", value: query, oninput: (event) => ((query = event.target.value), (open = null), draw()) }),
        h(
          "div",
          { class: "chips", role: "group", "aria-label": "Which mods to show" },
          filters.map(([id, title, test]) => h("button", { type: "button", "data-key": `filter ${id}`, "aria-pressed": String(filter === id), onclick: () => ((filter = id), (open = null), draw()) }, `${title} ${all.filter(test).length}`)),
        ),
      ),
      [...new Set(shown.map((one) => one.group))].map((name) => h("section", { class: "group" }, h("h3", null, name), h("div", { class: "list" }, shown.filter((one) => one.group === name).map(line)))),
      shown.length ? null : h("p", { class: "hint" }, "No mod matches."),
    );
    if (jump) element.querySelector(`[data-key="open ${jump}"]`)?.scrollIntoView({ block: "start" });
  }

  return {
    element,
    draw,
    route() {
      wanted = addressed();
      draw();
    },
    enter: () => pc({ do: "mods.check" }),
  };
}
