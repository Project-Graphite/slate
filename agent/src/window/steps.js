import { tr } from "/lang.js";
import { store, h, pc, current } from "/app.js";

let choices = [];
let offered = null;

export const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
export const select = (key, label, value, options, change) =>
  h("select", { "data-key": key, "aria-label": label, value, onchange: (event) => change(event.target.value) }, options.map(([id, name]) => h("option", { value: id }, name)));
export const input = (key, label, value, change, placeholder) =>
  h("input", { type: "text", "data-key": key, "aria-label": label, placeholder: placeholder ?? label, value: value ?? "", oninput: (event) => change(event.target.value) });

export async function readChoices() {
  const listed = await pc({ do: "routine", message: { act: "routine.choices" } });
  if (listed.ok) choices = listed.v.filter((choice) => choice.act !== "routine.range");
}

export async function readOffered() {
  if (offered) return;
  offered = [];
  const reply = await pc({ do: "routine", message: { act: "rules.actions" } });
  if (reply.ok) offered = reply.v;
}

const titled = { page: tr("Turn to a page"), message: tr("Show a message"), dim: tr("Dim"), sound: tr("Play a sound"), key: tr("Press a key"), notify: tr("Notify on the PC"), run: tr("Run") };

function actions() {
  return [
    ...choices.map((choice) => {
      const label = choice.act === "command" ? choice.label : tr(choice.label);
      return { name: `${tr(choice.group)}: ${label}`, label, run: { ...choice.with, act: choice.act } };
    }),
    ...(offered ?? []).map(({ act, with: given }) => {
      const name = `${act.replace(".", " ")}${given?.name ? `: ${given.name}` : ""}`;
      return { name, label: name, run: { ...given, act } };
    }),
  ];
}

export function steps(list, path, change) {
  const pages = current()?.desk?.pages ?? [];
  const devices = store.pc.rules?.devices ?? [];
  const more = actions();
  const fixed = {
    page: [tr("Turn a device to a page"), { kind: "page", page: pages[0]?.id ?? "", label: pages[0]?.name }],
    message: [tr("Show a message on devices"), { kind: "message", text: "" }],
    notify: [tr("Show a message in Windows"), { kind: "notify", text: "" }],
    sound: [tr("Play a sound"), { kind: "sound" }],
    dim: [tr("Dim devices"), { kind: "dim" }],
    keys: [tr("Press keys on the PC"), { kind: "run", label: tr("Press keys"), run: { act: "keys", keys: "" } }],
    link: [tr("Open a link on the PC"), { kind: "run", label: tr("Open a link"), run: { act: "link", url: "" } }],
    set: [tr("Set a value for devices to show"), { kind: "run", label: tr("Set a value"), run: { act: "pushed.set", key: "", value: "" } }],
    lock: [tr("Lock the PC"), { kind: "run", label: tr("Lock the PC"), run: { act: "system", what: "lock" } }],
    voice: [tr("Listen for a voice command"), { kind: "run", label: tr("Listen for a voice command"), run: { act: "voice.listen" } }],
  };
  const add = (id) => {
    const made = fixed[id]?.[1] ?? (more[Number(id)] && { kind: "run", label: more[Number(id)].label, run: more[Number(id)].run });
    if (made) change([...list, structuredClone(made)]);
  };
  const on = (step, key, own) => {
    const options = [["", tr("Every device")], ...own, ...devices.map((device) => [device.id, device.name])];
    if (step.device && options.every(([id]) => id !== step.device)) options.push([step.device, tr("A device that is not paired")]);
    return select(`${key} device`, tr("Where"), step.device ?? "", options, (id) => (step.device = id));
  };
  const text = (key, label, holder, part, placeholder) => input(`${key} ${part}`, label, holder[part], (typed) => (holder[part] = typed), placeholder);
  const detail = (step, at) => {
    const key = `${path} ${at}`;
    if (step.kind === "page")
      return [
        select(`${key} page`, tr("Page"), step.page, [...(step.page && pages.some((page) => page.id === step.page) ? [] : [[step.page, step.label ?? tr("Choose a page")]]), ...pages.map((page) => [page.id, page.name])], (id) => {
          step.page = id;
          step.label = pages.find((page) => page.id === id)?.name;
        }),
        on(step, key, []),
      ];
    if (step.kind === "message") return [text(key, path === "voice" ? tr("Message") : tr("Message, {detail} says why"), step, "text"), select(`${key} level`, tr("How loud"), step.level ?? "", [["quiet", tr("Quiet")], ["", tr("Normal")], ["urgent", tr("Urgent")]], (level) => (step.level = level)), on(step, key, [])];
    if (step.kind === "notify") return text(key, path === "voice" ? tr("Message") : tr("Message, {detail} says why"), step, "text");
    if (step.kind === "sound") return on(step, key, [["pc", tr("This PC")]]);
    if (step.kind === "dim" || step.kind === "key") return on(step, key, []);
    if (step.run?.act === "keys") return text(key, tr("Keys"), step.run, "keys", "ctrl+shift+m");
    if (step.run?.act === "link") return text(key, tr("Address"), step.run, "url", "https://");
    if (step.run?.act === "pushed.set") return [text(key, tr("Name of the value"), step.run, "key"), text(key, tr("Value"), step.run, "value")];
    if (step.run?.act === "callout.send") return text(key, tr("What to send, empty sends the reason"), step.run, "text");
    return null;
  };
  return h(
    "div",
    { class: "list" },
    list.map((step, at) => h("div", { class: "entry" }, h("strong", null, step.kind === "run" ? step.label : titled[step.kind]), detail(step, at), button(`${path} drop ${at}`, tr("Remove"), () => change(list.filter((_, index) => index !== at)), "quiet"))),
    select(`${path} add`, tr("Add an action"), "", [["", tr("Add an action")], ...Object.entries(fixed).map(([id, [name]]) => [id, name]), ...more.map((one, at) => [String(at), one.name])], add),
  );
}
