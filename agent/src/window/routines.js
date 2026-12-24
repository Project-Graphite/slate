import { tr } from "/lang.js";
import { store, h, redraw, field, arrow, toggle, pc } from "/app.js";
import { button, input, readChoices, readOffered, select, steps } from "/steps.js";

const run = async (message) => pc({ do: "routine", message });
const comparisons = { ">": tr("Above"), "<": tr("Below"), ">=": tr("At least"), "<=": tr("At most"), "=": tr("Equal to"), "!=": tr("Not equal to"), on: tr("On"), stale: tr("Not updated for") };

export function routines() {
  let kinds = [];
  let presets = [];
  let state = null;
  let draft = null;
  let trial;
  const names = { layout: "", screens: "", ignore: null };
  const element = h("div", { class: "sheet" });

  const group = (title, ...rows) => (rows.flat().some(Boolean) ? h("section", { class: "group" }, h("h3", null, title), h("div", { class: "list" }, rows)) : null);
  const row = (title, detail, ...controls) => h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), detail ? h("p", null, detail) : null), controls);
  const number = (text) => (text.trim() === "" || Number.isNaN(Number(text)) ? null : Number(text));

  async function refresh() {
    const [asked] = await Promise.all([run({ act: "routine.state" }), readChoices()]);
    if (asked.ok) state = asked.v;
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
    readOffered().then(draw);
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
          ? toggle(`on ${rule.id}`, rule.name, rule.on, (on) => send({ act: "rules.enable", id: rule.id, on }))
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
        row(tr("Record how long each app is used"), tr("Kept only on this PC. Time without the keyboard or mouse is left out."), toggle("time on", tr("Computer time"), time.on, (on) => send({ act: "screentime.settings", on }))),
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
