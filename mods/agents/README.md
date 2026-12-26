# Coding agents, Beacon and Lattice

Three Slate mods in one program, `slate-agents.exe`. Slate starts one process for each mod that is on.
Each folder here holds that mod's `mod.json`; the released folder also holds the program.

| Folder | Run as | Widgets |
| --- | --- | --- |
| `coding-agents` | `slate-agents.exe agents` | `sessions`: what each agent is doing, read from its own files on this PC. `limits`: plan limits, with a mark for how far each time window has gone |
| `beacon` | `slate-agents.exe beacon` | `sessions`: live sessions, requests and prompts from [Beacon](https://github.com/Project-Graphite/beacon) |
| `lattice` | `slate-agents.exe lattice` | `sessions`, `tokens`, `limits` from [Lattice](https://github.com/Project-Graphite/lattice), and starting a session |

Files are read only while a widget is shown. Beacon is followed while a device could show its requests.

## Settings of Coding agents

| Setting | Meaning |
| --- | --- |
| Answer agents from your devices | Off at first. Adds the hooks below |
| Offer a reply when Claude finishes a turn | Claude waits up to 90 seconds for a reply from a device |
| Show chat titles and last words | Off at first, so chat text stays on the PC |
| Other Claude Code folders | A second account: its sessions and plan limits |
| API keys | Ollama Cloud, Z.ai and MiniMax limits. Without one, the provider's usual environment variable is used |

Claude, Codex, Antigravity, Grok, Mistral Vibe, Cline and Command Code limits are found from their own sign-ins, and CodexBar, when
installed, adds more providers and a 30 day spend estimate.

## Approvals

A request waits on a device only while one is connected and shows Slate. When none is, or the mod is not running, the hook exits at once
with code 0 and the agent asks on the PC. A request that nobody answers goes back after 90 seconds.
Agents that Beacon already answers are left to Beacon.

Switching it on changes these files for each agent found on this PC, and in running WSL distributions for Claude Code and Cursor.
The hook runs `slate-agents.exe hook <agent> <the mod's data folder>`.

| Agent | File |
| --- | --- |
| Claude Code | `.claude\settings.json` |
| Codex | `.codex\hooks.json`, and in `.codex\config.toml` a tool `ask_on_tablet` that asks one question |
| Cursor | `.cursor\hooks.json` |
| Copilot CLI | `.copilot\hooks\slate.json` |
| Pi, Gentle Shell | an extension file `extensions\slate-approvals.ts` |
| WorkBuddy | `.workbuddy\settings.json` |

OpenCode and Mistral Vibe are asked through their own local services, with no file changes.

A file is copied to `<name>.slate.bak` before its first change. Switching the setting off, or switching off or removing the mod,
takes out only what Slate added and deletes the copy; when nothing else changed meanwhile the file is byte for byte as before. Closing
Slate changes nothing. Hooks that earlier Slate versions added (`Slate.exe hook …`) are replaced when approvals are on and removed
when they are off.

The mod keeps `approvals.json` (which files it changed) and the last Claude limits in its data folder.
