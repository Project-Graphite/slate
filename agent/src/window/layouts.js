import { tr } from "/lang.js";
import { h, redraw, pc } from "/app.js";
import { button } from "/steps.js";

const MOVES = 700;
const STRENGTHS = [tr("Saves power"), tr("Balanced"), tr("Fast"), tr("Fastest")];

const run = (message) => pc({ do: "routine", message });

function ground(areas) {
  const left = Math.min(...areas.map(([x]) => x));
  const top = Math.min(...areas.map(([, y]) => y));
  const wide = Math.max(...areas.map(([x, , width]) => x + width)) - left;
  const high = Math.max(...areas.map(([, y, , height]) => y + height)) - top;
  const share = ([x, y, width, height]) => [(x - left) / wide, (y - top) / high, width / wide, height / high];
  return { ratio: wide / high, screens: areas.map(share) };
}

function put(element, [x, y, width, height]) {
  for (const [name, value] of Object.entries({ left: x, top: y, width, height })) element.style[name] = `${value * 100}%`;
  return element;
}

function within(screens, { screen, part, minimised, maximised }) {
  const [x, y, width, height] = screens[screen] ?? screens[0];
  if (minimised) return [x + width / 2, y + height, 0, 0];
  if (maximised) return [x, y, width, height];
  return [x + part[0] * width, y + part[1] * height, part[2] * width, part[3] * height];
}

function picture(areas, now, places) {
  if (!areas.length) return null;
  const { ratio, screens } = ground(areas);
  const stay = new Set(places?.map((one) => one.from));
  const pane = (spot, kind, at) => put(h("b", { class: spot.minimised ? "minimised" : kind, title: spot.app }, h("span", null, spot.app)), within(screens, at));
  const covered = (spot) => {
    const [x, y, width, height] = within(screens, spot);
    return places.some((one) => {
      const [left, top, wide, high] = within(screens, one);
      return left + wide > x + 0.002 && x + width > left + 0.002 && top + high > y + 0.002 && y + height > top + 0.002;
    });
  };
  const element = h(
    "div",
    { class: "windows", "aria-hidden": "true" },
    screens.map((area) => put(h("i"), area)),
    now.map((spot, index) => (places && (stay.has(index) || covered(spot)) ? null : pane(spot, places ? "still" : null, spot))).reverse(),
    (places ?? []).map((spot) => {
      const drawn = pane(spot, spot.from === null ? "missing" : null, now[spot.from] ?? spot);
      if (now[spot.from]) setTimeout(() => put(drawn, within(screens, spot)), MOVES / 3);
      return drawn;
    }).reverse(),
  );
  element.style.setProperty("--ratio", ratio);
  return element;
}

export function layouts() {
  let state = null;
  let trial;
  let naming = "";
  const chosen = { layout: null, display: null };
  const element = h("div", { class: "sheet" });

  async function refresh() {
    const asked = await run({ act: "routine.state" });
    if (asked.ok) state = asked.v.profiles;
    draw();
    clearTimeout(trial);
    if (state?.trial) trial = setTimeout(refresh, 15500);
  }

  async function send(message) {
    const reply = await run(message);
    await refresh();
    return reply.ok;
  }

  const names = (family) => state[family === "layout" ? "layouts" : "displays"].map((one) => one.name);

  async function keep(family, act) {
    const before = names(family);
    if (await send({ act })) choose(family, names(family).find((name) => !before.includes(name)) ?? null);
  }

  function choose(family, name) {
    chosen[family] = name;
    naming = name ?? "";
    draw();
  }

  const named = (family, name) =>
    h(
      "form",
      {
        class: "actions",
        onsubmit: async (event) => {
          event.preventDefault();
          const to = naming.trim();
          if (await send({ act: `${family}.rename`, name, to })) choose(family, to);
        },
      },
      h("input", { type: "text", "data-key": `${family} name`, "aria-label": tr("Name"), maxlength: 40, value: naming, oninput: (event) => (naming = event.target.value) }),
      h("button", { type: "submit", "data-key": `${family} rename` }, tr("Name it")),
      button(`${family} remove`, tr("Remove"), async () => confirm(tr('Remove "{name}"?', { name })) && (await send({ act: `${family}.remove`, name })) && choose(family, null), "danger"),
    );

  const card = (key, label, on, act, ...inside) => h("button", { type: "button", class: "quiet", "data-key": key, "aria-pressed": String(on), onclick: act }, inside, h("span", null, label));

  function windows() {
    const layout = state.layouts.find((one) => one.name === chosen.layout);
    const missing = [...new Set((layout?.places ?? []).filter((one) => one.from === null).map((one) => one.app))];
    return h(
      "section",
      { class: "group" },
      h("h3", null, layout ? layout.name : tr("Your windows now")),
      picture(state.areas, state.now, layout?.places),
      missing.length ? h("p", { class: "hint" }, tr("Not open: {apps}", { apps: missing.join(", ") })) : null,
      h("div", { class: "actions" }, layout ? button("layout apply", tr("Put them there"), () => send({ act: "layout.apply", name: layout.name }), "strong") : button("layout keep", tr("Keep how your windows are now"), () => keep("layout", "layout.keep"), "strong")),
      layout ? named("layout", layout.name) : null,
      state.layouts.length
        ? h("div", { class: "tiles windowed" }, card("layout now", tr("Now"), !layout, () => choose("layout", null), picture(state.areas, state.now)), state.layouts.map((one) => card(`layout ${one.name}`, one.name, one === layout, () => choose("layout", one.name), picture(state.areas, one.places))))
        : h("p", { class: "hint" }, tr("One click later puts every window back in its place, on the screen it was on.")),
    );
  }

  function screens() {
    const saved = state.displays.find((one) => one.name === chosen.display);
    const drawn = (one) => {
      const areas = one.screens.map((screen) => [screen.x, screen.y, screen.width, screen.height]);
      const shown = picture(areas, []);
      shown?.querySelectorAll("i").forEach((element, at) => element.append(`${Math.min(areas[at][2], areas[at][3])}p`));
      return shown;
    };
    return h(
      "section",
      { class: "group" },
      h("h3", null, tr("Screens")),
      state.trial
        ? h("div", { class: "notice" }, tr("The screens go back by themselves unless you keep them."), " ", button("keep", tr("Keep"), () => send({ act: "display.keep" }), "strong"), " ", button("back", tr("Go back"), () => send({ act: "display.back" })))
        : null,
      state.displays.length
        ? h("div", { class: "tiles windowed" }, state.displays.map((one) => card(`display ${one.name}`, one.now ? tr("{name}, now", { name: one.name }) : one.name, one === saved, () => choose("display", one === saved ? null : one.name), drawn(one))))
        : h("p", { class: "hint" }, tr("Keep which screens are on, their size and their speed, and change back with one click.")),
      saved ? h("p", { class: "hint" }, saved.screens.map((one) => `${one.name}: ${one.width} × ${one.height}, ${one.hertz} Hz`).join(". ")) : null,
      h(
        "div",
        { class: "actions" },
        saved && !saved.now ? button("display apply", tr("Change to these screens"), () => send({ act: "display.apply", name: saved.name }), "strong") : null,
        state.displays.some((one) => one.now) ? null : button("display keep", tr("Keep the screens as they are now"), () => keep("display", "display.save")),
      ),
      saved ? named("display", saved.name) : null,
    );
  }

  function speed() {
    if (state.plans.length < 2) return null;
    const ranked = state.plans.toSorted((one, other) => (one.strength ?? 9) - (other.strength ?? 9));
    return h("section", { class: "group" }, h("h3", null, tr("How hard the PC works")), h("div", { class: "chips" }, ranked.map((plan) => h("button", { type: "button", class: "quiet", "data-key": `plan ${plan.id}`, "aria-pressed": String(plan.active), onclick: () => send({ act: "powerplan.set", name: plan.name }) }, STRENGTHS[plan.strength] ?? plan.name))));
  }

  function draw() {
    redraw(element, h("header", null, h("h1", null, tr("Layouts"))), state ? [windows(), screens(), speed()] : null);
  }

  return { element, draw, enter: refresh };
}
