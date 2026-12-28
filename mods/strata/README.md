# Strata

Use [Strata](https://strata.project-graphite.com) as Slate’s calendar for events, tasks and reminders. You can also sync quick notes.

To package the mod, include `strata/mod.json` and `slate-strata.exe`.

## Settings

| Key | Setting | How to set it up |
| --- | --- | --- |
| `token` | Access token | In Strata, open Settings > Developer and create a token. Select `items:read` to view items and `items:write` to edit them |
| `address` | Strata address | Leave blank to use strata.project-graphite.com |
| `notes` | Keep notes in Strata too | Off by default |

Slate sends nothing to Strata without a token. With `notes` off, it contacts Strata only for calendar requests and connection checks.

## Notes

When enabled, quick notes sync both ways after edits in Slate and every five minutes. The mod tracks matching notes in `links.json` in its data folder.

- If both apps make different changes to the same title or text, Slate keeps both versions.
- Deleting a linked note in Slate moves it to Strata’s trash. If at least two notes are linked and all linked notes disappear from Slate together, Slate restores them from Strata instead.
- Deleting a note in Strata removes it from Slate only if it came from Strata and hasn’t changed in Slate.
- Slate imports up to 10,000 characters per note or 200 checklist items of up to 500 characters each. Longer notes and lists stay in Strata. Slate shortens imported titles to 80 characters.

## When note sync is off

Turning off sync leaves notes in both apps and keeps `links.json`. When you turn sync back on, notes deleted in Slate while sync was off move to Strata’s trash unless the safeguard above applies.
