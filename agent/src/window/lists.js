import { tr } from "/lang.js";
import { store, h, toggle, picker, pc } from "/app.js";

const run = (message) => pc({ do: "routine", message });
const words = (title, detail) => h("div", { class: "words" }, h("strong", null, title), detail ? h("p", null, detail) : null);
const group = (title, ...rows) => h("section", { class: "group" }, title ? h("h3", null, title) : null, h("div", { class: "list" }, rows));
const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
const remove = (key, name, message) => button(key, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name })) && run(message), "danger");

const typed = (tag, values, key, label) =>
  h(tag, { type: tag === "input" ? "text" : null, "data-key": key, "aria-label": label, placeholder: label, value: values[key] ?? "", oninput: (event) => (values[key] = event.target.value) });

const form = (values, message, ...fields) =>
  h(
    "form",
    {
      class: "entry",
      onsubmit: async (event) => {
        event.preventDefault();
        if (!(await run(message())).ok) return;
        for (const key of Object.keys(values)) delete values[key];
        for (const field of event.target.querySelectorAll("input, textarea")) field.value = field.defaultValue = "";
      },
    },
    fields,
    h("button", { type: "submit", "data-key": `add ${message().act}` }, tr("Save")),
  );

export function snippetsPanel(draw) {
  const values = {};
  return () =>
    group(
      tr("Snippets"),
      store.pc.snippets.map((one) =>
        h("div", { class: "row" }, words(one.name, one.text), button(`edit ${one.name}`, tr("Edit"), () => (Object.assign(values, { snippet: one.name, text: one.text }), draw())), remove(`remove ${one.name}`, one.name, { act: "clip.forget", name: one.name })),
      ),
      form(values, () => ({ act: "clip.save", name: values.snippet ?? "", text: values.text ?? "" }), typed("input", values, "snippet", tr("Name")), typed("textarea", values, "text", tr("Text that a tap copies or types"))),
    );
}

export function networkPanel() {
  const watched = {};
  const sleeping = {};
  return () => [
    group(
      tr("Addresses to watch"),
      store.pc.targets.map((one) => h("div", { class: "row" }, words(one), remove(`remove ${one}`, one, { act: "network.remove", target: one }))),
      form(watched, () => ({ act: "network.add", target: watched.target ?? "" }), typed("input", watched, "target", tr("Name, address or web page"))),
    ),
    group(
      tr("Devices to wake"),
      store.pc.wake.map((one) => h("div", { class: "row" }, words(one.name, one.mac), button(`wake ${one.mac}`, tr("Wake"), () => run({ act: "network.wake", mac: one.mac })), remove(`remove ${one.mac}`, one.name, { act: "network.forget", mac: one.mac }))),
      form(sleeping, () => ({ act: "network.save", name: sleeping.sleeper ?? "", mac: sleeping.mac ?? "" }), typed("input", sleeping, "sleeper", tr("Name")), typed("input", sleeping, "mac", tr("Address, 01:23:45:67:89:AB"))),
    ),
  ];
}

const warnings = [["0", tr("As each device is set")], ...[5, 10, 15, 20, 30, 50].map((level) => [String(level), `${level}%`])];

export function batteriesPanel(draw) {
  let known = [];
  const load = async () => {
    const reply = await run({ act: "batteries.list" });
    if (reply.ok) known = reply.v;
    draw();
  };
  const set = async (message) => {
    await run({ act: "batteries.set", ...message });
    await load();
  };
  load();
  return () =>
    group(
      tr("What this PC has seen"),
      known.map((one) =>
        h(
          "div",
          { class: "row" },
          words(one.name),
          h("input", { type: "text", "data-key": `label ${one.name}`, "aria-label": tr("Own name for {name}", { name: one.name }), placeholder: tr("Own name"), value: one.label ?? "", onchange: (event) => set({ name: one.name, label: event.target.value }) }),
          picker(`warn ${one.name}`, tr("Warn below"), warnings, String(one.warn ?? 0), (warn) => set({ name: one.name, warn: Number(warn) })),
          toggle(`shown ${one.name}`, tr("Show {name}", { name: one.name }), !one.hidden, (shown) => set({ name: one.name, hidden: !shown })),
        ),
      ),
      known.length ? null : h("p", { class: "empty" }, tr("No wireless device has reported its battery yet.")),
    );
}