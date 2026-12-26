# Strata

A Slate mod that shows the events, tasks and reminders kept in [Strata](https://strata.project-graphite.com) as Slate's calendar, and keeps
Slate's notes and habits in step with Strata. `strata/mod.json` and the built `slate-strata.exe` make the mod's folder.

## Settings

| Key | Setting | |
| --- | --- | --- |
| `token` | Access token | From Strata, Settings, Developer. `items:read` to read, `items:write` to change |
| `address` | Strata address | Empty for strata.project-graphite.com |
| `notes` | Keep notes and habits in Strata too | Off at first |

Without a token nothing is sent to Strata. With `notes` off Strata is asked only when Slate asks for the calendar or a check.

## Notes and habits

Quick notes and habits are copied both ways, after a change in Slate and every five minutes. `links.json` in the mod's folder remembers which is which.

- A note changed on both sides is kept twice.
- A note or habit deleted in Slate goes to Strata's trash (a habit is deleted for good). If two or more are linked and all of them are missing at once,
  nothing is deleted and they come back from Strata.
- One deleted in Strata is deleted in Slate only if it came from Strata and was not changed since.
- Slate takes check-ins for today and yesterday only, so older days of a habit stay in Strata.
- A note longer than 10,000 letters, or a list over 200 items or with an item over 500 letters, stays in Strata only. A title is shortened to 80 letters in Slate.

## Switched off

Notes and habits stay as they are in both places. `links.json` is kept, so switching on again carries on: what was deleted in Slate meanwhile is then
deleted in Strata.
