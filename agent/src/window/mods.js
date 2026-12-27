import { tr } from "/lang.js";
import { store, h, glyph, redraw, toggle, pc, current } from "/app.js";
import { serviceForms, calendarPanel, discordPanel, extraScreenPanel, placePanel, sensorsPanel, usbPanel } from "/pc.js";
import { batteriesPanel, networkPanel, snippetsPanel } from "/lists.js";
import { soundsPanel } from "/sounds.js";
import { button, megabytes } from "/steps.js";

const filters = [
  ["all", tr("All"), () => true],
  ["on", tr("On"), (one) => one.on],
  ["off", tr("Off"), (one) => !one.on],
  ["setup", tr("Needs setting up"), (one) => one.state === "setup" || one.state === "trouble"],
];

const dots = { ready: "dot on", trouble: "dot bad", setup: "dot warn", absent: "dot", off: "dot" };

const elsewhere = (title, about, hash) => () => () =>
  h("div", { class: "list" }, h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), h("p", null, about)), h("button", { type: "button", "data-key": `go ${hash}`, onclick: () => (location.hash = hash) }, tr("Open"))));

const extras = {
  weather: placePanel,
  calendar: calendarPanel,
  discord: discordPanel,
  clipboard: snippetsPanel,
  network: networkPanel,
  batteries: batteriesPanel,
  players: soundsPanel,
  readings: sensorsPanel,
  extrascreen: extraScreenPanel,
  usb: usbPanel,
  commands: elsewhere(tr("Commands"), tr("The programs and scripts a key can run."), "commands"),
  rules: elsewhere(tr("Routines"), tr("Rules, what starts them and what they do."), "routines"),
  senses: elsewhere(tr("Senses"), tr("Every automation, with a switch and a try button."), "senses"),
  voice: elsewhere(tr("Voice commands"), tr("What you can say, and what it does."), "voice"),
  profiles: elsewhere(tr("Layouts"), tr("Pictures of your windows and screens, to keep and to bring back."), "layouts"),
  timers: elsewhere(tr("Time and notes"), tr("Timers, alarms and what is ringing."), "time"),
  notes: elsewhere(tr("Time and notes"), tr("Notes and checklists."), "time"),
  prayer: elsewhere(tr("Time and notes"), tr("How prayer times are worked out."), "time"),
};

const addressed = () => location.hash.split("/")[1] ?? null;

function provided(one) {
  const desk = current()?.desk ?? store.desks.find((known) => known.desk)?.desk;
  const mine = (uses) => uses?.some((used) => one.topics.includes(used) || one.actions.includes(used));
  const listed = (entries, label) => [...new Set(entries.filter((entry) => mine(entry.uses)).map(label))];
  const lines = [
    [tr("Widgets"), listed(desk?.kinds ?? [], (kind) => tr(kind.title))],
    [tr("Keys"), listed(desk?.catalogue ?? [], (ready) => tr(ready.label))],
    [tr("Values for rules"), one.rules.map((name) => tr(name))],
  ].filter(([, names]) => names.length);
  return [
    lines.map(([title, names]) => h("div", { class: "field" }, h("span", null, title), h("p", null, names.join(", ")))),
    !desk && (one.topics.length || one.actions.length) ? h("p", { class: "hint" }, tr("Connect a device to see the widgets and keys it adds.")) : null,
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

  function get(offer) {
    const { getting } = store.pc.shelf;
    return getting?.id === offer.id
      ? h("progress", { max: offer.size, value: getting.done, "aria-label": tr("Download {name}", { name: tr(offer.name) }) })
      : button(`shelf ${offer.id}`, `${offer.here ? tr("Update") : tr("Get")} · ${megabytes(offer.size)}`, () => pc({ do: "shelf.get", id: offer.id }), "strong");
  }

  function added(one) {
    const offer = store.pc.shelf.offers.find((known) => known.id === one.id && known.here !== known.version);
    return h("div", { class: "actions" }, offer ? get(offer) : null, button(`shelf remove ${one.id}`, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name: tr(one.name) })) && pc({ do: "shelf.remove", id: one.id }), "danger"));
  }

  function shelf(matching) {
    const { offers, trouble } = store.pc.shelf;
    const open = offers.filter((one) => !one.here && matching(one));
    if (!open.length && !trouble) return null;
    return h(
      "section",
      { class: "group" },
      h("h3", null, tr("More mods")),
      trouble ? h("p", { class: "hint" }, tr(trouble)) : null,
      open.length ? h("div", { class: "list" }, open.map((one) => h("div", { class: "row" }, glyph(one.icon), h("div", { class: "words" }, h("strong", null, tr(one.name)), h("p", null, tr(one.about))), get(one)))) : null,
    );
  }

  function found(offered) {
    const accept = async (one) => (await pc({ do: "mod", id: one.id, on: true })).ok && choose(one.id);
    return offered.length
      ? h(
          "section",
          { class: "group" },
          h("h3", null, tr("Found by Slate")),
          h(
            "div",
            { class: "list" },
            offered.map((one) =>
              h(
                "div",
                { class: "row" },
                glyph(one.icon),
                h("div", { class: "words" }, h("strong", null, tr(one.name)), h("p", null, tr(one.offered))),
                button(`later ${one.id}`, tr("Not now"), () => pc({ do: "mods.later", id: one.id }), "quiet"),
                button(`accept ${one.id}`, tr("Switch on"), () => accept(one), "strong"),
              ),
            ),
          ),
        )
      : null;
  }

  function details(one) {
    if (one.on && extras[one.id]) panel ||= extras[one.id](draw);
    return h(
      "div",
      { class: "opened", id: `mod-${one.id}` },
      one.reads ? h("p", { class: "hint" }, tr(one.reads)) : null,
      one.on
        ? h("div", { class: "actions" }, h("button", { type: "button", "data-key": `check ${one.id}`, disabled: checking === one.id, onclick: () => check(one.id) }, checking === one.id ? tr("Checking") : tr("Check")))
        : h("p", { class: "hint" }, tr("Switched off. Nothing of it runs on the PC or on your devices. What you set here is kept.")),
      one.on && panel ? panel() : null,
      one.link && one.state !== "ready"
        ? h("div", { class: "actions" }, h("button", { type: "button", "data-key": `get ${one.id}`, onclick: () => pc({ do: "mods.get", id: one.id }) }, tr("Get {name}", { name: tr(one.name) })))
        : null,
      services ? services(draw) : null,
      provided(one),
      one.added ? added(one) : null,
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
          h("span", { class: "words" }, h("strong", null, tr(one.name)), h("span", null, tr(one.about))),
          h("span", { class: `state ${one.state}` }, h("span", { class: dots[one.state] }), h("span", null, tr(one.words))),
        ),
        toggle(`mod ${one.id}`, tr(one.name), one.on, (on) => pc({ do: "mod", id: one.id, on })),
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
    const named = (...words) => words.some((one) => tr(one).toLowerCase().includes(text));
    const asked = (one) => matches(one) && named(one.name, one.about, one.group, one.words);
    const offered = all.filter((one) => one.offered && one.id !== open && asked(one));
    const shown = all.filter((one) => one.id === open || (asked(one) && !offered.includes(one)));
    const more = filter === "all" ? shelf((one) => named(one.name, one.about)) : null;
    redraw(
      element,
      h("header", null, h("h1", null, tr("Mods"))),
      h(
        "div",
        { class: "find" },
        h("input", { type: "search", "data-key": "find mod", "aria-label": tr("Search mods"), placeholder: tr("Search mods"), value: query, oninput: (event) => ((query = event.target.value), draw()) }),
        h(
          "div",
          { class: "chips", role: "group", "aria-label": tr("Which mods to show") },
          filters.map(([id, title, test]) => h("button", { type: "button", "data-key": `filter ${id}`, "aria-pressed": String(filter === id), onclick: () => ((filter = id), draw()) }, `${title} ${all.filter(test).length}`)),
        ),
      ),
      found(offered),
      [...new Set(shown.map((one) => one.group))].map((name) => h("section", { class: "group" }, h("h3", null, tr(name)), h("div", { class: "list" }, shown.filter((one) => one.group === name).map(line)))),
      more,
      shown.length || offered.length || more ? null : h("p", { class: "hint" }, tr("No mod matches.")),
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
    enter: () => Promise.all([pc({ do: "mods.check" }), pc({ do: "shelf.look" })]),
  };
}
