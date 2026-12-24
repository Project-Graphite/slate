import { tr } from "/lang.js";
import { store, h, redraw, field, toggle, pc, current } from "/app.js";
import { button, input, readChoices, readOffered, steps } from "/steps.js";

const run = (message) => pc({ do: "routine", message });
const EVERY = 3000;
const filters = [
  ["all", tr("All"), () => true],
  ["own", tr("Your own"), (one) => one.own],
  ["changed", tr("Changed by you"), (one) => one.changed],
  ["off", tr("Off"), (one) => !one.on],
];

export function voice() {
  let state = null;
  let query = "";
  let filter = "all";
  let draft = null;
  let phrases = null;
  let typed = "";
  let answer = null;
  const drawn = new Map();
  const [top, trial, list, more] = [0, 1, 2, 3].map(() => h("div", { class: "part" }));
  const element = h("div", { class: "sheet" }, top, trial, list, more);

  const mod = () => store.pc?.mods.find((one) => one.id === "voice");
  const words = (title, ...lines) => h("div", { class: "words" }, h("strong", null, title), lines);
  const group = (title, ...rows) => (rows.flat().some(Boolean) ? h("section", { class: "group" }, h("h3", null, title), h("div", { class: "list" }, rows)) : null);
  const quoted = (say) => say.map((phrase) => `“${phrase}”`).join("  ");
  const lines = (text) => text.split("\n").map((line) => line.trim()).filter(Boolean);

  function part(where, known, make) {
    const now = JSON.stringify(known);
    if (drawn.get(where) === now) return;
    drawn.set(where, now);
    redraw(where, [make()]);
  }

  async function refresh() {
    if (!mod()?.on) return;
    const reply = await run({ act: "voice.state" });
    if (reply.ok) state = reply.v;
    draw();
  }

  async function send(message) {
    const reply = await run(message);
    await refresh();
    return reply;
  }

  async function say(text, sure) {
    const pages = (current()?.desk?.pages ?? []).map(({ id, name }) => ({ id, name }));
    const reply = await run({ act: "voice.heard", texts: [text], pages, sure });
    answer = reply.ok ? { ...reply.v, typed: text } : null;
    await refresh();
  }

  function redrawList() {
    drawn.delete(list);
    draw();
  }

  function answered() {
    if (!answer) return null;
    if (answer.sure) return h("div", { class: "row" }, words(tr("{name}?", { name: tr(answer.sure) })), button("voice sure", tr("Yes, do it"), () => say(answer.text, true), "strong"), button("voice no", tr("No"), () => ((answer = null), draw()), "quiet"));
    if (answer.maybe) return h("div", { class: "row" }, words(tr("“{text}” is not one of your commands", { text: answer.text }), answer.maybe.length ? h("p", null, `${tr("Close to it:")} ${quoted(answer.maybe.map((one) => one.say))}`) : null), button("voice teach", tr("Make it a command"), () => edit(blank(answer.text))));
    return h("div", { class: "row" }, words(tr(answer.did)));
  }

  function test() {
    return group(
      tr("Try it without speaking"),
      h(
        "form",
        {
          class: "entry",
          onsubmit: (event) => {
            event.preventDefault();
            if (typed.trim()) say(typed);
          },
        },
        input("voice typed", tr("What you would say"), typed, (text) => (typed = text), tr("volume 30")),
        h("button", { type: "submit", class: "strong", "data-key": "voice say" }, tr("Do it")),
      ),
      answered(),
    );
  }

  const blank = (text = "") => ({ id: "", name: "", on: true, say: text, then: [], ask: false });

  async function edit(one) {
    draft = one;
    phrases = null;
    redrawList();
    element.querySelector('[data-key="voice phrases"]')?.focus({ preventScroll: true });
    element.querySelector("form.editor")?.scrollIntoView({ block: "start" });
    await Promise.all([readChoices(), readOffered()]);
    redrawList();
  }

  const box = (key, value, change) => field(tr("What you say, one way on each line"), h("textarea", { "data-key": key, rows: "4", value, oninput: (event) => change(event.target.value) }));
  const hints = () => h("p", { class: "hint" }, tr("Parts that change go in braces, and what it does can use them too: "), state.slots.map((one) => `${one.slot} ${tr(one.about)}`).join("; "), ".");

  function editor() {
    return h(
      "form",
      {
        class: "editor",
        onsubmit: async (event) => {
          event.preventDefault();
          const reply = await send({ act: "voice.save", command: { ...draft, say: lines(draft.say) } });
          if (reply.ok) draft = null;
          redrawList();
        },
      },
      h("h2", null, draft.id ? tr("Edit {name}", { name: draft.name }) : tr("New command")),
      box("voice phrases", draft.say, (text) => (draft.say = text)),
      hints(),
      field(tr("Name (optional)"), input("voice name", tr("Name"), draft.name, (text) => (draft.name = text), tr("The first line above"))),
      h("h3", null, tr("Do")),
      steps(draft.then, "voice", (then) => {
        draft.then = then;
        redrawList();
      }),
      h("label", null, h("input", { type: "checkbox", "data-key": "voice ask", checked: draft.ask, onchange: (event) => (draft.ask = event.target.checked) }), " ", tr("Ask before doing it")),
      h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "voice save" }, tr("Save")), button("voice cancel", tr("Cancel"), () => ((draft = null), redrawList()), "quiet")),
    );
  }

  function row(one) {
    const changing = phrases?.id === one.id;
    const name = one.own ? one.name : tr(one.name);
    return h(
      "div",
      { class: "row" },
      words(
        name,
        h("p", null, quoted(one.say)),
        one.ask ? h("p", null, tr("Asks before doing it")) : null,
        changing ? h("div", { class: "editor" }, box(`phrases ${one.id}`, phrases.text, (text) => (phrases.text = text)), h("div", { class: "actions" }, button(`phrases save ${one.id}`, tr("Save"), async () => {
          if ((await send({ act: "voice.say", id: one.id, say: lines(phrases.text) })).ok) phrases = null;
          redrawList();
        }, "strong"), one.changed ? button(`phrases usual ${one.id}`, tr("Back to the usual words"), async () => {
          await send({ act: "voice.say", id: one.id, say: [] });
          phrases = null;
          redrawList();
        }) : null, button(`phrases cancel ${one.id}`, tr("Cancel"), () => ((phrases = null), redrawList()), "quiet"))) : null,
      ),
      changing ? null : button(`edit ${one.id}`, one.own ? tr("Edit") : tr("Change the words"), () => {
        if (one.own) return edit({ ...structuredClone(one), say: one.say.join("\n") });
        phrases = { id: one.id, text: one.say.join("\n") };
        redrawList();
      }),
      one.own ? button(`remove ${one.id}`, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name: one.name })) && send({ act: "voice.remove", id: one.id }), "danger") : null,
      toggle(`on ${one.id}`, name, one.on, (on) => send({ act: "voice.enable", id: one.id, on })),
    );
  }

  function commands() {
    const text = query.trim().toLowerCase();
    const matches = filters.find(([id]) => id === filter)[2];
    const shown = state.commands.filter((one) => matches(one) && [tr(one.name), tr(one.group), ...one.say].some((word) => word.toLowerCase().includes(text)));
    return [
      draft ? editor() : h("div", { class: "actions" }, button("voice add", tr("Add a command"), () => edit(blank()), "strong")),
      h(
        "div",
        { class: "find" },
        h("input", { type: "search", "data-key": "find command", "aria-label": tr("Search commands"), placeholder: tr("Search commands"), value: query, oninput: (event) => ((query = event.target.value), draw()) }),
        h("div", { class: "chips", role: "group", "aria-label": tr("Which commands to show") }, filters.map(([id, title, fits]) => h("button", { type: "button", "data-key": `filter ${id}`, "aria-pressed": String(filter === id), onclick: () => ((filter = id), draw()) }, `${title} ${state.commands.filter(fits).length}`))),
      ),
      [...new Set(shown.map((one) => one.group))].map((name) => group(tr(name), shown.filter((one) => one.group === name).map(row))),
      shown.length ? null : h("p", { class: "hint" }, tr("No command matches.")),
    ];
  }

  function rest() {
    return [
      group(
        tr("While you speak"),
        h("div", { class: "row" }, words(tr("Lower the apps on the PC"), h("p", null, tr("So music does not drown you out. They go back up right after."))), toggle("voice quiet", tr("Lower the apps on the PC"), state.quiet, (on) => send({ act: "voice.quiet", on }))),
      ),
      group(
        tr("What was heard"),
        state.heard.map((one) => h("div", { class: "row" }, words(`“${one.text}”`, h("p", { class: one.failed ? "bad" : null }, one.failed ? tr(one.failed) : one.did ? tr(one.did) : tr("Not one of your commands"))), one.did ? null : button(`teach ${one.at}`, tr("Make it a command"), () => edit(blank(one.text))), h("span", { class: "hint" }, new Date(one.at).toLocaleTimeString()))),
        state.heard.length ? h("div", { class: "row" }, words(tr("Kept only until Slate closes")), button("voice clear", tr("Clear"), () => send({ act: "voice.clear" }))) : null,
      ),
    ];
  }

  function draw() {
    const one = mod();
    if (!one) return;
    part(top, one.on, () => [
      h("header", null, h("h1", null, tr("Voice commands")), h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": "voice on", "aria-label": tr("Voice commands"), checked: one.on, onchange: (event) => pc({ do: "mod", id: "voice", on: event.target.checked }).then(refresh) })),
      h("p", { class: "hint" }, one.on ? tr("Tap the microphone on a device and say one of these. It listens only after a tap, understands you on the device itself, and never answers with a voice.") : tr("Voice commands are switched off: no device listens.")),
    ]);
    const known = one.on ? state : null;
    part(trial, known && [answer], () => (known ? test() : []));
    part(list, known && [known.commands, query, filter], () => (known ? commands() : []));
    part(more, known && [known.heard, known.quiet], () => (known ? rest() : []));
  }

  const timer = setInterval(() => (element.isConnected ? refresh() : clearInterval(timer)), EVERY);
  return { element, draw, enter: refresh };
}
