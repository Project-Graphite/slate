import { board } from "/board.js";
import { routines } from "/routines.js";
import { pad } from "/pad.js";
import { scripts } from "/web.js";
import { tabletSettings, tablets, features, connections, approvals, actions, commands, thisPc } from "/pc.js";

export const store = { pc: null, desks: [], device: null, picture: {} };

const SVG = "http://www.w3.org/2000/svg";

const rightToLeft = ["ar", "fa"];
let words = {};

export const tr = (text) => (typeof text === "string" ? (words[text] ?? text) : text);

async function speak() {
  const locale = new Intl.Locale(navigator.language).maximize();
  const code =
    locale.language === "zh" && locale.script === "Hant" ? "zh-Hant" : locale.language === "pt" && locale.region === "BR" ? "pt-BR" : locale.language;
  if (code === "en") return;
  const response = await fetch(`/lang/${code}.json`);
  if (!response.ok) return;
  words = await response.json();
  document.documentElement.lang = code;
  document.documentElement.dir = rightToLeft.includes(code) ? "rtl" : "ltr";
}

export function h(tag, props, ...children) {
  const element = document.createElement(tag);
  for (const [key, value] of Object.entries(props ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (key.startsWith("on")) element[key] = value;
    else if (key === "value" || key === "checked" || key === "disabled") element[key] = value;
    else element.setAttribute(key, value === true ? "" : ["title", "aria-label", "placeholder"].includes(key) ? tr(value) : value);
  }
  element.append(...children.flat(Infinity).filter((child) => child !== null && child !== undefined && child !== false).map(tr));
  if (props && "value" in props) element.value = props.value;
  return element;
}

export function glyph(path) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "glyph");
  svg.setAttribute("aria-hidden", "true");
  const line = document.createElementNS(SVG, "path");
  line.setAttribute("d", path ?? "M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10z");
  svg.append(line);
  return svg;
}

export function redraw(container, ...children) {
  const active = container.contains(document.activeElement) ? document.activeElement : null;
  const key = active?.dataset.key;
  const typing = active?.matches("input:not([type=checkbox]), textarea");
  const kept = typing ? [active.value, active.selectionStart, active.selectionEnd, active.value !== active.defaultValue] : null;
  const scrolled = [...container.querySelectorAll("[data-scroll]")].map((element) => [element.dataset.scroll, element.scrollTop]);
  container.replaceChildren(...children.flat(Infinity).filter(Boolean));
  for (const [name, top] of scrolled) {
    const element = container.querySelector(`[data-scroll="${name}"]`);
    if (element) element.scrollTop = top;
  }
  if (!key) return;
  const next = container.querySelector(`[data-key="${CSS.escape(key)}"]`);
  if (!next) return;
  next.focus({ preventScroll: true });
  if (kept && kept[3]) {
    next.value = kept[0];
    next.setSelectionRange(kept[1], kept[2]);
  }
}

export function field(label, control) {
  return h("label", { class: "field" }, h("span", null, label), control);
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

async function post(path, body) {
  let reply;
  try {
    const response = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    reply = await response.json();
  } catch {
    reply = { ok: false, error: "Slate did not answer. Open the window again from the tray" };
  }
  if (!reply.ok) toast(reply.error, true);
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

const sections = [
  ["board", "Board", "M5 4h4a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM15 4h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM15 12h4a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1zM5 16h4a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z", board],
  ["tablet", "Device settings", "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4", tabletSettings],
  ["tablets", "Devices", "M5 3h14a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11 18h2", tablets],
  ["features", "Features", "M8 6h8a4 4 0 0 1 0 8H8a4 4 0 0 1 0-8zM8 8.5v3M10 18h4", features],
  ["connections", "Connections", "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1", connections],
  ["scripts", "Scripts", "M9 8l-4 4 4 4M15 8l4 4-4 4", scripts],
  ["approvals", "Approvals", "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6zM9 12l2 2 4-4", approvals],
  ["actions", "Action results", "M6 16v-5a6 6 0 0 1 12 0v5l2 2H4zM10 20.5a2 2 0 0 0 4 0", actions],
  ["commands", "Commands", "M4 6h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1zM7 10l3 2-3 2M12.5 15h4", commands],
  ["routines", "Routines", "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7", routines],
  ["time", "Time and notes", "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2", pad],
  ["pc", "This PC", "M4 5h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM9 21h6M12 17v4", thisPc],
];

const rail = document.querySelector(".rail");
const main = document.querySelector("main");
let view;
let shown;

function section() {
  return sections.find(([id]) => id === location.hash.slice(1)) ?? sections[0];
}

function drawRail() {
  const live = store.desks.filter((desk) => desk.live);
  redraw(
    rail,
    h("div", { class: "brand" }, "Slate"),
    sections.map(([id, title, icon]) =>
      h("button", { "data-key": id, title, "aria-current": id === section()[0] ? "page" : null, onclick: () => (location.hash = id) }, glyph(icon), h("span", null, title)),
    ),
    h("div", { class: "foot" }, h("span", { class: live.length ? "dot on" : "dot" }), h("span", null, live.length ? live.map((desk) => desk.name).join(", ") : "No device connected")),
  );
}

export function render() {
  drawRail();
  if (shown !== section()[0]) {
    shown = section()[0];
    view = section()[3]();
    main.replaceChildren(view.element);
    main.scrollTop = 0;
  }
  if (store.pc) view.draw();
}

window.onhashchange = render;

await speak();
const events = new EventSource("/events");
const curtain = document.querySelector(".curtain");
let lost;

events.onopen = () => {
  clearTimeout(lost);
  curtain.hidden = true;
};
events.onerror = () => {
  clearTimeout(lost);
  lost = setTimeout(() => (curtain.hidden = false), 3000);
};
events.addEventListener("pc", (event) => {
  store.pc = JSON.parse(event.data);
  render();
});
events.addEventListener("desk", (event) => {
  store.desks = JSON.parse(event.data);
  if (!store.desks.some((desk) => desk.id === store.device && desk.live)) {
    store.device = (store.desks.find((desk) => desk.live) ?? current() ?? store.desks.find((desk) => desk.desk) ?? store.desks[0])?.id ?? null;
  }
  render();
});
events.addEventListener("picture", (event) => {
  const { device, jpeg } = JSON.parse(event.data);
  store.picture[device] = `data:image/jpeg;base64,${jpeg}`;
  view?.picture?.();
});

drawRail();
