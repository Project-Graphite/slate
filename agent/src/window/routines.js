import { store, h, redraw, field, pc, current } from "/app.js";

const run = async (message) => pc({ do: "routine", message });
const comparisons = { ">": "Above", "<": "Below", ">=": "At least", "<=": "At most", "=": "Equal to", "!=": "Not equal to", on: "On", stale: "Not updated for" };

export function routines() {
  let kinds = [];
  let choices = [];
  let offered = null;
  let presets = [];
  let state = null;
  let draft = null;
  const names = { layout: "", screens: "", ignore: null };
  const element = h("div", { class: "sheet" });

  const group = (title, ...rows) => (rows.flat().some(Boolean) ? h("section", { class: "group" }, h("h3", null, title), h("div", { class: "list" }, rows)) : null);
  const row = (title, detail, ...controls) => h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), detail ? h("p", null, detail) : null), controls);
  const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);
  const select = (key, label, value, options, change) =>
    h("select", { "data-key": key, "aria-label": label, value, onchange: (event) => change(event.target.value) }, options.map(([id, name]) => h("option", { value: id }, name)));
  const input = (key, label, value, change, placeholder) =>
    h("input", { type: "text", "data-key": key, "aria-label": label, placeholder: placeholder ?? label, value: value ?? "", oninput: (event) => change(event.target.value) });
  const number = (text) => (text.trim() === "" || Number.isNaN(Number(text)) ? null : Number(text));

  async function refresh() {
    const [asked, listed] = await Promise.all([run({ act: "routine.state" }), run({ act: "routine.choices" })]);
    if (asked.ok) state = asked.v;
    if (listed.ok) choices = listed.v.filter((choice) => choice.act !== "routine.range");
    draw();
  }

  async function send(message) {
    const reply = await run(message);
    await refresh();
    return reply;
  }

  function condition(one, path, change) {
    if (one.kind === "all" || one.kind === "any") {
      return h(
        "div",
        { class: "editor" },
        select(`${path} join`, "Join", one.kind, [["all", "All of these"], ["any", "Any of these"]], (kind) => change({ ...one, kind })),
        one.of.map((child, at) =>
          condition(child, `${path}.${at}`, (next) => {
            const of = next ? one.of.map((old, index) => (index === at ? next : old)) : one.of.filter((_, index) => index !== at);
            change(of.length === 1 ? of[0] : { ...one, of });
          }),
        ),
        button(`${path} more`, "Add a condition", () => change({ ...one, of: [...one.of, { kind: "app" }] })),
        button(`${path} group`, "Add a group", () => change({ ...one, of: [...one.of, { kind: one.kind === "all" ? "any" : "all", of: [{ kind: "app" }, { kind: "app" }] }] })),
        h("label", null, h("input", { type: "checkbox", "data-key": `${path} not`, checked: one.not, onchange: (event) => (one.not = event.target.checked) }), " Not"),
      );
    }
    const kind = kinds.find((known) => known.id === one.kind);
    const quiet = (key, value) => (one[key] = value);
    const pickKind = (id) => {
      const next = kinds.find((known) => known.id === id);
      change({ kind: id, op: next.ops[0] ?? "", value: next.value, not: one.not });
    };
    return h(
      "div",
      { class: "entry" },
      select(`${path} kind`, "What happens", one.kind, kinds.map((known) => [known.id, known.title]), pickKind),
      kind?.name ? input(`${path} name`, kind.name, one.name, (text) => quiet("name", text)) : null,
      kind?.ops.length
        ? select(`${path} op`, "Compare", one.op, kind.ops.map((op) => [op, comparisons[op]]), (op) =>
            change({ ...one, op, value: kind.value !== null ? one.value : ["=", "!=", "on"].includes(op) ? null : number(String(one.arg ?? "")) }),
          )
        : null,
      kind && kind.value !== null ? input(`${path} value`, `Number${kind.unit ? `, ${kind.unit}` : ""}`, one.value, (text) => quiet("value", number(text))) : null,
      kind && kind.value === null && kind.ops.length && one.op !== "on"
        ? input(`${path} compare`, one.op === "stale" ? "Seconds" : kind.arg, one.value ?? one.arg, (text) => {
            quiet("arg", text);
            quiet("value", ["=", "!="].includes(one.op) ? null : number(text));
          })
        : null,
      kind?.arg && !kind.ops.length ? input(`${path} arg`, kind.arg, one.arg, (text) => quiet("arg", text)) : null,
      kind?.ops.length && !["on", "=", "!=", "stale"].includes(one.op) ? input(`${path} release`, "Release at (optional)", one.release, (text) => quiet("release", number(text))) : null,
      h("label", null, h("input", { type: "checkbox", "data-key": `${path} not`, checked: one.not, onchange: (event) => quiet("not", event.target.checked) }), " Not"),
      path === "when"
        ? button(`${path} group`, "Add another", () => change({ kind: "all", of: [one, { kind: "app" }] }))
        : button(`${path} remove`, "Remove", () => change(null), "danger"),
    );
  }

  const titled = { page: "Turn to a page", message: "Show a message", dim: "Dim", sound: "Play a sound", key: "Press a key", notify: "Notify on the PC", run: "Run" };

  function actions() {
    return [
      ...choices.map((choice) => ({ name: `${choice.group}: ${choice.label}`, label: choice.label, run: { ...choice.with, act: choice.act } })),
      ...(offered ?? []).map(({ act, with: given }) => {
        const name = `${act.replace(".", " ")}${given?.name ? `: ${given.name}` : ""}`;
        return { name, label: name, run: { ...given, act } };
      }),
    ];
  }

  function steps(list, path, change) {
    const pages = current()?.desk?.pages ?? [];
    const devices = store.pc.rules?.devices ?? [];
    const more = actions();
    const fixed = {
      page: ["Turn a device to a page", { kind: "page", page: pages[0]?.id ?? "", label: pages[0]?.name }],
      message: ["Show a message on devices", { kind: "message", text: "" }],
      notify: ["Show a message in Windows", { kind: "notify", text: "" }],
      sound: ["Play a sound", { kind: "sound" }],
      dim: ["Dim devices", { kind: "dim" }],
      keys: ["Press keys on the PC", { kind: "run", label: "Press keys", run: { act: "keys", keys: "" } }],
      link: ["Open a link on the PC", { kind: "run", label: "Open a link", run: { act: "link", url: "" } }],
      set: ["Set a value for devices to show", { kind: "run", label: "Set a value", run: { act: "pushed.set", key: "", value: "" } }],
      lock: ["Lock the PC", { kind: "run", label: "Lock the PC", run: { act: "system", what: "lock" } }],
    };
    const add = (id) => {
      const made = fixed[id]?.[1] ?? (more[Number(id)] && { kind: "run", label: more[Number(id)].label, run: more[Number(id)].run });
      if (made) change([...list, structuredClone(made)]);
    };
    const on = (step, key, own) => {
      const options = [["", "Every device"], ...own, ...devices.map((device) => [device.id, device.name])];
      if (step.device && options.every(([id]) => id !== step.device)) options.push([step.device, "A device that is not paired"]);
      return select(`${key} device`, "Where", step.device ?? "", options, (id) => (step.device = id));
    };
    const text = (key, label, holder, part, placeholder) => input(`${key} ${part}`, label, holder[part], (typed) => (holder[part] = typed), placeholder);
    const detail = (step, at) => {
      const key = `${path} ${at}`;
      if (step.kind === "page")
        return [
          select(`${key} page`, "Page", step.page, [...(step.page && pages.some((page) => page.id === step.page) ? [] : [[step.page, step.label ?? "Choose a page"]]), ...pages.map((page) => [page.id, page.name])], (id) => {
            step.page = id;
            step.label = pages.find((page) => page.id === id)?.name;
          }),
          on(step, key, []),
        ];
      if (step.kind === "message") return [text(key, "Message, {detail} says why", step, "text"), select(`${key} level`, "How loud", step.level ?? "", [["quiet", "Quiet"], ["", "Normal"], ["urgent", "Urgent"]], (level) => (step.level = level)), on(step, key, [])];
      if (step.kind === "notify") return text(key, "Message, {detail} says why", step, "text");
      if (step.kind === "sound") return on(step, key, [["pc", "This PC"]]);
      if (step.kind === "dim" || step.kind === "key") return on(step, key, []);
      if (step.run?.act === "keys") return text(key, "Keys", step.run, "keys", "ctrl+shift+m");
      if (step.run?.act === "link") return text(key, "Address", step.run, "url", "https://");
      if (step.run?.act === "pushed.set") return [text(key, "Name of the value", step.run, "key"), text(key, "Value", step.run, "value")];
      if (step.run?.act === "callout.send") return text(key, "What to send, empty sends the reason", step.run, "text");
      return null;
    };
    return h(
      "div",
      { class: "list" },
      list.map((step, at) => h("div", { class: "entry" }, h("strong", null, step.kind === "run" ? step.label : titled[step.kind]), detail(step, at), button(`${path} drop ${at}`, "Remove", () => change(list.filter((_, index) => index !== at)), "quiet"))),
      select(`${path} add`, "Add an action", "", [["", "Add an action"], ...Object.entries(fixed).map(([id, [name]]) => [id, name]), ...more.map((one, at) => [String(at), one.name])], add),
    );
  }

  function editor() {
    const set = (part) => {
      Object.assign(draft, part);
      draw();
    };
    const quiet = (key, value) => (draft[key] = value);
    return h(
      "form",
      {
        class: "editor",
        onsubmit: async (event) => {
          event.preventDefault();
          const rule = draft;
          if ((await send({ act: "rules.save", rule })).ok) {
            draft = null;
            draw();
          }
        },
      },
      h("h2", null, draft.id ? `Edit ${draft.name}` : draft.when ? "New rule" : "New profile"),
      field("Name", input("rule name", "Name", draft.name, (text) => quiet("name", text))),
      draft.when ? [h("h3", null, "When"), condition(draft.when, "when", (when) => set({ when }))] : null,
      h("h3", null, draft.when ? "Do" : "When switched on"),
      steps(draft.then, "then", (then) => set({ then })),
      h("h3", null, draft.when ? "When it ends" : "When switched off"),
      steps(draft.after, "after", (after) => set({ after })),
      draft.when ? field("Only after it has been true for, in seconds", input("hold", "Seconds", draft.hold, (text) => quiet("hold", number(text) ?? 0))) : null,
      draft.when ? field("Then wait before running again, in minutes", input("rest", "Minutes", draft.rest, (text) => quiet("rest", number(text) ?? 0))) : null,
      draft.when ? field("Stays on after it stops being true, in seconds (optional)", input("keep", "Seconds", draft.keep, (text) => quiet("keep", number(text)))) : null,
      h("label", null, h("input", { type: "checkbox", "data-key": "back", checked: draft.back, onchange: (event) => quiet("back", event.target.checked) }), " Undo when it ends: the page goes back and set values are removed"),
      h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "rule save" }, "Save"), button("rule cancel", "Cancel", () => ((draft = null), draw()), "quiet")),
    );
  }

  const blank = (extra) => ({ id: "", name: "", on: true, then: [], after: [], hold: 0, rest: 0, back: true, ...extra });

  function edit(rule) {
    draft = rule;
    draw();
    if (!offered) {
      offered = [];
      run({ act: "rules.actions" }).then((reply) => {
        if (reply.ok) offered = reply.v;
        draw();
      });
    }
  }

  const last = ({ ran }) => (ran ? `Last ran ${new Date(ran.at).toLocaleString()}: ${ran.why}${ran.failed ? `. ${ran.failed}` : ""}` : null);

  function rules() {
    const known = store.pc.rules;
    if (!known) return null;
    const holding = new Set(known.holding.map((one) => one.id));
    const line = (rule) =>
      row(
        holding.has(rule.id) ? `${rule.name}, on now` : rule.name,
        [rule.says, rule.blocked, last(rule)].filter(Boolean).join(". "),
        rule.when
          ? h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": `on ${rule.id}`, "aria-label": rule.name, checked: rule.on, onchange: (event) => send({ act: "rules.enable", id: rule.id, on: event.target.checked }) })
          : button(`toggle ${rule.id}`, holding.has(rule.id) ? "Switch off" : "Switch on", () => send({ act: "rules.toggle", id: rule.id })),
        button(`test ${rule.id}`, "Test", () => send({ act: "rules.test", id: rule.id })),
        button(`up ${rule.id}`, "Move up", () => send({ act: "rules.move", id: rule.id, by: -1 }), "quiet"),
        button(`down ${rule.id}`, "Move down", () => send({ act: "rules.move", id: rule.id, by: 1 }), "quiet"),
        button(`edit ${rule.id}`, "Edit", () => edit(structuredClone(rule))),
        button(`remove ${rule.id}`, "Remove", () => send({ act: "rules.remove", id: rule.id }), "danger"),
      );
    return [
      h("div", { class: "actions" }, button("add rule", "Add a rule", () => edit(blank({ when: { kind: "app" } })), "strong"), select("preset", "Start from a ready rule", "", [["", "Start from a ready rule"], ...presets.map((preset, at) => [String(at), preset.name])], (at) => at && edit(structuredClone(presets[at]))), button("add profile", "Add a profile", () => edit(blank({}))), button("pause", known.paused ? "Resume the rules" : "Pause all for an hour", () => send({ act: "rules.pause" }))),
      draft ? editor() : null,
      group("When this happens", known.rules.filter((rule) => rule.when).map(line)),
      group("Profiles you switch on and off", known.rules.filter((rule) => !rule.when).map(line)),
    ];
  }

  function saved(title, key, family, list, about) {
    return group(
      title,
      list.map((one) =>
        row(one.name, about(one), button(`apply ${family} ${one.name}`, "Apply", () => send({ act: `${family}.apply`, name: one.name })), button(`drop ${family} ${one.name}`, "Remove", () => send({ act: `${family}.remove`, name: one.name }), "danger")),
      ),
      h(
        "form",
        {
          class: "entry",
          onsubmit: async (event) => {
            event.preventDefault();
            if ((await send({ act: `${family}.save`, name: names[key] })).ok) names[key] = "";
            draw();
          },
        },
        input(`new ${family}`, "Name", names[key], (text) => (names[key] = text)),
        h("button", { type: "submit", "data-key": `save ${family}` }, "Save the present one"),
      ),
    );
  }

  function profiles() {
    if (!state) return null;
    const { profiles, time } = state;
    const ignore = names.ignore ?? time.ignore.join("\n");
    return [
      saved("Window layouts", "layout", "layout", profiles.layouts, (one) => `${one.windows} windows`),
      saved("Screen profiles", "screens", "display", profiles.displays, (one) => one.screens.map((screen) => `${screen.name} ${screen.width} x ${screen.height} at ${screen.hertz} Hz`).join(", ")),
      profiles.trial
        ? group("The screens changed", row("Keep them?", "They go back by themselves after 15 seconds.", button("keep", "Keep", () => send({ act: "display.keep" }), "strong"), button("back", "Go back", () => send({ act: "display.back" }))))
        : null,
      group(
        "Computer time",
        row("Record how long each app is used", "Kept only on this PC. Time without the keyboard or mouse is left out.", h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": "time on", "aria-label": "Computer time", checked: time.on, onchange: (event) => send({ act: "screentime.settings", on: event.target.checked }) })),
        row("Idle after", null, select("idle", "Idle after", String(time.idle), [1, 2, 5, 10, 15, 30, 60].map((minutes) => [String(minutes), `${minutes} min`]), (idle) => send({ act: "screentime.settings", idle: Number(idle) }))),
        h("div", { class: "editor" }, field("Apps to leave out, one on each line", h("textarea", { "data-key": "ignore", value: ignore, oninput: (event) => (names.ignore = event.target.value) })), h("div", { class: "actions" }, button("ignore save", "Save the list", async () => {
          await send({ act: "screentime.settings", ignore: ignore.split("\n") });
          names.ignore = null;
        }), button("time clear", "Clear what was recorded", () => send({ act: "screentime.clear" }), "danger"))),
      ),
    ];
  }

  function draw() {
    redraw(element, h("header", null, h("h1", null, "Routines")), rules(), profiles());
  }

  Promise.all([run({ act: "rules.kinds" }), run({ act: "rules.presets" })]).then(([known, ready]) => {
    if (known.ok) kinds = known.v;
    if (ready.ok) presets = ready.v;
    refresh();
  });
  return { element, draw };
}
