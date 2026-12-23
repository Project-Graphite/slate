import { tr } from "/lang.js";
import { h, pc, toast, failure } from "/app.js";

const group = (title, ...rows) => h("section", { class: "group" }, title ? h("h3", null, title) : null, h("div", { class: "list" }, rows));

const row = (title, detail, ...controls) =>
  h("div", { class: "row" }, h("div", { class: "words" }, h("strong", null, title), detail ? h("p", null, detail) : null), controls);

const button = (key, label, act, kind) => h("button", { type: "button", "data-key": key, class: kind, onclick: act }, label);

const copy = (key, text) =>
  button(key, tr("Copy"), async () => {
    await navigator.clipboard.writeText(text);
    toast(tr("Copied"));
  });

function examples(address, token) {
  return [
    [
      "PowerShell",
      `Invoke-RestMethod -Method Post -Uri ${address}/push/backup -Headers @{ Authorization = "Bearer ${token}" } -ContentType application/json -Body '{"value":"passed","label":"Backup"}'`,
    ],
    ["curl", `curl -X POST ${address}/notify -H "Authorization: Bearer ${token}" -d "{\\"title\\":\\"Build\\",\\"text\\":\\"Done\\",\\"sound\\":true}"`],
    [
      "Home Assistant",
      `rest_command:\n  slate_push:\n    url: "${address}/push/{{ key }}"\n    method: post\n    headers:\n      Authorization: "Bearer ${token}"\n    payload: "{{ value }}"`,
    ],
  ];
}

export function scriptsPanel(draw) {
  let shown = null;
  let hidden = true;
  let trouble = null;

  async function load() {
    const reply = await pc({ do: "webhooks.show" });
    trouble = reply.ok ? null : reply.error;
    if (reply.ok) shown = reply.v;
    draw();
  }

  async function set(key, on) {
    await pc({ do: "service.save", service: "webhooks", id: null, values: { [key]: on ? "yes" : "no" } });
    setTimeout(load, 2500);
    load();
  }

  const toggle = (key, label, on) =>
    h("input", { type: "checkbox", class: "switch", role: "switch", "data-key": key, "aria-label": label, checked: on, onchange: (event) => set(key, event.target.checked) });

  function content() {
    if (!shown) return trouble ? failure(trouble, load) : h("p", { class: "hint" }, tr("Reading the settings."));
    const address = shown.network && shown.far ? shown.far : shown.local;
    const token = shown.token ?? "";
    const pushed = Object.entries(shown.pushed ?? {});
    return [
      h("p", { class: "hint" }, tr("Your scripts can send values and messages to the device. The port and the actions a script may run are set below, under Webhooks.")),
      shown.trouble ? h("div", { class: "notice" }, tr(shown.trouble)) : null,
      group(
        tr("Webhooks"),
        row(tr("On this PC"), shown.local, toggle("on", tr("Accept requests from this PC"), shown.on)),
        row(tr("On the home network"), tr("Over HTTPS with Slate's own certificate. Windows may ask to allow it"), toggle("network", tr("Accept requests from the home network"), shown.network)),
      ),
      shown.on
        ? [
            group(
              tr("Access"),
              row(
                tr("Token"),
                hidden ? tr("Every request needs it") : token,
                button("show token", hidden ? tr("Show") : tr("Hide"), () => ((hidden = !hidden), draw())),
                copy("copy token", token),
                button("new token", tr("New token"), async () => {
                  if (!confirm(tr("Make a new token? Scripts that use the old one stop working."))) return;
                  await pc({ do: "webhooks.token" });
                  load();
                }, "danger"),
              ),
              row(tr("Address"), address, copy("copy address", address)),
              shown.network ? row(tr("Certificate fingerprint"), shown.fingerprint, copy("copy fingerprint", shown.fingerprint)) : null,
            ),
            group(
              tr("Examples"),
              examples(address, hidden ? "YOUR_TOKEN" : token).map(([name, text], index) =>
                row(name, text, copy(`copy example ${index}`, examples(address, token)[index][1])),
              ),
              shown.network ? h("p", { class: "hint" }, tr("Slate's certificate is its own, so curl needs -k and Home Assistant needs verify_ssl: false. Compare the fingerprint first.")) : null,
            ),
          ]
        : null,
      group(
        tr("Values on the device"),
        pushed.length
          ? pushed.map(([key, entry]) =>
              row(key, `${entry.value ?? ""} ${entry.unit ?? ""}`.trim(), button(`remove ${key}`, tr("Remove"), async () => {
                if (!confirm(tr('Remove "{name}"?', { name: key }))) return;
                await pc({ do: "pushed.remove", key });
                load();
              }, "danger")),
            )
          : h("p", { class: "empty" }, tr("Nothing has been sent yet.")),
      ),
    ];
  }

  load();
  return content;
}

export function widgetsPanel() {
  return () =>
    group(
      null,
      row(tr("Widgets folder"), tr("One folder per widget, with index.html and slate.json. An example is made the first time"), button("widgets folder", tr("Open the folder"), () => pc({ do: "webhooks.folder" }))),
    );
}
