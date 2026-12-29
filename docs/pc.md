# The window on your PC

Open Slate from the system tray or Start menu. On **Board**, add, move or resize widgets and edit pages and keys. You can edit offline and back up or restore your pages. Changes sync when the device connects.

Select a widget for its settings. Its own come first, and **Appearance** holds the ones every widget has.

Use Ctrl+C and Ctrl+V to copy and paste widgets. Ctrl+Z and Ctrl+Y undo and redo edits made on either screen.

**Screen sizes.** Slate fits each page to the screen. Editing at a different size saves a separate arrangement for that size. Use the size picker to edit it.

Slate opens a local page in Microsoft Edge. Only this PC can access it, and only while the window is open. Your device shares its screen only while you view **Board**.

**Where the board lives.** Each device uploads its board on first connection. After that, the PC’s copy takes priority if both change. The settings folder holds current and previous boards in `boards`, images in `pictures` and custom fonts in `fonts`.

Offline, you can browse the last synced board, use timers and notes, and unlock with your PIN. To reuse a board on a new device, select **Copy the board of**. Both apps must run the same version.

## Mods

Open **Mods** to enable features, connect accounts and check settings. Turning a mod off stops its connections and actions and hides its widgets and keys from the picker. Existing widgets let you turn it back on.

App integrations start off. Slate checks only whether the app is installed until you choose **Switch on**. Choose **Not now** to dismiss the suggestion permanently.

| App | Setup | Data source |
| --- | --- | --- |
| Steam | Switch it on | Local Steam files. See [Steam friends](widgets.md#steam-friends) for public profile requests |
| SteelSeries Sonar | Switch it on | Channels from SteelSeries GG on this PC |
| OBS Studio | Switch it on | Slate reads the WebSocket port and password from local OBS settings and can enable the server. For another PC, enter its address and password under **Mods** |
| Spotify, Discord | Create a developer app for each service | See [Spotify](widgets.md#spotify-and-lyrics) and [Discord](widgets.md#discord) |

If a widget needs setup, follow its prompt to sign in, open the app or retry. Slate reconnects automatically after an app restarts or its password changes.

On Android, open **Mods** in settings to check each mod’s status. Changing a mod requires full access.

## More mods

Add or remove optional programs under **Mods** > **More mods**.

| Mod | What it adds | Download |
| --- | --- | --- |
| Assistant | Control your PC and ask questions by voice. See [Assistant](voice.md#assistant) | 250 MB |
| Coding agents | Monitor sessions and plan usage, and respond to requests from Claude Code, Codex and other agents | 1.5 MB |
| Beacon | Live sessions, requests and prompts from [Beacon](https://github.com/Project-Graphite/beacon) | 1.5 MB |
| Lattice | Review sessions, token usage and plan limits from [Lattice](https://github.com/Project-Graphite/lattice) or start a session | 1.5 MB |
| Strata | Events, tasks and notes kept in [Strata](https://strata.project-graphite.com) | 1 MB |

Slate requests the list from your version’s GitHub release only when you open **Mods**. **Get** downloads the mod, verifies its SHA-256 checksum and starts it. Enabled mods run under your Windows account.

See what each mod changes on your PC in [Assistant](../mods/assistant/README.md), [Coding agents, Beacon and Lattice](../mods/agents/README.md) and [Strata](../mods/strata/README.md).

See [Mods of your own](mods.md) to add custom keys or widgets with `mod.json`. Manually added mods start off.

## Your own commands

Devices can run only the custom commands you add on the PC. Add and test them under **Automations** > **Commands**. Slate saves them in `config.json` in the settings folder.

```json
"commands": {
  "Back up photos": { "path": "C:\\Tools\\backup.exe", "args": ["--photos"] }
}
```

They appear under **Action** when you add a key.

## Window layouts

Use **Window layouts** to save and restore window positions. Open them from **Open windows**, under **PC** in device settings or under **Automations** on the PC.

- Select **Save window layout** to keep the current positions. Renaming a window layout preserves existing keys and rules.
- Tap a window layout to preview it, then **Restore** to move open windows. Dashed outlines mark apps you need to open yourself.
- **Screens** saves active displays, resolutions and refresh rates. Slate restores the previous settings automatically unless you confirm the changes.
- **Power plans** switches the Windows power plan. Use **Desktops** on Android to switch, create or close virtual desktops.

You can also apply window layouts with keys and rules.

## Devices

- **Following the PC.** Under **Screen and idle**, use **Screen off when PC** to turn off the screen on shutdown, restart or sleep, and optionally on lock. Allow Slate to lock the Android screen.
  Keep Slate in the foreground. While charging, the device wakes automatically when Slate reconnects. Enter your PIN if prompted. After an unexpected disconnect, the screen turns off after a minute without touch.
- **USB cable.** Enable **USB cable** under **Devices** on the PC. You need `adb` on the PC and USB debugging permission on Android. Slate switches automatically between USB when connected and Wi-Fi when unplugged. You can pair over USB. Under **Mods** > **USB cable**, exclude devices or install `Slate.apk` from the folder containing `Slate.exe`.
- **Device permissions.** Under **Devices**, choose full access, media and sound only, or view only. All three show widget content, including Discord messages. Media access allows soundboard playback and volume changes, but no file edits, additions or deletions. Only full-access devices receive mod requests, including coding agent approvals.

## Results

Check results and errors under **Alerts** > **History**. Under **Confirmations**, choose whether to show results on Android, Windows or both. If you turn both off, errors still appear.

Tap a card or swipe sideways to dismiss it. Questions and alarms stay until you respond. During focus sessions, routine notifications wait. Check the history for background errors and connection changes.

Under **Alerts**, drag the card to where alerts should appear or tap a place. Cards avoid both docks and open settings.

On Windows, Slate uses [Graphite notification cards](https://github.com/Project-Graphite/modules/tree/main/notifications). They share settings with Lattice, Beacon and Duet. Drag a card to move it or open **This PC** > **Notifications** to choose the screen, position, duration and full-screen behaviour.

Cards appear even during Windows Do Not Disturb. Notifications received while the PC is locked or displays are off wait until you return.

## Updates

Slate automatically checks GitHub for updates once a day. You choose when to install them under **This PC**. Slate verifies the SHA-256 checksum before installation. To stop automatic checks, turn off **Automatic update checks**.

Your PC also provides Android updates. Select **Update now** on Android or **Update the app** under **Devices** on the PC. Android asks for permission to install apps and may ask you to confirm an update.

## Uninstall Slate

Open **Installed apps** in Windows Settings. Uninstalling removes Slate, its shortcut and startup entry. Mods undo their changes before removal. If a mod can’t do that, Slate keeps it and explains why.

Windows asks for administrator permission to remove the CPU monitoring task and its copy of Slate in Program Files, the display driver and firewall rules, if installed. If you decline, Slate lists what remains.

Choose **No** to keep settings and pairings in `%LOCALAPPDATA%\Slate` and retain saved sign-ins. Choosing **Yes** deletes them.
