import { tr } from "/lang.js";
import { store, h, redraw, field, toggle, pc, edit, current, devicePicker, slow, failure } from "/app.js";
import { pictureInput } from "/board.js";

function sheet(title, content) {
  const element = h("div", { class: "sheet" });
  const draw = () => redraw(element, h("header", null, h("h1", null, title)), content(draw));
  return { element, draw };
}

const group = (title, ...rows) => h("section", { class: "group" }, title ? h("h3", null, title) : null, h("div", { class: "list" }, rows));

const row = (words, ...controls) => h("div", { class: "row" }, h("div", { class: "words" }, words), controls);

const words = (title, detail, bad) => [h("strong", null, title), detail ? h("p", { class: bad ? "bad" : null }, detail) : null];

const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);

const fitting = (desk) => {
  const known = new Map(desk.settings.map((setting) => [setting.key, setting]));
  known.set("wallpaper", { value: desk.wallpaper ?? "" });
  const fits = (setting) =>
    !setting.only ||
    setting.only.some((wish) => {
      const [, key, not, value] = wish.match(/^(\w+)(!?)=(.*)$/);
      const asked = known.get(key);
      return (!asked || fits(asked)) && (asked?.value === value) !== Boolean(not);
    });
  return fits;
};

const pressed = (key, label, on, act, kind, ...children) =>
  h("button", { type: "button", "data-key": key, class: kind, "aria-pressed": String(on), "aria-label": label, title: label, onclick: act }, children);

function painted(tag, colour, ...children) {
  const element = h(tag, null, children);
  element.style.background = colour;
  return element;
}

export function steps(setting, title, set) {
  const names = setting.choices.map(([, label]) => tr(label));
  const at = setting.choices.findIndex(([value]) => value === setting.value);
  const said = h("output", null, names[at] ?? "");
  const range = h("input", { type: "range", "data-key": setting.key, "aria-label": title, "aria-valuetext": names[at], min: 0, max: names.length - 1, step: 1, value: at, onchange: (event) => set(setting.choices[event.target.value][0]) });
  const follow = () => {
    said.textContent = names[range.value];
    range.setAttribute("aria-valuetext", names[range.value]);
  };
  return h("div", { class: "steps", oninput: follow }, range, said);
}

const FONTS = { CONDENSED: "Bahnschrift SemiCondensed, Arial Narrow, sans-serif", SERIF: "Georgia, serif", MONO: "Consolas, monospace", CASUAL: "Segoe Print, Comic Sans MS, cursive" };

const chip = (key, label, on, act) => pressed(key, label, on, act, "quiet", label);

function tiles(setting, kind, title, set, picture) {
  return h("div", { class: `tiles ${kind}`, role: "group", "aria-label": title }, setting.choices.map(([id, label]) => pressed(`${setting.key} ${id}`, tr(label), id === setting.value, () => set(id), "quiet", picture(id, label), h("span", null, tr(label)))));
}

const bar = (kind) => h("i", { class: `drawn ${kind.toLowerCase()}` }, h("b"), h("b"));

function drawnDock(id) {
  return h("i", { class: "docked" }, [tr("Home"), tr("Music"), tr("Games")].map((name, at) => h("b", { class: at ? null : "on" }, id === "NAMES" ? null : h("u"), id === "NAMES" || (id === "BUBBLES" && !at) ? name : null)));
}

function mini(value, options) {
  const at = (key) => options[key] ?? value(key);
  const setting = value.of("cards");
  const card = setting.sets[at("cards")] ?? setting.sets.flat;
  const [back, surface, ink, accent] = value.of("black").colours[at("black")];
  const own = at("accent") === "OWN" ? value("ownAccent") : value.of("accent").colours[at("accent")][3];
  const element = h(
    "div",
    { class: `mini ${options.small ? "small" : ""}`, "data-side": options.small ? "HIDDEN" : value("side"), "data-edges": card.edges, "aria-hidden": "true" },
    h("div", null, h("section", null, h("u"), h("b"), h("s")), h("section", null, h("i"), h("s"))),
    h("div", null, h("section", null, h("em"), h("div", null, h("b"), h("s"), h("i"))), h("section", null, ["", "", "", ""].map(() => h("q")))),
    options.small || value("side") === "HIDDEN" ? null : h("nav", { class: value("dockAway") === "5" ? "away" : null }, drawnDock(value("dock"))),
  );
  const share = options.small ? 0.28 : 0.5;
  const values = { back, surface, ink, accent: at("accent") === "INK" ? accent : own, corner: `${card.corners * share}px`, gap: `${card.gap * share}px`, margin: `${card.margin * share}px`, inner: `${card.inner * share}px`, solid: `${card.opacity}%` };
  for (const [name, one] of Object.entries(values)) element.style.setProperty(`--mini-${name}`, one);
  element.classList.toggle("coloured", value("covers") !== "grey");
  element.classList.toggle("pictured", !options.small && value.pictured);
  return element;
}

function sized(tag, share) {
  const element = h(tag);
  element.style.height = `${share}%`;
  return element;
}

function atRest(value) {
  if (value("aod") === "false") return h("div", { class: "resting" }, mini(value, {}));
  const facts = value("aodPicture") === "NONE" || value("aodClock") === "true";
  const shows = (key) => value(key) === "true";
  const time = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" }).format(new Date());
  const heard = h("div", { class: "heard" }, value("restBars") === "true" ? Array.from({ length: 48 }, (_, at) => sized("u", 50 + 34 * Math.cos(at * 0.55) - Math.abs(at - 24))) : null);
  if (value("aodPicture") === "COVER") return h("div", { class: "resting aod cover", "aria-hidden": "true" }, h("i"), h("div", null, facts ? h("span", null, time) : null, h("b", null, tr("Now playing")), h("s")), heard);
  return h(
    "div",
    { class: `resting aod ${value("aodPicture").toLowerCase()}`, "aria-hidden": "true" },
    facts
      ? [
          h("strong", null, time),
          h("span", null, new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" }).format(new Date()), shows("aodWeather") ? " · 18°" : null),
          shows("aodMusic") ? h("small", null, tr("Now playing")) : null,
          shows("aodEvents") ? h("small", null, tr("Next event")) : null,
          shows("aodBatteries") ? h("small", null, tr("Low batteries")) : null,
        ]
      : null,
    heard,
  );
}

function control(setting, value, set) {
  const { key, choices, way, colours } = setting;
  const title = tr(setting.title);
  if (way === "steps") return steps(setting, title, set);
  if (way === "accent")
    return h("div", { class: "swatches accent", role: "group", "aria-label": title }, choices.map(([id, label]) => pressed(`${key} ${id}`, tr(label), id === setting.value, () => set(id), "quiet", painted("i", id === "OWN" ? value("ownAccent") : colours[id][3]))));
  if (key === "ownAccent") return h("input", { type: "color", "data-key": key, "aria-label": title, value: setting.value, onchange: (event) => set(event.target.value) });
  if (way === "theme") return tiles(setting, "wide", title, set, (id) => mini(value, { small: true, black: id }));
  if (way === "style") return tiles(setting, "wide", title, set, (id) => mini(value, { small: true, cards: id }));
  if (way === "font")
    return tiles(setting, "", title, set, (id) => {
      const shown = h("i", { class: "letters" }, "Aa");
      shown.style.fontFamily = FONTS[id] ?? "inherit";
      shown.style.fontWeight = id === "LIGHT" ? 300 : 500;
      return shown;
    });
  if (way === "side") return tiles(setting, "", title, set, bar);
  if (way === "dock") return tiles(setting, "wide", title, set, drawnDock);
  if (way === "place")
    return h("div", { class: "places", role: "group", "aria-label": title }, choices.map(([id, label]) => pressed(`${key} ${id}`, tr(label), id === setting.value, () => set(id), "quiet", h("i"), h("b", null, h("u"), h("s")))));
  if (way === "devices") {
    const here = ["BOTH", "TABLET"].includes(setting.value);
    const there = ["BOTH", "PC"].includes(setting.value);
    const pick = (tablet, pc) => set(tablet && pc ? "BOTH" : tablet ? "TABLET" : pc ? "PC" : "PROBLEMS");
    return h("div", { class: "chips", role: "group", "aria-label": title }, chip(`${key} here`, tr("On the device"), here, () => pick(!here, there)), chip(`${key} there`, tr("On this PC"), there, () => pick(here, !there)));
  }
  if (way === "switch") return toggle(key, title, setting.value === choices[0][0], (on) => set(choices[on ? 0 : 1][0]));
  if (way === "kept") return button(`${key} usual`, tr("Back to usual"), () => set(choices[0][0]));
  if (setting.typed !== undefined)
    return h("input", { type: way === "time" ? "time" : "text", "data-key": key, "aria-label": title, value: setting.value, placeholder: tr(setting.typed), onchange: (event) => set(event.target.value || setting.typed) });
  const kind = choices.length <= 4 && choices.map(([, label]) => tr(label)).join("").length <= 40 ? "segments" : "chips";
  return h("div", { class: kind, role: "group", "aria-label": title }, choices.map(([id, label]) => chip(`${key} ${id}`, tr(label), id === setting.value, () => set(id))));
}

export function tabletSettings() {
  let area = null;
  const view = sheet(tr("Device settings"), (draw) => {
    const tablet = current();
    const desk = tablet?.desk;
    const chooser = store.desks.length > 1 ? h("div", { class: "chips", role: "group", "aria-label": tr("Settings for") }, h("span", null, tr("Settings for")), devicePicker()) : null;
    if (!desk) return [chooser, h("p", { class: "hint" }, tr("These appear once the phone or tablet has connected."))];
    const areas = [...new Set(desk.settings.map((setting) => setting.group))];
    if (!areas.includes(area)) area = areas[0];
    const fits = fitting(desk);
    const shown = desk.settings.filter((setting) => setting.group === area && fits(setting) && (setting.way !== "kept" || setting.value !== setting.choices[0][0]));
    const set = (key, value) => edit({ op: "setting", key, value });
    const of = (key) => desk.settings.find((one) => one.key === key);
    const value = Object.assign((key) => of(key)?.value, { of, pictured: Boolean(desk.wallpaper) || of("wallpaperPhotos")?.value === "true" });
    const place = shown.find((setting) => setting.way === "place");
    const picture = (op, chosen) => h("fieldset", { class: "all actions", disabled: desk.locked },
      pictureInput(tr("Choose a picture from this PC"), 1920, (id) => edit({ op, value: id })),
      chosen ? button(`${op} none`, tr("Remove the picture"), () => edit({ op, value: "" })) : null,
    );
    const pictured = ["theme", "style", "font", "side", "dock"];
    const line = (setting) => {
      const mixed = setting.sets && !setting.value ? tr("Your own mix") : null;
      const kept = setting.way === "kept" ? tr(setting.choices.find(([id]) => id === setting.value)?.[1] ?? setting.value) : null;
      return [
        h("div", { class: pictured.includes(setting.way) ? "row tall" : "row" }, h("div", { class: "words" }, words(setting.title === setting.part ? null : tr(setting.title), mixed ?? kept)), control(setting, value, (chosen) => set(setting.key, chosen))),
        setting.key === "aodPicture" && setting.value === "OWN" ? row(words(tr("Picture behind the clock")), picture("aodOwn", desk.aodOwn)) : null,
        setting.key === "aodPicture" && setting.value === "FOLDER" ? row(words(null, tr("The folder of the photo frame, which you choose under Mods"))) : null,
      ];
    };
    const several = (chips) => row(words(tr("Shows")), h("div", { class: "chips", role: "group", "aria-label": tr("Shows") }, chips.map((one) => chip(one.key, tr(one.title), one.value === one.choices[0][0], () => set(one.key, one.choices[one.value === one.choices[0][0] ? 1 : 0][0])))));
    const parts = [...new Set(shown.filter((setting) => setting !== place).map((setting) => setting.part))].map((name) => {
      const mine = shown.filter((setting) => setting.part === name && setting !== place);
      const chips = mine.filter((setting) => setting.way === "chip");
      return group(
        tr(name),
        name === "Picture behind the page" ? row(words(tr("Your own picture")), picture("wallpaper", desk.wallpaper)) : null,
        mine.map((setting) => (setting.way !== "chip" ? line(setting) : setting === chips[0] ? several(chips) : null)),
      );
    });
    const aside = place ? h("div", { class: "large" }, control(place, value, (chosen) => set(place.key, chosen)), h("p", { class: "hint" }, tr(place.title))) : { "When nobody touches it": () => atRest(value), Look: () => mini(value, {}), "Dock and pages": () => mini(value, {}) }[area]?.();
    return [
      chooser,
      tablet.live ? null : h("div", { class: "notice" }, tr("{name} is not connected. Changes are kept on this PC and it gets them when it connects.", { name: tablet.name })),
      desk.locked ? h("div", { class: "notice" }, tr("The pages are locked."), " ", button("unlock", tr("Unlock"), () => set("locked", "false"))) : null,
      h("div", { class: "actions areas", role: "tablist" }, areas.map((name) => h("button", { type: "button", role: "tab", "data-key": `area ${name}`, "aria-selected": String(name === area), onclick: () => ((area = name), draw()) }, tr(name)))),
      h("div", { class: aside ? "beside" : null }, h("div", { class: "groups" }, parts), aside ? h("aside", null, aside) : null),
    ];
  });
  view.element.classList.add("broad");
  return view;
}

const access = [
  ["everything", tr("Everything")],
  ["media", tr("Media and sound only")],
  ["look", tr("Only look")],
];

export function usbPanel() {
  const folder = {};
  return () => usbSection(folder);
}

const cabled = (found) => `${found.model || found.serial}: ${tr(found.said)}`;

function usbSection(folder) {
  const { usb } = store.pc;
  return group(
    null,
    usb.status
      ? row(words(tr("Not working"), tr(usb.status), true))
      : usb.found.length
        ? usb.found.map((found) =>
            row(
              words(found.model || found.serial, tr(found.said)),
              h("span", { class: found.linked ? "dot on" : "dot" }),
              found.missing && usb.package ? slow(`install ${found.serial}`, tr("Install Slate"), tr("Installing"), () => pc({ do: "usb.install", serial: found.serial }), "strong") : null,
              button(`ignore ${found.serial}`, tr("Ignore"), () => pc({ do: "usb.ignore", serial: found.serial })),
            ),
          )
        : row(words(tr("Plug the device in"), unplugged)),
    usb.ignored.map((serial) => row(words(serial, tr("Ignored")), button(`heed ${serial}`, tr("Use again"), () => pc({ do: "usb.heed", serial })))),
    row(words(tr("Open Slate when the cable connects"), tr("Brings Slate to the front on the device.")), toggle("usb open", tr("Open Slate when the cable connects"), usb.open, (open) => pc({ do: "usb.open", open }))),
    h(
      "details",
      { open: folder.shown, ontoggle: (event) => (folder.shown = event.target.open) },
      h("summary", null, tr("More")),
      row(
        words(tr("Folder with adb"), tr("Leave empty to use PATH or the Android SDK.")),
        h(
          "form",
          {
            class: "entry",
            onsubmit: (event) => {
              event.preventDefault();
              pc({ do: "usb.adb", folder: folder.text ?? usb.adb });
            },
          },
          h("input", { type: "text", "data-key": "adb folder", "aria-label": tr("Folder with adb"), value: folder.text ?? usb.adb, oninput: (event) => (folder.text = event.target.value) }),
          h("button", { type: "submit", "data-key": "adb save" }, tr("Save")),
        ),
      ),
      row(
        words(tr("Wireless debugging"), tr("On the device open Developer options, then Wireless debugging. Pair once with the address and code under Pair device with pairing code, then connect with the address on the first screen.")),
        h(
          "form",
          {
            class: "entry",
            onsubmit: (event) => {
              event.preventDefault();
              pc(folder.code ? { do: "usb.pair", address: folder.address ?? "", code: folder.code } : { do: "usb.connect", address: folder.address ?? "" });
            },
          },
          h("input", { type: "text", "data-key": "adb address", "aria-label": tr("Address and port"), placeholder: "192.168.1.5:41234", value: folder.address ?? "", oninput: (event) => (folder.address = event.target.value) }),
          h("input", { type: "text", "data-key": "adb code", "aria-label": tr("Pairing code"), placeholder: tr("Code, when pairing"), value: folder.code ?? "", oninput: (event) => (folder.code = event.target.value) }),
          h("button", { type: "submit", "data-key": "adb connect" }, tr("Pair or connect")),
        ),
      ),
    ),
  );
}

const unplugged = tr("Slate uses the cable by itself as soon as the device is plugged into this PC. The first time, allow USB debugging on it: in its settings tap Build number seven times, then switch on USB debugging under Developer options.");
const DOWNLOAD = "github.com/Project-Graphite/slate/releases/latest";

const joining = (addresses) =>
  h(
    "div",
    { class: "joining" },
    h("img", { src: "/app-code.svg", alt: tr("A code that opens the download of the app") }),
    h(
      "ol",
      null,
      h("li", null, words(tr("Get the app"), tr("Point the camera of the phone or tablet at this code, or open {address} on it, and install Slate.apk.", { address: DOWNLOAD }))),
      h(
        "li",
        null,
        words(
          tr("Open Slate on it and choose {computer}", { computer: store.pc.computer }),
          addresses?.length ? tr("Both have to be in the same network. If this PC is not in the list, type {address} there.", { address: addresses.join(` ${tr("or")} `) }) : tr("Both have to be in the same network."),
        ),
      ),
      h("li", null, words(tr("Compare the code"), tr("Both show the same six digits. Then press Pair here."))),
    ),
  );

const AFTERWARDS = ["weather", "voice"];

const routes = { usb: tr("Connected by USB cable"), wifi: tr("Connected over Wi-Fi"), adb: tr("Connected through adb") };

export function tablets() {
  let renaming = null;
  let asked;
  let heard;
  let ticking;
  let reach;
  const look = async () => {
    const [reply] = await Promise.all([pc({ do: "devices.reach" }), ...AFTERWARDS.map((id) => pc({ do: "mods.check", id }))]);
    reach = reply.ok ? reply.v : null;
    view.draw();
  };
  const view = sheet(tr("Devices"), (draw) => {
    const { tablets: known, pairing, usb, mods } = store.pc;
    clearTimeout(ticking);
    if (heard !== pairing) {
      heard = pairing;
      asked = Date.now();
    }
    const left = Math.max(0, pairing.seconds - Math.round((Date.now() - asked) / 1000));
    if (left > 0) ticking = setTimeout(draw, 1000);
    const unfinished = known.length ? mods.filter((one) => AFTERWARDS.includes(one.id) && one.state === "setup") : [];
    return [
      reach?.blocked && !known.some((tablet) => tablet.by === "wifi")
        ? h(
            "div",
            { class: "notice" },
            h("span", null, tr("Windows keeps phones and tablets out of this PC in the network it is in now.")),
            " ",
            slow("admit", tr("Let them in"), tr("Waiting for Windows"), async () => {
              await pc({ do: "devices.admit" });
              await look();
            }),
          )
        : null,
      pairing.code
        ? group(
            tr("Waiting to pair"),
            row(
              [h("strong", null, pairing.name), h("p", { class: "code" }, pairing.code), h("p", null, tr("Pair it only if the device shows this code."))],
              button("accept", tr("Pair"), () => pc({ do: "pairing.answer", accept: true }), "strong"),
              button("decline", tr("Decline"), () => pc({ do: "pairing.answer", accept: false })),
            ),
          )
        : null,
      group(
        known.length ? tr("Paired") : tr("Pair a phone or tablet"),
        known.length
          ? known.map((tablet) =>
              renaming === tablet.id
                ? h(
                    "form",
                    {
                      class: "row",
                      onsubmit: async (event) => {
                        event.preventDefault();
                        if ((await pc({ do: "tablet.rename", id: tablet.id, name: event.target.elements.name.value })).ok) renaming = null;
                        draw();
                      },
                    },
                    h("div", { class: "words" }, h("input", { type: "text", name: "name", "data-key": "rename", "aria-label": tr("Device name"), maxlength: 40, value: tablet.name })),
                    h("button", { type: "submit", class: "strong", "data-key": "rename save" }, tr("Save")),
                    button("rename cancel", tr("Cancel"), () => ((renaming = null), draw()), "quiet"),
                  )
                : row(
                    words(
                      tablet.name,
                      [
                        tablet.connected ? routes[tablet.by] : tr("Not connected"),
                        !tablet.newer ? null : tablet.updates ? tr("Its app is older than Slate on this PC") : tr("Its app is older than Slate on this PC. Open {address} on it and install the new one", { address: DOWNLOAD }),
                      ]
                        .filter(Boolean)
                        .join(". "),
                    ),
                    h("span", { class: tablet.connected ? "dot on" : "dot" }),
                    tablet.newer && tablet.updates ? button(`update ${tablet.id}`, tr("Update the app"), () => pc({ do: "tablet.update", id: tablet.id }), "strong") : null,
                    h(
                      "select",
                      { "data-key": `access ${tablet.id}`, "aria-label": tr("What {name} may do", { name: tablet.name }), value: tablet.access, onchange: (event) => pc({ do: "tablet.access", id: tablet.id, access: event.target.value }) },
                      access.map(([value, label]) => h("option", { value }, label)),
                    ),
                    button(`rename ${tablet.id}`, tr("Rename"), () => {
                      renaming = tablet.id;
                      draw();
                      document.querySelector('[data-key="rename"]').select();
                    }),
                    button(`forget ${tablet.id}`, tr("Forget"), () => confirm(tr('Forget "{name}"? It has to be paired again.', { name: tablet.name })) && pc({ do: "tablet.forget", id: tablet.id }), "danger"),
                  ),
            )
          : joining(reach?.addresses),
        known.length
          ? row(
              words(tr("Another phone or tablet"), left > 0 ? tr("It can ask to pair for {seconds} seconds more.", { seconds: left }) : tr("Lets one more device ask to pair for three minutes.")),
              button("pair", tr("Pair a device"), () => pc({ do: "pair" })),
            )
          : null,
        known.length && left > 0 ? joining(reach?.addresses) : null,
      ),
      unfinished.length
        ? group(
            tr("Left to set up"),
            unfinished.map((one) => row(words(tr(one.name), tr(one.words)), button(`finish ${one.id}`, tr("Set up"), () => (location.hash = one.id === "voice" ? "voice" : `mods/${one.id}`)))),
          )
        : null,
      group(
        null,
        row(
          words(tr("USB cable"), !usb.on ? tr("Uses the cable as soon as a device is plugged into this PC, and Wi-Fi when it is not.") : usb.status ? tr(usb.status) : usb.found.map(cabled).join(". ") || unplugged, Boolean(usb.status)),
          toggle("usb on", tr("USB cable"), usb.on, (on) => pc({ do: "mod", id: "usb", on })),
        ),
        known.length ? row(words(tr("Rest the screens"), tr("Dims every connected device until it is touched.")), button("rest devices", tr("Rest"), () => pc({ do: "devices.rest" }))) : null,
      ),
    ];
  });
  return { ...view, enter: look };
}

export function serviceForms(ids) {
  let open = null;
  let saving = false;
  return (draw) => {
    const all = store.pc.services.filter((service) => ids.includes(service.id));
    const edit = (service, entry) => {
      open = { service: service.id, id: entry?.id ?? null, values: { ...entry?.values }, secrets: entry?.secrets ?? {} };
      draw();
    };
    const state = (entry) => (entry.ok === null ? tr("Set up") : tr(entry.said));
    const line = (service, entry) =>
      open?.service === service.id && open.id === entry.id
        ? form(service)
        : row(
            words(service.many ? `${tr(service.name)}: ${entry.title}` : tr(service.name), state(entry), entry.ok === false),
            h("span", { class: entry.ok === false ? "dot bad" : "dot on" }),
            slow(`check ${entry.id}`, entry.ok === false ? tr("Try again") : tr("Check"), tr("Checking"), () => pc({ do: "service.check", service: service.id, id: entry.id })),
            button(`edit ${entry.id}`, tr("Edit"), () => edit(service, entry)),
            button(`remove ${entry.id}`, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name: service.many ? entry.title : tr(service.name) })) && pc({ do: "service.remove", service: service.id, id: entry.id }), "danger"),
          );
    const add = (service) =>
      open?.service === service.id && open.id === null
        ? form(service)
        : service.many || !service.entries.length
          ? row(
              words(service.entries.length ? tr("Another {name}", { name: tr(service.name) }) : tr(service.name), tr(service.about)),
              service.page ? button(`page ${service.id}`, service.paste ? tr("Open the page") : tr("Where to get it"), () => pc({ do: "service.page", service: service.id }), service.paste ? null : "quiet") : null,
              service.paste
                ? slow(`paste ${service.id}`, tr("Paste"), tr("Waiting for you"), () => pc({ do: "service.paste", service: service.id }), "strong")
                : button(`add ${service.id}`, service.many ? tr("Add") : tr("Set up"), () => edit(service, null)),
            )
          : null;
    const control = (service, one) => {
      const key = `${service.id} ${one.key}`;
      const value = open.values[one.key] ?? "";
      const typed = (event) => (open.values[one.key] = event.target.value);
      const label = one.needed ? tr(one.title) : tr("{title} (optional)", { title: tr(one.title) });
      if (one.kind === "switch") return h("label", { class: "field" }, h("span", null, tr(one.title)), toggle(key, tr(one.title), value === "yes", (on) => (open.values[one.key] = on ? "yes" : "no")));
      if (one.kind === "pick") return field(label, h("select", { "data-key": key, value, onchange: typed }, h("option", { value: "" }, tr("Choose")), one.choices.map(([id, name]) => h("option", { value: id }, tr(name)))));
      if (one.kind === "lines") return field(label, h("textarea", { "data-key": key, placeholder: tr(one.hint), value, oninput: typed }));
      const hint = one.kind === "secret" && open.secrets[one.key] ? tr("Saved. Type to replace it") : tr(one.hint);
      return field(label, h("input", { type: one.kind === "secret" ? "password" : "text", "data-key": key, placeholder: hint, autocomplete: "off", value, oninput: typed }));
    };
    const form = (service) =>
      h(
        "form",
        {
          class: "editor",
          onsubmit: async (event) => {
            event.preventDefault();
            saving = true;
            draw();
            const reply = await pc({ do: "service.save", service: service.id, id: open.id, values: open.values });
            saving = false;
            if (reply.ok || reply.error?.startsWith("Saved")) open = null;
            draw();
          },
        },
        h("h2", null, tr(service.name)),
        service.help ? h("p", { class: "hint" }, tr(service.help)) : null,
        service.fields.map((one) => control(service, one)),
        h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "service save", disabled: saving }, saving ? tr("Saving") : tr("Save")), button("service cancel", tr("Cancel"), () => ((open = null), draw()), "quiet")),
      );
    return h("div", { class: "list" }, all.map((service) => [service.entries.map((entry) => line(service, entry)), add(service)]));
  };
}

export function discordPanel() {
  const paste = (key, kind, waits) =>
    waits
      ? h("button", { type: "button", "data-key": key, disabled: true }, tr("Paste"))
      : slow(key, tr("Paste"), tr("Waiting for Discord"), async () => (await pc({ do: "discord.paste" })).ok && pc({ do: "mods.check", id: "discord" }), kind);
  return () => {
    const { app, begun, why, fix } = store.pc.discord;
    return h(
      "div",
      { class: "list" },
      app
        ? row(
            words("Discord", why ? tr(why) : tr("Connected"), Boolean(fix)),
            fix ? slow("discord fix", tr(fix.title), tr("Waiting for Discord"), () => pc({ do: "routine", message: { act: fix.act } }), "strong") : null,
            button("discord disconnect", tr("Disconnect"), () => confirm(tr("Disconnect Discord?")) && pc({ do: "discord.disconnect" }), "danger"),
          )
        : [
            row(words(tr("Make an application at Discord"), tr("Discord lets a program join your call only through an application of your own. Any name will do.")), button("discord page", tr("Open the page"), () => pc({ do: "discord.page" }), begun ? null : "strong")),
            row(words(tr("Copy its application ID"), tr("Its OAuth2 page opens then, with the redirect address on your clipboard.")), paste("discord id", null, false)),
            row(words(tr("Paste the address as a redirect, save, and copy the client secret"), tr("Discord then asks once whether Slate may join in. Press Authorize there.")), paste("discord secret", "strong", !begun)),
          ],
    );
  };
}

const places = [
  ["top-start", tr("Top left")],
  ["top", tr("Top")],
  ["top-end", tr("Top right")],
  ["bottom-start", tr("Bottom left")],
  ["bottom", tr("Bottom")],
  ["bottom-end", tr("Bottom right")],
];

const home = (place) => ({ place, across: place.includes("-") ? 16 : 0, down: 16 });

const actionNames = {
  keys: tr("Key press"),
  link: tr("Open link"),
  command: tr("Command"),
  agenda: tr("Calendar"),
  calendar: tr("Calendars"),
  end: tr("End process"),
  place: tr("Weather place"),
};

const actionName = (act) => {
  const family = act.split(".")[0];
  return actionNames[family] ?? tr(store.pc.mods.find((one) => one.actions.includes(family))?.name ?? act);
};

export function actions() {
  return sheet(tr("Notifications"), () => {
    const { notify, overlay, screens, done } = store.pc;
    const known = [["", tr("The one in use")], ["main", tr("The main one")], ...screens.map((screen) => [screen.id, `${screen.name} (${screen.detail})`])];
    if (!known.some(([id]) => id === overlay.screen)) known.push([overlay.screen, tr("One that is not connected, so the main one")]);
    const start = home(overlay.place);
    const moved = overlay.across !== start.across || overlay.down !== start.down;
    const change = (part) => pc({ do: "overlay", overlay: { ...overlay, ...part } });
    const choice = (key, title, detail, choices, value, set) =>
      row(
        words(title, detail),
        h("select", { "data-key": key, "aria-label": title, value, onchange: (event) => change(set(event.target.value)) }, choices.map(([id, label]) => h("option", { value: id }, label))),
      );
    const clock = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    return [
      group(
        tr("On this PC's screen, for all Graphite apps"),
        row(words(tr("Results"), tr("Shows here whether what you did on the device really worked. “Say when something worked”, in the device settings, chooses which.")), toggle("notify", tr("Results"), notify, (on) => pc({ do: "notify", on }))),
        row(words(tr("Place")), h("div", { class: "places", role: "group", "aria-label": tr("Place") }, places.map(([id, label]) => pressed(`overlay ${id}`, label, id === overlay.place && !moved, () => change(home(id)), "quiet", h("i"), h("b", null, h("u"), h("s")))))),
        choice("overlay screen", tr("Screen"), null, known, overlay.screen, (screen) => ({ screen })),
        row(words(tr("Over full-screen games and videos")), toggle("overlay games", tr("Over full-screen games and videos"), overlay.games, (games) => change({ games }))),
        row(
          words(tr("Anywhere else"), tr("Show a message and drag it to where you want them, also to another screen.")),
          moved ? button("overlay back", tr("Back to its corner"), () => change(start)) : null,
          button("overlay try", tr("Show one"), () => change({})),
        ),
      ),
      group(
        tr("Since Slate started"),
        done.length
          ? done.map((entry) =>
              row(
                words(tr(entry.said), `${actionName(entry.act)}, ${clock.format(entry.at)}${entry.ok ? "" : `, ${tr("did not happen")}`}`, !entry.ok),
                h("span", { class: entry.ok ? "dot on" : "dot bad" }),
              ),
            )
          : h("p", { class: "empty" }, tr("Nothing yet. Actions from your devices appear here with what happened.")),
      ),
    ];
  });
}

function splitArguments(text) {
  return [...text.matchAll(/"([^"]*)"|(\S+)/g)].map((match) => match[1] ?? match[2]);
}

const joinArguments = (args) => args.map((arg) => (/\s|^$/.test(arg) ? `"${arg}"` : arg)).join(" ");

const commandSwitches = [
  ["terminal", tr("Run in a terminal you can see")],
  ["output", tr("Show its output on the device")],
  ["value", tr("Show the last number it prints on its key")],
  ["confirm", tr("Hold the key to run it")],
];

export function commands() {
  let form = null;
  const said = {};
  return sheet(tr("Commands"), (draw) => {
    const follow = async (name) => {
      const reply = await pc({ do: "command.output", name });
      if (!reply.ok) return;
      said[name] = reply.v.lines.join("\n");
      draw();
      if (reply.v.running && location.hash === "#commands") setTimeout(() => follow(name), 1000);
    };
    const test = async (name) => {
      await pc({ do: "command.test", name });
      follow(name);
    };
    const all = Object.entries(store.pc.commands);
    const open = (name, command) => {
      form = {
        old: name,
        name: name ?? "",
        path: command?.path ?? "",
        args: joinArguments(command?.args ?? []),
        folder: command?.folder ?? "",
        every: String(command?.every || ""),
        limit: String(command?.limit || ""),
        check: joinArguments(command?.check ?? []),
        off: joinArguments(command?.off ?? []),
        range: (command?.range ?? []).join(" "),
      };
      for (const [key] of commandSwitches) form[key] = command?.[key] ?? false;
      draw();
      document.querySelector('[data-key="name"]')?.focus({ preventScroll: true });
      document.querySelector("form.editor")?.scrollIntoView({ block: "start" });
    };
    const input = (label, key, placeholder) =>
      field(label, h("input", { type: "text", "data-key": key, placeholder, value: form[key], oninput: (event) => (form[key] = event.target.value) }));
    const body = () => {
      const range = form.range.split(/[\s,]+/).filter(Boolean).map(Number);
      return {
        ...form,
        do: "command.save",
        args: splitArguments(form.args),
        off: splitArguments(form.off),
        check: splitArguments(form.check),
        every: Number(form.every) || 0,
        limit: Number(form.limit) || 0,
        range: range.length >= 2 ? [range[0], range[1], range[2] ?? 1] : null,
      };
    };
    return [
      h("p", { class: "hint" }, tr("Programs and scripts a key on a device can run. The device only chooses from this list.")),
      group(
        null,
        all.length
          ? all.map(([name, command]) =>
              row(
                words(name, [command.path, joinArguments(command.args ?? [])].join(" ").trim()),
                slow(`test ${name}`, tr("Test"), tr("Running"), () => test(name)),
                button(`edit ${name}`, tr("Edit"), () => open(name, command)),
                button(`remove ${name}`, tr("Remove"), () => confirm(tr('Remove "{name}"?', { name })) && pc({ do: "command.remove", name }), "danger"),
                said[name] ? h("pre", null, said[name]) : null,
              ),
            )
          : h("p", { class: "empty" }, tr("No commands yet.")),
      ),
      form
        ? h(
            "form",
            {
              class: "editor",
              onsubmit: async (event) => {
                event.preventDefault();
                const reply = await pc(body());
                if (reply.ok) form = null;
                draw();
              },
            },
            h("h2", null, form.old ? tr("Edit {name}", { name: form.old }) : tr("New command")),
            input(tr("Name"), "name", tr("Backup")),
            input(tr("Program or script"), "path", "C:\\Tools\\backup.exe"),
            input(tr("Arguments"), "args", "--fast \"D:\\My files\""),
            input(tr("Working folder (optional)"), "folder", ""),
            commandSwitches.map(([key, label]) => h("label", null, h("input", { type: "checkbox", "data-key": key, checked: form[key], onchange: (event) => (form[key] = event.target.checked) }), ` ${label}`)),
            input(tr("Run again every so many seconds, while shown (optional)"), "every", "30"),
            input(tr("Stop it after so many seconds (optional)"), "limit", "60"),
            input(tr("On and off: a command that succeeds while it is on (optional)"), "check", "tasklist /fi ..."),
            input(tr("On and off: arguments that switch it off (optional)"), "off", "--off"),
            input(tr("Takes a number for {value}: lowest, highest, step (optional)"), "range", "0 100 1"),
            h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "save" }, tr("Save command")), button("cancel", tr("Cancel"), () => ((form = null), draw()), "quiet")),
          )
        : h("div", { class: "actions" }, button("add", tr("Add a command"), () => open(undefined), "strong")),
    ];
  });
}

const leads = [
  [-1, tr("Off")],
  [0, tr("At the start")],
  [5, tr("5 minutes before")],
  [10, tr("10 minutes before")],
  [15, tr("15 minutes before")],
  [30, tr("30 minutes before")],
  [60, tr("1 hour before")],
];

function calendarSection(known, change, why, again) {
  if (!known) return group(tr("Calendar"), why ? failure(why, again) : h("p", { class: "empty" }, tr("Reading the calendars.")));
  return group(
    tr("Calendar"),
    row(
      words(tr("Remind before an event"), tr("Shown on the PC and on every connected device.")),
      h("select", { "data-key": "lead", "aria-label": tr("Remind before an event"), value: String(known.lead), onchange: (event) => change({ act: "calendar.lead", minutes: Number(event.target.value) }) }, leads.map(([value, label]) => h("option", { value: String(value) }, label))),
    ),
    row(words(tr("Reminder sound"), tr("Played by the device.")), toggle("reminder sound", tr("Reminder sound"), known.sound, (on) => change({ act: "calendar.sound", on }))),
    known.calendars.map((one) =>
      row(
        words(one.name, tr(one.about)),
        h("select", { "data-key": `colour ${one.id}`, "aria-label": tr("Colour of {name}", { name: one.name }), value: one.colour ?? "", onchange: (event) => change({ act: "calendar.colour", calendar: one.id, colour: event.target.value }) }, known.colours.map(([value, label]) => h("option", { value }, tr(label)))),
        toggle(`shown ${one.id}`, tr("Show {name}", { name: one.name }), one.shown, (shown) => change({ act: "calendar.show", calendar: one.id, shown })),
      ),
    ),
    known.problems.map((problem) => row(words(tr("Not read"), tr(problem), true))),
    known.calendars.length ? null : h("p", { class: "empty" }, tr("Add a calendar link below.")),
  );
}

export function calendarPanel(draw) {
  let calendars = null;
  let why = null;
  const calendar = (message) => pc({ do: "calendar", message });
  const load = async () => {
    const reply = await calendar({ act: "agenda.calendars" });
    calendars = reply.ok ? reply.v : null;
    why = reply.ok ? null : reply.error;
    draw();
  };
  const change = async (message) => {
    await calendar(message);
    await load();
  };
  load();
  return () => calendarSection(calendars, change, why, load);
}

export function placePanel(draw) {
  let query = store.pc.weather ? "" : Intl.DateTimeFormat().resolvedOptions().timeZone.split("/").at(-1).replaceAll("_", " ");
  let places = null;
  return () => {
    const { weather } = store.pc;
    return group(
      null,
      row([
        words(weather ? weather.name : tr("No place yet"), weather ? tr("Your devices show the weather for this place.") : tr("Search for a place to show its weather on your devices.")),
        h(
          "form",
          {
            class: "entry",
            onsubmit: async (event) => {
              event.preventDefault();
              if (!query.trim()) return;
              const reply = await pc({ do: "places", query });
              places = reply.ok ? reply.v : null;
              draw();
            },
          },
          h("input", { type: "search", "data-key": "query", "aria-label": tr("Search for a place"), placeholder: tr("City or town"), value: query, oninput: (event) => (query = event.target.value) }),
          h("button", { type: "submit", "data-key": "search" }, tr("Search")),
        ),
      ]),
      places && !places.length ? h("p", { class: "empty" }, tr("No place has that name.")) : null,
      (places ?? []).map((place, index) =>
        row(
          words(place.name, place.region),
          button(`place ${index}`, tr("Use"), async () => {
            if ((await pc({ do: "place", place: { name: place.name, latitude: place.latitude, longitude: place.longitude } })).ok) places = null;
            await pc({ do: "mods.check", id: "weather" });
          }),
        ),
      ),
    );
  };
}

export function sensorsPanel() {
  return () => {
    const { sensors } = store.pc;
    return group(
      null,
      row(
        words(
          sensors.on ? tr("CPU temperature is on") : tr("CPU temperature is off"),
          sensors.on
            ? tr("A small helper with administrator rights reads it, only while something shows it.")
            : sensors.driver
              ? tr("Windows asks once for permission, then Slate reads it through a small helper.")
              : tr("First install the PawnIO driver, then switch this on. Not needed when LibreHardwareMonitor or MSI Afterburner already runs."),
        ),
        sensors.on || sensors.driver ? null : button("driver page", tr("Get PawnIO"), () => pc({ do: "sensors.driver" })),
        sensors.on
          ? button("sensors off", tr("Switch off"), () => pc({ do: "sensors.switch", on: false }), "danger")
          : button("sensors on", tr("Switch on"), () => pc({ do: "sensors.switch", on: true }), "strong"),
      ),
    );
  };
}

export function extraScreenPanel() {
  return () => {
    const { extrascreen } = store.pc;
    return group(
      null,
      row(
        words(
          extrascreen.on ? tr("The screen driver is installed") : tr("The screen driver is not installed"),
          !extrascreen.on
            ? tr("Windows needs a driver for one more screen. Slate brings Virtual Display Driver along, which is signed and open source. Windows asks for permission once, and may ask whether you trust SignPath Foundation.")
            : extrascreen.ours
              ? tr("Add the Extra screen page on your device and press Start there. Move the screen in the display settings of Windows.")
              : tr("It was there before Slate, so Slate uses it and leaves it installed."),
        ),
        !extrascreen.on
          ? button("extra screen on", tr("Install"), () => pc({ do: "extrascreen.driver", on: true }), "strong")
          : extrascreen.ours
            ? button("extra screen off", tr("Remove"), () => pc({ do: "extrascreen.driver", on: false }), "danger")
            : null,
      ),
      row(
        words(tr("Keep the mouse off it while its page is closed"), tr("The mouse goes there only while the Extra screen page is open on the device. When this is off, a pointer on its page in the dock shows when the mouse is there.")),
        toggle("extra screen mouse", tr("Keep the mouse off it while its page is closed"), !extrascreen.roams, (kept) => pc({ do: "extrascreen.mouse", roams: !kept })),
      ),
    );
  };
}

export function thisPc() {
  return sheet(tr("This PC"), () => {
    const { version, startup, update, services } = store.pc;
    const looks = services.find((one) => one.id === "updates").entries[0];
    return [
      group(
        "Slate",
        row(words(tr("Start with Windows"), tr("Slate waits in the tray after you sign in.")), toggle("startup", tr("Start with Windows"), startup, (on) => pc({ do: "startup", on }))),
        row(words(tr("Log"), tr("What went wrong, and when.")), button("log", tr("Open the log"), () => pc({ do: "log" }))),
        row(words(tr("Settings folder"), tr("Devices, pages, timers, notes and commands.")), button("folder", tr("Open the folder"), () => pc({ do: "folder" }))),
        row(
          words(tr("Version"), update ? tr("{version}. Version {update} is available.", { version, update }) : version),
          slow("update check", tr("Check"), tr("Checking"), () => pc({ do: "update.check" })),
          update ? slow("update install", tr("Install"), tr("Installing"), () => pc({ do: "update.install" }), "strong") : null,
        ),
        row(words(tr("Look for updates"), tr("Asks GitHub once a day for a newer Slate, and nothing is installed until you choose it here.")), toggle("updates", tr("Look for updates"), (looks?.values.on ?? "yes") === "yes", (on) => pc({ do: "service.save", service: "updates", id: looks?.id ?? null, values: { on: on ? "yes" : "no" } }))),
      ),
    ];
  });
}
