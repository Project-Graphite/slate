import { tr } from "/lang.js";
import { store, h, glyph, redraw, field, picker, edit, post, current, toast, render, devicePicker, slow, TYPED } from "/app.js";
import { steps } from "/pc.js";

let page = null;
let turned = null;
let selected = null;
let editing = null;
let dragging = false;
let outdated = null;
let apps = null;
let picking = false;
let copied = null;
let wanted = "";
let size = 0;
let tab = "widgets";
let follow = true;
let edited = null;
let had = null;
let website = "";
let naming = "";
let dressed = false;

const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const percent = (share) => `${share * 100}%`;
const NEW_PAGES = ["add", "page.add", "page.duplicate", "page.template", "tile.copy"];
const SIDES = ["x", "y", "w", "h"];

const actionTypes = [
  ["ready", tr("Ready-made")],
  ["app", tr("Open an app")],
  ["link", tr("Open web pages")],
  ["keys", tr("Press keys")],
  ["text", tr("Type text")],
  ["command", tr("Run a command")],
  ["page", tr("Go to a page")],
];

function mark(desk, icon) {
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

export function pictureInput(label, widest, use) {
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
        return toast(tr("Not a picture"), true);
      }
      const id = await kept(data);
      if (id) use(id);
      file.value = "";
    },
  });
  return field(label, file);
}

function fitted(page) {
  const fit = page.fits?.[size];
  const tiles = page.tiles.map((tile) => ({ ...tile, ...fit?.tiles[tile.id] }));
  return { ...page, ...fit, tiles: tiles.sort((one, other) => one.y - other.y || one.x - other.x) };
}

const widgetsOf = (desk) => (desk.mods ?? []).flatMap((mod) => mod.widgets.map((one) => ({ ...one, widget: `${mod.id}/${one.id}`, about: one.about || mod.name, icon: one.icon || mod.icon })));
const ofMod = (tile) => (tile.kind === "MOD" ? widgetsOf(current().desk).find((one) => one.widget === tile.values.widget) : null);
const titled = (tile) => (tile.values.name ? tile.title : tr(ofMod(tile)?.name ?? tile.title));

export function board() {
  const header = h("header");
  const notice = h("div", { class: "notice", role: "status" });
  const picture = h("img", { alt: tr("The device's screen") });
  const grid = h("div", { class: "grid" });
  const bar = h("div", { class: "bar", "aria-hidden": "true" });
  const screen = h("div", { class: "screen" }, picture, grid, bar);
  const tablet = h("div", { class: "tablet" }, screen);
  const pages = h("div", { class: "pages" });
  const inspector = h("aside", { class: "inspector", "aria-label": tr("Widget"), "data-scroll": "inspector" });
  const element = h("div", { class: "board" }, h("section", { class: "stage" }, header, notice, h("div", { class: "bench" }, tablet), pages), inspector);

  function state() {
    const tabletDesk = current();
    const desk = tabletDesk?.desk ?? null;
    const live = Boolean(tabletDesk?.live && desk);
    if (edited !== store.device) {
      edited = store.device;
      page = turned = selected = editing = had = null;
      picking = false;
    }
    if (desk) {
      if (live && (!page || (follow && !selected && !editing))) page = desk.shown;
      if (desk.pages.some((one) => one.id === turned)) {
        page = turned;
        selected = null;
        turned = null;
      }
      if (!desk.pages.some((one) => one.id === page)) page = desk.pages[0]?.id ?? null;
      const added = had && desk.pages.find((one) => one.id === page)?.tiles.find((one) => !had.has(one.id));
      if (added) {
        selected = added.id;
        had = editing = null;
        inspector.scrollTop = 0;
      }
    }
    const shownPage = desk?.pages.find((one) => one.id === page) ?? null;
    const view = shownPage && fitted(shownPage);
    const tile = view?.tiles.find((one) => one.id === selected) ?? null;
    return { tabletDesk, desk, live, page: shownPage, view, tile };
  }

  function drawPicture() {
    const { live, desk } = current() ?? {};
    const source = live && desk && !size ? store.picture[store.device] : null;
    if (source !== outdated) outdated = null;
    picture.hidden = !source;
    bar.hidden = Boolean(source);
    if (source) picture.src = source;
    screen.classList.toggle("live", Boolean(source));
    screen.classList.toggle("arranging", dragging || Boolean(outdated));
  }

  function ownIcon(key, use) {
    const get = async () => {
      const reply = await post("/pc", { do: "look.icon", url: website });
      if (!reply.ok) return;
      const id = await kept(reply.v);
      if (id) use(`pic:${id}`);
    };
    return [
      field(tr("Emoji or up to three letters"), h("input", { type: "text", "data-key": `${key} letters`, maxlength: 8, onchange: (event) => event.target.value.trim() && use(`text:${event.target.value.trim()}`) })),
      pictureInput(tr("Picture from this PC"), 192, (id) => use(`pic:${id}`)),
      field(
        tr("Website icon"),
        h("input", {
          type: "text",
          "data-key": `${key} address`,
          placeholder: "example.com",
          value: website,
          oninput: (event) => (website = event.target.value),
          onkeydown: (event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            get();
          },
        }),
      ),
      slow(`${key} fetch`, tr("Get the icon"), tr("Getting the icon"), get),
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
      h("header", null, h("div", { class: "words" }, h("h2", null, tr("Ready-made pages")), h("p", { class: "hint" }, tr("Only pages supported by this PC are listed."))), h("button", { class: "quiet icon", "data-key": "close", "aria-label": tr("Back to the widget list"), onclick: () => ((picking = false), draw()) }, glyph(desk.icons.close))),
      h(
        "fieldset",
        { class: "kinds", disabled: desk.locked },
        desk.templates.map((template) =>
          h(
            "button",
            {
              "data-key": `template ${template.id}`,
              onclick: async () => {
                if (await send({ op: "page.template", after: shownPage.id, template: template.id }, tr("{title} added", { title: tr(template.title) }))) {
                  picking = false;
                  draw();
                }
              },
            },
            preview(template.tiles),
            h("span", null, tr(template.title), h("small", null, tr(template.about))),
          ),
        ),
      ),
    ];
  }

  function pageSettings(desk, shownPage) {
    const look = (key, value) => send({ op: "page.look", page: shownPage.id, key, value });
    const dropped = desk.dropped === shownPage.id;
    const grids = [[4, 8], [6, 12], [12, 8], [16, 10], [16, 12], [20, 12]];
    return [
      h("h3", null, tr("Page appearance")),
      pictureInput(tr("Wallpaper"), 1920, (id) => look("wallpaper", id)),
      shownPage.look.wallpaper ? h("button", { type: "button", "data-key": "page picture none", onclick: () => look("wallpaper", "") }, tr("Remove the picture")) : null,
      desk.looks.map((setting) => {
        const mixed = !shownPage.look[setting.key] && setting.pieces.some((piece) => shownPage.look[piece]);
        return field(
          tr(setting.title),
          h("select", { "data-key": `look ${setting.key}`, value: mixed ? "mix" : (shownPage.look[setting.key] ?? ""), onchange: (event) => look(setting.key, event.target.value) }, mixed ? h("option", { value: "mix", disabled: true }, tr("Your own mix")) : null, setting.choices.map(([value, label]) => h("option", { value }, tr(label)))),
        );
      }),
      field(
        tr("Grid"),
        h(
          "select",
          {
            "data-key": "grid",
            value: `${shownPage.columns} by ${shownPage.rows}`,
            onchange: (event) => {
              const [columns, rows] = event.target.value.split(" by ").map(Number);
              send({ op: "page.grid", page: shownPage.id, columns, rows }, tr("Grid changed"));
            },
          },
          grids.map(([columns, rows]) => h("option", { value: `${columns} by ${rows}` }, tr("{columns} by {rows}", { columns, rows }))),
        ),
      ),
      shownPage.own ? h("button", { type: "button", "data-key": "page arrange", onclick: () => send({ op: "page.arrange", page: shownPage.id }, tr("Other screen sizes are arranged automatically")) }, tr("Auto-arrange other screen sizes")) : null,
      h("button", { type: "button", "data-key": "home page", disabled: desk.home === shownPage.id || dropped, onclick: () => send({ op: "page.home", page: shownPage.id }, tr("Home page set")) }, tr("Set as home page")),
      h("button", { type: "button", "data-key": "drop page", disabled: desk.home === shownPage.id, onclick: () => send({ op: "page.drop", page: shownPage.id, on: !dropped }) }, dropped ? tr("Put page back in dock") : tr("Use as swipe-down page")),
    ];
  }

  function layouts(desk) {
    return [
      h("h3", null, tr("Page sets")),
      h("p", { class: "hint" }, tr("Keep all pages and widgets together under a name.")),
      h(
        "div",
        { class: "keys" },
        desk.layouts.map((layout) =>
          h(
            "div",
            null,
            h("button", { type: "button", "data-key": `layout ${layout}`, onclick: () => send({ op: "layout.use", name: layout }, tr("Pages changed. Select Undo to restore the previous pages")) }, layout),
            h("button", { type: "button", class: "quiet icon", "data-key": `layout drop ${layout}`, "aria-label": tr("Delete {name}", { name: layout }), onclick: () => send({ op: "layout.delete", name: layout }, tr("Deleted")) }, glyph(desk.icons.trash)),
          ),
        ),
      ),
      h(
        "form",
        {
          class: "field",
          onsubmit: async (event) => {
            event.preventDefault();
            if (!(await send({ op: "layout.save", name: naming.trim() }, tr("Page set saved")))) return;
            naming = "";
            draw();
          },
        },
        h("input", { type: "text", "data-key": "layout name", "aria-label": tr("Name"), placeholder: tr("Name"), maxlength: 24, value: naming, oninput: (event) => (naming = event.target.value) }),
        h("button", { type: "submit", "data-key": "layout save" }, tr("Save set")),
      ),
    ];
  }

  function turn(id) {
    if (id === page && !selected) tab = "page";
    page = id;
    selected = null;
    editing = null;
    picking = false;
    const tabletDesk = current();
    if (tabletDesk?.live && tabletDesk.desk) {
      tabletDesk.desk.shown = id;
      edit({ op: "show", page: id });
    }
    draw();
  }

  async function send(op, said) {
    const reply = await edit(op);
    if (!reply.ok) {
      had = null;
      return false;
    }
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
      tr("Copy the board of"),
      h(
        "select",
        { "data-key": "copy layout", value: "", onchange: (event) => event.target.value && send({ op: "copy", from: event.target.value }, tr("Board copied")) },
        h("option", { value: "" }, tr("Choose a device")),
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
        if (file.files[0]) await send({ op: "import", board: await file.files[0].text() }, tr("Backup restored. Select Undo to restore your previous pages"));
        file.value = "";
      },
    });
    redraw(
      header,
      h("h1", null, tr("Board")),
      h(
        "span",
        { class: "status" },
        h("span", { class: live ? "dot on" : "dot" }),
        store.desks.length > 1 ? devicePicker() : (tabletDesk?.name ?? tr("No device")),
        h("span", { class: "live" }, live ? tr("Live") : tr("Not live")),
      ),
      live ? h("label", { class: "status" }, h("input", { type: "checkbox", "data-key": "follow", checked: follow, onchange: (event) => ((follow = event.target.checked), draw()) }), tr("Follow the device")) : null,
      h(
        "div",
        { class: "actions" },
        desk?.sizes
          ? h(
              "select",
              { "data-key": "screen size", "aria-label": tr("Screen size"), value: String(size), onchange: (event) => ((size = Number(event.target.value)), (selected = null), draw()) },
              desk.sizes.map((one, index) => h("option", { value: String(index) }, `${tr(one.name)}, ${one.width} × ${one.height}`)),
            )
          : null,
        h("button", { class: "quiet", "data-key": "undo", title: "Ctrl+Z", disabled: !desk?.undo, onclick: () => send({ op: "undo" }, tr("Undone")) }, tr("Undo")),
        h("button", { class: "quiet", "data-key": "redo", title: "Ctrl+Y", disabled: !desk?.redo, onclick: () => send({ op: "redo" }, tr("Redone")) }, tr("Redo")),
        h("button", { class: "quiet", "data-key": "export", disabled: !desk, onclick: download }, tr("Back up")),
        h("button", { class: "quiet", "data-key": "import", disabled: !desk, onclick: () => file.click() }, tr("Restore")),
        h("button", { class: "quiet", "data-key": "reset", title: tr("Restore the original pages"), disabled: !desk, onclick: () => send({ op: "reset" }, tr("Original pages restored. Select Undo to restore yours")) }, tr("Reset")),
      ),
      file,
    );
  }

  async function download() {
    const reply = await edit({ op: "export" });
    if (!reply.ok) return;
    const link = h("a", { href: URL.createObjectURL(new Blob([reply.v], { type: "application/json" })), download: "slate-backup.json" });
    link.click();
    URL.revokeObjectURL(link.href);
    toast(tr("Backup saved to your downloads"));
  }

  function drawNotice({ tabletDesk, desk, live }) {
    notice.hidden = live && !desk.locked;
    if (notice.hidden) return;
    if (!tabletDesk) return redraw(notice, tr("No phone or tablet is paired yet."), " ", h("button", { type: "button", "data-key": "go devices", onclick: () => (location.hash = "tablets") }, tr("Pair a device")));
    if (desk?.locked) return redraw(notice, tr("Pages locked"), " ", h("button", { type: "button", "data-key": "unlock", onclick: () => send({ op: "setting", key: "locked", value: "false" }, tr("Unlocked")) }, tr("Unlock")));
    if (desk) return redraw(notice, tr("Device offline. Changes save on this PC and sync when it reconnects."));
    if (tabletDesk.live) return redraw(notice, tr("Waiting for the board. If nothing appears, update Slate on the phone or tablet."));
    redraw(notice, tr("Connect the device once to see its board, or copy the board of another device."), copier(tabletDesk.others));
  }

  function place(element, tile, size) {
    element.style.insetInlineStart = percent(tile.x / size.columns);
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
    const were = new Map(
      [...grid.children].map((one) => {
        const { insetInlineStart, top, width, height } = getComputedStyle(one);
        return [one.dataset.key, { insetInlineStart, top, width, height }];
      }),
    );
    const tiles = view?.tiles ?? [];
    redraw(grid, tiles.map((tile) => tileButton(desk, view, tile)));
    for (const one of grid.children) Object.assign(one.style, were.get(one.dataset.key));
    for (const one of grid.children) one.getBoundingClientRect();
    tiles.forEach((tile, at) => place(grid.children[at], tile, view));
  }

  function tileButton(desk, shownPage, tile) {
    const kind = desk.kinds?.find((one) => one.kind === tile.kind);
    const element = h(
      "button",
      {
        class: "tile",
        title: titled(tile),
        "data-key": `tile ${tile.id}`,
        "aria-pressed": String(tile.id === selected),
        "aria-label": tr("{title}, column {column}, row {row}, {width} by {height}", { title: titled(tile), column: tile.x + 1, row: tile.y + 1, width: tile.w, height: tile.h }),
        onclick: () => choose(tile.id),
        onkeydown: (event) => keyboard(event, shownPage, tile),
        onpointerdown: (event) => drag(event, element, desk, kind, shownPage, tile),
      },
      h("span", { class: "face" }, glyph(desk.icons?.[ofMod(tile)?.icon ?? kind?.icon]), h("b", null, titled(tile))),
      h("span", { class: "handle" }),
    );
    place(element, tile, shownPage);
    return element;
  }

  function choose(id) {
    if (selected !== id) {
      editing = null;
      inspector.scrollTop = 0;
    }
    selected = id;
    draw();
    if (id && matchMedia("(max-width: 1040px)").matches) inspector.scrollIntoView({ block: "nearest" });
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
      send({ op: "delete", page: shownPage.id, tile: tile.id }, tr("Widget removed. Select Undo to restore it"));
    }
  }

  function drag(event, element, desk, kind, shownPage, tile) {
    if (event.button !== 0 || desk.locked) return;
    const resizing = event.target.classList.contains("handle");
    const box = grid.getBoundingClientRect();
    const cell = [box.width / shownPage.columns, box.height / shownPage.rows];
    const [least, lowest] = [Math.min(kind?.minWidth ?? 1, shownPage.columns), Math.min(kind?.minHeight ?? 1, shownPage.rows)];
    const scrolled = screen.scrollTop;
    const others = [...grid.children];
    const landing = h("div", { class: "landing" });
    let next = tile;
    let asked = 0;
    const change = () => ({
      op: resizing ? "resize" : "move",
      page: shownPage.id,
      tile: tile.id,
      columns: shownPage.columns,
      push: true,
      ...(resizing ? { w: next.w, h: next.h } : { x: next.x, y: next.y }),
    });
    const settle = (places) => {
      shownPage.tiles.forEach((other, at) => other.id !== tile.id && place(others[at], places?.[other.id] ?? other, shownPage));
      element.classList.toggle("bad", !places);
      landing.hidden = !places;
      if (places) place(landing, places[tile.id], shownPage);
    };
    element.setPointerCapture(event.pointerId);
    element.onpointermove = async (move) => {
      const by = [move.clientX - event.clientX, move.clientY - event.clientY + screen.scrollTop - scrolled];
      if (!dragging) {
        if (Math.hypot(...by) < 4) return;
        dragging = true;
        element.onclick = null;
        element.classList.add("moving");
        grid.append(landing);
        settle({ [tile.id]: tile });
        drawPicture();
      }
      const [x, y] = [by[0] / cell[0], by[1] / cell[1]];
      const held = resizing
        ? { ...tile, w: clamp(tile.w + x, least, shownPage.columns - tile.x), h: clamp(tile.h + y, lowest, shownPage.rows - tile.y) }
        : { ...tile, x: clamp(tile.x + x, 0, shownPage.columns - tile.w), y: clamp(tile.y + y, 0, shownPage.rows - tile.h) };
      place(element, held, shownPage);
      const cells = Object.fromEntries(SIDES.map((side) => [side, Math.round(held[side])]));
      if (SIDES.every((side) => cells[side] === next[side])) return;
      next = cells;
      const mine = ++asked;
      const reply = await edit({ ...change(), try: true });
      if (dragging && mine === asked) settle(reply.v);
    };
    element.onpointerup = element.onpointercancel = async (end) => {
      element.onpointermove = element.onpointerup = element.onpointercancel = null;
      if (!dragging) return;
      dragging = false;
      element.classList.remove("moving", "bad");
      selected = tile.id;
      if (end.type === "pointerup" && SIDES.some((side) => next[side] !== tile[side])) {
        outdated = store.picture[store.device];
        if (await send(change())) return;
        outdated = null;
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
        { role: "tablist", "aria-label": tr("Pages"), class: "actions" },
        desk.pages.map((one, at) =>
          h(
            "button",
            {
              role: "tab",
              "data-key": `page ${one.id}`,
              "aria-selected": String(one.id === page),
              title: desk.dropped === one.id ? tr("Swipe-down page") : null,
              onclick: () => turn(one.id),
              onkeydown: (event) => {
                const next = desk.pages[at + { ArrowLeft: -1, ArrowRight: 1 }[event.key]];
                if (!next) return;
                turn(next.id);
                pages.querySelector(`[data-key="page ${next.id}"]`)?.focus();
              },
            },
            one.name,
            desk.dropped === one.id ? glyph(desk.icons?.arrowDown) : null,
          ),
        ),
      ),
      h(
        "div",
        { class: "tools", inert: desk.locked },
        h("input", {
          type: "text",
          "data-key": `name ${page}`,
          "aria-label": tr("Page name"),
          maxlength: 24,
          value: shownPage?.name ?? "",
          onchange: (event) => event.target.value.trim() && send({ op: "page.rename", page: shownPage.id, name: event.target.value.trim() }, tr("Page renamed")),
        }),
        h("button", { class: "quiet icon", "data-key": "page left", title: tr("Move page left"), "aria-label": tr("Move page left"), disabled: index <= 0, onclick: () => move(-1) }, glyph(desk.icons?.back)),
        h("button", { class: "quiet icon", "data-key": "page right", title: tr("Move page right"), "aria-label": tr("Move page right"), disabled: index >= desk.pages.length - 1, onclick: () => move(1) }, glyph(desk.icons?.forward)),
        h("button", { class: "quiet", "data-key": "page template", onclick: () => ((picking = true), (selected = null), draw()) }, tr("Ready-made")),
        h("button", { class: "quiet icon", "data-key": "page add", title: tr("Add a page"), "aria-label": tr("Add a page"), onclick: () => ((tab = "widgets"), send({ op: "page.add", after: page, name: tr("Page {number}", { number: desk.pages.length + 1 }) }, tr("Page added"))) }, glyph(desk.icons?.plus)),
        h("button", { class: "quiet icon", "data-key": "page copy", title: tr("Duplicate page"), "aria-label": tr("Duplicate page"), onclick: () => send({ op: "page.duplicate", page }, tr("Page duplicated")) }, glyph(desk.icons?.copy)),
        h("button", { class: "quiet icon", "data-key": "page delete", title: tr("Delete page"), "aria-label": tr("Delete page"), disabled: desk.pages.length < 2, onclick: () => send({ op: "page.delete", page }, tr("Page deleted. Select Undo to restore it")) }, glyph(desk.icons?.trash)),
      ),
    );
  }

  function drawInspector({ tabletDesk, desk, page: shownPage, view, tile }) {
    inspector.hidden = !desk?.kinds;
    if (inspector.hidden) return;
    if (picking && !tile) return redraw(inspector, templateList(desk, shownPage));
    if (!tile) {
      const content = {
        widgets: () => [
          h("p", { class: "hint" }, tr("Select a widget to edit it. Drag to move or drag a corner to resize. Use arrow keys to move, Shift + arrows to resize and Delete to remove.")),
          h("input", { type: "search", "data-key": "find widget", "aria-label": tr("Search widgets"), placeholder: tr("Search widgets"), value: wanted, oninput: (event) => ((wanted = event.target.value), draw()) }),
          copied?.tile ? h("button", { "data-key": "paste widget", title: "Ctrl+V", onclick: pasteWidget }, tr("Paste the copied widget")) : null,
          kindList(desk, shownPage),
        ],
        page: () => [
          iconPicker(desk, tr("Page dock icon"), shownPage.icon, (icon) => send({ op: "page.icon", page: shownPage.id, icon })),
          ownIcon("page icon", (icon) => send({ op: "page.icon", page: shownPage.id, icon })),
          pageSettings(desk, shownPage),
        ],
        layouts: () => [layouts(desk), copier(tabletDesk.others)],
      };
      redraw(
        inspector,
        h(
          "div",
          { role: "tablist", class: "actions" },
          [
            ["widgets", tr("Widgets")],
            ["page", tr("This page")],
            ["layouts", tr("Page sets")],
          ].map(([id, name]) => h("button", { role: "tab", "data-key": `tab ${id}`, "aria-selected": String(tab === id), onclick: () => ((tab = id), (inspector.scrollTop = 0), draw()) }, name)),
        ),
        h("fieldset", { class: "all", disabled: desk.locked }, content[tab]()),
      );
      return;
    }
    const kind = desk.kinds.find((one) => one.kind === tile.kind);
    const options = kind?.options ?? [];
    const looks = options.filter((option) => option.appearance);
    redraw(
      inspector,
      h(
        "header",
        null,
        h("div", { class: "words" }, h("h2", null, titled(tile)), h("p", { class: "hint" }, tr(ofMod(tile)?.about ?? kind?.about))),
        h("button", { class: "quiet icon", "data-key": "close", "aria-label": tr("Back to the widget list"), onclick: () => choose(null) }, glyph(desk.icons.close)),
      ),
      h(
        "fieldset",
        { class: "all", disabled: desk.locked },
        ownOptions(tile, options.filter((option) => !option.appearance && !option.line)),
        kind?.keys ? keyList(desk, tile, kind.sets) : null,
        looks.length
          ? h(
              "details",
              { open: dressed, ontoggle: (event) => (dressed = event.target.open) },
              h("summary", null, tr("Appearance")),
              h("div", null, looks.map((option) => optionControl(tile, option))),
            )
          : null,
        options.filter((option) => option.line).map((option) => optionControl(tile, option)),
        h(
          "div",
          { class: "pair" },
          measure(tr("Width"), tile.w, Math.min(kind?.minWidth ?? 1, view.columns), view.columns, (w) => ({ op: "resize", page: shownPage.id, tile: tile.id, columns: view.columns, w, h: tile.h })),
          measure(tr("Height"), tile.h, kind?.minHeight ?? 1, view.rows, (rows) => ({ op: "resize", page: shownPage.id, tile: tile.id, columns: view.columns, w: tile.w, h: rows })),
        ),
        h("button", { "data-key": "copy widget", title: "Ctrl+C", onclick: copyWidget }, tr("Copy widget")),
        h("button", { class: "danger", "data-key": "remove", onclick: () => send({ op: "delete", page: shownPage.id, tile: tile.id }, tr("Widget removed. Select Undo to restore it")) }, tr("Remove widget")),
      ),
    );
  }

  function copyWidget() {
    copied = { ...copied, tile: selected };
    tab = "widgets";
    toast(tr("Copied. Open a page and paste it"));
  }

  const awaitWidget = () => (had = new Set(current().desk.pages.flatMap((one) => one.tiles.map((tile) => tile.id))));

  function pasteWidget() {
    awaitWidget();
    send({ op: "tile.copy", tile: copied.tile, page }, tr("Widget pasted"));
  }

  function kindList(desk, shownPage) {
    const text = wanted.trim().toLowerCase();
    const offered = desk.kinds.flatMap((kind) => (kind.kind === "MOD" ? widgetsOf(desk).map((one) => ({ ...kind, ...one, title: one.name })) : [kind]));
    const found = offered.filter((kind) => !kind.off && [kind.title, kind.about, kind.group ?? ""].some((words) => tr(words).toLowerCase().includes(text)));
    if (!found.length) return h("p", { class: "empty" }, tr("No matching widgets."));
    return [...new Set(found.map((kind) => kind.group ?? ""))].map((group) => [
      group ? h("h3", null, tr(group)) : null,
      h(
        "div",
        { class: "kinds" },
        found
          .filter((kind) => (kind.group ?? "") === group)
          .map((kind) =>
            h(
              "button",
              {
                "data-key": `add ${kind.widget ?? kind.kind}`,
                onclick: () => {
                  awaitWidget();
                  send({ op: "add", page: shownPage.id, kind: kind.kind, widget: kind.widget, w: kind.widget && kind.width, h: kind.widget && kind.height }, tr("{title} added", { title: tr(kind.title) }));
                },
              },
              glyph(desk.icons[kind.icon]),
              h("span", null, tr(kind.title), h("small", null, tr(kind.about))),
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

  function ownOptions(tile, options) {
    const what = options.find((option) => option.title === "Shows");
    const chips = options.filter((option) => option.chip);
    const grouped = chips.length > 1 ? [what, ...chips] : [];
    const chosen = (option) => tile.values?.[option.key] ?? option.choices[0][0];
    const set = (option, value) => send({ op: "option", tile: tile.id, key: option.key, value });
    return [
      grouped.length
        ? h(
            "fieldset",
            { class: "field" },
            h("legend", null, tr("Shows")),
            what ? picker(`option ${tile.id} ${what.key}`, tr("Shows"), what.choices, chosen(what), (value) => set(what, value)) : null,
            h(
              "div",
              { class: "chips" },
              chips.map((option) => {
                const shown = chosen(option) === option.chip;
                return h("button", { type: "button", "data-key": `option ${tile.id} ${option.key}`, "aria-pressed": String(shown), onclick: () => set(option, option.choices.find(([value]) => (value === option.chip) !== shown)[0]) }, tr(option.title));
              }),
            ),
          )
        : null,
      options.filter((option) => !grouped.includes(option)).map((option) => optionControl(tile, option)),
    ];
  }

  function optionControl(tile, option) {
    const value = tile.values?.[option.key];
    const set = (next) => send({ op: "option", tile: tile.id, key: option.key, value: next });
    const key = `option ${tile.id} ${option.key}`;
    const title = tr(option.title);
    if (tile.kind === "MOD" && option.key === "widget") return null;
    if (tile.kind === "MOD" && option.key === "filters") return ofMod(tile)?.filters.map((filter) => filterControl(tile, filter, value ?? "", set));
    if (option.many) return manyControl(option, key, value ?? [], set);
    if (option.text) {
      return field(title, h("textarea", { "data-key": key, value: value ?? "", onchange: (event) => set(event.target.value) }));
    }
    if (option.typed !== undefined) {
      return field(title, h("input", { type: "text", "data-key": key, value: value ?? "", placeholder: tr(option.typed), onchange: (event) => set(event.target.value) }));
    }
    if (option.line) {
      return field(title, h("input", { type: "text", "data-key": key, maxlength: 40, value: value ?? "", placeholder: titled(tile), onchange: (event) => set(event.target.value) }));
    }
    if (option.key === "columns") return field(title, steps({ ...option, key, value: value ?? option.choices[0][0] }, title, set));
    return field(title, picker(key, title, option.choices, value ?? option.choices[0]?.[0], set));
  }

  function filterControl(tile, filter, written, set) {
    const chosen = new Map(written.split("&").filter(Boolean).map((pair) => pair.split("=")));
    const title = tr(filter.title);
    const change = (value) => {
      if (value) chosen.set(filter.key, value);
      else chosen.delete(filter.key);
      set([...chosen].map((pair) => pair.join("=")).join("&"));
    };
    return field(title, picker(`option ${tile.id} ${filter.key}`, title, [["", filter.all], ...filter.choices], chosen.get(filter.key) ?? "", change));
  }

  function manyControl(option, key, chosen, set) {
    const names = new Map(option.choices);
    const label = ([id, name]) => (id.includes("/") ? `${tr(name)}, ${id.split("/")[0]}` : tr(name));
    return h(
      "fieldset",
      { class: "field" },
      h("legend", null, tr(option.title)),
      h(
        "div",
        { class: "chips" },
        chosen.map((id) =>
          h("button", { type: "button", "data-key": `${key} ${id}`, "aria-label": tr("Remove {name}", { name: tr(names.get(id) ?? id) }), onclick: () => set(chosen.filter((one) => one !== id)) }, tr(names.get(id) ?? id), glyph(current().desk.icons.close)),
        ),
      ),
      h("input", {
        type: "text",
        list: "choices",
        "data-key": `${key} add`,
        "aria-label": tr("Add to {title}", { title: tr(option.title) }),
        placeholder: tr("Type to add"),
        onchange: (event) => {
          const found = option.choices.find((choice) => label(choice) === event.target.value);
          if (!found) return;
          event.target.value = event.target.defaultValue = "";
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
    const keys = tile.keys ?? [];
    const groups = sets ? [...new Set(keys.map((key) => key.set ?? ""))] : [""];
    return h(
      "fieldset",
      { class: "field" },
      h("legend", null, tr("Keys")),
      groups.map((set) => [
        sets ? h("p", { class: "hint" }, tr(names.get(set) ?? set)) : null,
        h("div", { class: "keys" }, keys.filter((key) => !sets || (key.set ?? "") === set).map((key) => [keyCell(desk, tile, keys, key), editing?.id === key.id ? keyEditor(desk, tile, sets) : null]), sets ? null : addKey(desk)),
      ]),
      sets ? h("div", { class: "keys" }, addKey(desk)) : null,
      editing && !editing.id ? keyEditor(desk, tile, sets) : null,
      copied?.key ? h("button", { "data-key": "key paste", onclick: () => send({ op: "key.put", tile: tile.id, key: { ...copied.key, id: crypto.randomUUID().slice(0, 8) } }, tr("Key pasted")) }, tr("Paste {name}", { name: copied.key.label })) : null,
      sets
        ? field(
            tr("Start from a ready-made set"),
            h(
              "select",
              { "data-key": "key set", value: "", onchange: (event) => send({ op: "keys.customise", tile: tile.id, set: event.target.value === "every" ? "" : event.target.value }, tr("Keys added, ready to edit")) },
              h("option", { value: "" }, tr("Choose")),
              desk.sets.map(([id, name]) => h("option", { value: id || "every" }, tr(name))),
            ),
          )
        : null,
    );
  }

  const addKey = (desk) =>
    h("button", { class: "add", "data-key": "key add", title: tr("Add a key"), "aria-label": tr("Add a key"), onclick: () => ((editing = { label: "", icon: "sparkle", action: { type: "keys", keys: "" } }), (website = ""), draw()) }, glyph(desk.icons.plus));

  function keyCell(desk, tile, keys, key) {
    const label = key.label || tr("Unnamed");
    const name = key.dial ? tr("{name}, dial {side}", { name: label, side: tr(key.dial) }) : label;
    const own = keys.filter((other) => (other.set ?? "") === (key.set ?? ""));
    const at = own.indexOf(key);
    const move = (by) => own[at + by] && send({ op: "key.move", tile: tile.id, key: key.id, to: keys.indexOf(own[at + by]) });
    const element = h(
      "button",
      {
        "data-key": `key ${key.id}`,
        title: name,
        "aria-label": tr("{name}, key {place} of {count}", { name, place: at + 1, count: own.length }),
        "aria-expanded": String(editing?.id === key.id),
        onclick: () => ((editing = editing?.id === key.id ? null : structuredClone(key)), (website = ""), draw()),
        onkeydown: (event) => {
          const across = getComputedStyle(element.parentElement).gridTemplateColumns.split(" ").length;
          const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -across, ArrowDown: across }[event.key];
          if (!by) return;
          event.preventDefault();
          move(by);
        },
        onpointerdown: (event) => dragKey(event, element, move),
      },
      mark(desk, key.icon),
      h("span", null, key.dial ? tr("Dial {side}", { side: tr(key.dial) }) : label),
    );
    return element;
  }

  function dragKey(event, element, move) {
    if (event.button !== 0 || element.matches(":disabled")) return;
    const cells = [...element.parentElement.children].filter((cell) => cell.matches("button:not(.add)"));
    const from = cells.indexOf(element);
    const spots = cells.map((cell) => [cell.offsetLeft, cell.offsetTop]);
    const shelf = element.parentElement.getBoundingClientRect();
    let to = from;
    element.setPointerCapture(event.pointerId);
    element.onpointermove = (step) => {
      const now = element.parentElement.getBoundingClientRect();
      const by = [step.clientX - event.clientX, step.clientY - event.clientY + shelf.top - now.top];
      if (!dragging) {
        if (Math.hypot(...by) < 4) return;
        dragging = true;
        element.onclick = null;
        element.classList.add("moving");
      }
      element.style.translate = by.map((far) => `${far}px`).join(" ");
      const away = spots.map(([x, y]) => Math.hypot(spots[from][0] + by[0] - x, spots[from][1] + by[1] - y));
      to = away.indexOf(Math.min(...away));
      cells.forEach((cell, index) => {
        if (cell === element) return;
        const spot = spots[index + (index > from && index <= to ? -1 : index < from && index >= to ? 1 : 0)];
        cell.style.translate = `${spot[0] - spots[index][0]}px ${spot[1] - spots[index][1]}px`;
      });
      const view = inspector.getBoundingClientRect();
      inspector.scrollTop += step.clientY > view.bottom - 40 ? 12 : step.clientY < view.top + 40 ? -12 : 0;
    };
    element.onpointerup = element.onpointercancel = async (end) => {
      element.onpointermove = element.onpointerup = element.onpointercancel = null;
      if (!dragging) return;
      dragging = false;
      if (end.type !== "pointerup" || to === from || !(await move(to - from))) draw();
    };
  }

  function keyEditor(desk, tile, sets) {
    const action = editing.action;
    const same = desk.catalogue.findIndex((ready) => JSON.stringify(ready.action) === JSON.stringify(action));
    const type = !editing.ready && actionTypes.some(([type]) => type === action.type) ? action.type : editing.ready || same >= 0 ? "ready" : "device";
    const setAction = (next) => ((editing.action = next), (editing.ready = false), draw());
    const choose = (label, options, value, pick) =>
      field(label, h("select", { "data-key": "action value", required: true, value: value ?? "", onchange: (event) => pick(event.target.value) }, h("option", { value: "" }, tr("Choose")), options.map(([id, name]) => h("option", { value: id }, name))));
    const typedField = (label, key, placeholder) =>
      field(label, h("input", { type: "text", "data-key": "action value", required: true, placeholder, value: action[key], oninput: (event) => (action[key] = event.target.value) }));
    let detail;
    if (type === "ready") {
      detail = field(
        tr("Key"),
        h(
          "select",
          {
            "data-key": "action value",
            required: true,
            value: same < 0 ? "" : String(same),
            onchange: (event) => {
              const ready = desk.catalogue[event.target.value];
              if (!ready) return;
              Object.assign(editing, { label: ready.label, icon: ready.icon, action: ready.action, ready: true });
              draw();
            },
          },
          h("option", { value: "" }, tr("Choose")),
          [...new Set(desk.catalogue.map((ready) => ready.group))].map((group) =>
            h("optgroup", { label: tr(group) }, desk.catalogue.map((ready, index) => (ready.group === group ? h("option", { value: String(index) }, ready.action.type === "command" ? ready.label : tr(ready.label)) : null))),
          ),
        ),
      );
    } else if (type === "app") {
      if (!apps) loadApps();
      detail = choose(tr("App"), (apps ?? []).map((app) => [app.id, app.name]), action.id, (id) => {
        editing.label ||= apps.find((app) => app.id === id)?.name ?? "";
        editing.icon = "app";
        setAction({ type, id });
      });
    } else if (type === "link") detail = field(tr("Web pages, one on each line"), h("textarea", { "data-key": "action value", required: true, rows: "3", placeholder: "https://", value: action.url, oninput: (event) => (action.url = event.target.value) }));
    else if (type === "keys") detail = typedField(tr("Keys"), "keys", "ctrl+shift+m");
    else if (type === "text") detail = field(tr("Text"), h("textarea", { "data-key": "action value", required: true, value: action.text, oninput: (event) => (action.text = event.target.value) }));
    else if (type === "command") detail = choose(tr("Command"), Object.keys(store.pc.commands).map((name) => [name, name]), action.name, (name) => setAction({ type, name }));
    else if (type === "page") detail = choose(tr("Page"), desk.pages.map((one) => [one.id, one.name]), action.page, (id) => setAction({ type, page: id }));
    else detail = h("p", { class: "hint" }, tr("Set up on the device. Edit its name and icon here."));

    const blank = { app: { id: "" }, link: { url: "" }, keys: { keys: "" }, text: { text: "" }, command: { name: "" }, page: { page: "" } };
    return h(
      "form",
      {
        class: "editor",
        onsubmit: async (event) => {
          event.preventDefault();
          const { ready, ...key } = editing;
          key.label = key.label.trim();
          if (!key.label) return toast(tr("Give the key a name"), true);
          if (key.icon === "app" && key.action.type !== "app") key.icon = "sparkle";
          if (await send({ op: "key.put", tile: tile.id, key }, tr("Key saved"))) {
            editing = null;
            draw();
          }
        },
      },
      sets
        ? [
            field(
              tr("For the app"),
              h("input", { type: "text", list: "key-sets", "data-key": "key app", placeholder: tr("Every other app, or a program such as game.exe"), value: editing.set ?? "", oninput: (event) => (editing.set = event.target.value.trim().toLowerCase()) }),
            ),
            h("datalist", { id: "key-sets" }, desk.sets.filter(([id]) => id).map(([id, name]) => h("option", { value: id }, tr(name)))),
            field(
              tr("Place"),
              h(
                "select",
                { "data-key": "key place", value: editing.dial ?? "", onchange: (event) => (editing.dial = event.target.value) },
                [
                  ["", tr("Key")],
                  ["left", tr("Dial turned left")],
                  ["right", tr("Dial turned right")],
                  ["press", tr("Dial pressed")],
                ].map(([value, label]) => h("option", { value }, label)),
              ),
            ),
          ]
        : null,
      field(
        tr("Action"),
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
          type === "device" ? h("option", { value: "device" }, tr("Set up on the device")) : null,
        ),
      ),
      detail,
      field(tr("Name"), h("input", { type: "text", "data-key": "key label", maxlength: 24, value: editing.label, oninput: (event) => (editing.label = event.target.value) })),
      iconPicker(desk, tr("Icon"), editing.icon, (name) => ((editing.icon = name), draw())),
      ownIcon("key icon", (name) => ((editing.icon = name), toast(tr("Icon set. Save the key")), draw())),
      h(
        "div",
        { class: "actions" },
        h("button", { class: "strong", type: "submit", "data-key": "key save" }, tr("Save key")),
        editing.id ? h("button", { class: "quiet", type: "button", "data-key": "key copy", onclick: () => ((copied = { ...copied, key: structuredClone(editing) }), toast(tr("Copied")), draw()) }, tr("Copy")) : null,
        h("button", { class: "quiet", type: "button", "data-key": "key cancel", onclick: () => ((editing = null), draw()) }, tr("Cancel")),
        editing.id ? h("button", { class: "danger", type: "button", "data-key": "key drop", onclick: async () => (await send({ op: "key.delete", tile: tile.id, key: editing.id }, tr("Key deleted. Select Undo to restore it"))) && ((editing = null), draw()) }, tr("Delete")) : null,
      ),
    );
  }

  async function loadApps() {
    apps = [];
    const reply = await post("/pc", { do: "apps" });
    apps = reply.ok ? reply.v : null;
    if (reply.ok) render();
  }

  function keys(event) {
    const key = event.key.toLowerCase();
    if (!event.ctrlKey || event.target.matches(TYPED)) return;
    if (key === "c" && selected && getSelection().isCollapsed) copyWidget();
    if (key === "v" && copied?.tile) pasteWidget();
    if (!["z", "y"].includes(key)) return;
    event.preventDefault();
    const redo = key === "y" || event.shiftKey;
    if (current()?.desk?.[redo ? "redo" : "undo"]) send({ op: redo ? "redo" : "undo" }, redo ? tr("Redone") : tr("Undone"));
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

  return { element, draw, keys, picture: drawPicture };
}
