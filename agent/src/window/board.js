import { store, h, glyph, redraw, field, edit, current, toast, render, tr } from "/app.js";

let page = null;
let turned = null;
let selected = null;
let editing = null;
let dragging = false;
let apps = null;
let picking = false;
let copied = null;
let wanted = "";
let size = 0;

const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const percent = (share) => `${share * 100}%`;
const NEW_PAGES = ["add", "page.add", "page.duplicate", "page.template"];

export function mark(desk, icon) {
  if (icon?.startsWith("text:")) return h("b", { class: "mark" }, icon.slice(5));
  return glyph(desk.icons[icon?.startsWith("pic:") ? "image" : icon]);
}

async function shrunk(file, widest) {
  const picture = await createImageBitmap(file);
  const share = Math.min(1, widest / Math.max(picture.width, picture.height));
  const canvas = h("canvas", { width: Math.round(picture.width * share), height: Math.round(picture.height * share) });
  canvas.getContext("2d").drawImage(picture, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL(widest > 200 ? "image/jpeg" : "image/png", 0.86).split(",")[1];
}

async function kept(data) {
  const reply = await edit({ op: "picture.add", data });
  return reply.ok ? reply.v : null;
}

function fitted(page) {
  const fit = page?.fits?.[size];
  if (!fit) return page;
  return { ...page, columns: fit.columns, rows: fit.rows, row: fit.row, tiles: page.tiles.map((tile) => ({ ...tile, ...fit.tiles[tile.id] })) };
}

export function board() {
  const header = h("header");
  const notice = h("div", { class: "notice", role: "status" });
  const picture = h("img", { alt: "The device's screen" });
  const grid = h("div", { class: "grid" });
  const bar = h("div", { class: "bar", "aria-hidden": "true" });
  const screen = h("div", { class: "screen" }, picture, grid, bar);
  const tablet = h("div", { class: "tablet" }, screen);
  const pages = h("div", { class: "pages" });
  const inspector = h("aside", { class: "inspector", "aria-label": "Widget", "data-scroll": "inspector" });
  const element = h("div", { class: "board" }, h("section", { class: "stage" }, header, notice, h("div", { class: "bench" }, tablet), pages), inspector);

  function state() {
    const tabletDesk = current();
    const desk = tabletDesk?.desk ?? null;
    const live = Boolean(tabletDesk?.live && desk);
    if (desk) {
      if (live) page = desk.shown;
      if (desk.pages.some((one) => one.id === turned)) {
        page = turned;
        selected = null;
        turned = null;
      }
      if (!desk.pages.some((one) => one.id === page)) page = desk.pages[0]?.id ?? null;
    }
    const shownPage = desk?.pages.find((one) => one.id === page) ?? null;
    const view = fitted(shownPage);
    const tile = view?.tiles.find((one) => one.id === selected) ?? null;
    return { tabletDesk, desk, live, page: shownPage, view, tile };
  }

  function drawPicture() {
    const { live } = state();
    const source = live && !size ? store.picture[store.device] : null;
    picture.hidden = !source;
    bar.hidden = Boolean(source);
    if (source) picture.src = source;
    screen.classList.toggle("live", Boolean(source));
  }

  function pictureInput(label, widest, use) {
    const file = h("input", {
      type: "file",
      accept: "image/*",
      "data-key": label,
      onchange: async () => {
        if (!file.files[0]) return;
        let data;
        try {
          data = await shrunk(file.files[0], widest);
        } catch {
          return toast("That is not a picture", true);
        }
        const id = await kept(data);
        if (id) use(id);
        file.value = "";
      },
    });
    return field(label, file);
  }

  function ownIcon(key, use) {
    const address = h("input", { type: "text", "data-key": `${key} address`, placeholder: "example.com" });
    return [
      field("Or an emoji, or up to three letters", h("input", { type: "text", "data-key": `${key} letters`, maxlength: 8, onchange: (event) => event.target.value.trim() && use(`text:${event.target.value.trim()}`) })),
      pictureInput("Or a picture from this PC", 192, (id) => use(`pic:${id}`)),
      field("Or the icon of a website", address),
      h(
        "button",
        {
          type: "button",
          "data-key": `${key} fetch`,
          onclick: async () => {
            const response = await fetch("/pc", { method: "POST", body: JSON.stringify({ do: "look.icon", url: address.value }) });
            const reply = await response.json();
            if (!reply.ok) return toast(reply.error, true);
            const id = await kept(reply.v);
            if (id) use(`pic:${id}`);
          },
        },
        "Get the icon",
      ),
    ];
  }

  function preview(tiles) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 120 80");
    svg.setAttribute("class", "preview");
    svg.setAttribute("aria-hidden", "true");
    for (const [x, y, w, height] of tiles) {
      const box = document.createElementNS("http://www.w3.org/2000/svg", "rect");
      for (const [name, value] of Object.entries({ x: x * 10, y: y * 10, width: w * 10 - 3, height: height * 10 - 3, rx: 3 })) box.setAttribute(name, value);
      svg.append(box);
    }
    return svg;
  }

  function templateList(desk, shownPage) {
    return [
      h("header", null, h("div", { class: "words" }, h("h2", null, "Ready-made pages"), h("p", { class: "hint" }, "Only pages the PC can fill are offered.")), h("button", { class: "quiet icon", "data-key": "close", "aria-label": "Back to the widget list", onclick: () => ((picking = false), draw()) }, glyph(desk.icons.close))),
      h(
        "div",
        { class: "kinds" },
        desk.templates.map((template) =>
          h(
            "button",
            {
              "data-key": `template ${template.id}`,
              onclick: async () => {
                if (await send({ op: "page.template", after: shownPage.id, template: template.id }, `${template.title} added`)) {
                  picking = false;
                  draw();
                }
              },
            },
            preview(template.tiles),
            h("span", null, template.title, h("small", null, template.about)),
          ),
        ),
      ),
    ];
  }

  function pageSettings(desk, shownPage) {
    const look = (key, value) => send({ op: "page.look", page: shownPage.id, key, value });
    const grids = ["4 by 8", "6 by 12", "12 by 8", "16 by 10", "20 by 12"];
    return [
      h("h3", null, "Look of this page"),
      pictureInput("Picture behind the page", 1920, (id) => look("wallpaper", id)),
      shownPage.look.wallpaper ? h("button", { type: "button", "data-key": "page picture none", onclick: () => look("wallpaper", "") }, "Remove the picture") : null,
      desk.looks.map((setting) =>
        field(
          setting.title,
          h("select", { "data-key": `look ${setting.key}`, value: shownPage.look[setting.key] ?? "", onchange: (event) => look(setting.key, event.target.value) }, setting.choices.map(([value, label]) => h("option", { value }, label))),
        ),
      ),
      field(
        "Grid",
        h(
          "select",
          {
            "data-key": "grid",
            value: `${shownPage.columns} by ${shownPage.rows}`,
            onchange: (event) => {
              const [columns, rows] = event.target.value.split(" by ").map(Number);
              send({ op: "page.grid", page: shownPage.id, columns, rows }, "Grid changed");
            },
          },
          grids.map((grid) => h("option", { value: grid }, grid)),
        ),
      ),
      shownPage.own ? h("button", { type: "button", "data-key": "page arrange", onclick: () => send({ op: "page.arrange", page: shownPage.id }, "Other sizes are arranged by themselves again") }, "Arrange other screen sizes by themselves again") : null,
      h("button", { type: "button", "data-key": "home page", disabled: desk.home === shownPage.id, onclick: () => send({ op: "page.home", page: shownPage.id }, "This is the home page now") }, "Make this the home page"),
    ];
  }

  function layouts(desk) {
    const name = h("input", { type: "text", "data-key": "layout name", "aria-label": "Layout name", placeholder: "Name", maxlength: 24 });
    return [
      h("h3", null, "Saved layouts"),
      h(
        "div",
        { class: "keys" },
        desk.layouts.map((layout) =>
          h(
            "div",
            null,
            h("button", { type: "button", "data-key": `layout ${layout}`, onclick: () => send({ op: "layout.use", name: layout }, "Layout changed. Undo brings the old one back") }, layout),
            h("button", { type: "button", class: "quiet icon", "data-key": `layout drop ${layout}`, "aria-label": `Delete ${layout}`, onclick: () => send({ op: "layout.delete", name: layout }, "Layout deleted") }, glyph(desk.icons.trash)),
          ),
        ),
      ),
      name,
      h("button", { type: "button", "data-key": "layout save", onclick: () => name.value.trim() && send({ op: "layout.save", name: name.value.trim() }, "Layout saved") }, "Save the current pages"),
    ];
  }

  function turn(id) {
    page = id;
    selected = null;
    editing = null;
    if (state().live) edit({ op: "show", page: id });
    draw();
  }

  async function send(op, said) {
    const reply = await edit(op);
    if (!reply.ok) return false;
    toast(said);
    if (NEW_PAGES.includes(op.op) && reply.v) {
      turned = reply.v;
      draw();
    }
    return true;
  }

  function copier(others) {
    if (!others?.length) return null;
    return field(
      "Copy the layout of",
      h(
        "select",
        { "data-key": "copy layout", value: "", onchange: (event) => event.target.value && send({ op: "copy", from: event.target.value }, "Layout copied") },
        h("option", { value: "" }, "Choose a device"),
        others.map(([id, name]) => h("option", { value: id }, name)),
      ),
    );
  }

  function drawHeader({ tabletDesk, desk, live }) {
    const file = h("input", {
      type: "file",
      accept: ".json,application/json",
      hidden: true,
      onchange: async () => {
        if (file.files[0]) await send({ op: "import", board: await file.files[0].text() }, "Restored. Undo brings the old pages back");
        file.value = "";
      },
    });
    redraw(
      header,
      h("h1", null, "Board"),
      h(
        "span",
        { class: "status" },
        h("span", { class: live ? "dot on" : "dot" }),
        store.desks.length > 1
          ? store.desks.map((one) => h("button", { type: "button", class: "quiet", "data-key": `device ${one.id}`, "aria-pressed": String(store.device === one.id), onclick: () => ((store.device = one.id), render()) }, one.name))
          : (tabletDesk?.name ?? "No device"),
        h("span", { class: "live" }, live ? "Live" : "Not live"),
      ),
      desk?.sizes
        ? h(
            "select",
            { "data-key": "screen size", "aria-label": "Screen size", value: String(size), onchange: (event) => ((size = Number(event.target.value)), (selected = null), draw()) },
            desk.sizes.map((one, index) => h("option", { value: String(index) }, `${one.name}, ${one.width} by ${one.height}`)),
          )
        : null,
      h("button", { class: "quiet", "data-key": "undo", disabled: !desk?.undo, onclick: () => send({ op: "undo" }, "Undone") }, "Undo"),
      h("button", { class: "quiet", "data-key": "export", disabled: !desk, onclick: download }, "Back up"),
      h("button", { class: "quiet", "data-key": "import", disabled: !desk, onclick: () => file.click() }, "Restore"),
      h("button", { class: "quiet", "data-key": "reset", title: "Bring back the first layout", disabled: !desk, onclick: () => send({ op: "reset" }, "The first layout is back. Undo brings yours back") }, "Reset"),
      file,
    );
  }

  async function download() {
    const reply = await edit({ op: "export" });
    if (!reply.ok) return;
    const link = h("a", { href: URL.createObjectURL(new Blob([reply.v], { type: "application/json" })), download: "slate-backup.json" });
    link.click();
    URL.revokeObjectURL(link.href);
    toast("Backup saved to your downloads");
  }

  function drawNotice({ tabletDesk, desk, live }) {
    notice.hidden = live && Boolean(desk);
    if (notice.hidden) return;
    if (!tabletDesk) return redraw(notice, tr("No phone or tablet is paired. Pair one under Devices, then its board appears here."));
    if (desk) return redraw(notice, tr("The device is not connected. Changes are kept on this PC and it gets them when it connects."));
    if (tabletDesk.live) return redraw(notice, tr("Waiting for the board. If nothing appears, update Slate on the phone or tablet."));
    redraw(notice, tr("Connect the device once to see its board, or copy the layout of another device."), copier(tabletDesk.others));
  }

  function place(element, tile, size) {
    element.style.left = percent(tile.x / size.columns);
    element.style.top = percent(tile.y / size.rows);
    element.style.width = `calc(${percent(tile.w / size.columns)} - 4px)`;
    element.style.height = `calc(${percent(tile.h / size.rows)} - 4px)`;
  }

  function drawScreen({ desk, view }) {
    tablet.hidden = !desk;
    if (!desk) return;
    const chosen = desk.sizes?.[size] ?? { ...desk.screen, areaHeight: 0 };
    tablet.style.setProperty("--ratio", chosen.width / chosen.height);
    screen.classList.toggle("other", size > 0);
    const [left, top, width, height] = size
      ? [14 / chosen.width, 14 / chosen.height, chosen.areaWidth / chosen.width, chosen.areaHeight / chosen.height]
      : [desk.grid.left, desk.grid.top, desk.grid.width, desk.grid.height];
    const tall = view?.row ? Math.max(view.rows * view.row, chosen.areaHeight) / chosen.areaHeight : 1;
    for (const [side, share] of Object.entries({ left, top, width, height: height * tall })) grid.style[side] = percent(share);
    redraw(bar, desk.pages.map((one) => h(one.id === page ? "b" : "span", null, one.name)));
    redraw(grid, (view?.tiles ?? []).map((tile) => tileButton(desk, view, tile)));
  }

  function tileButton(desk, shownPage, tile) {
    const kind = desk.kinds.find((one) => one.kind === tile.kind);
    const element = h(
      "button",
      {
        class: "tile",
        "data-key": `tile ${tile.id}`,
        "aria-pressed": String(tile.id === selected),
        "aria-label": `${tile.title}, column ${tile.x + 1}, row ${tile.y + 1}, ${tile.w} by ${tile.h}`,
        onclick: () => choose(tile.id),
        onkeydown: (event) => keyboard(event, shownPage, tile),
        onpointerdown: (event) => drag(event, element, desk, kind, shownPage, tile),
      },
      glyph(desk.icons[kind?.icon]),
      h("span", null, tile.title),
      h("span", { class: "handle" }),
    );
    place(element, tile, shownPage);
    return element;
  }

  function choose(id) {
    if (selected !== id) editing = null;
    selected = id;
    draw();
  }

  function keyboard(event, shownPage, tile) {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (step) {
      event.preventDefault();
      const [x, y] = step;
      if (event.shiftKey) send({ op: "resize", page: shownPage.id, tile: tile.id, columns: shownPage.columns, w: tile.w + x, h: tile.h + y });
      else send({ op: "move", page: shownPage.id, tile: tile.id, columns: shownPage.columns, x: tile.x + x, y: tile.y + y });
    } else if (event.key === "Delete") {
      event.preventDefault();
      send({ op: "delete", page: shownPage.id, tile: tile.id }, "Widget removed. Undo brings it back");
    }
  }

  function drag(event, element, desk, kind, shownPage, tile) {
    if (event.button !== 0) return;
    const resizing = event.target.classList.contains("handle");
    const box = grid.getBoundingClientRect();
    const cell = [box.width / shownPage.columns, box.height / shownPage.rows];
    let next = null;
    element.setPointerCapture(event.pointerId);
    element.onpointermove = (move) => {
      const by = [move.clientX - event.clientX, move.clientY - event.clientY];
      if (!dragging && Math.hypot(...by) < 4) return;
      dragging = true;
      element.classList.add("moving");
      const [x, y] = [Math.round(by[0] / cell[0]), Math.round(by[1] / cell[1])];
      next = resizing
        ? { ...tile, w: clamp(tile.w + x, kind?.minWidth ?? 1, shownPage.columns - tile.x), h: clamp(tile.h + y, kind?.minHeight ?? 1, shownPage.rows - tile.y) }
        : { ...tile, x: clamp(tile.x + x, 0, shownPage.columns - tile.w), y: clamp(tile.y + y, 0, shownPage.rows - tile.h) };
      place(element, next, shownPage);
    };
    element.onpointerup = element.onpointercancel = async (end) => {
      element.onpointermove = element.onpointerup = element.onpointercancel = null;
      if (!dragging) return;
      dragging = false;
      selected = tile.id;
      const changed = next && ["x", "y", "w", "h"].some((side) => next[side] !== tile[side]);
      if (end.type === "pointerup" && changed) {
        await send(
          resizing
            ? { op: "resize", page: shownPage.id, tile: tile.id, columns: shownPage.columns, w: next.w, h: next.h }
            : { op: "move", page: shownPage.id, tile: tile.id, columns: shownPage.columns, x: next.x, y: next.y },
        );
      }
      draw();
    };
  }

  function drawPages({ desk, page: shownPage }) {
    if (!desk) return redraw(pages);
    const index = desk.pages.indexOf(shownPage);
    const move = (by) => send({ op: "page.move", page: shownPage.id, to: index + by });
    redraw(
      pages,
      h(
        "div",
        { role: "tablist", "aria-label": "Pages", class: "actions" },
        desk.pages.map((one) =>
          h("button", { role: "tab", "data-key": `page ${one.id}`, "aria-selected": String(one.id === page), onclick: () => turn(one.id) }, one.name),
        ),
      ),
      h(
        "div",
        { class: "tools" },
        h("input", {
          type: "text",
          "data-key": `name ${page}`,
          "aria-label": "Page name",
          maxlength: 24,
          value: shownPage?.name ?? "",
          defaultValue: shownPage?.name ?? "",
          onchange: (event) => event.target.value.trim() && send({ op: "page.rename", page, name: event.target.value.trim() }, "Page renamed"),
        }),
        h("button", { class: "quiet icon", "data-key": "page left", title: "Move this page left", "aria-label": "Move this page left", disabled: index <= 0, onclick: () => move(-1) }, glyph(desk.icons.back)),
        h("button", { class: "quiet icon", "data-key": "page right", title: "Move this page right", "aria-label": "Move this page right", disabled: index >= desk.pages.length - 1, onclick: () => move(1) }, glyph(desk.icons.forward)),
        h("button", { class: "quiet", "data-key": "page template", onclick: () => ((picking = true), (selected = null), draw()) }, "Ready-made"),
        h("button", { class: "quiet icon", "data-key": "page add", title: "Add a page", "aria-label": "Add a page", onclick: () => send({ op: "page.add", after: page, name: `Page ${desk.pages.length + 1}` }, "Page added") }, glyph(desk.icons.plus)),
        h("button", { class: "quiet icon", "data-key": "page copy", title: "Duplicate this page", "aria-label": "Duplicate this page", onclick: () => send({ op: "page.duplicate", page }, "Page duplicated") }, glyph(desk.icons.copy)),
        h("button", { class: "quiet icon", "data-key": "page delete", title: "Delete this page", "aria-label": "Delete this page", disabled: desk.pages.length < 2, onclick: () => send({ op: "page.delete", page }, "Page deleted. Undo brings it back") }, glyph(desk.icons.trash)),
      ),
    );
  }

  function drawInspector({ tabletDesk, desk, page: shownPage, view, tile }) {
    inspector.hidden = !desk;
    if (!desk) return;
    if (picking && !tile) return redraw(inspector, templateList(desk, shownPage));
    if (!tile) {
      redraw(
        inspector,
        h("header", null, h("div", { class: "words" }, h("h2", null, "Add a widget"), h("p", { class: "hint" }, "Select a widget on the board to set it up. Drag it to move it, drag its corner to resize it. With the keyboard, arrows move, shift and arrows resize, Delete removes."))),
        h("input", { type: "search", "data-key": "find widget", "aria-label": "Search widgets", placeholder: "Search widgets", value: wanted, oninput: (event) => ((wanted = event.target.value), draw()) }),
        copied?.tile ? h("button", { "data-key": "paste widget", onclick: () => send({ op: "tile.copy", tile: copied.tile, page: shownPage.id }, "Widget pasted") }, "Paste the copied widget") : null,
        kindList(desk, shownPage),
        h(
          "fieldset",
          { class: "all" },
          iconPicker(desk, "Icon of this page in the dock", shownPage.icon, (icon) => send({ op: "page.icon", page: shownPage.id, icon })),
          ownIcon("page icon", (icon) => send({ op: "page.icon", page: shownPage.id, icon })),
          pageSettings(desk, shownPage),
          layouts(desk),
          copier(tabletDesk.others),
        ),
      );
      return;
    }
    const kind = desk.kinds.find((one) => one.kind === tile.kind);
    redraw(
      inspector,
      h(
        "header",
        null,
        h("div", { class: "words" }, h("h2", null, tile.title), h("p", { class: "hint" }, kind?.about)),
        h("button", { class: "quiet icon", "data-key": "close", "aria-label": "Back to the widget list", onclick: () => choose(null) }, glyph(desk.icons.close)),
      ),
      h(
        "fieldset",
        { class: "all" },
        (kind?.options ?? []).map((option) => optionControl(tile, option)),
        kind?.keys ? keyList(desk, tile, kind.sets) : null,
        h(
          "div",
          { class: "pair" },
          measure("Width", tile.w, Math.min(kind?.minWidth ?? 1, view.columns), view.columns, (w) => ({ op: "resize", page: shownPage.id, tile: tile.id, columns: view.columns, w, h: tile.h })),
          measure("Height", tile.h, kind?.minHeight ?? 1, view.rows, (rows) => ({ op: "resize", page: shownPage.id, tile: tile.id, columns: view.columns, w: tile.w, h: rows })),
        ),
        h("button", { "data-key": "copy widget", onclick: () => ((copied = { ...copied, tile: tile.id }), toast("Copied. Open a page and paste it")) }, "Copy widget"),
        h("button", { class: "danger", "data-key": "remove", onclick: () => send({ op: "delete", page: shownPage.id, tile: tile.id }, "Widget removed. Undo brings it back") }, "Remove widget"),
      ),
    );
  }

  function kindList(desk, shownPage) {
    const text = wanted.trim().toLowerCase();
    const found = desk.kinds.filter((kind) => !kind.off && [kind.title, kind.about, kind.group ?? ""].some((words) => words.toLowerCase().includes(text)));
    if (!found.length) return h("p", { class: "empty" }, "No widget is called that.");
    return [...new Set(found.map((kind) => kind.group ?? ""))].map((group) => [
      group ? h("h3", null, group) : null,
      h(
        "div",
        { class: "kinds" },
        found
          .filter((kind) => (kind.group ?? "") === group)
          .map((kind) =>
            h(
              "button",
              { "data-key": `add ${kind.kind}`, onclick: () => send({ op: "add", page: shownPage.id, kind: kind.kind }, `${kind.title} added`) },
              glyph(desk.icons[kind.icon]),
              h("span", null, kind.title, h("small", null, kind.about)),
            ),
          ),
      ),
    ]);
  }

  function measure(label, value, low, high, op) {
    return field(
      label,
      h(
        "select",
        { "data-key": label, value: String(value), onchange: (event) => send(op(Number(event.target.value))) },
        Array.from({ length: high - low + 1 }, (_, step) => h("option", { value: String(low + step) }, String(low + step))),
      ),
    );
  }

  function optionControl(tile, option) {
    const value = tile.values?.[option.key];
    const set = (next) => send({ op: "option", tile: tile.id, key: option.key, value: next });
    const key = `option ${tile.id} ${option.key}`;
    if (option.many) return manyControl(option, key, value ?? [], set);
    if (option.text) {
      return field(option.title, h("textarea", { "data-key": key, value: value ?? "", defaultValue: value ?? "", onchange: (event) => set(event.target.value) }));
    }
    if (option.typed !== undefined) {
      return field(option.title, h("input", { type: "text", "data-key": key, value: value ?? "", defaultValue: value ?? "", placeholder: option.typed, onchange: (event) => set(event.target.value) }));
    }
    if (option.line) {
      return field(option.title, h("input", { type: "text", "data-key": key, maxlength: 40, value: value ?? "", defaultValue: value ?? "", placeholder: tile.title, onchange: (event) => set(event.target.value) }));
    }
    return field(
      option.title,
      h("select", { "data-key": key, value: value ?? option.choices[0]?.[0], onchange: (event) => set(event.target.value) }, option.choices.map(([choice, label]) => h("option", { value: choice }, label))),
    );
  }

  function manyControl(option, key, chosen, set) {
    const names = new Map(option.choices);
    const label = ([id, name]) => (id.includes("/") ? `${name}, ${id.split("/")[0]}` : name);
    return h(
      "fieldset",
      { class: "field" },
      h("legend", null, option.title),
      h(
        "div",
        { class: "chips" },
        chosen.map((id) =>
          h("button", { type: "button", "data-key": `${key} ${id}`, "aria-label": `Remove ${names.get(id) ?? id}`, onclick: () => set(chosen.filter((one) => one !== id)) }, names.get(id) ?? id, glyph(current().desk.icons.close)),
        ),
      ),
      h("input", {
        type: "text",
        list: "choices",
        "data-key": `${key} add`,
        "aria-label": `Add to ${option.title}`,
        placeholder: "Type to add",
        onchange: (event) => {
          const found = option.choices.find((choice) => label(choice) === event.target.value);
          if (!found) return;
          event.target.value = "";
          if (!chosen.includes(found[0])) set([...chosen, found[0]]);
        },
      }),
      h("datalist", { id: "choices" }, option.choices.map((choice) => h("option", { value: label(choice) }))),
    );
  }

  function iconPicker(desk, legend, chosen, pick) {
    return h(
      "fieldset",
      { class: "field" },
      h("legend", null, legend),
      h(
        "div",
        { class: "icons", "data-scroll": legend },
        Object.entries(desk.icons).map(([name, path]) =>
          h("button", { type: "button", "data-key": `${legend} ${name}`, title: name, "aria-label": name, "aria-pressed": String(chosen === name), onclick: () => pick(name) }, glyph(path)),
        ),
      ),
    );
  }

  function keyList(desk, tile, sets) {
    const names = new Map(desk.sets);
    const placed = (key) => (sets ? ` (${names.get(key.set ?? "") ?? key.set}${key.dial ? `, dial ${key.dial}` : ""})` : "");
    const keys = tile.keys ?? [];
    return h(
      "fieldset",
      { class: "field" },
      h("legend", null, "Keys"),
      h(
        "div",
        { class: "keys" },
        keys.map((key, index) => [
          h(
            "div",
            null,
            h("button", { "data-key": `key ${key.id}`, "aria-expanded": String(editing?.id === key.id), onclick: () => ((editing = editing?.id === key.id ? null : structuredClone(key)), draw()) }, mark(desk, key.icon), (key.label || "Unnamed") + placed(key)),
            h("button", { class: "quiet icon", "data-key": `up ${key.id}`, "aria-label": `Move ${key.label} up`, disabled: index === 0, onclick: () => send({ op: "key.move", tile: tile.id, key: key.id, to: index - 1 }) }, glyph(desk.icons.arrowUp)),
            h("button", { class: "quiet icon", "data-key": `down ${key.id}`, "aria-label": `Move ${key.label} down`, disabled: index === keys.length - 1, onclick: () => send({ op: "key.move", tile: tile.id, key: key.id, to: index + 1 }) }, glyph(desk.icons.arrowDown)),
            h("button", { class: "quiet icon", "data-key": `drop ${key.id}`, "aria-label": `Delete ${key.label}`, onclick: () => send({ op: "key.delete", tile: tile.id, key: key.id }, "Key deleted. Undo brings it back") }, glyph(desk.icons.trash)),
          ),
          editing?.id === key.id ? keyEditor(desk, tile, sets) : null,
        ]),
      ),
      editing && !editing.id ? keyEditor(desk, tile, sets) : null,
      copied?.key ? h("button", { "data-key": "key paste", onclick: () => send({ op: "key.put", tile: tile.id, key: { ...copied.key, id: crypto.randomUUID().slice(0, 8) } }, "Key pasted") }, `Paste ${copied.key.label}`) : null,
      h("button", { "data-key": "key add", onclick: () => ((editing = { label: "", icon: "sparkle", action: { type: "keys", keys: "" } }), draw()) }, "Add a key"),
      sets
        ? field(
            "Start from a ready-made set",
            h(
              "select",
              { "data-key": "key set", value: "", onchange: (event) => send({ op: "keys.customise", tile: tile.id, set: event.target.value === "every" ? "" : event.target.value }, "Keys added, ready to edit") },
              h("option", { value: "" }, "Choose"),
              desk.sets.map(([id, name]) => h("option", { value: id || "every" }, name)),
            ),
          )
        : null,
    );
  }

  const actionTypes = [
    ["ready", "Ready-made"],
    ["app", "Open an app"],
    ["link", "Open a link"],
    ["keys", "Press keys"],
    ["command", "Run a command"],
    ["page", "Go to a page"],
  ];

  function keyEditor(desk, tile, sets) {
    const action = editing.action;
    const typed = actionTypes.some(([type]) => type === action.type) && !editing.ready;
    const type = typed ? action.type : "ready";
    const setAction = (next) => ((editing.action = next), (editing.ready = false), draw());
    const choose = (label, options, value, pick) =>
      field(label, h("select", { "data-key": "action value", value: value ?? "", onchange: (event) => pick(event.target.value) }, h("option", { value: "" }, "Choose"), options.map(([id, name]) => h("option", { value: id }, name))));
    const typedField = (label, key, placeholder) =>
      field(label, h("input", { type: "text", "data-key": "action value", placeholder, value: action[key], defaultValue: action[key], oninput: (event) => (action[key] = event.target.value) }));
    let detail;
    if (type === "ready") {
      const same = desk.catalogue.findIndex((ready) => JSON.stringify(ready.action) === JSON.stringify(action));
      detail = field(
        "Key",
        h(
          "select",
          {
            "data-key": "action value",
            value: String(same),
            onchange: (event) => {
              const ready = desk.catalogue[Number(event.target.value)];
              if (!ready) return;
              Object.assign(editing, { label: ready.label, icon: ready.icon, action: ready.action, ready: true });
              draw();
            },
          },
          h("option", { value: "-1" }, "Choose"),
          [...new Set(desk.catalogue.map((ready) => ready.group))].map((group) =>
            h("optgroup", { label: group }, desk.catalogue.map((ready, index) => (ready.group === group ? h("option", { value: String(index) }, ready.label) : null))),
          ),
        ),
      );
    } else if (type === "app") {
      if (!apps) loadApps();
      detail = choose("App", (apps ?? []).map((app) => [app.id, app.name]), action.id, (id) => {
        editing.label ||= apps.find((app) => app.id === id)?.name ?? "";
        editing.icon = "app";
        setAction({ type, id });
      });
    } else if (type === "link") detail = typedField("Link", "url", "https://");
    else if (type === "keys") detail = typedField("Keys", "keys", "ctrl+shift+m");
    else if (type === "command") detail = choose("Command", Object.keys(store.pc.commands).map((name) => [name, name]), action.name, (name) => setAction({ type, name }));
    else detail = choose("Page", desk.pages.map((one) => [one.id, one.name]), action.page, (id) => setAction({ type, page: id }));

    const blank = { app: { id: "" }, link: { url: "" }, keys: { keys: "" }, command: { name: "" }, page: { page: "" } };
    return h(
      "form",
      {
        class: "editor",
        onsubmit: async (event) => {
          event.preventDefault();
          const { ready, ...key } = editing;
          key.label = key.label.trim();
          if (!key.label) return toast("Give the key a name", true);
          if (key.icon === "app" && key.action.type !== "app") key.icon = "sparkle";
          if (await send({ op: "key.put", tile: tile.id, key }, "Key saved")) {
            editing = null;
            draw();
          }
        },
      },
      sets
        ? [
            field(
              "For the app",
              h("input", { type: "text", list: "key-sets", "data-key": "key app", placeholder: "Every other app, or a program such as game.exe", value: editing.set ?? "", defaultValue: editing.set ?? "", oninput: (event) => (editing.set = event.target.value.trim().toLowerCase()) }),
            ),
            h("datalist", { id: "key-sets" }, desk.sets.filter(([id]) => id).map(([id, name]) => h("option", { value: id }, name))),
            field(
              "Place",
              h(
                "select",
                { "data-key": "key place", value: editing.dial ?? "", onchange: (event) => (editing.dial = event.target.value) },
                [["", "Key"], ["left", "Dial turned left"], ["right", "Dial turned right"], ["press", "Dial pressed"]].map(([value, label]) => h("option", { value }, label)),
              ),
            ),
          ]
        : null,
      field(
        "Does",
        h(
          "select",
          {
            "data-key": "action type",
            value: type,
            onchange: (event) => {
              const next = event.target.value;
              editing.ready = next === "ready";
              editing.action = next === "ready" ? editing.action : { type: next, ...blank[next] };
              draw();
            },
          },
          actionTypes.map(([id, name]) => h("option", { value: id }, name)),
        ),
      ),
      detail,
      field("Name", h("input", { type: "text", "data-key": "key label", maxlength: 24, value: editing.label, oninput: (event) => (editing.label = event.target.value) })),
      iconPicker(desk, "Icon", editing.icon, (name) => ((editing.icon = name), draw())),
      ownIcon("key icon", (name) => ((editing.icon = name), toast("Icon set. Save the key"), draw())),
      h(
        "div",
        { class: "actions" },
        h("button", { class: "strong", type: "submit", "data-key": "key save" }, "Save key"),
        editing.id ? h("button", { class: "quiet", type: "button", "data-key": "key copy", onclick: () => ((copied = { ...copied, key: structuredClone(editing) }), toast("Copied"), draw()) }, "Copy") : null,
        h("button", { class: "quiet", type: "button", "data-key": "key cancel", onclick: () => ((editing = null), draw()) }, "Cancel"),
      ),
    );
  }

  async function loadApps() {
    apps = [];
    const response = await fetch("/pc", { method: "POST", body: JSON.stringify({ do: "apps" }) });
    apps = (await response.json()).v ?? [];
    draw();
  }

  function draw() {
    if (dragging) return;
    const now = state();
    drawHeader(now);
    drawNotice(now);
    drawScreen(now);
    drawPicture();
    drawPages(now);
    drawInspector(now);
  }

  return { element, draw, picture: drawPicture };
}
