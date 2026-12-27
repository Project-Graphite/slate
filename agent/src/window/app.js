import { tr } from "/lang.js";
import { board } from "/board.js";
import { layouts } from "/layouts.js";
import { routines } from "/routines.js";
import { senses } from "/senses.js";
import { voice } from "/voice.js";
import { mods } from "/mods.js";
import { pad } from "/pad.js";
import { tabletSettings, tablets, actions, commands, thisPc } from "/pc.js";

export const store = { pc: null, desks: [], common: {}, device: null, chosen: false, picture: {} };

export const TYPED = "input:not([type=checkbox], [type=file]), textarea";

const SVG = "http://www.w3.org/2000/svg";

export function h(tag, props, ...children) {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(props ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (key.startsWith("on")) element[key] = value;
    else if (key === "value" || key === "checked" || key === "disabled") element[key] = value;
    else element.setAttribute(key, value === true ? "" : value);
  }
  element.append(...children.flat(Infinity).filter((child) => child !== null && child !== undefined && child !== false));
  if (props && "value" in props) element.value = element.defaultValue = props.value ?? "";
  return element;
}

const drawn = (tag, values, ...inside) => {
  const element = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(values)) element.setAttribute(key, value);
  element.append(...inside);
  return element;
};

function layer(text) {
  const [, mark, d] = text.match(/^[*@^]?([+=~]?)(.*)$/);
  return drawn("path", { d, ...(mark && { fill: "currentColor", "fill-rule": "evenodd", "fill-opacity": mark === "+" ? 1 : 0.28 }), ...(mark === "~" && { stroke: "none" }) });
}

export function glyph(path) {
  const icon = path ?? "M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10z";
  const struck = icon.startsWith("/");
  const parts = icon.slice(struck ? 1 : 0).split("|").map(layer);
  return drawn("svg", { viewBox: "0 0 24 24", class: "glyph", "aria-hidden": "true" }, ...(struck ? [drawn("g", { "clip-path": "url(#beside-the-stroke)" }, ...parts), layer("M4 4l16 16")] : parts));
}

export function redraw(container, ...children) {
  const active = container.contains(document.activeElement) ? document.activeElement : null;
  const typing = active?.matches(TYPED);
  if (typing && !active.oninput && active.value !== active.defaultValue) {
    active.onblur = () => setTimeout(render, 200);
    return;
  }
  const key = active?.dataset.key;
  const keyed = () => [...container.querySelectorAll("[data-key]")];
  const at = keyed().indexOf(active);
  const scrolled = [...container.querySelectorAll("[data-scroll]")].map((element) => [element.dataset.scroll, element.scrollTop]);
  container.replaceChildren(...children.flat(Infinity).filter(Boolean));
  for (const [name, top] of scrolled) {
    const element = container.querySelector(`[data-scroll="${name}"]`);
    if (element) element.scrollTop = top;
  }
  if (!key) return;
  const same = container.querySelector(`[data-key="${CSS.escape(key)}"]`);
  const next = same ?? keyed()[Math.min(at, keyed().length - 1)];
  next?.focus({ preventScroll: true });
  if (!typing || !same) return;
  if (active.oninput && same.value) same.value = active.value;
  if (active.selectionStart !== null) same.setSelectionRange(active.selectionStart, active.selectionEnd);
}

export const arrow = (key, label, up, act, disabled) =>
  h("button", { type: "button", "data-key": key, class: "quiet icon", title: label, "aria-label": label, disabled, onclick: act }, glyph(up ? "M12 19V5M6 11l6-6 6 6" : "M12 5v14M6 13l6 6 6-6"));

export function field(label, control) {
  return h("label", { class: "field" }, h("span", null, label), control);
}

export const toggle = (key, label, on, change) =>
  h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": key, "aria-label": label, checked: on, onchange: (event) => change(event.target.checked) });

const OPPOSITES = { On: "Off", Show: "Hide", Shown: "Hidden", Yes: "No" };

export function picker(key, label, choices, value, change) {
  const on = choices.length === 2 && choices.find(([, said]) => choices.some(([, other]) => other === OPPOSITES[said]));
  if (on) return toggle(key, label, value === on[0], (chosen) => change(choices.find((one) => (one === on) === chosen)[0]));
  return h("select", { "data-key": key, "aria-label": label, value, onchange: (event) => change(event.target.value) }, choices.map(([id, said]) => h("option", { value: id }, tr(said))));
}

const toastBox = document.querySelector(".toast");
let fading;

export function toast(text, bad) {
  if (!text) return;
  toastBox.textContent = tr(text);
  toastBox.className = bad ? "toast shown bad" : "toast shown";
  clearTimeout(fading);
  fading = setTimeout(() => toastBox.classList.remove("shown"), bad ? 6000 : 3000);
}

export async function post(path, body) {
  let reply;
  try {
    const response = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    reply = await response.json();
  } catch {
    reply = { ok: false, error: tr("Slate did not answer. Open the window again from the tray") };
  }
  if (!reply.ok) {
    toast(reply.error, true);
    render();
  }
  return reply;
}

export async function pc(body) {
  const reply = await post("/pc", body);
  if (reply.ok && typeof reply.v === "string") toast(reply.v);
  return reply;
}

export const edit = (op) => post("/desk", { device: store.device, op });

export function current() {
  return store.desks.find((desk) => desk.id === store.device) ?? null;
}

export function devicePicker() {
  return store.desks.map((one) =>
    h("button", { type: "button", class: "quiet", "data-key": `device ${one.id}`, "aria-pressed": String(store.device === one.id), onclick: () => ((store.device = one.id), (store.chosen = true), render()) }, one.name),
  );
}

const working = new Set();

export function slow(key, label, doing, act, kind) {
  return h(
    "button",
    {
      type: "button",
      "data-key": key,
      class: kind,
      disabled: working.has(key),
      onclick: async () => {
        working.add(key);
        render();
        await act();
        working.delete(key);
        render();
      },
    },
    working.has(key) ? doing : label,
  );
}

export function failure(why, again) {
  return h("div", { class: "notice" }, h("span", null, tr(why)), " ", h("button", { type: "button", "data-key": "try again", onclick: again }, tr("Try again")));
}

const sections = [
  [tr("Board"), "M5 4h4a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM15 4h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM15 12h4a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zM5 16h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z", [["board", tr("Board"), board]]],
  [tr("Devices"), "M5 3h14a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11 18h2", [["tablet", tr("Settings"), tabletSettings], ["tablets", tr("Pairing and cable"), tablets]]],
  [tr("Mods"), "M8 6h8a4 4 0 0 1 0 8H8a4 4 0 0 1 0-8zM8 8.5v3M10 18h4", [["mods", tr("Mods"), mods]]],
  [tr("Automations"), "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z", [["senses", tr("Senses"), senses], ["voice", tr("Voice"), voice], ["routines", tr("Routines"), routines], ["layouts", tr("Layouts"), layouts], ["commands", tr("Commands"), commands]]],
  [tr("Time and notes"), "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2", [["time", tr("Time and notes"), pad]]],
  [tr("This PC"), "M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM9 21h6M12 17v4", [["pc", "Slate", thisPc], ["actions", tr("Notifications"), actions]]],
];

const rail = document.querySelector(".rail");
const main = document.querySelector("main");
const curtain = document.querySelector(".curtain");
const tabs = h("div", { class: "tabs", role: "tablist" });
const views = {};
const opened = {};
let view;
let shown;

const named = () => location.hash.slice(1).split("/")[0];

function section() {
  return sections.find(([, , parts]) => parts.some(([id]) => id === named())) ?? sections[0];
}

function part() {
  const [, , parts] = section();
  return parts.find(([id]) => id === named()) ?? parts[0];
}

function drawRail() {
  const live = store.desks.filter((desk) => desk.live);
  redraw(
    rail,
    h("div", { class: "brand" }, "Slate"),
    sections.map(([title, icon, parts]) =>
      h("button", { "data-key": title, title, "aria-current": title === section()[0] ? "page" : null, onclick: () => (location.hash = opened[title] ?? parts[0][0]) }, glyph(icon), h("span", null, title)),
    ),
    h("div", { class: "foot" }, h("span", { class: live.length ? "dot on" : "dot" }), h("span", { dir: "auto" }, live.length ? live.map((desk) => desk.name).join(", ") : tr("No device connected"))),
  );
}

export function render() {
  drawRail();
  const [id, , make] = part();
  if (shown !== id) {
    const [title, , parts] = section();
    shown = opened[title] = id;
    view = views[id] ||= make();
    tabs.hidden = parts.length === 1;
    redraw(tabs, parts.map(([one, name]) => h("button", { type: "button", role: "tab", "data-key": `tab ${one}`, "aria-selected": String(one === id), onclick: () => (location.hash = one) }, name)));
    if (tabs.isConnected) tabs.nextElementSibling.replaceWith(view.element);
    else main.replaceChildren(tabs, view.element);
    main.scrollTop = 0;
    view.enter?.();
  }
  if (store.pc) view.draw();
}
const watched = () => pc({ do: "screen.watch", on: !document.hidden && part()[0] === "board" });

window.onhashchange = () => {
  render();
  view.route?.();
  watched();
};

document.onvisibilitychange = watched;

document.onkeydown = (event) => {
  if (event.key === "Escape") [...main.querySelectorAll('[data-key$="cancel"], [data-key="close"]')].at(-1)?.click();
  else view?.keys?.(event);
};

document.addEventListener(
  "change",
  (event) => {
    if (event.target.matches(TYPED)) event.target.defaultValue = event.target.value;
  },
  true,
);

curtain.querySelector("h1").textContent = tr("This window is closed");
curtain.querySelector("p").textContent = tr("Slate stopped serving it. Open it again from the tray icon.");

const events = new EventSource("/events");
let lost;

events.onopen = () => {
  clearTimeout(lost);
  lost = undefined;
  curtain.hidden = true;
  watched();
};
events.onerror = () => {
  lost ??= setTimeout(() => (curtain.hidden = false), 3000);
};
events.addEventListener("pc", (event) => {
  const before = store.pc;
  store.pc = JSON.parse(event.data);
  const { wanted, tablets } = store.pc;
  if (wanted && (before ? before.wanted?.at !== wanted.at : !location.hash)) location.hash = `mods/${wanted.id}`;
  else if (!before && !location.hash && !tablets.length) location.hash = "tablets";
  render();
});
events.addEventListener("catalogue", (event) => {
  store.common = JSON.parse(event.data);
  for (const { desk } of store.desks) if (desk) Object.assign(desk, store.common);
  render();
});
events.addEventListener("desk", (event) => {
  store.desks = JSON.parse(event.data).map((one) => (one.name === undefined ? store.desks.find((known) => known.id === one.id) : one));
  for (const { desk } of store.desks) if (desk) Object.assign(desk, store.common);
  if (!current()) store.chosen = false;
  if (!store.chosen && !current()?.live) store.device = (store.desks.find((desk) => desk.live) ?? current() ?? store.desks.find((desk) => desk.desk) ?? store.desks[0])?.id ?? null;
  render();
});
events.addEventListener("shown", (event) => {
  const pages = JSON.parse(event.data);
  for (const { id, desk } of store.desks) if (desk) desk.shown = pages[id] ?? desk.shown;
  if (shown === "board") render();
});
events.addEventListener("picture", (event) => {
  const { device, jpeg } = JSON.parse(event.data);
  store.picture[device] = `data:image/jpeg;base64,${jpeg}`;
  view?.picture?.();
});

drawRail();
