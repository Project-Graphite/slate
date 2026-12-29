import { tr } from "/lang.js";
import { store, h, glyph, field, pc, post, toast } from "/app.js";
import { button, megabytes } from "/steps.js";

const PLAYED = ".mp3,.wav,.m4a,.aac,.wma,.flac";
const LARGEST = 17e6;
const HANDLE = "M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01";
const PLAY = "M8 5l11 7-11 7z";
const STOP = "M7 7h10v10H7z";

const time = (seconds) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

const read = (file) =>
  new Promise((done, failed) => {
    const reader = new FileReader();
    reader.onload = () => done(reader.result.split(",")[1] ?? "");
    reader.onerror = failed;
    reader.readAsDataURL(file);
  });

let refreshing = null;
setInterval(() => refreshing?.(), 1000);

export function soundsPanel(draw) {
  let state = null;
  let outputs = null;
  let open = null;
  let shown = null;
  let adding = null;
  let dragged = null;
  let drawn;
  let element;

  async function load() {
    const reply = await post("/pc", { do: "sound", message: { act: "sound.state" } });
    if (reply.ok) state = reply.v;
  }

  async function refresh() {
    if (!element?.isConnected || document.hidden || dragged || adding) return;
    await load();
    if (JSON.stringify(state) !== drawn && !element.querySelector("input[type=range]:active")) draw();
  }

  async function run(act, message) {
    const reply = await pc({ do: "sound", message: { act, ...message } });
    await load();
    draw();
    return reply;
  }

  async function add(files) {
    for (const file of files) {
      adding = file.name;
      draw();
      if (file.size > LARGEST) {
        toast(tr("{name} exceeds {size}. Copy it directly to the soundboard folder", { name: file.name, size: megabytes(LARGEST) }), true);
        continue;
      }
      let data;
      try {
        data = await read(file);
      } catch {
        toast(tr("Couldn't read {name}", { name: file.name }), true);
        continue;
      }
      await pc({ do: "sound", message: { act: "sound.add", name: file.name, group: shown ?? "", data } });
    }
    adding = null;
    await load();
    draw();
  }

  async function edit(sound) {
    open = open === sound.id ? null : sound.id;
    draw();
    if (outputs || !open) return;
    const reply = await post("/pc", { do: "sound", message: { act: "sound.outputs" } });
    if (reply.ok) outputs = reply.v;
    draw();
  }

  const files = h("input", { type: "file", multiple: true, accept: PLAYED, hidden: true, onchange: () => add([...files.files]).then(() => (files.value = "")) });

  const place = (sound) => (event) => {
    if (!dragged || dragged === sound.id) return;
    event.preventDefault();
    const box = event.currentTarget.getBoundingClientRect();
    const after = event.clientY > box.top + box.height / 2;
    for (const row of element.querySelectorAll(".before, .after")) row.classList.remove("before", "after");
    event.currentTarget.classList.add(after ? "after" : "before");
  };

  const land = (sound, next) => (event) => {
    if (!dragged || dragged === sound.id) return;
    event.preventDefault();
    const other = event.currentTarget.classList.contains("after") ? (next?.id ?? "") : sound.id;
    const id = dragged;
    dragged = null;
    if (other === id) draw();
    else run("sound.before", { id, other });
  };

  function editor(sound) {
    const change = (message) => run("sound.change", { id: sound.id, ...message });
    const listed = outputs && (sound.output && outputs.every(([id]) => id !== sound.output) ? [...outputs, [sound.output, tr("Disconnected device")]] : outputs);
    return h(
      "div",
      { class: "editor" },
      field(tr("Name"), h("input", { type: "text", "data-key": `name ${sound.id}`, value: sound.name, onchange: (event) => change({ name: event.target.value }) })),
      sound.linked
        ? h("p", { class: "hint" }, sound.file)
        : field(tr("Group"), h("input", { type: "text", list: "sound-groups", placeholder: tr("No group"), "data-key": `group ${sound.id}`, value: sound.group, onchange: (event) => run("sound.group", { id: sound.id, group: event.target.value }) })),
      store.common?.icons
        ? h(
            "fieldset",
            { class: "field" },
            h("legend", null, tr("Icon")),
            h(
              "div",
              { class: "icons", "data-scroll": "sound icons" },
              Object.entries(store.common.icons).map(([name, path]) =>
                h("button", { type: "button", "data-key": `icon ${name}`, title: name, "aria-label": name, "aria-pressed": String((sound.icon || "music") === name), onclick: () => change({ icon: name }) }, glyph(path)),
              ),
            ),
          )
        : null,
      listed
        ? field(tr("Play through"), h("select", { "data-key": `output ${sound.id}`, value: sound.output, onchange: (event) => change({ output: event.target.value }) }, h("option", { value: "" }, tr("The default output")), listed.map(([id, name]) => h("option", { value: id }, name))))
        : null,
      h("div", { class: "actions" }, button(`delete ${sound.id}`, sound.linked ? tr("Remove") : tr("Delete"), () => ((open = null), run("sound.delete", { id: sound.id })), "danger"), button("sound cancel", tr("Close"), () => ((open = null), draw()), "quiet")),
    );
  }

  function line(sound, next) {
    const about = [sound.bad ? tr("Windows cannot play the file") : null, shown ? null : sound.group, sound.linked ? tr("Outside the folder") : null, sound.length ? time(Math.ceil(sound.length / 1000)) : null];
    const volume = h("input", {
      type: "range",
      "data-key": `volume ${sound.id}`,
      "aria-label": tr("Volume of {name}", { name: sound.name }),
      min: 0,
      max: 100,
      value: sound.volume,
      onchange: (event) => run("sound.volume", { id: sound.id, value: Number(event.target.value) }),
    });
    return h(
      "div",
      { class: "row sound", ondragover: place(sound), ondrop: land(sound, next) },
      h(
        "span",
        {
          class: "grip",
          draggable: "true",
          title: tr("Drag to sort"),
          ondragstart: (event) => {
            dragged = sound.id;
            event.dataTransfer.effectAllowed = "move";
            event.dataTransfer.setData("text/plain", sound.name);
            event.dataTransfer.setDragImage(event.currentTarget.parentElement, 0, 0);
          },
          ondragend: () => ((dragged = null), draw()),
        },
        glyph(HANDLE),
      ),
      h(
        "button",
        { type: "button", class: "icon", "data-key": `play ${sound.id}`, "aria-pressed": String(sound.playing), title: sound.playing ? tr("Stop") : tr("Listen"), "aria-label": sound.playing ? tr("Stop {name}", { name: sound.name }) : tr("Listen to {name}", { name: sound.name }), onclick: () => run("sound.toggle", { id: sound.id, alone: true }) },
        glyph(sound.playing ? STOP : PLAY),
      ),
      h("div", { class: "words" }, h("strong", null, sound.name), h("p", { class: sound.bad ? "bad" : null }, about.filter(Boolean).join(" · "))),
      volume,
      h("button", { type: "button", "data-key": `edit ${sound.id}`, "aria-expanded": String(open === sound.id), onclick: () => edit(sound) }, tr("Edit")),
    );
  }

  const unheard = () => state.call?.on && state.call.another;

  const audience = () =>
    h(
      "div",
      { class: "row" },
      h(
        "div",
        { class: "words" },
        h("strong", null, tr("Who hears the sounds")),
        h(
          "p",
          null,
          unheard()
            ? tr("Discord uses another microphone, so the call hears no sounds. Select “{microphone}”.", { microphone: state.call.microphone })
            : state.call
              ? tr("Others in the call can hear the sounds if you select “{microphone}” as the call microphone.", { microphone: state.call.microphone })
              : tr("Only you can hear the sounds. To share them in a call, use a virtual microphone such as SteelSeries Sonar, VoiceMeeter or VB-Cable."),
        ),
      ),
      unheard() ? button("microphone", tr("Use it in Discord"), () => run("sound.microphone")) : null,
      state.call
        ? h(
            "div",
            { class: "segments", role: "group", "aria-label": tr("Who hears the sounds") },
            [[false, tr("You")], [true, tr("Everyone")]].map(([on, title]) => h("button", { type: "button", class: "quiet", "data-key": `call ${on}`, "aria-pressed": String(state.call.on === on), onclick: () => run("sound.call", { on }) }, title)),
          )
        : null,
    );

  function empty() {
    return h(
      "div",
      { class: "row" },
      h("div", { class: "words" }, h("strong", null, tr("No sounds yet")), h("p", null, tr("Drop audio files here or add five sample sounds."))),
      button("starters", tr("Add five sounds"), () => run("sound.starters")),
    );
  }

  const carries = (event) => event.dataTransfer.types.includes("Files");

  refreshing = refresh;
  load().then(draw);

  return () => {
    if (!state) return null;
    drawn = JSON.stringify(state);
    if (shown && !state.groups.includes(shown)) shown = null;
    const listed = state.sounds.filter((sound) => !shown || sound.group === shown);
    const left = [
      state.more ? tr("Showing 500 sounds. {count} more files are hidden.", { count: state.more }) : null,
      state.others ? tr("Cannot play {count} other files in the folder.", { count: state.others }) : null,
    ].filter(Boolean);
    element = h(
      "section",
      {
        class: "group",
        ondragover: (event) => {
          if (!carries(event)) return;
          event.preventDefault();
          element.classList.add("dropping");
        },
        ondragleave: (event) => element.contains(event.relatedTarget) || element.classList.remove("dropping"),
        ondrop: (event) => {
          if (!carries(event)) return;
          event.preventDefault();
          element.classList.remove("dropping");
          add([...event.dataTransfer.files]);
        },
      },
      h("h3", null, tr("Soundboard")),
      h(
        "div",
        { class: "list" },
        h(
          "div",
          { class: "row" },
          h("div", { class: "words" }, h("strong", null, tr("Soundboard folder")), h("p", null, state.folder)),
          button("add sounds", adding ? tr("Adding {name}", { name: adding }) : tr("Add files"), () => files.click(), "strong"),
          button("open sounds", tr("Open"), () => run("sound.folder")),
          button("choose sounds", tr("Change"), () => run("sound.choose")),
          state.usual ? null : button("usual sounds", tr("Back to Music"), () => run("sound.usual"), "quiet"),
          files,
        ),
        state.groups.length
          ? h(
              "div",
              { class: "row" },
              h(
                "div",
                { class: "chips", role: "group", "aria-label": tr("Group") },
                [null, ...state.groups].map((group) => h("button", { type: "button", "data-key": `group ${group ?? ""}`, "aria-pressed": String(shown === group), onclick: () => ((shown = group), draw()) }, group ?? tr("All"))),
              ),
            )
          : null,
        state.undo ? h("div", { class: "row" }, h("div", { class: "words" }, h("p", null, tr("{name} was deleted.", { name: state.undo }))), button("undo sound", tr("Undo"), () => run("sound.undo"))) : null,
        state.sounds.length ? listed.map((sound, at) => [line(sound, listed[at + 1]), open === sound.id ? editor(sound) : null]) : empty(),
        audience(),
      ),
      h("datalist", { id: "sound-groups" }, state.groups.map((group) => h("option", { value: group }))),
      left.map((words) => h("p", { class: "hint" }, words)),
    );
    return element;
  };
}
