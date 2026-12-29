import { tr } from "/lang.js";
import { store, h, pc, post, current } from "/app.js";

const APPS = "Apps and web pages";
const KEYS = "Keys and text";
const DEVICES = "This device";
const MOST = 60;

let offered = [];
let apps = [];
let adding = null;
let group = APPS;
let query = "";

export const megabytes = (bytes) => `${Math.floor(bytes / 1e6)} MB`;

export const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
export const select = (key, label, value, options, change) =>
  h("select", { "data-key": key, "aria-label": label, value, onchange: (event) => change(event.target.value) }, options.map(([id, name]) => h("option", { value: id }, name)));
export const input = (key, label, value, change, placeholder) =>
  h("input", { type: "text", "data-key": key, "aria-label": label, placeholder: placeholder ?? label, value: value ?? "", oninput: (event) => change(event.target.value) });

function pressed(event) {
  if (event.key === "Tab") return null;
  event.preventDefault();
  const known = { " ": "space", Escape: "esc", Pause: "pause", Insert: "insert", Enter: "enter" };
  const key = /^F\d+$/.test(event.key) ? event.key.toLowerCase() : /^(Key|Digit)/.test(event.code) ? event.code.at(-1).toLowerCase() : event.code === "Backquote" ? "`" : known[event.key];
  if (!key) return null;
  const held = [["ctrlKey", "ctrl"], ["altKey", "alt"], ["shiftKey", "shift"], ["metaKey", "win"]].filter(([name]) => event[name]).map(([, name]) => name);
  event.target.blur();
  return [...held, key].join("+");
}

const shown = (keys) => keys.split("+").map((key) => key[0].toUpperCase() + key.slice(1)).join(" + ");

export const shortcut = (key, label, value, save) => [
  h("input", {
    type: "text",
    readonly: true,
    "data-key": key,
    "aria-label": label,
    placeholder: tr("Click, then press keys"),
    value: value ? shown(value) : "",
    onkeydown: (event) => {
      const keys = pressed(event);
      if (keys) save(keys);
    },
  }),
  value ? button(`${key} off`, tr("Remove"), () => save(""), "quiet") : null,
];

export async function readOffered() {
  const [actions, listed] = await Promise.all([pc({ do: "routine", message: { act: "rules.actions" } }), post("/pc", { do: "apps" })]);
  if (actions.ok) offered = actions.v;
  if (listed.ok) apps = listed.v;
}

export function startAdding(path) {
  adding = path;
  group = APPS;
  query = "";
}

const titled = { page: tr("Go to a page"), message: tr("Show a message"), dim: tr("Dim"), sound: tr("Play a sound"), key: tr("Press a key"), notify: tr("Notify on the PC"), run: tr("Run") };
const run = (label, does) => ({ kind: "run", label, run: does });

function everything() {
  const page = current()?.desk?.pages?.[0];
  const one = (where, name, step) => ({ group: where, name, step });
  const fixed = [
    one(APPS, tr("Open web pages"), run(tr("Open web pages"), { act: "link", url: "" })),
    one(APPS, tr("Open a folder"), run(tr("Open a folder"), { act: "folder", path: "" })),
    one(KEYS, tr("Press keys"), run(tr("Press keys"), { act: "keys", keys: "" })),
    one(KEYS, tr("Type text"), run(tr("Type text"), { act: "input.text", text: "" })),
    one(DEVICES, tr("Go to a page"), { kind: "page", page: page?.id ?? "", label: page?.name }),
    one(DEVICES, tr("Show a message"), { kind: "message", text: "" }),
    one(DEVICES, tr("Show a message on the PC"), { kind: "notify", text: "" }),
    one(DEVICES, tr("Play a sound"), { kind: "sound" }),
    one(DEVICES, tr("Dim devices"), { kind: "dim" }),
    one(DEVICES, tr("Listen for a voice command"), run(tr("Listen for a voice command"), { act: "voice.listen" })),
  ];
  return [
    ...fixed.filter((known) => known.group !== DEVICES),
    ...apps.map((app) => one(APPS, app.name, run(tr("Open {name}", { name: app.name }), { act: "open", app: app.id }))),
    ...offered.filter((known) => known.group !== DEVICES),
    ...fixed.filter((known) => known.group === DEVICES),
    ...offered.filter((known) => known.group === DEVICES),
  ];
}

function chooser(path, add, refresh) {
  const all = everything();
  const groups = [...new Set(all.map((one) => one.group))];
  const wanted = query.trim().toLowerCase();
  const found = all.filter((one) => (wanted ? `${tr(one.name)} ${tr(one.group)}`.toLowerCase().includes(wanted) : one.group === group));
  const shown = found.slice(0, MOST);
  return h(
    "div",
    { class: "editor chooser" },
    h("input", { type: "search", "data-key": `${path} find`, "aria-label": tr("Search apps and actions"), placeholder: tr("Search apps and actions"), value: query, oninput: (event) => ((query = event.target.value), refresh()) }),
    h(
      "div",
      { class: "chips", role: "group", "aria-label": tr("Kind of action") },
      groups.map((name) => h("button", { type: "button", "data-key": `${path} in ${name}`, "aria-pressed": String(!wanted && group === name), onclick: () => ((group = name), (query = ""), refresh()) }, tr(name))),
    ),
    h(
      "div",
      { class: "offers", "data-scroll": `${path} offers` },
      groups
        .filter((name) => shown.some((one) => one.group === name))
        .map((name) => [
          wanted ? h("h3", null, tr(name)) : null,
          h("div", { class: "chips" }, shown.filter((one) => one.group === name).map((one, at) => button(`${path} take ${name} ${at}`, tr(one.name), () => add(one.step)))),
        ]),
      found.length > shown.length ? h("p", { class: "hint" }, tr("{count} more. Search for one by name.", { count: found.length - shown.length })) : null,
      found.length ? null : h("p", { class: "hint" }, tr("Nothing matches.")),
    ),
    h("div", { class: "actions" }, button(`${path} done`, tr("Done adding"), () => ((adding = null), refresh()))),
  );
}

export function steps(list, path, change) {
  const pages = current()?.desk?.pages ?? [];
  const devices = store.pc.rules?.devices ?? [];
  const on = (step, key, own) => {
    const options = [["", tr("Every device")], ...own, ...devices.map((device) => [device.id, device.name])];
    if (step.device && options.every(([id]) => id !== step.device)) options.push([step.device, tr("Unpaired device")]);
    return select(`${key} device`, tr("Where"), step.device ?? "", options, (id) => (step.device = id));
  };
  const text = (key, label, holder, part, placeholder) => input(`${key} ${part}`, label, holder[part], (typed) => (holder[part] = typed), placeholder);
  const lines = (key, label, holder, part, placeholder) => h("textarea", { "data-key": `${key} ${part}`, "aria-label": label, placeholder, rows: "3", value: holder[part], oninput: (event) => (holder[part] = event.target.value) });
  const detail = (step, at) => {
    const key = `${path} ${at}`;
    const voiced = path === "voice";
    if (step.kind === "page")
      return [
        select(`${key} page`, tr("Page"), step.page, [...(step.page && pages.some((page) => page.id === step.page) ? [] : [[step.page, step.label ?? tr("Choose a page")]]), ...pages.map((page) => [page.id, page.name])], (id) => {
          step.page = id;
          step.label = pages.find((page) => page.id === id)?.name;
        }),
        on(step, key, []),
      ];
    if (step.kind === "message") return [text(key, voiced ? tr("Message") : tr("Message, use {detail} for the reason"), step, "text"), select(`${key} level`, tr("Volume"), step.level ?? "", [["quiet", tr("Quiet")], ["", tr("Normal")], ["urgent", tr("Urgent")]], (level) => (step.level = level)), on(step, key, [])];
    if (step.kind === "notify") return text(key, voiced ? tr("Message") : tr("Message, use {detail} for the reason"), step, "text");
    if (step.kind === "sound") return on(step, key, [["pc", tr("This PC")]]);
    if (step.kind === "dim" || step.kind === "key") return on(step, key, []);
    if (step.run?.act === "keys") return text(key, tr("Keys"), step.run, "keys", "ctrl+shift+m");
    if (step.run?.act === "link") return lines(key, tr("Web pages, one on each line"), step.run, "url", tr("One address on each line. They all open together."));
    if (step.run?.act === "folder") return text(key, tr("Folder"), step.run, "path", "C:\\Projects");
    if (step.run?.act === "input.text") return lines(key, tr("Text"), step.run, "text", tr("Text to type in the active app"));
    if (["audio.volume", "monitor.brightness"].includes(step.run?.act))
      return input(`${key} value`, tr("Percent"), step.run.value, (typed) => (step.run.value = typed.trim() === "" || Number.isNaN(Number(typed)) ? typed : Number(typed)), voiced ? tr("50, or {number}") : "50");
    if (step.run?.act === "callout.send") return text(key, tr("Leave blank to send the reason"), step.run, "text");
    return null;
  };
  return h(
    "div",
    { class: "list" },
    list.map((step, at) => h("div", { class: "entry" }, h("strong", null, step.kind === "run" ? tr(step.label) : titled[step.kind]), detail(step, at), button(`${path} drop ${at}`, tr("Remove"), () => change(list.filter((_, index) => index !== at)), "quiet"))),
    adding === path
      ? chooser(path, (step) => change([...list, structuredClone(step)]), () => change(list))
      : h("div", { class: "entry" }, button(`${path} add`, tr("Add an action"), () => (startAdding(path), change(list)))),
  );
}
