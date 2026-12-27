# Mods of your own

A mod is a folder with a file `mod.json` in `%LOCALAPPDATA%\Slate\mods\<folder name>\` (or
`%SLATE_HOME%\mods\` when that variable is set). There are two kinds:

- **An app that is already there** and answers over HTTP on this PC. The mod puts its switches on your
  devices as keys, lit up with what is really on. Slate runs nothing. See
  [An app over HTTP](#an-app-over-http).
- **A program that Slate runs.** It can bring widgets, keys, settings, a calendar or an understanding
  of what is said. See [A program](#a-program). The mods in [`mods/`](../mods) of this repository are
  of this kind.

Slate looks into the folder every few seconds, so nothing has to be started again. A mod you put there
is **off**, and Slate offers it once, on your devices and in **Mods** in the window on the PC. While it
is off Slate asks it nothing and runs nothing of it. One that cannot work says in **Mods** what is wrong
with it, and is read again when you change its folder. Changing `mod.json` ends a program and starts it
again. To remove a mod, press **Remove** there, or switch it off and delete its folder. One that you put
back later is off again.

A program has all the rights of your Windows account, and Slate does not hold it back. Add one only
if you trust who made it.

## An app over HTTP

```json
{
  "name": "Desk lamp",
  "about": "One plain sentence.",
  "get": "https://example.com/desk-lamp",
  "address": "http://localhost:5000",
  "state": "state",
  "press": "press",
  "keys": [
    { "id": "lamp", "title": "Lamp", "icon": "bulb", "on": "Lamp", "say": "lamp" },
    { "id": "away", "title": "Leave", "title_on": "Come back", "icon": "power", "on": "Away" }
  ],
  "dark": "Away"
}
```

Only `name`, `about` and `address` are required. A field Slate does not know is an error.

| Field | Meaning |
| --- | --- |
| `address` | `http://localhost:` or `http://127.0.0.1:` and a port |
| `get` | A page to get the app from, opened by the button **Get** while the app is not running |
| `state` | The path that says how things are, such as `state`. Slate reads it about once a second while a device is connected |
| `press` | The path a pressed key is sent to |
| `keys` | The keys devices are offered while the app runs |
| `dark` | A name in the state. While it is `true`, each device that shows Slate switches its screen off, whatever **Off with the PC** is set to |
| `spotify` | Lets the app control Spotify, see [below](#spotify) |

The folder's name and each key's `id` have small letters, digits and hyphens. The folder's name
cannot be one Slate uses itself, such as `media`.

### `keys`

| Field | Meaning |
| --- | --- |
| `id` | What Slate sends when the key is pressed |
| `title` | The name of the key |
| `icon` | One of the icons of the key editor, such as `bulb`, `sun`, `monitor`, `power`, `bolt` or `lock` |
| `on` | The name in the state that is `true` while it is on |
| `title_on` | Another name for the key while it is on |
| `say` | What you call it when it is something to switch on and off, such as `lamp` |

A key can also be the answer to a knock, a step of a routine and what a timer does at its end. With
`say` it gets three more things: the voice commands "lamp on" and "lamp off", the same two as steps
for routines, and the automation **Lamp off when I leave** under Senses. That one switches it on
again only if it was what switched it off.

The state can hold more keys, for things only the app knows, such as looks a person made in it:

```json
{ "Lamp": true, "Away": false,
  "Keys": [
    { "Id": "warm", "Title": "Warm", "Icon": "flame", "Group": "Look", "On": true, "Choice": true },
    { "Id": "party", "Title": "Party", "On": false },
    { "Id": "left-screen", "Title": "Left screen", "On": true, "Monitor": "\\\\?\\DISPLAY#DELA0EC#5&1df4dd1b&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}" }
  ] }
```

They come after those of `mod.json`, in this order, and go when the app leaves them out. `Id` and
`Title` are required and work like `id` and `title`. `On` says whether the key is lit. `Group` is a
heading for keys that belong together. With `Choice`, it is one of several of which one is always on,
so nothing can switch it off. `Monitor` is for a key that turns one monitor off and on, and holds the
monitor's device path, the `monitorDevicePath` of Windows' `DisplayConfigGetDeviceInfo`. Slate then
shows the key with that monitor in **Monitors**, and the Assistant turns the monitor off and on by its
name. The keys can be keys of a device, steps of a routine and something you ask the
Assistant for, but get no voice commands of their own.

### The screens of your devices

With `dark`, a device's screen goes off with your app and comes back when the state says `false`
again, by itself while the device is charging. If you wake the device before that, its screen goes
off again after a minute without a touch. Android has to let Slate lock the screen first: press the
button that turns the screen off in the dock once.

## What the app answers

`GET /state` returns one object with what `on` and `dark` name:

```json
{ "Lamp": true, "Away": false }
```

`POST /press` gets the key's `id` as plain text and switches it over. It returns a sentence for the
person who pressed, or a problem:

```json
{ "Say": "The lamp is on" }
```

```json
{ "Error": "The lamp did not answer" }
```

An app that answers `404` is said to need an update, and one that does not answer is said not to be
running. Slate waits one second for the state and 15 seconds for a press.

## Spotify

```json
"spotify": { "state": "spotify-remote", "ask": "spotify-request" }
```

Slate then controls Spotify through this app while the mod is on and the app answers, and otherwise
through your own Spotify sign-in.

`GET` on the `state` path returns `null` when nothing is known, or:

| Field | Meaning |
| --- | --- |
| `Api` | `3` |
| `Title`, `Uri` | The song |
| `Liked` | Whether it is in Liked songs |
| `Volume` | Spotify's own volume, from 0 to 100 |
| `SavedIn` | The names of your playlists that hold the song |
| `Queue` | The next songs, each with `Title`, `Artist`, `Cover`, `Uri` and `Uid` |

`POST` on the `ask` path gets `{ "Name": …, … }` and returns `Say` or `Error`, as above, or a list:

| `Name` | With | Returns |
| --- | --- | --- |
| `queue`, `playlists`, `albums`, `artists`, `liked`, `recent`, `devices` | `Offset` | `Items` |
| `open` | `Uri`, `Offset` | `Items` |
| `search` | `Text` | `Items` |
| `saved` | `Uri`, `Text`, `Offset` | `Items`: your playlists, with `Active` on those that hold the song |
| `play` | `Uri`, `Context`, `Uid` | `Say` |
| `skip`, `remove` | `Uri`, `Uid` | `Say` |
| `add`, `radio`, `transfer` | `Uri` | `Say` |
| `save` | `Uri`, `Context` (the playlist), `On` | `Say` |
| `create` | `Text` (the new playlist's name), `Uri` | `Say` |
| `volume` | `Value` | `Say` |
| `like` | `On` | `Say` |

An item has `Kind` (`track`, `playlist`, `album`, `artist` or `device`), `Uri`, `Title`, `Sub` and
`Cover`. The PC loads each `Cover` for its devices, so it has to be an `https://` address on
`scdn.co` or `spotifycdn.com`. Beside `Items`, a list can have `Next`, the `Offset` of its next page,
and `Play`, the `Uri` that plays all of it.

## A program

```json
{
  "name": "Dice",
  "about": "One plain sentence.",
  "version": "1.0.0",
  "icon": "sparkle",
  "run": "dice.exe",
  "settings": [{ "key": "sides", "title": "Sides", "hint": "6" }],
  "widgets": [{ "id": "last", "name": "Last throw", "about": "What fell last", "icon": "sparkle", "width": 2, "height": 1 }],
  "keys": [{ "id": "throw", "title": "Throw", "icon": "bolt" }]
}
```

`run` is a file in the mod's folder, and `arguments` are what it gets. Slate starts it when the mod is
on, ends it when the mod is switched off or Slate ends, and starts it again after a crash, with longer
and longer pauses. What it writes to standard error goes to `slate.log`.

| Field | Meaning |
| --- | --- |
| `settings` | What the window on the PC asks for: `key`, `title`, and `ask`, one of `text` (the default), `secret` (kept in Windows Credential Manager), `switch` or `lines`. `hint` is an example, and `needed` says that the mod does not work without it |
| `help` | A sentence above the settings |
| `widgets` | What can be put on a page: `id`, `name`, `about`, `icon`, the usual `width` and `height`, and `filters` |
| `keys` | As [above](#keys) |
| `reads`, `does` | The topics of Slate the mod reads and the actions it does, such as `["notes"]` and `["pad"]`. `["*"]` is all of them, except that no mod gets pictures of your windows |
| `boards` | `true` to read and change the pages of a device |
| `calendar`, `voice` | `true` to be the calendar Slate reads and writes, or to hear what is said to it. One mod can be each |

A filter has a `key`, a `title`, `choices` as pairs of value and name, and `all`, the name of no choice.
A widget with a filter shows only rows that fit it.

### What they say to each other

One JSON object a line, in UTF-8, over the program's standard input and output.

Slate says:

| Message | When |
| --- | --- |
| `{"t": "hello", "api": 1, "slate": "1.3.0", "folder": "…", "settings": {…}}` | First. `folder` is where the mod may keep its own data, `%LOCALAPPDATA%\Slate\mods-data\<folder name>`. It stays when the mod is updated or removed |
| `{"t": "settings", "settings": {…}}` | They changed |
| `{"t": "shown", "widgets": ["last"], "banners": true}` | What devices show now. `banners` says that one would show a notice at once. Nothing shown means nothing to do |
| `{"t": "topic", "topic": "notes", "value": …}` | A topic the mod watches |
| `{"t": "ask", "id": 7, "what": "key", …}` | Something that wants an answer |
| `{"t": "answer", "id": 3, "value": …}` or `"error": "…"` | To what the mod asked for |

The mod says:

| Message | Meaning |
| --- | --- |
| `{"t": "answer", "id": 7, "value": …}` or `"error": "…"` | To an `ask`, within 15 seconds. An error is shown to the person as it is |
| `{"t": "show", "widget": "last", "view": {…}}` | What a widget shows |
| `{"t": "asking", "asking": [notice, …]}` | Everything that wants an answer from the person now |
| `{"t": "state", "state": {"Lamp": true}}` | What `on` and `dark` in `mod.json` name |
| `{"t": "watch", "topics": {"notes": 1000}}` | Topics to hear about, each with how often Slate should read it, in milliseconds. When somebody else asks for it more often, you hear it more often too |
| `{"t": "read", "id": 1, "topics": ["stats"], "fresh": true}` | Read topics once. `fresh` first reads again what Slate otherwise reads only while somebody looks at it. The answer is `{"values": {…}, "off": {…}}`, and `off` says why a topic is not there |
| `{"t": "do", "id": 2, "do": {"act": "pad.note.save", …}}` | Do something in Slate |
| `{"t": "boards", "id": 3, "device": "…"}`, `{"t": "change", "id": 4, "device": "…", "change": {…}}` | Read and change the pages of a device |

| `what` | With | Answer |
| --- | --- | --- |
| `check` | | How it stands, in a sentence, or what is wrong |
| `key` | `key` | A sentence for the person who pressed, or `null` |
| `open` | `with`, from what was tapped | The view of a sheet |
| `press` | `with`, `text` from a `write` row or a reply, `chosen` from a `choose` row | A sentence, `null`, or `{"say": "…", "view": {…}, "close": true}` |
| `off` | | The mod is being switched off or removed. Put back what it changed on this PC, within 5 seconds. An error says what is still changed: the person sees it, and the mod is not removed. After no answer at all, a second **Remove** removes it anyway |

An answer to a `what` the mod does not know is an error.

[`mods/kit`](../mods/kit) does all of this for a mod in Rust. What `calendar` and `voice` add is in the
sources of [Strata](../mods/strata) and the [Assistant](../mods/assistant).

### A view

```json
{ "title": "Last throw", "rows": [{ "title": "Four", "note": "just now" }], "buttons": [{ "title": "Throw again", "press": { "throw": true } }] }
```

`title`, `note` (about all rows, so a widget with a filter hides it), `empty` (shown without rows), `problem` (shown instead of rows), `rows`, `buttons` and `now`.
`now` is `true` while something is going on. The control centre then shows the widget.
A sheet can also say `again`: ask for it again after so many milliseconds. A row is one of these:

| Row | Fields |
| --- | --- |
| Heading | `head`, `note` |
| Line | `title`, `sub`, `note` and `value` at its end, `icon`, `tone` (`good`, `accent`, `danger` or `muted`), `bar` from 0 to 1 with a `mark` on it, `open`, `press`, `buttons` |
| Text | `text`, and `as`: `plain`, `quiet`, `markdown`, `code` or `diff` |
| Numbers side by side | `numbers`: a list of `name` and `value` |
| Bars side by side | `bars`: a list of `name`, `value`, `said` and `open` |
| Something to write | `write`: `hint`, `lines`, `send`, `press` |
| Something to choose | `choose`: `id`, `many`, `from` (a list of `id`, `title` and `sub`) and `own` for an answer of one's own |

A row with `"of": {"agent": "claude"}` is hidden by a filter `agent` with another value. `open` and
`press` are any JSON, which comes back as `with`. A button has a `title`, an `icon`, `press` or `open`,
and `strong`, `danger`, `hold` (it has to be held, so say so in the title: “Hold to allow”) or `confirm` (a question first).

A notice has `id`, `title`, `text`, `icon`, `open`, `buttons`, `until` (milliseconds since 1970),
`away` (a `press` that closing the card sends) and `quiet` (no sound). Devices show it as a card above
any page until it leaves the list, is put away or `until` has passed. A button of a notice can say
`replies`: the card then opens a field to write in, with the `choices` of the notice, a list of texts,
as ready answers above it. The words come back as `text`.
