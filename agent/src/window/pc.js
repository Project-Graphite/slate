import { store, h, glyph, redraw, field, pc, edit, current, toast } from "/app.js";

function sheet(title, content) {
  const element = h("div", { class: "sheet" });
  const draw = () => redraw(element, h("header", null, h("h1", null, title)), content(draw));
  return { element, draw };
}

const group = (title, ...rows) => h("section", { class: "group" }, title ? h("h3", null, title) : null, h("div", { class: "list" }, rows));

const row = (words, ...controls) => h("div", { class: "row" }, h("div", { class: "words" }, words), controls);

const words = (title, detail, bad) => [h("strong", null, title), detail ? h("p", { class: bad ? "bad" : null }, detail) : null];

const toggle = (key, label, on, change, disabled) =>
  h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": key, "aria-label": label, checked: on, disabled, onchange: (event) => change(event.target.checked) });

const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);

export function tabletSettings() {
  return sheet("Device settings", () => {
    const tablet = current();
    const desk = tablet?.desk;
    if (!desk) return h("p", { class: "hint" }, "These appear once the phone or tablet has connected.");
    const groups = [...new Set(desk.settings.map((setting) => setting.group ?? ""))];
    const set = (key, value) => edit({ op: "setting", key, value });
    return [
      tablet.live ? null : h("div", { class: "notice" }, `${tablet.name} is not connected. Changes are kept on this PC and it gets them when it connects.`),
      groups.map((name) =>
        group(
          name,
          desk.settings
            .filter((setting) => (setting.group ?? "") === name)
            .map((setting) => {
              const control = setting.typed !== undefined
                ? h("input", { type: "text", "data-key": setting.key, "aria-label": setting.title, value: setting.value, defaultValue: setting.value, placeholder: setting.typed, onchange: (event) => set(setting.key, event.target.value) })
                : h(
                "select",
                { "data-key": setting.key, "aria-label": setting.title, value: setting.value, onchange: (event) => set(setting.key, event.target.value) },
                setting.choices.map(([value, label]) => h("option", { value }, label)),
              );
              return row(words(setting.title, setting.about), control);
            }),
        ),
      ),
    ];
  });
}

const access = [
  ["everything", "Everything"],
  ["media", "Media and sound only"],
  ["look", "Only look"],
];

function usbSection(folder, draw) {
  const { usb } = store.pc;
  return group(
    "Over a USB cable",
    row(words("Connect over USB", usb.on ? usb.status || "Looking for the tablet" : "Works without Wi-Fi when USB debugging is allowed on the tablet."), toggle("usb on", "Connect over USB", usb.on, (on) => pc({ do: "usb.on", on }))),
    row(
      [
        words("Folder with adb", "Leave empty to use PATH or the Android SDK."),
        h(
          "form",
          {
            class: "entry",
            onsubmit: (event) => {
              event.preventDefault();
              pc({ do: "usb.adb", folder: folder.text ?? usb.adb });
            },
          },
          h("input", { type: "text", "data-key": "adb folder", "aria-label": "Folder with adb", value: folder.text ?? usb.adb, oninput: (event) => (folder.text = event.target.value) }),
          h("button", { type: "submit", "data-key": "adb save" }, "Save"),
        ),
      ],
      button("usb find", "Look for tablets", async () => {
        await pc({ do: "usb.find" });
        draw();
      }),
    ),
    usb.found.map((found) =>
      row(
        words(found.model || found.serial, found.state === "device" ? found.serial : "Allow USB debugging on it"),
        usb.serial === found.serial ? h("span", { class: "dot on" }) : button(`use ${found.serial}`, "Use this one", () => pc({ do: "usb.choose", serial: found.serial })),
      ),
    ),
    row(
      words("Without a cable", "On the device open Developer options, then Wireless debugging. Pair once with the address and code under Pair device with pairing code, then connect with the address on the first screen."),
      h(
        "form",
        {
          class: "entry",
          onsubmit: (event) => {
            event.preventDefault();
            pc(folder.code ? { do: "usb.pair", address: folder.address ?? "", code: folder.code } : { do: "usb.connect", address: folder.address ?? "" });
          },
        },
        h("input", { type: "text", "data-key": "adb address", "aria-label": "Address and port", placeholder: "192.168.1.5:41234", value: folder.address ?? "", oninput: (event) => (folder.address = event.target.value) }),
        h("input", { type: "text", "data-key": "adb code", "aria-label": "Pairing code", placeholder: "Code, when pairing", value: folder.code ?? "", oninput: (event) => (folder.code = event.target.value) }),
        h("button", { type: "submit", "data-key": "adb connect" }, "Pair or connect"),
      ),
    ),
    usb.serial ? row(words("Install Slate on the chosen tablet", "Installs or updates the app that came with this program."), button("usb install", "Install", () => pc({ do: "usb.install" }), "strong")) : null,
  );
}

export function tablets() {
  const folder = {};
  let renaming = null;
  let asked = 0;
  let ticking;
  return sheet("Devices", (draw) => {
    const { tablets: known, pairing } = store.pc;
    clearTimeout(ticking);
    if (pairing.seconds > 0) {
      asked ||= Date.now();
      ticking = setTimeout(draw, 1000);
    } else asked = 0;
    const left = Math.max(0, pairing.seconds - Math.round((Date.now() - asked) / 1000));
    return [
      pairing.code
        ? group(
            "Waiting to pair",
            row(
              [h("strong", null, pairing.name), h("p", { class: "code" }, pairing.code), h("p", null, "Pair it only if the device shows this code.")],
              button("accept", "Pair", () => pc({ do: "pairing.answer", accept: true }), "strong"),
              button("decline", "Decline", () => pc({ do: "pairing.answer", accept: false })),
            ),
          )
        : null,
      group(
        "Paired",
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
                    h("div", { class: "words" }, h("input", { type: "text", name: "name", "data-key": "rename", "aria-label": "Device name", maxlength: 40, value: tablet.name, defaultValue: tablet.name })),
                    h("button", { type: "submit", class: "strong", "data-key": "rename save" }, "Save"),
                    button("rename cancel", "Cancel", () => ((renaming = null), draw()), "quiet"),
                  )
                : row(
                    words(tablet.name, tablet.connected ? "Connected now" : "Not connected"),
                    h("span", { class: tablet.connected ? "dot on" : "dot" }),
                    h(
                      "select",
                      { "data-key": `access ${tablet.id}`, "aria-label": `What ${tablet.name} may do`, value: tablet.access, onchange: (event) => pc({ do: "tablet.access", id: tablet.id, access: event.target.value }) },
                      access.map(([value, label]) => h("option", { value }, label)),
                    ),
                    button(`rename ${tablet.id}`, "Rename", () => ((renaming = tablet.id), draw())),
                    button(`forget ${tablet.id}`, "Forget", () => pc({ do: "tablet.forget", id: tablet.id }), "danger"),
                  ),
            )
          : h("p", { class: "empty" }, "No phone or tablet is paired yet."),
      ),
      group(
        null,
        row(
          words(
            "Pair a device",
            pairing.seconds > 0 ? `Open Slate on the phone or tablet and choose this PC. Open for ${left} seconds more.` : known.length ? "Lets one more device ask to pair for three minutes." : "Open Slate on the phone or tablet and choose this PC.",
          ),
          button("pair", "Pair a device", () => pc({ do: "pair" }), "strong"),
        ),
      ),
      usbSection(folder, draw),
    ];
  });
}

export function connections() {
  let found = null;
  let secret = "";
  const forms = services();
  const view = sheet("Connections", (draw) => [
    h("div", { class: "actions" }, button("check", found === false ? "Checking" : "Check again", check)),
    found
      ? group(
          null,
          found.map((one) =>
            row(
              [
                words(one.name, one.ok ? `Connected. ${one.about}.` : `${one.why}.`, !one.ok),
                one.id === "discord" && !one.saved
                  ? h(
                      "form",
                      {
                        class: "entry",
                        onsubmit: async (event) => {
                          event.preventDefault();
                          if ((await pc({ do: "discord.connect", token: secret })).ok) {
                            secret = "";
                            check();
                          }
                        },
                      },
                      h("input", { type: "password", "data-key": "secret", "aria-label": "Discord client ID and secret", placeholder: "Client ID, a space, then the secret", autocomplete: "off", value: secret, oninput: (event) => (secret = event.target.value) }),
                      h("button", { type: "submit", class: "strong", "data-key": "discord connect" }, "Connect"),
                      button("discord page", "Get them", () => pc({ do: "discord.page" }), "quiet"),
                    )
                  : null,
                one.id === "discord" && !one.saved
                  ? h("p", null, "Create an application there and add the redirect http://127.0.0.1 under OAuth2.")
                  : null,
              ],
              h("span", { class: one.ok ? "dot on" : "dot bad" }),
              one.id === "discord" && !one.ok && one.saved
                ? button("discord sign in", "Sign in", () => discord({ do: "discord.connect" }))
                : null,
              one.id === "discord" && one.saved ? button("discord disconnect", "Disconnect", () => discord({ do: "discord.disconnect" }), "danger") : null,
            ),
          ),
        )
      : h("p", { class: "hint" }, "Checking what Slate can reach on this PC."),
    forms(draw),
  ]);
  async function discord(body) {
    await pc(body);
    check();
  }
  async function check() {
    found = found ? found : false;
    const reply = await pc({ do: "connections" });
    found = reply.ok ? reply.v : null;
    view.draw();
  }
  check();
  return view;
}

function services() {
  let open = null;
  let query = "";
  return (draw) => {
    const text = query.trim().toLowerCase();
    const all = store.pc.services.filter((service) => [service.name, service.about, service.group].some((words) => words.toLowerCase().includes(text)));
    const edit = (service, entry) => {
      open = { service: service.id, id: entry?.id ?? null, values: { ...entry?.values }, secrets: entry?.secrets ?? {} };
      draw();
    };
    const state = (entry) => (entry.ok === null ? "Set up" : entry.said);
    const line = (service, entry) =>
      open?.service === service.id && open.id === entry.id
        ? form(service)
        : row(
            words(service.many ? `${service.name}: ${entry.title}` : service.name, state(entry), entry.ok === false),
            h("span", { class: entry.ok === false ? "dot bad" : "dot on" }),
            button(`check ${entry.id}`, "Check", () => pc({ do: "service.check", service: service.id, id: entry.id })),
            button(`edit ${entry.id}`, "Edit", () => edit(service, entry)),
            button(`remove ${entry.id}`, "Remove", () => pc({ do: "service.remove", service: service.id, id: entry.id }), "danger"),
          );
    const add = (service) =>
      open?.service === service.id && open.id === null
        ? form(service)
        : service.many || !service.entries.length
          ? row(
              words(service.entries.length ? `Another ${service.name}` : service.name, service.about),
              service.page ? button(`page ${service.id}`, "Where to get it", () => pc({ do: "service.page", service: service.id }), "quiet") : null,
              button(`add ${service.id}`, service.many ? "Add" : "Set up", () => edit(service, null)),
            )
          : null;
    const control = (service, one) => {
      const key = `${service.id} ${one.key}`;
      const value = open.values[one.key] ?? "";
      const typed = (event) => (open.values[one.key] = event.target.value);
      const label = one.needed ? one.title : `${one.title} (optional)`;
      if (one.kind === "switch") return h("label", { class: "field" }, h("span", null, one.title), toggle(key, one.title, value === "yes", (on) => (open.values[one.key] = on ? "yes" : "no")));
      if (one.kind === "pick") return field(label, h("select", { "data-key": key, value, onchange: typed }, h("option", { value: "" }, "Choose"), one.choices.map(([id, name]) => h("option", { value: id }, name))));
      if (one.kind === "lines") return field(label, h("textarea", { "data-key": key, placeholder: one.hint, value, oninput: typed }));
      const hint = one.kind === "secret" && open.secrets[one.key] ? "Saved. Type to replace it" : one.hint;
      return field(label, h("input", { type: one.kind === "secret" ? "password" : "text", "data-key": key, placeholder: hint, autocomplete: "off", value, oninput: typed }));
    };
    const form = (service) =>
      h(
        "form",
        {
          class: "editor",
          onsubmit: async (event) => {
            event.preventDefault();
            const reply = await pc({ do: "service.save", service: service.id, id: open.id, values: open.values });
            if (reply.ok || reply.error?.startsWith("Saved")) open = null;
            draw();
          },
        },
        h("h2", null, service.name),
        service.help ? h("p", { class: "hint" }, service.help) : null,
        service.fields.map((one) => control(service, one)),
        h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "service save" }, "Save"), button("service cancel", "Cancel", () => ((open = null), draw()), "quiet")),
      );
    if (!store.pc.services.length) return null;
    return [
      h("input", { type: "search", "data-key": "find service", "aria-label": "Search services", placeholder: "Search services", value: query, oninput: (event) => ((query = event.target.value), draw()) }),
      [...new Set(all.map((service) => service.group))].map((name) =>
        group(
          name,
          all.filter((service) => service.group === name).map((service) => [service.entries.map((entry) => line(service, entry)), add(service)]),
        ),
      ),
    ];
  };
}

export function approvals() {
  let known = null;
  const view = sheet("Approvals", () => {
    if (!known) return h("p", { class: "hint" }, "Looking for agents");
    const change = async (body) => {
      await pc(body);
      load();
    };
    const card = (agent) => {
      const save = (values) => change({ do: "approvals.save", agent: agent.id, ...values });
      const check = (key, title, on) => row(words(title), toggle(`${agent.id} ${key}`, `${agent.name}: ${title}`, on, (value) => save({ [key]: value })));
      const state = agent.beacon ? "Beacon answers these, so Slate leaves them to Beacon." : !agent.found && !agent.on ? "Not found on this PC." : `${agent.about}.`;
      return group(
        null,
        row(
          words(agent.name, state),
          agent.on
            ? button(`off ${agent.id}`, "Turn off", () => change({ do: "approvals.off", agent: agent.id }), "danger")
            : h("button", { type: "button", "data-key": `on ${agent.id}`, class: "strong", disabled: agent.beacon || !agent.found, onclick: () => change({ do: "approvals.on", agent: agent.id }) }, "Turn on"),
        ),
        agent.files.length
          ? row([
              h("p", null, agent.on ? "Slate changed:" : "Turning it on changes:"),
              agent.files.map((file) => h("p", { class: "hint" }, file)),
              h("details", null, h("summary", null, "What Slate adds"), h("pre", null, agent.adds)),
            ])
          : null,
        agent.on
          ? [
              row(
                words("Seconds to answer", "After this the question goes back to the terminal."),
                h("input", { type: "number", "data-key": `${agent.id} seconds`, "aria-label": `${agent.name}: seconds to answer`, min: 10, max: 3600, value: agent.seconds, onchange: (event) => save({ seconds: Number(event.target.value) }) }),
              ),
              check("away", "Only when I am away from the PC", agent.away),
              agent.canReply ? check("reply", "Offer a reply when a turn ends", agent.reply) : null,
              agent.canWsl ? check("wsl", "Also in running Linux distributions", agent.wsl) : null,
            ]
          : null,
      );
    };
    return [
      h("p", { class: "hint" }, "Answer agents from the tablet. Everything is off until you turn it on, one agent at a time. Settings files are copied first, and turning an agent off removes only what Slate added."),
      known.agents.map(card),
      known.remembered.length
        ? group(
            "Allowed without asking",
            known.remembered.map(([folder, tool]) => row(words(tool, folder))),
            row(words("Ask again for all of these"), button("forget remembered", "Forget", () => change({ do: "approvals.forget" }), "danger")),
          )
        : null,
    ];
  });
  async function load() {
    const reply = await pc({ do: "approvals.list" });
    if (reply.ok) known = reply.v;
    view.draw();
  }
  load();
  return view;
}

const actionNames = {
  keys: "Key press",
  link: "Open link",
  command: "Command",
  strata: "Strata",
  calendar: "Calendars",
  end: "End process",
  place: "Weather place",
  tablet: "Tablet",
};

const actionName = (act) => {
  const family = act.split(".")[0];
  return actionNames[family] ?? store.pc.features.find((one) => one.actions.includes(family))?.name ?? act;
};

export function actions() {
  return sheet("Action results", () => {
    const { notify, done } = store.pc;
    const clock = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    return [
      group(null, row(words("Windows notification", "Shows here whether what you did on the device really worked. The device setting “Say so” chooses which results."), toggle("notify", "Windows notification", notify, (on) => pc({ do: "notify", on })))),
      group(
        "Since Slate started",
        done.length
          ? done.map((entry) =>
              row(
                words(entry.said, `${actionName(entry.act)}, ${clock.format(entry.at)}${entry.ok ? "" : ", did not happen"}`, !entry.ok),
                h("span", { class: entry.ok ? "dot on" : "dot bad" }),
              ),
            )
          : h("p", { class: "empty" }, "Nothing yet. Actions from your devices appear here with what happened."),
      ),
    ];
  });
}

export function features() {
  return sheet("Features", () => {
    const all = store.pc.features;
    return [
      h("p", { class: "hint" }, "Turn off what you don't use. The PC stops reading it, and its widgets and keys leave the tablet's lists. Widgets already on a page say they are off."),
      [...new Set(all.map((one) => one.group))].map((name) =>
        group(
          name,
          all.filter((one) => one.group === name).map((one) => row(words(one.name, one.about), toggle(`feature ${one.id}`, one.name, one.on, (on) => pc({ do: "feature", id: one.id, on })))),
        ),
      ),
    ];
  });
}

function splitArguments(text) {
  return [...text.matchAll(/"([^"]*)"|(\S+)/g)].map((match) => match[1] ?? match[2]);
}

const joinArguments = (args) => args.map((arg) => (/\s|^$/.test(arg) ? `"${arg}"` : arg)).join(" ");

const commandSwitches = [
  ["terminal", "Run in a terminal you can see"],
  ["output", "Show its output on the tablet"],
  ["value", "Show the last number it prints on its key"],
  ["confirm", "Hold the key to run it"],
];

export function commands() {
  let form = null;
  return sheet("Commands", (draw) => {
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
      h("p", { class: "hint" }, "Programs and scripts a key on a device can run. The device only chooses from this list."),
      group(
        null,
        all.length
          ? all.map(([name, command]) =>
              row(
                words(name, [command.path, joinArguments(command.args ?? [])].join(" ").trim()),
                button(`test ${name}`, "Test", () => pc({ do: "command.test", name })),
                button(`edit ${name}`, "Edit", () => open(name, command)),
                button(`remove ${name}`, "Remove", () => pc({ do: "command.remove", name }), "danger"),
              ),
            )
          : h("p", { class: "empty" }, "No commands yet."),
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
            h("h2", null, form.old ? `Edit ${form.old}` : "New command"),
            input("Name", "name", "Backup"),
            input("Program or script", "path", "C:\\Tools\\backup.exe"),
            input("Arguments", "args", "--fast \"D:\\My files\""),
            input("Working folder (optional)", "folder", ""),
            commandSwitches.map(([key, label]) => h("label", null, h("input", { type: "checkbox", "data-key": key, checked: form[key], onchange: (event) => (form[key] = event.target.checked) }), ` ${label}`)),
            input("Run again every so many seconds, while shown (optional)", "every", "30"),
            input("Stop it after so many seconds (optional)", "limit", "60"),
            input("On and off: a command that succeeds while it is on (optional)", "check", "tasklist /fi ..."),
            input("On and off: arguments that switch it off (optional)", "off", "--off"),
            input("Takes a number for {value}: lowest, highest, step (optional)", "range", "0 100 1"),
            h("div", { class: "actions" }, h("button", { type: "submit", class: "strong", "data-key": "save" }, "Save command"), button("cancel", "Cancel", () => ((form = null), draw()), "quiet")),
          )
        : h("div", { class: "actions" }, button("add", "Add a command", () => open(undefined), "strong")),
    ];
  });
}

const leads = [
  [-1, "Off"],
  [0, "At the start"],
  [5, "5 minutes before"],
  [10, "10 minutes before"],
  [15, "15 minutes before"],
  [30, "30 minutes before"],
  [60, "1 hour before"],
];

function calendarSection(known, change) {
  if (!known) return group("Calendar", h("p", { class: "empty" }, "Reading the calendars."));
  return group(
    "Calendar",
    row(
      words("Remind before an event", "Shown on the PC and on every connected tablet."),
      h("select", { "data-key": "lead", "aria-label": "Remind before an event", value: String(known.lead), onchange: (event) => change({ act: "calendar.lead", minutes: Number(event.target.value) }) }, leads.map(([value, label]) => h("option", { value: String(value) }, label))),
    ),
    row(words("Reminder sound", "Played by the tablet."), toggle("reminder sound", "Reminder sound", known.sound, (on) => change({ act: "calendar.sound", on }))),
    known.calendars.map((one) =>
      row(
        words(one.name, one.about),
        h("select", { "data-key": `colour ${one.id}`, "aria-label": `Colour of ${one.name}`, value: one.colour ?? "", onchange: (event) => change({ act: "calendar.colour", calendar: one.id, colour: event.target.value }) }, known.colours.map(([value, label]) => h("option", { value }, label))),
        toggle(`shown ${one.id}`, `Show ${one.name}`, one.shown, (shown) => change({ act: "calendar.show", calendar: one.id, shown })),
      ),
    ),
    known.problems.map((why) => row(words("Not read", why, true))),
    known.calendars.length ? null : h("p", { class: "empty" }, "Add Strata or a calendar link under Connections."),
  );
}

export function thisPc() {
  let query = "";
  let places = null;
  let calendars = null;
  const calendar = async (message) => pc({ do: "calendar", message });
  const load = async () => {
    const reply = await calendar({ act: "agenda.calendars" });
    calendars = reply.ok ? reply.v : null;
    view.draw();
  };
  const change = async (message) => {
    await calendar(message);
    await load();
  };
  const view = sheet("This PC", (draw) => {
    const { version, startup, weather, sensors, update } = store.pc;
    return [
      group(
        "Weather",
        row([
          words(weather ? weather.name : "No place yet", weather ? "Your devices show the weather for this place." : "Search for a place to show its weather on your devices."),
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
            h("input", { type: "search", "data-key": "query", "aria-label": "Search for a place", placeholder: "City or town", value: query, oninput: (event) => (query = event.target.value) }),
            h("button", { type: "submit", "data-key": "search" }, "Search"),
          ),
        ]),
        places && !places.length ? h("p", { class: "empty" }, "No place has that name.") : null,
        (places ?? []).map((place, index) =>
          row(
            words(place.name, place.region),
            button(`place ${index}`, "Use", async () => {
              if ((await pc({ do: "place", place: { name: place.name, latitude: place.latitude, longitude: place.longitude } })).ok) places = null;
              draw();
            }),
          ),
        ),
      ),
      calendarSection(calendars, change),
      group(
        "CPU temperature",
        row(
          words(
            sensors.on ? "On" : "Off",
            sensors.on
              ? "A small helper with administrator rights reads it, only while something shows it."
              : sensors.driver
                ? "Windows asks once for permission, then Slate reads it through a small helper."
                : "First install the PawnIO driver, then switch this on. Not needed when LibreHardwareMonitor or MSI Afterburner already runs.",
          ),
          sensors.on || sensors.driver ? null : button("driver page", "Get PawnIO", () => pc({ do: "sensors.driver" })),
          sensors.on
            ? button("sensors off", "Switch off", () => pc({ do: "sensors.switch", on: false }), "danger")
            : button("sensors on", "Switch on", () => pc({ do: "sensors.switch", on: true }), "strong"),
        ),
      ),
      group(
        "Slate",
        row(words("Start with Windows", "Slate waits in the tray after you sign in."), toggle("startup", "Start with Windows", startup, (on) => pc({ do: "startup", on }))),
        row(words("Log", "What went wrong, and when."), button("log", "Open the log", () => pc({ do: "log" }))),
        row(words("Settings folder", "Paired devices, commands and the last known board."), button("folder", "Open the folder", () => pc({ do: "folder" }))),
        row(
          words("Version", update ? `${version}. Version ${update} is available.` : version),
          button("update check", "Check", () => pc({ do: "update.check" })),
          update ? button("update install", "Install", () => pc({ do: "update.install" }), "strong") : null,
        ),
      ),
    ];
  });
  load();
  return view;
}
