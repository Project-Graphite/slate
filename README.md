# Slate

A tablet as a control panel for a Windows PC: what is playing, a volume mixer, a key deck, system readings, batteries, coding agents, weather and clocks. Every page is yours to rearrange on the tablet itself.

Slate has two parts. A small tray program on the PC reads the PC and carries out actions. An Android app on the tablet shows them. They talk directly over your own network, with no account and no server in between.

## Set up

You need Windows 10 or 11, an Android 8 or newer tablet on the same network, [Rust](https://rustup.rs) and the Android SDK.

1. On the PC, build and start the tray program:

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\install.ps1
   ```

   Windows asks once whether Slate may use the network. Allow it on private networks.

2. Build the tablet app and copy the APK to the tablet, or install it over USB:

   ```powershell
   cd android
   .\gradlew.bat assembleRelease
   adb install app\build\outputs\apk\release\app-release.apk
   ```

3. Open Slate on the tablet and choose your PC. Both screens show a six-digit code. If they match, choose OK on the PC.

To add another tablet later, choose **Pair a tablet** from the tray icon first. **Start with Windows** and **Forget** are in the same menu.

## Widgets

| Widget | What it does |
| --- | --- |
| Now playing | Cover, position, shuffle, repeat and controls for any Windows media app |
| Windows mixer | A fader, mute and live meter per app, and the default devices |
| Sonar mixer, Sonar routing | SteelSeries Sonar's channels, output, microphone and voice preset |
| Keys | Apps, hotkeys, web links, media, mutes, lock, displays off, sleep and your own commands |
| Batteries | Every wireless device, lowest first, with a warning on every page when one runs low |
| Agents, Plan limits | Coding agent sessions and approvals from Beacon, and Claude and Codex usage |
| Reading, Graph, Drives, Processes | Processor, graphics, memory, network and disk, and a way to end a process |
| Weather, Clock, World clock, Calendar, Timer, Note | Kept on the tablet, apart from the forecast |

Tap the pencil to edit a page. Drag a widget to move it, drop it on another to swap them, and pull its corner to resize it.

Sideways swipes only ever turn the page. Faders move up and down from where they are, and approving an agent, ending a process, sleeping the PC and forgetting it all need a hold.

### Batteries

Slate reads Bluetooth devices that report a level to Windows, Razer wireless mice and keyboards, and the Logitech PRO X 2 LIGHTSPEED headset. A device that is asleep or off keeps its last known level.

### Your own commands

A tablet can only start commands that you list on the PC. Choose **Open the settings folder** from the tray icon, then add them to `config.json` and restart Slate:

```json
"commands": {
  "Back up photos": { "path": "C:\\Tools\\backup.exe", "args": ["--photos"] }
}
```

They appear under **Action** when you add a key.

## Battery and speed

The PC only reads what a tablet is showing. With no tablet connected, nothing is read at all. The tablet connects only while Slate is open, keeps to the visible page, and on battery asks less often and turns the live meters off. It dims when nobody touches it, and sooner when the PC is locked.

## Security

- The connection is TLS 1.3 or 1.2 to a certificate the tablet pins when it pairs. The code on both screens proves nobody is in between.
- The PC answers only paired tablets on the local network. It keeps a hash of each tablet's token, and seals its own key with Windows data protection. The tablet seals its token with the Android Keystore.
- A tablet can press keys, open installed apps and open web links, so pair only tablets you trust. It cannot send a command line.

## Development

```powershell
cd agent; cargo test
cd android; .\gradlew.bat testDebugUnitTest
```

`Slate.exe --bind 127.0.0.1` keeps the agent off the network, and an Android emulator still reaches it. `SLATE_HOME` moves its settings folder.

The agent listens on TCP 47830 for JSON lines and on UDP 47831 for tablets looking for it.

## Credits

Slate started from [PhoneBox](https://github.com/ersinkoc/phonebox) by Ersin KOÇ. [NOTICE.md](NOTICE.md) lists what it builds on. Weather by [Open-Meteo](https://open-meteo.com), under CC BY 4.0.

Slate is part of Project Graphite and is released under the [MIT licence](LICENSE).
