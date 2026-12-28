# Mods of your own

Place `mod.json` in `%LOCALAPPDATA%\Slate\mods\<folder name>\`. If `SLATE_HOME` is set, create the mod folder under `%SLATE_HOME%\mods\` instead. Choose one of two types.

- **Connect an existing app.** Slate sends HTTP requests to a running app on this PC and displays its switches as keys. Lit keys indicate active switches. See [An app over HTTP](#an-app-over-http).
- **Run a program.** Slate starts your executable to provide widgets, keys, settings, calendar access or voice commands. See [A program](#a-program) and the examples in [`mods/`](../mods).

Slate checks the folder every few seconds. New mods start **off**. Slate offers each one once on your devices and under **Mods** on the PC. It won’t start or contact the mod until you enable it.

Check **Mods** for errors. Slate checks the folder again after changes. Editing `mod.json` restarts a running mod. To uninstall, choose **Remove** or disable the mod and delete its folder. Reinstalled mods start off.

Mod programs run with all the permissions of your Windows account. Install only mods from authors you trust.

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

An HTTP mod requires `name`, `about` and `address`. Add `press` if you define `keys`, and `state` if you use `on` or `dark`. Slate rejects unknown fields.

| Field | Meaning |
| --- | --- |
| `address` | `http://localhost:` or `http://127.0.0.1:` and a port |
| `get` | HTTPS download page opened by **Get** when the app isn’t running |
| `state` | Path for reading app state. Slate polls about once a second while a device is connected |
| `press` | Path that receives the pressed key’s ID |
| `keys` | Keys available while the app runs |
| `dark` | State field that turns off screens on devices showing Slate when `true`, regardless of **Screen off when PC** |
| `spotify` | Route Spotify controls through this app. See [below](#spotify) |

Use only lowercase English letters, digits and hyphens in folder names and key IDs (`id`). Give each key a unique ID. Built-in names such as `media` are reserved for Slate.

### `keys`

| Field | Meaning |
| --- | --- |
| `id` | What Slate sends when the key is pressed |
| `title` | The name of the key |
| `icon` | One of the icons of the key editor, such as `bulb`, `sun`, `monitor`, `power`, `bolt` or `lock` |
| `on` | Boolean state field that lights the key when `true`. Required for `title_on` and `say` |
| `title_on` | Label shown while the key is on |
| `say` | Spoken name for an on/off switch, such as `lamp` |

Use a key in a routine or trigger it with a knock or timer. Setting `say` to "lamp" adds "lamp on" and "lamp off" as voice commands and routine steps. The Senses automation **Lamp off when I leave** turns the lamp back on only if it switched it off.

Return additional keys in the app’s state for options such as user-created presets.

```json
{ "Lamp": true, "Away": false,
  "Keys": [
    { "Id": "warm", "Title": "Warm", "Icon": "flame", "Group": "Look", "On": true, "Choice": true },
    { "Id": "party", "Title": "Party", "On": false },
    { "Id": "left-screen", "Title": "Left screen", "On": true, "Monitor": "\\\\?\\DISPLAY#DELA0EC#5&1df4dd1b&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}" }
  ] }
```

Slate appends dynamic keys after the keys in `mod.json`, in response order. Omit a key to remove it. Each key needs a unique `Id` and a non-empty `Title`, equivalent to `id` and `title`.

`On` controls the light and `Group` sets a heading. Use `Choice` for mutually exclusive options that can’t be switched off individually.

For a monitor switch, set `Monitor` to the `monitorDevicePath` returned by Windows’ `DisplayConfigGetDeviceInfo`. Slate shows the key under **Monitors** and the Assistant can switch the monitor by name.

Use dynamic keys on devices, in routines or through the Assistant. They don’t create separate voice commands.

### Device screen control

Press the dock’s screen-off button once and allow Slate to lock the screen when Android asks. While the field named by `dark` is true, waking the device manually keeps it awake until a minute passes without a touch. When the field returns to `false`, a charging device wakes automatically.

## HTTP requests and responses

`GET /state` returns an object with the fields named by `on` and `dark`.

```json
{ "Lamp": true, "Away": false }
```

`POST /press` receives the key’s `id` as plain text. The app handles the press and returns a message or an error for the user.

```json
{ "Say": "The lamp is on" }
```

```json
{ "Error": "The lamp did not answer" }
```

Slate waits one second for state and 15 seconds for a key press. A `404` prompts the user to update the app. If the app doesn’t respond, Slate reports that it isn’t running.

## Spotify

```json
"spotify": { "state": "spotify-remote", "ask": "spotify-request" }
```

Slate uses the app for Spotify controls while the mod is enabled and responding. Otherwise, Slate uses your Spotify sign-in.

`GET` on the `state` path returns `null` if the state is unknown. Otherwise it returns these fields.

| Field | Meaning |
| --- | --- |
| `Api` | `3` |
| `Title`, `Uri` | Track title and URI |
| `Liked` | Whether the track is in Liked Songs |
| `Volume` | Spotify's own volume, from 0 to 100 |
| `SavedIn` | Names of your playlists that contain the track |
| `Queue` | The next songs, each with `Title`, `Artist`, `Cover`, `Uri` and `Uid` |

`POST` on the `ask` path accepts `{ "Name": …, … }` and returns `Say`, `Error` or a list.

| `Name` | With | Returns |
| --- | --- | --- |
| `queue`, `playlists`, `albums`, `artists`, `liked`, `recent`, `devices` | `Offset` | `Items` |
| `open` | `Uri`, `Offset` | `Items` |
| `search` | `Text` | `Items` |
| `saved` | `Uri`, `Text`, `Offset` | `Items` lists your playlists. `Active` marks those containing the track |
| `play` | `Uri`, `Context`, `Uid` | `Say` |
| `skip`, `remove` | `Uri`, `Uid` | `Say` |
| `add`, `radio`, `transfer` | `Uri` | `Say` |
| `save` | `Uri`, `Context` (the playlist), `On` | `Say` |
| `create` | `Text` (the new playlist's name), `Uri` | `Say` |
| `volume` | `Value` | `Say` |
| `like` | `On` | `Say` |

Each item has `Kind` (`track`, `playlist`, `album`, `artist` or `device`), `Uri`, `Title`, `Sub` and `Cover`. The PC fetches covers for devices. Use an `https://` URL on `scdn.co` or `spotifycdn.com`.

Alongside `Items`, a response can include `Next` (the next page’s `Offset`) and `Play` (the `Uri` for playing the whole list).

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

Set `run` to the executable’s filename in the mod folder and `arguments` to its command-line arguments. Slate starts the program when enabled and stops it when disabled or when Slate exits. After a crash, Slate retries with increasing delays. Standard error goes to `slate.log`.

| Field | Meaning |
| --- | --- |
| `settings` | PC settings use `key`, `title` and `ask`. Choose `text` (default), `secret` (Windows Credential Manager), `switch` or `lines`. Use `hint` for an example and `needed` for a required value |
| `help` | A sentence above the settings |
| `widgets` | Widget definitions include `id`, `name`, `about`, `icon`, default `width` and `height`, and `filters` |
| `keys` | As [above](#keys) |
| `reads`, `does` | Allowed topics and action groups, such as `["notes"]` and `["pad"]`. Even with `["*"]`, mods can’t read downloads or request window images |
| `boards` | `true` to read and change the pages of a device |
| `calendar`, `voice` | Set `calendar` to `true` to handle calendar reads and writes, or `voice` to `true` to handle speech. Only one mod can fill each role |

A filter has a `key`, a `title` and `choices` (value and label pairs). Use `all` for the label that shows every row. Selecting a value shows only matching rows.

### Message format

Exchange one UTF-8 JSON object per line over the program’s standard input and output.

Messages from Slate

| Message | When |
| --- | --- |
| `{"t": "hello", "api": 1, "slate": "1.3.0", "folder": "…", "settings": {…}}` | First message. Store mod data in `folder` (`%LOCALAPPDATA%\Slate\mods-data\<folder name>`). This folder survives updates and mod removal |
| `{"t": "settings", "settings": {…}}` | Sent when settings change |
| `{"t": "shown", "widgets": ["last"], "banners": true}` | Lists visible widgets. `banners` indicates whether a device can display a notice now |
| `{"t": "topic", "topic": "notes", "value": …}` | Update to a subscribed topic |
| `{"t": "ask", "id": 7, "what": "key", …}` | Request requiring a reply with the same `id` |
| `{"t": "answer", "id": 3, "value": …}` or `"error": "…"` | Reply to a request from the mod |

Messages from the mod

| Message | Meaning |
| --- | --- |
| `{"t": "answer", "id": 7, "value": …}` or `"error": "…"` | Reply to `ask` within 15 seconds, or 5 seconds for `off`. Users see the error text unchanged |
| `{"t": "show", "widget": "last", "view": {…}}` | Current widget view |
| `{"t": "asking", "asking": [notice, …]}` | Complete list of pending notices |
| `{"t": "state", "state": {"Lamp": true}}` | Values for the fields named by `on` and `dark` in `mod.json` |
| `{"t": "watch", "topics": {"notes": 1000}}` | Subscribe to topics with polling intervals in milliseconds. A faster subscriber can increase the update rate |
| `{"t": "read", "id": 1, "topics": ["stats"], "fresh": true}` | Read topics once. `fresh` refreshes on-demand topics first. The reply is `{"values": {…}, "off": {…}}`. Check `off` for reasons a topic is missing |
| `{"t": "do", "id": 2, "do": {"act": "pad.note.save", …}}` | Run a Slate action |
| `{"t": "boards", "id": 3, "device": "…"}`, `{"t": "change", "id": 4, "device": "…", "change": {…}}` | Read or edit a device’s pages |

| `what` | With | Answer |
| --- | --- | --- |
| `check` | | One sentence describing the mod’s status or error |
| `key` | `key` | A message for the user or `null` |
| `open` | `with` from the selected item | A sheet view |
| `press` | `with`, `text` from a `write` row or a reply, `chosen` from a `choose` row | A sentence, `null`, or `{"say": "…", "view": {…}, "close": true}` |
| `off` | | Undo the mod’s PC changes within 5 seconds when disabling or removing it. Return an error describing any changes left in place to block removal. If the mod doesn’t reply, selecting **Remove** again forces removal |

Return an error for an unknown `what` value.

For Rust mods, use [`mods/kit`](../mods/kit). See [Strata](../mods/strata) for `calendar` and the [Assistant](../mods/assistant) for `voice`.

### A view

```json
{ "title": "Last throw", "rows": [{ "title": "Four", "note": "just now" }], "buttons": [{ "title": "Throw again", "press": { "throw": true } }] }
```

A view contains `title`, `note`, `empty`, `problem`, `rows`, `buttons` and `now`. Filters hide the overall note. Use `empty` when there are no rows and `problem` to replace rows with an error.

Set `now` to `true` to show an active widget in the control centre. In a sheet, set `again` to the refresh interval in milliseconds. The table lists the row types.

| Row | Fields |
| --- | --- |
| Heading | `head`, `note` |
| Line | `title`, `sub`, `note` and `value` at its end, `icon`, `tone` (`good`, `accent`, `danger` or `muted`), `bar` from 0 to 1 with a `mark` on it, `open`, `press`, `buttons` |
| Text | `text`, and `as`: `plain`, `quiet`, `markdown`, `code` or `diff` |
| Numbers side by side | `numbers`: a list of `name` and `value` |
| Bars side by side | `bars`: a list of `name`, `value`, `said` and `open` |
| Text input | `write`: `hint`, `lines`, `send`, `press` |
| Selection | `choose`: `id`, `many`, `from` (a list of `id`, `title` and `sub`) and `own` for a custom answer |

A row with `"of": {"agent": "claude"}` is hidden when the `agent` filter selects a different value. Slate returns the JSON from `open` or `press` as `with`.

Buttons use `title`, `icon` and either `press` or `open`. Use `strong` or `danger` for emphasis, `confirm` for a confirmation prompt or `hold` for a long press. Include the gesture in the title, such as “Hold to allow”.

A notice uses `id`, `title`, `text`, `icon`, `open` and `buttons`. The card stays above the current page until dismissed, removed from the list or expired. Set `until` in milliseconds since 1970, `away` to the `press` sent on dismissal and `quiet` to silence the alert.

Set `replies` on a button to open a text field. The notice’s `choices` appear as suggested replies. Slate returns the reply as `text`.
