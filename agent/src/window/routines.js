import { tr } from "/lang.js";
import { store, h, redraw, field, arrow, pc, current } from "/app.js";

const run = async (message) => pc({ do: "routine", message });
const comparisons = { ">": tr("Above"), "<": tr("Below"), ">=": tr("At least"), "<=": tr("At most"), "=": tr("Equal to"), "!=": tr("Not equal to"), on: tr("On"), stale: tr("Not updated for") };

export function routines() {
  let kinds = [];
  let choices = [];
  let offered = null;
  let presets = [];
  let state = null;
  let draft = null;
  let trial;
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
    clearTimeout(trial);
    if (state?.profiles.trial) trial = setTimeout(refresh, 15500);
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
        select(`${path} join`, tr("Join"), one.kind, [["all", tr("All of these")], ["any", tr("Any of these")]], (kind) => change({ ...one, kind })),
        one.of.map((child, at) =>
          condition(child, `${path}.${at}`, (next) => {
            const of = next ? one.of.map((old, index) => (index === at ? next : old)) : one.of.filter((_, index) => index !== at);
            change(of.length === 1 ? of[0] : { ...one, of });
          }),
        ),
        button(`${path} more`, tr("Add a condition"), () => change({ ...one, of: [...one.of, { kind: "app" }] })),
        button(`${path} group`, tr("Add a group"), () => change({ ...one, of: [...one.of, { kind: one.kind === "all" ? "any" : "all", of: [{ kind: "app" }, { kind: "app" }] }] })),
        h("label", null, h("input", { type: "checkbox", "data-key": `${path} not`, checked: one.not, onchange: (event) => (one.not = event.target.checked) }), " ", tr("Not")),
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
      select(`${path} kind`, tr("What happens"), one.kind, kinds.map((known) => [known.id, tr(known.title)]), pickKind),
      kind?.name ? input(`${path} name`, tr(kind.name), one.name, (text) => quiet("name", text)) : null,
      kind?.ops.length
        ? select(`${path} op`, tr("Compare"), one.op, kind.ops.map((op) => [op, comparisons[op]]), (op) =>
            change({ ...one, op, value: kind.value !== null ? one.value : ["=", "!=", "on"].includes(op) ? null : number(String(one.arg ?? "")) }),
          )
        : null,
      kind && kind.value !== null ? input(`${path} value`, kind.unit ? tr("Number, {unit}", { unit: tr(kind.unit) }) : tr("Number"), one.value, (text) => quiet("value", number(text))) : null,
      kind && kind.value === null && kind.ops.length && one.op !== "on"
        ? input(`${path} compare`, one.op === "stale" ? tr("Seconds") : tr(kind.arg), one.value ?? one.arg, (text) => {
            quiet("arg", text);
            quiet("value", ["=", "!="].includes(one.op) ? null : number(text));
          })
        : null,
      kind?.arg && !kind.ops.length ? input(`${path} arg`, tr(kind.arg), one.arg, (text) => quiet("arg", text)) : null,
      kind?.ops.length && !["on", "=", "!=", "stale"].includes(one.op) ? input(`${path} release`, tr("Release at (optional)"), one.release, (text) => quiet("release", number(text))) : null,
      h("label", null, h("input", { type: "checkbox", "data-key": `${path} not`, checked: one.not, onchange: (event) => quiet("not", event.target.checked) }), " ", tr("Not")),
      path === "when"
        ? button(`${path} group`, tr("Add another"), () => change({ kind: "all", of: [one, { kind: "app" }] }))
        : button(`${path} remove`, tr("Remove"), () => change(null), "danger"),
    );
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

  function steps(list, path, change) {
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
      if (step.kind === "message") return [text(key, tr("Message, {detail} says why"), step, "text"), select(`${key} level`, tr("How loud"), step.level ?? "", [["quiet", tr("Quiet")], ["", tr("Normal")], ["urgent", tr("Urgent")]], (level) => (step.level = level)), on(step, key, [])];
      if (step.kind === "notify") return text(key, tr("Message, {detail} says why"), step, "text");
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
      h("h2", null, draft.id ? tr("Edit {name}", { name: draft.name }) : draft.when ? tr("New rule") : tr("New profile")),
      field(tr("Name"), input("rule name", tr("Name"), draft.name, (text) => quiet("name", text))),
      draft.when ? [h("h3", null, tr("When")), condition(draft.when, "when", (when) => set({ when }))] : null,
      h("h3", null, draft.when ? tr("Do") : tr("When switched on")),
      steps(draft.then, "then", (then) => set({ then })),
      h("h3", null, draft.when ? tr("When it ends") : tr("When switched off")),
      steps(draft.after, "after", (after) => set({ after })),
      draft.when ? field(tr("Only after it has been true for, in seconds"), input("hold", tr("Seconds"), draft.hold, (text) => quiet("hold", number(text) ?? 0))) : null,
      draft.when ? field(tr("Then wait before running again, in minutes"), input("rest", tr("Minutes"), draft.rest, (text) => quiet("rest", number(text) ?? 0))) : null,
      draft.when ? field(tr("Stays on after it stops being true, in seconds (optional)"), input("keep", tr("Seconds"), draft.keep, (text) => quiet("keep", number(text)))) : null,
      h("label", null, h("input", { type: "checkbox", "data-key": "back", checked: draft.back, onchange: (event) => quiet("back", event.target.checked) }), " ", tr("Undo when it ends: the page goes back and set values are removed")),
      h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "rule save" }, tr("Save")), button("rule cancel", tr("Cancel"), () => ((draft = null), draw()), "quiet")),
    );
  }

  const blank = (extra) => ({ id: "", name: "", on: true, then: [], after: [], hold: 0, rest: 0, back: true, ...extra });

  function edit(rule) {
    draft = rule;
    draw();
    element.querySelector('[data-key="rule name"]')?.focus({ preventScroll: true });
    element.querySelector("form.editor")?.scrollIntoView({ block: "start" });
    if (!offered) {
      offered = [];
      run({ act: "rules.actions" }).then((reply) => {
        if (reply.ok) offered = reply.v;
        draw();
      });
    }
  }

  const last = ({ ran }) => (ran ? `${tr("Last ran {when}", { when: new Date(ran.at).toLocaleString() })}: ${tr(ran.why)}${ran.failed ? `. ${tr(ran.failed)}` : ""}` : null);

  function rules() {
    const known = store.pc.rules;
    if (!known) return null;
    const holding = new Set(known.holding.map((one) => one.id));
    const line = (rule) =>
      row(
        holding.has(rule.id) ? tr("{name}, on now", { name: rule.name }) : rule.name,
        [tr(rule.says), tr(rule.blocked), last(rule)].filter(Boolean).join(". "),
        rule.when
          ? h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": `on ${rule.id}`, "aria-label": rule.name, checked: rule.on, onchange: (event) => send({ act: "rules.enable", id: rule.id, on: event.target.checked }) })
          : button(`toggle ${rule.id}`, holding.has(rule.id) ? tr("Switch off") : tr("Switch on"), () => send({ act: "rules.toggle", id: rule.id })),
        button(`test ${rule.id}`, tr("Test"), () => send({ act: "rules.test", id: rule.id })),
        arrow(`up ${rule.id}`, tr("Move up"), true, () => send({ act: "rules.move", id: rule.id, by: -1 })),
        arrow(`down ${rule.id}`, tr("Move down"), false, () => send({ act: "rules.move", id: rule.id, by: 1 })),
        button(`edit ${rule.id}`, tr("Edit"), () => edit(structuredClone(rule))),
        button(`remove ${rule.id}`, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name: rule.name })) && send({ act: "rules.remove", id: rule.id }), "danger"),
      );
    return [
      h("div", { class: "actions" }, button("add rule", tr("Add a rule"), () => edit(blank({ when: { kind: "app" } })), "strong"), select("preset", tr("Start from a ready rule"), "", [["", tr("Start from a ready rule")], ...presets.map((preset, at) => [String(at), tr(preset.name)])], (at) => at && edit({ ...structuredClone(presets[at]), name: tr(presets[at].name) })), button("add profile", tr("Add a profile"), () => edit(blank({}))), button("pause", known.paused ? tr("Resume the rules") : tr("Pause all for an hour"), () => send({ act: "rules.pause" }))),
      draft ? editor() : null,
      group(tr("When this happens"), known.rules.filter((rule) => rule.when).map(line)),
      group(tr("Profiles you switch on and off"), known.rules.filter((rule) => !rule.when).map(line)),
    ];
  }

  function saved(title, key, family, list, about) {
    return group(
      title,
      list.map((one) =>
        row(one.name, about(one), button(`apply ${family} ${one.name}`, tr("Apply"), () => send({ act: `${family}.apply`, name: one.name })), button(`drop ${family} ${one.name}`, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name: one.name })) && send({ act: `${family}.remove`, name: one.name }), "danger")),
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
        input(`new ${family}`, tr("Name"), names[key], (text) => (names[key] = text)),
        h("button", { type: "submit", "data-key": `save ${family}` }, tr("Save the present one")),
      ),
    );
  }

  function profiles() {
    if (!state) return null;
    const { profiles, time } = state;
    const ignore = names.ignore ?? time.ignore.join("\n");
    return [
      saved(tr("Window layouts"), "layout", "layout", profiles.layouts, (one) => tr("{count} windows", { count: one.windows })),
      saved(tr("Screen profiles"), "screens", "display", profiles.displays, (one) => one.screens.map((screen) => `${screen.name} ${screen.width} x ${screen.height}, ${screen.hertz} Hz`).join("; ")),
      profiles.trial
        ? group(tr("The screens changed"), row(tr("Keep them?"), tr("They go back by themselves after 15 seconds."), button("keep", tr("Keep"), () => send({ act: "display.keep" }), "strong"), button("back", tr("Go back"), () => send({ act: "display.back" }))))
        : null,
      group(
        tr("Computer time"),
        row(tr("Record how long each app is used"), tr("Kept only on this PC. Time without the keyboard or mouse is left out."), h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": "time on", "aria-label": tr("Computer time"), checked: time.on, onchange: (event) => send({ act: "screentime.settings", on: event.target.checked }) })),
        row(tr("Idle after"), null, select("idle", tr("Idle after"), String(time.idle), [1, 2, 5, 10, 15, 30, 60].map((minutes) => [String(minutes), tr("{minutes} min", { minutes })]), (idle) => send({ act: "screentime.settings", idle: Number(idle) }))),
        h("div", { class: "editor" }, field(tr("Apps to leave out, one on each line"), h("textarea", { "data-key": "ignore", value: ignore, oninput: (event) => (names.ignore = event.target.value) })), h("div", { class: "actions" }, button("ignore save", tr("Save the list"), async () => {
          await send({ act: "screentime.settings", ignore: ignore.split("\n") });
          names.ignore = null;
        }), button("time clear", tr("Clear what was recorded"), () => confirm(tr("Clear all the recorded computer time?")) && send({ act: "screentime.clear" }), "danger"))),
      ),
    ];
  }

  function draw() {
    redraw(element, h("header", null, h("h1", null, tr("Routines"))), rules(), profiles());
  }

  Promise.all([run({ act: "rules.kinds" }), run({ act: "rules.presets" })]).then(([known, ready]) => {
    if (known.ok) kinds = known.v;
    if (ready.ok) presets = ready.v;
    draw();
  });
  return { element, draw, enter: refresh };
}
