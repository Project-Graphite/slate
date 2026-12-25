# Mods of your own

A personal mod connects Slate to an app of yours that runs on this PC and answers over HTTP. It puts
that app's switches on your devices as keys, lit up with what is really on. It is a folder with one
file, `mod.json`, in `%LOCALAPPDATA%\Slate\mods\<folder name>\` (or `%SLATE_HOME%\mods\` when that
variable is set).

Slate reads the folder when it starts. A new mod is **off**. Switch it on under **Personal mods** in
**Mods**, in the window on the PC. A mod only talks to this PC and runs no program, and while it is
off Slate asks it nothing. One that cannot work says there what is wrong with it. To remove a mod,
delete its folder and start Slate again.

## The file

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
| `dark` | A name in the state. While it is `true`, each device that shows Slate switches its screen off, whatever **Screen off when the PC** is set to |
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
`Cover`. Beside `Items`, a list can have `Next`, the `Offset` of its next page, and `Play`, the `Uri`
that plays all of it.
