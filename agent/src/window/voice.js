import { tr } from "/lang.js";
import { store, h, redraw, field, toggle, pc, current } from "/app.js";
import { button, input, megabytes, readOffered, startAdding, steps } from "/steps.js";

const run = (message) => pc({ do: "routine", message });
const EVERY = 3000;
const SOON = 600;
const filters = [
  ["all", tr("All"), () => true],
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
  let kept = null;
  let word = null;
  const drawn = new Map();
  const opened = new Set();
  const [top, start, typing, list, more] = [0, 1, 2, 3, 4].map(() => h("div", { class: "part" }));
  const element = h("div", { class: "sheet" }, top, start, typing, list, more);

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
    const [reply, words] = await Promise.all([run({ act: "voice.state" }), run({ act: "dictation.words" })]);
    if (reply.ok) state = reply.v;
    if (words.ok) kept = words.v;
    if (word) learnt();
    if (kept?.learns) setTimeout(refresh, SOON);
    draw();
  }

  async function send(message) {
    const reply = await run(message);
    await refresh();
    return reply;
  }

  async function converse(message, text) {
    const reply = await run(message);
    answer = reply.ok ? { ...reply.v, typed: text } : null;
    await refresh();
  }

  const say = (text, sure) => converse({ act: "voice.heard", texts: [text], pages: (current()?.desk?.pages ?? []).map(({ id, name }) => ({ id, name })), sure }, text);
  const mean = (one) => () => (one.id ? converse({ act: "voice.mind", do: "meant", id: one.id, text: answer.text }, answer.text) : say(one.say));

  function redrawList() {
    drawn.delete(list);
    draw();
  }

  function answered() {
    if (!answer) return null;
    const { did, answer: told, ask, sure, choices = [], maybe = [], others = [], undo } = answer;
    const known = did || told || ask || sure;
    const asks = ask ?? (sure ? tr("{name}?", { name: tr(sure).replace(/\?$/, "") }) : maybe.length ? tr("Did you mean one of these?") : null);
    const title = [did && tr(did), told, asks].filter(Boolean).join(". ") || tr("“{text}” is not one of your commands", { text: answer.text });
    return h(
      "div",
      { class: "row" },
      words(
        title,
        others.length ? h("details", { class: "hint" }, h("summary", null, tr("No, I meant…")), others.map((one) => button(`voice other ${one.id}`, one.name, mean(one), "quiet"))) : null,
      ),
      sure ? [button("voice sure", tr("Yes, do it"), () => say(answer.text, true), "strong"), button("voice no", tr("No"), () => say("no"), "quiet")] : null,
      choices.map((one) => button(`voice choice ${one}`, one, () => say(one))),
      maybe.map((one, at) => button(`voice maybe ${at}`, tr(one.name), mean(one))),
      undo ? button("voice undo", tr("Undo"), () => converse({ act: "voice.mind", do: "undo" }, "")) : null,
      known ? null : button("voice teach", tr("Make it a command"), () => edit(blank(answer.text))),
    );
  }

  const blank = (text = "") => ({ id: "", name: "", on: true, say: text, then: [], ask: false });

  async function edit(one) {
    draft = one;
    phrases = null;
    if (!one.then.length) startAdding("voice");
    redrawList();
    element.querySelector('[data-key="voice phrases"]')?.focus({ preventScroll: true });
    element.querySelector("form.editor")?.scrollIntoView({ block: "start" });
    await readOffered();
    redrawList();
  }

  const box = (key, value, change) => field(tr("What you say, one way on each line"), h("textarea", { "data-key": key, rows: "3", value, placeholder: key === "voice phrases" ? tr("start work") : null, oninput: (event) => change(event.target.value) }));
  const hints = () => h("details", { class: "hint" }, h("summary", null, tr("Parts that change, like a number or a name")), h("p", null, tr("Write them in braces, and what it does can use them too: "), state.slots.map((one) => `${one.slot} ${tr(one.about)}`).join("; "), "."));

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
      h("h3", null, tr("What it does, in this order")),
      steps(draft.then, "voice", (then) => {
        draft.then = then;
        redrawList();
      }),
      field(tr("Name (optional)"), input("voice name", tr("Name"), draft.name, (text) => (draft.name = text), tr("The first line above"))),
      h("label", null, h("input", { type: "checkbox", "data-key": "voice ask", checked: draft.ask, onchange: (event) => (draft.ask = event.target.checked) }), " ", tr("Ask before doing it")),
      h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "voice save" }, tr("Save")), button("voice cancel", tr("Cancel"), () => ((draft = null), redrawList()), "quiet")),
    );
  }

  function row(one) {
    const changing = phrases?.id === one.id;
    const name = one.own ? one.name : tr(one.name);
    const others = one.say.length - 2;
    return h(
      "div",
      { class: "row" },
      words(
        name,
        h("p", null, quoted(one.say.slice(0, 2)), others > 0 ? ` ${others === 1 ? tr("and 1 more way") : tr("and {count} more ways", { count: others })}` : null),
        one.own ? h("p", null, one.then.map((step) => (step.kind === "message" || step.kind === "notify" ? step.text : tr(step.label || step.kind))).join(", ")) : null,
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

  function folded(name, all) {
    const wide = query.trim() !== "" || filter !== "all";
    return h(
      "details",
      { open: wide || opened.has(name), ontoggle: (event) => !wide && (event.target.open ? opened.add(name) : opened.delete(name)) },
      h("summary", { "data-key": `group ${name}` }, `${tr(name)}  ${all.length}`),
      all.map(row),
    );
  }

  function commands() {
    const text = query.trim().toLowerCase();
    const matches = filters.find(([id]) => id === filter)[2];
    const own = state.commands.filter((one) => one.own);
    const ready = state.commands.filter((one) => !one.own && matches(one) && [tr(one.name), tr(one.group), ...one.say].some((word) => word.toLowerCase().includes(text)));
    return [
      draft
        ? editor()
        : h(
            "section",
            { class: "group" },
            h("h3", null, tr("Your commands")),
            h("div", { class: "list" }, own.map(row), h("div", { class: "row" }, words(tr("Say one thing and several happen"), h("p", null, tr("Open apps, a set of web pages or a folder, change the sound, turn to a page, or anything else Slate can do."))), button("voice add", tr("Add a command"), () => edit(blank()), "strong"))),
          ),
      h(
        "section",
        { class: "group" },
        h("h3", null, tr("Ready-made commands")),
        h(
          "div",
          { class: "find" },
          h("input", { type: "search", "data-key": "find command", "aria-label": tr("Search commands"), placeholder: tr("Search commands"), value: query, oninput: (event) => ((query = event.target.value), draw()) }),
          h("div", { class: "chips", role: "group", "aria-label": tr("Which commands to show") }, filters.map(([id, title, fits]) => h("button", { type: "button", "data-key": `filter ${id}`, "aria-pressed": String(filter === id), onclick: () => ((filter = id), draw()) }, `${title} ${state.commands.filter((one) => !one.own && fits(one)).length}`))),
        ),
        ready.length ? h("div", { class: "list" }, [...new Set(ready.map((one) => one.group))].map((name) => folded(name, ready.filter((one) => one.group === name)))) : h("p", { class: "hint" }, tr("No command matches.")),
      ),
    ];
  }

  function caught(event, dictates) {
    if (event.key === "Tab") return;
    event.preventDefault();
    const known = { " ": "space", Escape: "esc", Pause: "pause", Insert: "insert", Enter: "enter" };
    const key = /^F\d+$/.test(event.key) ? event.key.toLowerCase() : /^(Key|Digit)/.test(event.code) ? event.code.at(-1).toLowerCase() : event.code === "Backquote" ? "`" : known[event.key];
    if (!key) return;
    const held = [["ctrlKey", "ctrl"], ["altKey", "alt"], ["shiftKey", "shift"], ["metaKey", "win"]].filter(([name]) => event[name]).map(([, name]) => name);
    event.target.blur();
    send({ act: "voice.keys", keys: [...held, key].join("+"), dictates });
  }

  const shown = (keys) => keys.split("+").map((key) => key[0].toUpperCase() + key.slice(1)).join(" + ");

  function model() {
    const { size, done, failed } = state.model;
    return group(
      tr("One step before you start"),
      h(
        "div",
        { class: "row" },
        words(
          tr("Download the speech model"),
          h("p", null, tr("Speech is understood on this PC, by one model of {size}. It is downloaded once and works without the internet after that.", { size: megabytes(size) })),
          done == null ? null : h("progress", { max: size, value: done, "aria-label": tr("Download the speech model") }),
          done == null ? null : h("p", null, tr("{done} of {size}", { done: megabytes(done), size: megabytes(size) })),
          failed ? h("p", { class: "bad" }, tr(failed)) : null,
        ),
        done == null ? button("voice model", failed ? tr("Try again") : tr("Download"), () => send({ act: "voice.model" }), "strong") : null,
      ),
    );
  }

  const keys = (name, title, about, value, trouble, dictates) =>
    h(
      "div",
      { class: "row" },
      words(title, h("p", null, about), trouble ? h("p", { class: "bad" }, tr(trouble)) : null),
      h("input", { type: "text", readonly: true, "data-key": name, "aria-label": title, placeholder: tr("Click and press keys"), value: value ? shown(value) : "", onkeydown: (event) => caught(event, dictates) }),
      value ? button(`${name} off`, tr("Remove"), () => send({ act: "voice.keys", keys: "", dictates }), "quiet") : null,
    );

  function parted(said) {
    const parts = [{ text: "" }];
    for (const { text, heard } of said) {
      if (heard) Object.assign(parts.at(-1), { text: parts.at(-1).text + text, heard, write: text });
      else text.split(/(\s+)/).forEach((one) => (one.trim() ? (parts.at(-1).text += one) : one && parts.push({ text: "" })));
    }
    return parts.filter((one) => one.text);
  }

  function spell(write, heard = [], was = "") {
    word = { write, heard: heard.join("\n"), was, sure: false, before: null, said: [] };
    draw();
    element.querySelector('[data-key="word write"]')?.focus();
  }

  function learnt() {
    if (word.before === null || kept.lesson === word.before) return;
    for (const { text, everyday } of kept.samples.slice(word.said.length)) {
      word.said.push(everyday ? tr("“{text}”, an everyday word, so it is left out", { text }) : `“${text}”`);
      if (!everyday && !lines(word.heard).includes(text)) word.heard = [...lines(word.heard), text].join("\n");
    }
  }

  async function teach() {
    Object.assign(word, { before: kept.lesson, said: [] });
    await run({ act: "dictation.learn" });
    await refresh();
  }

  function speller() {
    return h(
      "form",
      {
        class: "editor",
        onsubmit: async (event) => {
          event.preventDefault();
          const { write, heard, was, sure } = word;
          const reply = await run({ act: "dictation.word", write, heard: lines(heard), was, sure });
          if (reply.ok) word = reply.v?.everyday ? { ...word, sure: true } : null;
          await refresh();
        },
      },
      field(tr("The right spelling"), input("word write", tr("The right spelling"), word.write, (text) => (word.write = text), tr("A name or a word"))),
      field(tr("Also heard as, one on each line"), h("textarea", { "data-key": "word heard", rows: "3", value: word.heard, oninput: (event) => (word.heard = event.target.value) })),
      word.sure ? h("p", { class: "hint" }, tr("There is an everyday word among these. It would be typed as {word} every time.", { word: word.write })) : null,
      kept.learns || word.said.length ? h("p", { class: "hint" }, kept.learns ? tr("Say the word to your device, with a short pause after each time.") : tr("Heard:"), " ", word.said.join(", ")) : null,
      h(
        "div",
        { class: "actions" },
        h("button", { type: "submit", class: "strong", "data-key": "word save" }, word.sure ? tr("Save it all the same") : tr("Save")),
        kept.learns ? button("word teach", tr("Listening, {count} of 3", { count: word.said.length + 1 }), () => run({ act: "dictation.learn", on: false }).then(refresh)) : button("word teach", tr("Say it three times"), teach),
        button("word cancel", tr("Cancel"), () => ((word = null), draw()), "quiet"),
        word.was ? button("word remove", tr("Remove"), () => run({ act: "dictation.remove", write: word.was }).then(() => ((word = null), refresh())), "danger") : null,
      ),
    );
  }

  function types() {
    return group(
      tr("Voice typing"),
      keys("voice dictation", tr("Shortcut to dictate"), tr("What you say is typed into the window in front. Hold it while you speak, or press it once to start and once to stop. “New line”, “new paragraph” and “scratch that” work too."), state.dictation, state.dictationTrouble, true),
      word ? speller() : h("div", { class: "row" }, words(tr("Your words"), h("p", null, tr("Names and words that come out wrong. Write one the right way, and what sounds like it is typed like that."))), button("word add", tr("Add a word"), () => spell(""), "strong")),
      kept.words.length ? h("div", { class: "entry chips" }, kept.words.map((one) => button(`word ${one.write}`, one.write, () => spell(one.write, one.heard, one.write)))) : null,
      kept.typed.length
        ? [
            h("div", { class: "row" }, words(tr("Just typed"), h("p", null, tr("Click a word that came out wrong. This is kept for 10 minutes and never saved."))), button("typed clear", tr("Clear"), () => send({ act: "dictation.clear" }))),
            kept.typed.map(({ at, said }) => h("div", { class: "entry said" }, parted(said).map((one, place) => button(`said ${at} ${place}`, one.text, () => spell(one.write ?? "", [one.heard ?? one.text]), one.heard ? "spelled" : null)))),
          ]
        : null,
    );
  }

  function starts() {
    return group(
      tr("How to start"),
      h(
        "div",
        { class: "row" },
        words(
          tr("Keyword"),
          h("p", null, state.keyword ? tr("Say “{keyword}, open Slack” in one go, or only “{keyword}” and then the command.", { keyword: state.keyword }) : tr("Choose a word, and say it before a command: “slate, open Slack”.")),
          h("p", null, tr("The device's microphone stays on for this while Slate is on its screen. The sound goes only to this PC, and nothing of it is kept.")),
          h("p", null, tr("A word of two syllables or more, or an unusual one, is heard best.")),
        ),
        h("input", { type: "text", "data-key": "voice keyword", "aria-label": tr("Keyword"), placeholder: tr("slate"), value: state.keyword, onchange: (event) => send({ act: "voice.keyword", keyword: event.target.value }) }),
        state.keyword ? button("voice keyword off", tr("Remove"), () => send({ act: "voice.keyword", keyword: "" }), "quiet") : null,
      ),
      keys("voice keys", tr("Shortcut for a command"), tr("Hold it while you speak and let go when you are done. Or press it once, and it stops when you stop talking."), state.keys, state.trouble, false),
      h("div", { class: "row" }, words(tr("Lower the apps on the PC while you speak"), h("p", null, tr("So music does not drown you out. They go back up right after."))), toggle("voice quiet", tr("Lower the apps on the PC while you speak"), state.quiet, (on) => send({ act: "voice.quiet", on }))),
      store.pc.mods.some((one) => one.id === "assistant")
        ? null
        : h("div", { class: "row" }, words(tr("Say it in your own words"), h("p", null, tr("The Assistant mod understands what you mean, answers questions about your PC and asks when it is not sure."))), button("voice assistant", tr("Show it"), () => (location.hash = "mods/assistant"))),
    );
  }

  function rest() {
    return [
      group(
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
      h("p", { class: "hint" }, one.on ? tr("Say your keyword, or hold the shortcut or the Voice commands widget, and say a command. The microphone of your phone or tablet hears you, and this PC understands it without sending it anywhere.") : tr("Voice commands are switched off: no device listens.")),
    ]);
    const known = one.on ? state : null;
    part(start, known && [known.keyword, known.quiet, known.keys, known.trouble, known.model], () => (known ? [known.model.ready ? null : model(), starts()] : []));
    part(typing, known && kept && [kept, known.dictation, known.dictationTrouble, word?.was, word?.sure, word?.before, word?.said, Boolean(word)], () => (known && kept ? types() : []));
    part(list, known && [known.commands, query, filter], () => (known ? commands() : []));
    part(more, known && [known.heard, answer], () => (known ? rest() : []));
  }

  setInterval(() => element.isConnected && refresh(), EVERY);
  return { element, draw, enter: refresh };
}
