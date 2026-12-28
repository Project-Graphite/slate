# Coding agents, Beacon and Lattice

Coding agents, Beacon and Lattice share `slate-agents.exe`. Slate starts a separate process for each enabled mod. Each release folder includes the executable and its own `mod.json`.

| Folder | Run as | Widgets |
| --- | --- | --- |
| `coding-agents` | `slate-agents.exe agents` | `sessions` shows activity from local agent files. `limits` shows plan usage and marks how much of each usage period has elapsed |
| `beacon` | `slate-agents.exe beacon` | `sessions`: live sessions, requests and prompts from [Beacon](https://github.com/Project-Graphite/beacon) |
| `lattice` | `slate-agents.exe lattice` | View `sessions`, `tokens` and `limits` from [Lattice](https://github.com/Project-Graphite/lattice) or start a session |

Slate reads session files while the widget is visible. It monitors Beacon while a device can display requests.

## Coding agents settings

| Setting | Meaning |
| --- | --- |
| Answer agents from your devices | Off by default. Enabling it installs the hooks listed below |
| Offer a reply when Claude finishes a turn | Claude waits up to 90 seconds for a reply from a device |
| Show chat titles and last words | Off by default to keep chat text on the PC |
| Other Claude Code folders | Include sessions and plan limits from other Claude Code accounts |
| API keys | Used for Ollama Cloud, Z.ai and MiniMax limits. Leave blank to use the provider’s environment variable |

Slate uses existing sign-ins to check limits for Claude, Codex, Antigravity, Grok, Mistral Vibe, Cline and Command Code. If installed, CodexBar adds providers and a 30-day spending estimate.

## Approvals

Only connected devices with full access can receive requests while showing Slate. If none is available or the mod isn’t running, the hook exits with code 0 and the agent prompts you on the PC. Requests wait up to 90 seconds before returning to the PC. Beacon continues to handle agents it already manages.

**Answer agents from your devices** updates the files below for detected agents. For Claude Code and Cursor, this includes running WSL distributions. The hook runs `slate-agents.exe hook <agent> <the mod's data folder>`.

Start a new agent session after enabling approvals. In Codex, open `/hooks` to review and trust the hook.

| Agent | File |
| --- | --- |
| Claude Code | `.claude\settings.json` |
| Codex | `.codex\hooks.json` and a single-question tool named `ask_on_tablet` in `.codex\config.toml` |
| Cursor | `.cursor\hooks.json` |
| Copilot CLI | `.copilot\hooks\slate.json` |
| Pi, Gentle Shell | an extension file `extensions\slate-approvals.ts` |
| WorkBuddy | `.workbuddy\settings.json` |

Slate uses local services for OpenCode and Mistral Vibe without changing their files.

Before editing an existing file, Slate backs it up as `<name>.slate.bak`. If you turn off approvals, disable the mod or remove it, Slate removes only its own additions and deletes the backup. If nothing else changed, the original file is restored byte for byte.

Closing Slate leaves hooks in place. Slate replaces older hooks (`Slate.exe hook …`) when approvals are enabled and removes them when disabled.

The mod’s data folder stores the list of changed files in `approvals.json` and the last known Claude limits.
