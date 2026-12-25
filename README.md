# Slate

Somewhere in your home there's probably a tablet that used to be exciting. Put it next to your keyboard with Slate on it and it stops being a coaster.

![Slate on a tablet: turning the volume down, starting a recording from a key, moving a fader beside the lyrics, looking at the PC's readings, holding to allow a coding agent's request, and the agenda](.images/tour.webp)

The things you keep switching windows to check stay in front of you: what's playing, how loud everyone is, how hard the PC is working, your calendar, and which wireless thing is about to run out. And you can touch them. Drag a fader and Discord gets quieter, tap a key and the app opens on your PC.

It started with a swipe. I was using [PhoneBox](https://github.com/ersinkoc/phonebox) by Ersin KOÇ on my Galaxy Tab A7, and I'd swipe to the next page only for a volume fader to grab my finger and come along for the ride. A reasonable person would have learned to swipe somewhere else. I rebuilt the whole thing, on a lot of PhoneBox's ideas and some of its code. [NOTICE.md](NOTICE.md) says which.

| ![The Agents page: a request to run a command with Deny and Hold to allow, the running sessions, plan limits and tokens per day](.images/agents.png) | ![The always-on display: a large clock with the date, the weather, the song that is playing, the next event and a mouse at 17 percent](.images/aod.png) |
| --- | --- |
| Coding agents have a gift for asking something the moment you look away. Read the request and hold to allow it. | Leave it alone and it turns into a clock that still knows your next event, and that your mouse is at 17%. |

The PC in these pictures is made up, and so are the band and its lyrics. My real mouse battery is nobody's business.

Slate has two halves: a small tray program that reads the PC and carries out actions, and an Android app for a tablet or a phone. They talk directly over your own network or a USB cable, with no account and no server in between.

The short version is on [the project page](https://project-graphite.com/slate). The rest of this file is the long one: every widget, how the main parts work and what they touch.

## Install

You need Windows 10 or 11 (64-bit) and an Android 8 or newer phone or tablet on the same network.

1. From the [latest release](https://github.com/Project-Graphite/slate/releases/latest), download `Slate-Setup-<version>.exe` on the PC and run it. It installs for your account only, needs no administrator rights, adds Slate to the Start menu and starts it with Windows unless you untick that.

   The installer is not code-signed, so Windows SmartScreen shows **Windows protected your PC** with an unknown publisher. Choose **More info**, then **Run anyway**. The release's `SHA256SUMS.txt` lets you check the download first: `Get-FileHash <file> -Algorithm SHA256`.

   Slate opens on **Devices**, which shows the rest of the way. Windows asks once whether Slate may use the network. Allow it. If Windows keeps phones and tablets out anyway, **Devices** says so and has a button that lets them in.

2. Point the camera of the phone or tablet at the code on **Devices**, or download `Slate.apk` from the same release on it, and open the file. Android asks you to let the browser install apps. With USB debugging on and `adb` on the PC, you can instead switch on **USB cable** on the **Devices** page on the PC, plug the device in and choose **Install Slate** under **Mods**, **USB cable**.

3. Open Slate on the phone or tablet and choose your PC. If it is not in the list, type the address that **Devices** shows. Both screens show a six-digit code. If they match, press **Pair** on the PC.

Everything else is set up on the PC. **Devices** lists what is left, such as the place for the weather and the speech model for voice commands.

To add another device later, press **Pair a device** on **Devices** or in the menu of the tray icon first. **Start with Windows** and **Forget** are in the same menu.

To remove Slate, use **Installed apps** in Windows Settings. Uninstalling closes Slate and removes its program, shortcut, start with Windows entry and the approval hooks it added to coding agents. If you set up CPU temperature, installed the screen driver or allowed Slate through the firewall, Windows asks for administrator permission to remove the scheduled task, its copy in Program Files, the driver and the firewall rules, and Slate says what stays if you refuse. Your settings and pairings in `%LOCALAPPDATA%\Slate` are kept unless you choose to delete them.

## The window on the PC

Click the tray icon, or start Slate again from the Start menu, to open its window. It shows the device's screen live, or draws any page at another screen size, and you can move, resize, add and set up widgets there, copy and paste them (Ctrl+C and Ctrl+V), edit pages and keys, undo and redo (Ctrl+Z and Ctrl+Y, also for changes made on the device), and back up or restore the whole layout. It works with no device connected too, and the device gets your changes when it connects. It also pairs, renames and forgets devices and holds every integration under **Mods**. **Devices** has each device's settings, pairing and the cable, **Automations** has Senses, voice commands, routines and your own commands, and **This PC** has start with Windows, what the last actions did and how messages look.

**Screen sizes.** The grid follows the window. On a screen too small or the wrong way round for a page, Slate arranges its widgets into fewer or more columns and scrolls when needed. The saved page stays as it is until you edit it at that size, and that arrangement is then kept beside it. A phone starts with its own first layout. The size picker in the window shows and edits these arrangements.

The window is a Microsoft Edge app window on a page that Slate serves to this PC only, and only while the window is open. The device sends pictures of its screen only while you look at **Board** there.

**Where the board lives.** The PC keeps the board of every paired device: pages, widgets, keys, settings, saved layouts, pictures and your own font, in the `boards`, `pictures` and `fonts` folders of the settings folder, with the previous version of each board beside it. A device sends its board the first time it connects, shows the PC's board from then on, and takes the PC's version when both changed. While the PC is away the device shows the last board it got and does not change it: turning pages, timers, notes, counters and unlocking with the PIN still work. A newly paired device can start from the layout of another, under **Copy the layout of** in the window. The PC and the app must be the same version.

### Mods

Every integration is a mod: one row under **Mods** with its state in plain words and a switch. Open a mod to connect its accounts, change its settings, check that it works and see the widgets, keys and rule values it adds. **Clipboard** also has your snippets there, **Network tools** the addresses to watch and the devices to wake, and **Batteries** the name, warning and visibility of each wireless device. A mod that is off costs nothing: the PC stops reading it, closes its connections and refuses its actions, and its widgets and keys leave the lists on your devices. A widget already on a page says it is switched off, and works again when you switch the mod back on.

Settings on a device also has **Mods**, to see each state and switch one on or off. That needs full access for the device. Accounts are set up on the PC. Approval hooks change how other programs behave, so that mod is off until you switch it on. Mods that need an account show **Not set up** until they have one.

**Lattice**, **Beacon** and **Strata** each have a mod of their own, off at first on a new install. Each says whether it is off, not installed, needs setting up or an update, working or has a problem, with a button to get what is missing. An update keeps what you had: whoever had **Coding agents** or **Calendar** switched off does not get Lattice and Beacon, or Strata, switched back on.

An app of your own on this PC can have a mod too: a folder with one `mod.json` that puts its switches on your devices as keys. Nothing in Slate needs one. See [Mods of your own](docs/mods.md).

## Widgets

| Widget | What it does |
| --- | --- |
| Now playing | Cover, draggable position, controls, the player's own volume and a picker when several apps play. With Spotify signed in, Spotify's own volume, like, a checklist of the playlists a song is in, queue, search, playlists, albums, artists and devices |
| Lyrics | The words of what is playing, following the song. Tap a line to jump there |
| Windows mixer | A fader, mute and live meter per app from every output. Tap an app to solo it, move it to another output or hide it; tap a device to change it |
| Sonar mixer, Sonar routing | SteelSeries Sonar's channels with their apps, which drag between channels. Sheets hold chat mix, a draggable equaliser, smart volume, microphone processing, presets with search, outputs, Media and Aux, and streamer mode. Changes are saved into the selected preset |
| Keys | Apps, hotkeys, web links, media, mutes, recording, lock, displays off, sleep and your own commands. A key lights up while what it controls is on |
| Discord | Your call with who is speaking, mute, deafen and leave, and your channels to join. Behind it: servers, people's volume, the soundboard, voice settings, notifications and screen sharing |
| Batteries | Every wireless device, lowest or pinned first, with a warning on every page when one runs low, level history, time left, and a name, icon and warning level for each |
| Agents | Every Claude Code, Codex and Antigravity session, grouped by what needs you, working and finished. Read a request in full and allow, always allow, deny or answer it; send or queue a prompt, snooze, dismiss, open or continue in Lattice, or start a new session |
| Plan limits, Tokens | How much of each plan is used and whether it lasts until the reset, and tokens per day, agent and model |
| Reading, Graph, Disks, Processes | CPU, GPU, VRAM, memory, network and disk activity, CPU temperature and power, fan speed, every graphics card, longer graphs, per-core load, disk health, and ending, prioritising or restarting a process |
| Startup apps, This PC | Turn your startup apps on or off, see uptime, the last start and a waiting restart |
| Agenda, Month | Events and tasks from Strata and calendar links, read by the PC, in one list. Add, change, move and delete Strata events and tasks, invite guests, and get a reminder before an event |
| Trackpad, Typing | The device as the PC's touchpad and keyboard |
| Extra screen | The device as one more screen of the PC, with touch. See **Extra screen** |
| Power | Sleep, restart, shut down or sign out, now or later |
| Open windows | Every window with its app and screen: bring to front, minimise, maximise, close, snap, move to another screen and keep on top |
| Docker | Containers by compose project with health, CPU, memory and ports: start, stop, restart, pause, last log lines. Never deletes |
| GitHub | Review requests, your pull requests with checks, issues, notifications and workflow runs, through the signed-in `gh` CLI. Re-run, approve and merge with a hold |
| Mail | Unread mail in any IMAP account. Subjects, reading, mark read, archive and delete only when you switch previews on |
| Slack | Unread mentions and direct messages, with reply, mark read, status and do not disturb as far as your token allows |
| Trello | Your cards by due date, with checklists, moving, ticking and adding |
| Gitea | Review requests, pull requests, issues and notifications of a Gitea or Forgejo server |
| GitHub stars | Stars of the repositories you list, the change over a day and a week |
| Steam friends | Who is online and what they play, chat or join on the PC, and word when a chosen friend comes online |
| Monitors | Brightness, contrast, input and power of each screen that answers DDC/CI |
| Network | Connection, ping history and loss, your own targets, and waking devices by MAC address |
| Microphone and camera | Which app is listening or watching, mute, and bring it to front |
| Clipboard | The PC's copied text or picture, a button that copies its text to the device, text you type there for the PC, and saved snippets. What password managers copy is never shown |
| Games | Installed games from Steam, Xbox and the Microsoft Store, Epic, GOG, Ubisoft Connect, EA, Battle.net and Riot, and everything else in the NVIDIA app's library, last played first, with covers, search, launch, and what is running. The last spot opens the full list |
| Voice typing | Speak into the device, and the PC types it into the window in front, with undo and Enter. See **Voice commands** |
| Home voice | Speak or type to Home Assistant Assist. The pipeline in Home Assistant turns speech into text and speaks the answer, so nothing is recognised on the device |
| App keys | Keys and a dial that follow the app in front on the PC, with ready-made sets for common programs that you can change |
| PC notifications | What your Windows apps tell you, with dismiss, open, hide an app and one-tap login codes. Off until you turn it on in the window on the PC |
| Weather | Current weather, sunrise, sunset and rain, with hours, days, air quality and saved places behind it |
| Senses | What the device notices right now and which of its automations are on. See **Senses** |
| Voice commands | A big button to hold while you speak a command. Your words, and what the PC did, appear in it. See **Voice commands** |
| Plex, Jellyfin | What plays where, with position, controls, volume, audio and subtitle tracks and the queue, and continue watching, new items and the libraries to start on a chosen player |
| Photo frame | Pictures from folders on the PC or an Immich album, shrunk on the PC before they are sent |
| Camera | An IP camera over RTSP, MJPEG or snapshots, with ONVIF pan, tilt and zoom, or a PC screen or window you allow |
| Listen, Device microphone | The PC's sound on the device, and the device as the PC's microphone through a virtual audio cable. Both also as keys, and the microphone can start muted |
| Clock, Analog clock, Word clock, World clock | The time and date as digits, hands or words, and hours compared across cities |
| Timer, Note, Prayer times, Water, Counter, Habits, Focus history | Kept and run on the PC, the same on every device. See **Time and notes** |
| Time gone, Next up, Moon | How much of the day, week, month and year has passed, a countdown to your next event, and tonight's moon |
| Breathe, Quotes, Pet | Slow breathing to follow, one quote at a time or your own, and a small companion that reacts to the PC and your agents |
| Title, Stack, Page buttons, Computers | A heading, several widgets taking turns in one place, buttons that open your pages, and a switch between paired PCs |
| Home Assistant, Home dashboard | Lights, switches, climate and scenes of your home, or one of your Home Assistant dashboards as it is |
| 3D printers | Klipper, Bambu Lab and OctoPrint printers: temperatures and progress, pause, resume, stop, and start a stored file |
| MQTT | Values and switches from your MQTT broker |
| OBS Studio | Scenes, sources, sound, recording, streaming, replay and the virtual camera |
| Sound devices, Microphone | Levels, mute and the default output and microphone, audio profiles, and one microphone with hold to talk |
| Voicemeeter | The strips and buses of Voicemeeter, with mute, solo and routing |
| Soundboard, Radio | Your own sounds and internet radio stations, played on the PC |
| Spectrum, On air | The PC's sound as moving bars, and a light for when you are heard, seen, recorded or live |
| Stocks, Crypto, Exchange rates | Prices and rates for the list you choose, with their recent history |
| News, Websites | Your feeds and Hacker News, and whether your sites answer and how fast, with an alert if you want one |
| Pushed value, Messages | Values and messages that your own scripts send, through **Webhooks** under **Mods** |
| Picture, Web page | A picture or webcam from the web, any web page, or your own HTML with live data from the PC |
| Local models, Hermes | Load and unload models in llama-swap, Ollama and LM Studio, and see Hermes profiles, boards, tokens and cost |
| Rules | What your rules do right now, with a pause |
| Jobs, Command output | Start and stop builds, servers and Windows services, and show what a command of yours prints |
| Computer time | How long you used each app, once you switch it on |

Tap a widget to open what is behind it. Tap the pencil to edit a page, or hold a page's bubble in the dock to rename it and choose its icon. Drag a widget to move it and pull its corner to resize it. The others make room while you drag, an outline shows where it will land, and a red edge means that it does not fit there. On a page that scrolls, hold a widget for a moment before you drag it. **Undo** in the dock takes back the last changes to your pages.

Sideways swipes turn the page. Only a mixer with more faders than fit scrolls first. Faders move up and down from where they are, and approving an agent, ending a process, sleeping, restarting or shutting down the PC and forgetting it all need a hold.

The dock also shows what happens on the other pages. A page that glows green has something on, such as the extra screen, music or a call. Three moving dots mean that something works there, such as an agent, a timer or a print. An orange dot means that something needs you: an agent that waits, a timer that rings, a paused print, a processor at 90 °C or a graphics card at 85 °C. A mouse pointer means that the PC's mouse is on the extra screen.

Swipe along the dock to turn the page, also where the page itself takes your swipes. When not all pages fit in the dock, a swipe scrolls it instead. **Dock at**, in the device's settings, chooses the edge. **Floating** gives the page the whole screen, with a small bar over it whose last button brings the full dock for a few seconds. **Hidden** leaves only that button.

Swipe down from the top edge, on any page, for the **control centre**: brightness, volume, the microphone, what is playing, and lock, displays off and sleep for the PC. It is a page like the others, so **Edit this page** there adds, moves and removes widgets. Any page except the home page can take its place: choose **Drop this page from the top** for it, and it leaves the dock.

Swipe up from the bottom edge for the **app drawer** with the apps on the PC. **Apps**, **Games**, **System tools** and **Extras** (help files, web links and uninstallers) keep the long list apart, and a search looks through all of them. Hold an app to keep it at the top. A swipe that starts on a button of the dock opens it too, once it goes well above the dock; shorter ones and sideways ones stay with the dock.

The device's settings are in a few areas, with one search over all of them. What hardly anybody changes is under **Rarely changed**.

### Batteries

Slate reads:

- Bluetooth devices that report a level to Windows.
- Logitech mice, keyboards and headsets, through a receiver or a cable.
- Razer mice and keyboards, Corsair devices, SteelSeries Arctis and HyperX headsets, and Sonix keyboards.
- DualShock 4, DualSense and Xbox controllers.
- A laptop's own battery and a UPS.

It only ever sends a device the question that asks for its battery, and for Logitech also its name and type. A device that is asleep or off keeps its last known level.

### CPU temperature

Windows gives an ordinary program no CPU temperature. Slate takes it from [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)'s web server or MSI Afterburner when one of them runs. Otherwise switch it on in the window on the PC, under **Mods**, **Readings**:

1. Install [PawnIO](https://pawnio.eu), a signed driver.
2. Press **Switch on** and accept the one Windows prompt. The account must be an administrator.

Slate copies itself into Program Files and adds a scheduled task that runs that copy with administrator rights while a reading is wanted. The copy takes no input and hands out only the temperature and power figures. **Switch off** removes both. Intel processors and AMD Ryzen and Threadripper are read.

### Spotify and lyrics

For Spotify control beyond play, pause and skip, set up Spotify in the PC window, under **Mods**, with the client ID of your own app from the Spotify developer dashboard. Slate then uses the Spotify Web API for volume, like, playlists, queue and search, signs in with PKCE and keeps the token in Windows Credential Manager. Spotify allows some of these only with Premium, and does not let other apps remove a song from the queue or start a radio.

An app of your own can control Spotify instead, through [a mod](docs/mods.md#spotify).

Lyrics come from [LRCLIB](https://lrclib.net). The PC asks only while a device shows lyrics, sends the song's title, artist, album and length, and names itself `Slate`, nothing else.

### Calendars

The PC is the only source. The device shows what the PC reads and asks the PC to change it; it uses none of its own calendars and asks for no calendar permission.

- **Strata** is switched on and added in the window on the PC, under Mods, Strata. Make an access token in Strata under Settings, Developer, with `items:read` to show calendars and tasks and `items:write` to change them. Windows Credential Manager keeps the token. An address is needed only for your own Strata server.
- **Google Calendar** is connected inside Strata. New events are copied to the Google calendar chosen there, which **Calendars and reminders** can change.
- **Any other calendar** (Google, Outlook, iCloud and others) comes from its private ICS link, added under Mods, Calendar. These are read only, as are the calendars Strata follows.

**Calendars and reminders** in the month sheet, or **Mods**, **Calendar** in the window, chooses the calendars that show and their colours, how long before an event to be reminded and whether it makes a sound. These are kept on the PC. The PC reminds once, on Windows and on every connected device.

Strata has no way to answer an invitation, to change one time of a repeating event, or to move an event to another calendar.

- **GitHub workflows** that have `workflow_dispatch` can be added under Mods too, then started from the GitHub sheet or a key.

An event that is in two calendars is shown once.

### Lattice and Beacon

Slate reads coding agent sessions from each agent's own files. The **Lattice** and **Beacon** mods add what [Lattice](https://github.com/Project-Graphite/lattice) and [Beacon](https://github.com/Project-Graphite/beacon) know when they run on the PC: Lattice the stored sessions, tokens and limits, Beacon the live states and approvals. Each works without the other, and switching one off leaves the sessions Slate finds itself. The **Sessions**, **AI quotas** and **Deep work** pages are offered when Slate finds a coding agent.

Approvals work for Claude Code through Beacon, or through Slate's own **Agent approvals** mod, which answers Claude Code, Codex, Cursor, Copilot CLI, Pi, Gentle Shell, WorkBuddy, OpenCode and Mistral Vibe. Prompts work for Claude Code sessions, through Beacon. Codex and Antigravity sessions can be followed, snoozed, dismissed, opened, continued and started. Antigravity limits come from its `agy` command, which Slate runs at most every 15 minutes while a device shows them.

A session opens as a conversation: its last 30 messages in order, the newest at the bottom, with headings, lists, tables, code and links shown formatted. A link opens on the PC. The reply box stays below it, and a prompt sent while the agent works waits there until its turn ends. The information button has the folder, model, tokens, cost, tasks and activity, with snooze, dismiss and Lattice.

Keys can approve the next request (held) and show how many agents wait. With Beacon running they can also snooze agents and clear finished ones, and with Lattice running start a session.

### Your own commands

A device can only start commands that you list on the PC. Add them under **Automations**, **Commands** in the window on the PC, where you can also test them. They are kept in `config.json` in the settings folder:

```json
"commands": {
  "Back up photos": { "path": "C:\\Tools\\backup.exe", "args": ["--photos"] }
}
```

They appear under **Action** when you add a key.

### Discord

Slate talks to the Discord app on the PC, with an application of your own. Make one:

1. Create an application in the [Discord developer portal](https://discord.com/developers/applications).
2. Under **OAuth2**, add the redirect `http://127.0.0.1` and save.
3. Copy the client ID, a space and the client secret, then choose **Connect Discord** from the tray icon.

Discord asks once. Press **Authorize**. If you connected Discord with an older Slate and the device asks, disconnect and connect again to read channel chat. Slate cannot send messages, because Discord gives apps no way to. Windows Credential Manager keeps the application and the sign-in, and the device never sees them. If you refuse, Slate does not ask again until you disconnect and connect anew.

**Push to talk** opens your mic for as long as the button or key is held and then puts your mute and input mode back. Keys can also join a channel or play a soundboard sound.

**Share a screen** asks on the device what to share: a whole screen or an open app. Discord gives other programs no way to share a whole screen, so Slate opens Discord's share window on the PC and presses that screen in it. **Choose on the PC** only opens that window.

Discord lets one program at a time change voice settings, and undoes the changes when that program disconnects. So turn voice control off in any other program that does the same, and expect Slate to stay connected after it has changed one.

### Recording

Record, Save clip, Instant replay, Screenshot and Performance overlay drive NVIDIA ShadowPlay through the NVIDIA app. Their keys show what ShadowPlay is really doing: Record lights up with a running timer, and Save clip offers to turn instant replay on while it is off.

Without the NVIDIA app, Record, Save clip and Screenshot use the Windows Game Bar, and the keys say so. Game Bar records an app or a game, not the desktop, and Save clip needs background recording, switched on in Windows Settings under Gaming, Captures. Instant replay and Performance overlay are only there with NVIDIA.

**Games** lists what is installed on the PC: a game whose files are gone is not shown. Games from outside a store come from the NVIDIA app's library: to add one, add it there. Hide or rename an entry in Slate on the PC, under Mods, Games. Last played comes from Steam, the NVIDIA app and Windows, and otherwise from what Slate has seen running or started.

## Hands-on tools

- **Trackpad.** Move, tap to click, tap with two fingers for right click, scroll with two, pinch to zoom, and press and hold to drag. Three fingers swipe to task view and between desktops. Its options set speed, scroll direction and tap to click. The page does not turn while you touch it.
- **Typing.** What you type on the device goes to the PC's front window, with arrows, latching modifiers, media keys and a number pad.
- **Keys** can also type a saved text, run several steps with waits between them, alternate between two actions, hold a key down for as long as your finger stays, or open a folder of more keys. A run of steps stops at the first one that fails and says which.
- **Power.** A delayed sleep, restart, shut down or sign out shows a countdown on every page, with a way to cancel it. A planned restart or shutdown does not force apps to close.
- **Time and notes.** Pomodoro, stopwatch, countdowns to a date, alarms, several timers that can run a PC action when they end, meeting timers, notes and checklists, habits, water, counters and prayer times. All of it lives on the PC, which also rings: it shows a notification and plays a sound, and every connected device shows the same ring with Stop, Snooze and Start again. The device sets no Android alarms and rings only while Slate is open and connected. An alarm can wake a sleeping PC if Windows allows wake timers. While the PC is away, widgets show the last known state. **Time and notes** in the window on the PC changes everything with no device connected, and, with the Strata mod on, can keep notes and habits in Strata too.
- **Pages that follow the PC.** Make a rule under **Automations**, **Routines** with **An app is in front** or **An app fills the screen** and the action **Turn to a page**. It can turn back when the rule ends.

The PC releases held keys and mouse buttons when the device disconnects or stops answering.

## Extra screen

The device becomes one more screen of the PC. Drag windows onto it and use them with up to ten fingers. It works over the USB cable and over Wi-Fi.

1. In the window on the PC, under **Mods**, **Extra screen**, press **Install**. Windows has no way to add a screen without a driver, so Slate brings [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) along, which is signed and open source. Windows asks for administrator permission once, and may ask whether you trust SignPath Foundation, which signed it.
2. Add the **Extra screen** page on the device and press **Start**.

Slate picks the resolution and text size that fit the device, and leaves your other screens as they are. The new screen appears to the right of them the first time. Move it in the display settings of Windows, and it comes back to that place.

**Full screen** fills the device with the picture; the small tab at the left edge or Back leaves it. The screen stays on when you turn to another page, and its page glows green in the dock meanwhile. It stops when you remove the last extra screen from your pages. The device does not dim while it shows the picture, unless the PC is locked or asleep. When you press **Stop**, or the device is gone for 15 seconds, Windows takes the screen away and moves its windows to the others.

**Apps do not open there.** A window that opens on the extra screen, or that Windows puts there, goes back to your own screens at once. What you put there yourself stays: a window you drag, move with Windows+Shift+arrow or from the device, or bring back with a saved window layout. Slate cannot move the window of an app that runs as administrator.

**The mouse goes there only while its page is open on the device.** While another page is open, the mouse stops at the edge of the extra screen, and a mouse that was there returns to where it was before. A switch under **Mods**, **Extra screen** lets it go there at any time, and a pointer on the page in the dock then shows that it is there.

One device at a time can be the extra screen. **Remove** in the same place takes the driver away again.

## PC and device

Each of these is off until you turn it on.

- **PC notifications** are switched on in the window on the PC, under **Mods**, where you can also hide apps or show titles only. Dismissing on the device dismisses on the PC.
- **Following the PC.** The device dims when the PC locks, sleeps or is idle, and can wake a sleeping PC over the network. **Screen off when the PC**, under **Screen and night** in its settings, turns the screen off at once when the PC shuts down, restarts or sleeps, or also when it is locked, and on again when Slate is back on the PC. Android asks once to let Slate lock the screen. It works while Slate is on the screen, comes back by itself while the device is charging, also when **Screen off after** had turned it off before, and a device with a PIN asks for it. When the PC disappears without a word, the screen goes off after a minute without a touch.
- **USB cable.** Switch on **USB cable** once in the window on the PC, under **Devices**. From then on Slate uses the cable by itself while a device is plugged into the PC, and Wi-Fi when it is not. It needs `adb` on the PC and USB debugging allowed on the device. The dock on the device shows **USB cable** or **Wi-Fi**, and **Devices** on the PC says the same. A new device can be paired over the cable too. Under **Mods**, **USB cable** ignores single devices and installs `Slate.apk` from the folder of `Slate.exe` on a device without Slate.
- **Charging.** For a device that is always plugged in, Slate reminds you to unplug and plug it in at the levels you choose, or switches a smart charger through two web addresses or commands set on the PC.
- **What a device may do.** Under **Devices**, each one may do everything, control only media and sound, or only look.

## Updates

Once a day Slate asks GitHub for its newest release and says so when there is one. It installs one only when you choose to, under **This PC**, after checking the file's SHA-256. Switch **Look for updates** off there and it never asks.

The PC hands the new app to your devices too: when the one on a device is older, the device offers **Update now**, and **Devices** on the PC has **Update the app**. Android asks once whether Slate may install apps, and may ask you to confirm an update.

## Results

The PC checks that an action really happened before it says so. The device then shows the result, such as “Recording saved” or the reason it failed, and **Sounds and notices** in its settings keeps the list under **What was done**. Choose there whether results show on the device, on the PC, on both, or only when something goes wrong.

On the device, results and news show as a small card at the top of the page, with a bar that runs down until it goes. A card stays as long as its text takes to read, at least six seconds for news and problems, and waits until the page is lit. Swipe it away, or tap it for the list. Routine news, such as a change from Wi-Fi to the cable, and problems with work that runs by itself go only to the list.

On the PC, results, reminders and other news from Slate show as a small card over your windows, not as a Windows notification. The cards are [the ones every Graphite app shows](https://github.com/Project-Graphite/modules/tree/main/notifications), so those of Lattice, Beacon and Duet share their place and settings. Drag one to where you want them, or click it away. The window on the PC also chooses the place, the screen, how long a short one stays and whether they show over full-screen games and videos, under **This PC**, **Notifications**. What arrives while the PC is locked or its screens are off shows when you are back. The cards show while Windows' Do Not Disturb is on, too.

## Senses

A device on your desk can see and feel. **Senses**, under **Automations** in the window on the PC and in a device's settings, lists 20 ready automations in groups: when you leave and come back, looking after you, what you do at the desk, and keeping watch. The mod is off until you switch it on, and then every automation starts off too. None of them listens, so music and shows on your speakers start nothing.

- **Your own times and choices** are on the PC under each automation, and on the device behind the button beside it: how long you must be away before the PC locks or the displays go off, what two or three knocks do, whether it waits while an app fills the screen, and whether it is undone when you are back.
- **Try** does an automation once, at once and for real.
- **Look without doing anything** shows what the chosen sensors notice for five minutes, to see whether your knock is recognised before you switch anything on.
- **How easily a sensor reacts** goes from 1 to 5 for each sensor.
- A sensor is used only while an automation that is on needs it, or while you look. It works while Slate is on the device's screen. The camera needs Android's permission, asked for on the Senses page of the device.

You count as being at the desk while you use the PC or touch the device, or while its camera sees you move, so you can turn away from it to watch something. A light that goes on or off is no movement. In a room that is almost dark the camera cannot tell, and nothing changes until it can or you use the PC.

The device can also wake from its dimmed page or its clock when you look at it. It stays lit until 15 seconds after you look away, or up to two minutes if you choose so, and then goes back, unless you touched it. It needs to see your face turned to it for about half a second, so a glance with only your eyes is not enough, and it cannot wake a screen that is switched off. Knocks do not count while you touch the device, hold it or type on it.

The device finds faces and movement itself and sends only what it noticed, such as “two knocks” or “somebody is there”. Pictures leave it in three cases: when somebody moves the device while the PC is locked and that automation is on, when you scan, and in a time-lapse. The PC keeps them in **Pictures, Slate**; a scan is read and not kept. Time at the desk is kept in `desk.json` on the PC, and when it last saw you in `seen.txt`, so that it knows after a restart how long you were away.

**Scan** in a device's Senses page reads text with the back camera, in English or Arabic when Windows has that language, into the clipboard or a note, finds the total of a receipt, or looks up a book or film in Graphite Tracker. It can also take a time-lapse.

Slate does not record what the sensors read, and has no switch for it. For work on Senses itself you can add `"record": true` to `senses` in your own `config.json` while Slate is closed. It then uses every sensor and the front camera all the time, while Slate is on the device's screen, and keeps the numbers in `sensed`, in the settings folder on that PC. Nothing sends them anywhere. Pictures and sound are never part of it: of the camera it keeps how bright 16 by 12 spots are, once a second. At 2 GB the oldest days are deleted. The Senses page then shows a switch and **Delete**.

- `<day>-<device>.jsonl.gz` has one line a second: the time, what the device noticed, the mean force, the strongest jolt and turn, the light, magnetic and other sensors, the camera's spots, and how many of its pictures showed movement or a face. Around a jolt it also has every reading of the accelerometer (`forces`, steps of 1/500 m/s²) and the gyroscope (`turns`, steps of 1/1000 rad/s) as groups of four 16-bit numbers: milliseconds, x, y, z.
- `<day>-pc.jsonl` has a line whenever something changes on the PC: in use, somebody at the desk, automations that are on now, locked, playing, volume, full screen, in a game. It names no song, window or game.

What the sensors notice can start your own rules as well: choose **A device senses something**, **You are at the desk** and the others as the condition.

**The camera can recognise things** when [Understanding](https://github.com/Project-Graphite/modules/tree/main/understanding), a module of Project Graphite, is installed on the device. In a rule, choose **A device is in some state** and write what the camera has to see: `sees cup`, `sees cat`, `sees person`, or `sees people` for more than one. It knows 80 everyday things and looks every three seconds, only while a rule needs it. **Teach the camera what you do** in the device's Senses page adds your own, such as “reading”, from ten pictures each. Say “what do you see” and the device shows what it recognises. The pictures stay on the device and are not kept.

## Voice commands

Hold **Win + `` ` ``** on the PC, or hold the **Voice commands** widget, and say what the PC should do: “next song”, “volume 30”, “open Chrome”, “timer 10 minutes”, “remind me to call Sam in half an hour”, “show agents”, “lock the PC”. Let go when you are done. While you hold, a short pause is enough for the PC to act, so you can say one command after another. Say “help” for the whole list.

**You need not know the words** when [Understanding](https://github.com/Project-Graphite/modules/tree/main/understanding), a module of Project Graphite, is installed on a device: “this one is boring, move on” is then the next song, and “could you get Spotify going” opens it. Slate teaches it your commands by itself, which takes about a minute after they change. It is asked only when a sentence is not one of the known phrases. When it is not sure, the device shows what you may have meant, and what ends the session still asks first. The words never leave your PC and your device.

The device only lends its microphone. The PC understands every word with one speech model of its own, about 530 MB, which you download once under **Automations**, **Voice**, in the window on the PC. The PC's own microphone is never used.

- **It listens only while you ask it to**, for 30 seconds at most, and it never answers with a voice.
- **A keyword** can start it too, and none is set at first. Choose a word under **Voice** on the PC or under **Voice commands** in a device's settings, then say it and the command in one go: “slate, open Slack”. Or say only the word, wait until the device shows that it listens, and then say the command. The device's microphone stays on for this while Slate is on its screen, and Android shows that with a green dot. Loud talk or music near the device can hide it.
- **A short press works too**: press the shortcut once, or tap the widget or the microphone in the dock, and it stops when you stop talking. A key on the deck, two or three knocks in Senses and any rule can start it the same way.
- **Dictation** types what you say into the window in front, with capitals and punctuation. Hold **Win + Shift + `` ` ``** while you speak, press it once to start and once to stop, use the **Voice typing** widget, or say “dictate”. “New line”, “new paragraph”, “scratch that” and “stop dictating” do what they say. It stops by itself after 30 seconds without a word.
- **The shortcuts** are under **Automations**, **Voice**, in the window on the PC. Windows Terminal uses Win + `` ` `` for its drop-down window: whichever program starts first keeps it, and Slate tells you when it did not get the shortcut.
- **Your own words.** **Voice**, under **Automations** in the window on the PC, and **Voice commands** in a device's settings list every ready command with a switch and the words that start it, except those of a mod that is switched off. Change the words, one way of saying it on each line.
- **Your own commands** do one or several things, the same ones a rule can do, and can ask before they do it: open an app, a group of web pages or a folder, press keys, type text, change the sound, turn to a page, or use anything you have connected. **Add an action** sorts them by kind and has a search. Parts that change go in braces: `{number}`, `{time}`, `{clock}`, `{text}`, `{app}`, `{page}`, `{game}` and `{routine}`. “search recipes for {text}” can open a link that has `{text}` in it.
- **It stays out of the way.** A small microphone at the top of the page shows that the device listens, and a tick that the command was done. Text comes only with a number you did not say, such as the new volume after “louder”, and with a problem or a question. When it hears nothing, it goes without a word.
- **It asks first** before it puts the PC to sleep, restarts it or shuts it down. When nothing fits what it heard, or two commands fit equally well, it shows the nearest ones, if there are any, and can make what you said a new command.
- **The apps on the PC get quieter** while you speak and go back up right after, unless you switch that off. A program that is recording, such as a call, keeps its volume.
- **Try it without speaking** in the window on the PC does what you type.

It understands English and works without the internet after the download. The sound goes from the device to your PC over the same encrypted connection as everything else, is understood there and is not kept or sent anywhere. The last 20 things heard are kept as text until Slate closes on the PC, and never written to a file. The model uses the processor, not the graphics card, and about 500 MB of memory that Windows takes back when it needs it. Uninstalling Slate removes it.

The model is [Cohere Transcribe 2.0 nano](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf), run by [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp).

## Lock the device

**Lock to Slate**, under **PC and this device** in the settings, keeps the device in Slate: Home opens Slate, and Recents and notifications stop working. A swipe from an edge that brings up Android's own bars opens Slate's instead, and the bars go away again. A PIN is optional and is the only way to unlock it when set. Unlocking while the PC is away lasts until the PC connects again.

Android asks twice the first time: to make Slate the Home app, and to pin it. Accept both. Unlocking brings your usual Home back.

By itself this is Android's app pinning. Holding Back and Recents together unpins Slate for a moment, and it then asks to pin again. Android's own **Ask for PIN before unpinning**, under **Security, Pin app**, makes that gesture lock the device. To close that way out completely, let Slate manage the device's user profile once:

1. On the device, remove every account under **Settings, Accounts and backup**. Android allows the next step only on a profile without accounts.
2. On the PC, with USB debugging on:

   ```powershell
   adb shell dpm set-profile-owner --user current com.projectgraphite.slate/.Keeper
   ```

3. Add the accounts back.

It covers the profile Slate runs in. **Lock to Slate** also has the button that ends it, and Android does not remove Slate before that.

## Battery and speed

The PC only reads what a device is showing. With no device connected, nothing is read at all. The device connects only while Slate is open, or follows the PC while you have switched that on, keeps to the visible page, and on battery asks less often and turns the live meters off.

When nobody touches the device it switches to an always-on display: a large clock with the date, the weather, the next event, what is playing, a running timer, agents that wait for you and low batteries. It redraws about once a minute, moves a little to spare the screen, and comes sooner when the PC is locked. The moon button shows it right away, and a touch brings the page back. The button next to it turns the screen off completely, until you wake the device the way you always do. **Screen off after**, under **Screen and night** in its settings, does the same by itself when nobody has touched the device for 5 minutes to an hour. The screen stays on while you use the PC, with the mouse, the keyboard, a game or a video, and comes back when you start to use the PC again. Looking at the device counts as a touch while Senses wakes it that way, and the screen stays on while it is in use as an extra screen, plays the PC's sound, is its microphone or takes a time-lapse. A timer or alarm turns it on again. Android asks once to let Slate lock the screen; to uninstall Slate later, switch that off in Android's settings first. Settings has its delay and brightness, or the dimmed page instead.

The time zone, 12 or 24 hour clock, first day of the week, country and units follow the PC unless you choose otherwise in the settings, under **Rarely changed**.

When an action fails, `slate.log` in the settings folder keeps the reason too.

## Sound and pictures on the device

Listening, the device microphone, voice and the extra screen each use a second connection to the PC that pairs and encrypts like the first. Listening, the microphone and voice stop when Slate leaves the screen. The PC sound is heard only after **Let devices hear this PC** is on under Mods, Device sound, in the PC window. Windows has no virtual microphone, so the microphone plays into the output you choose there, usually the input of a virtual audio cable.

A camera's address and login stay on the PC, except for an RTSP camera when no ffmpeg is found: then the device plays the stream itself and is given the address with the login.

## Security

- The connection is TLS 1.3 or 1.2 to a certificate the device pins when it pairs. The code on both screens proves nobody is in between.
- The PC answers only paired devices on the local network. It keeps a hash of each device's token, and seals its own key with Windows data protection. The device seals its token with the Android Keystore.
- Unless you limit it, a paired device can move the mouse, type, press keys, open installed apps and web links, and start a coding agent in a folder that Lattice knows. That is as much as someone sitting at the PC can do, so pair only devices you trust and forget the ones you no longer use.
- It can also read the clipboard, close windows, stop containers, and approve and merge pull requests as you.
- Snippets are kept in `config.json` as plain text. Games without a local cover are looked up by name on the Steam store.

## Build from source

You need [Rust](https://rustup.rs) and the Android SDK.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
cd android; .\gradlew.bat assembleDebug
adb install app\build\outputs\apk\debug\app-debug.apk
```

The first line builds the tray program, installs it for your account and starts it.

A release build of the app is smaller and faster than the debug build. Without a signing key of your own, `-PdebugKey` signs it with this computer's debug key:

```powershell
.\gradlew.bat assembleRelease -PdebugKey
adb install -r app\build\outputs\apk\release\app-release.apk
```

It installs over an earlier build signed with the same debug key and keeps its pairing. Android does not install a build over one signed with another key, so uninstall the app first when you change between your own build and a published release.

## Development

```powershell
cd agent; cargo test
cd android; .\gradlew.bat testDebugUnitTest
```

A release is a `v<version>` tag that matches `version` in `agent/Cargo.toml`. It publishes the installer, `Slate.exe`, `Slate.apk` and their checksums, and `Slate.exe` is what a running Slate updates itself from. The app is signed with a key kept in the repository's Actions secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`; without them nothing is published. `scripts/setup.ps1` makes the same files locally with [Inno Setup](https://jrsoftware.org/isinfo.php) and the same variables, or `ANDROID_KEYSTORE_PATH` for a keystore file.

`Slate.exe --bind 127.0.0.1` keeps the agent off the network, and an Android emulator still reaches it. `SLATE_HOME` moves its settings folder.

The agent listens on TCP 47830 for JSON lines and on UDP 47831 for devices looking for it.

## Credits

[NOTICE.md](NOTICE.md) lists the work Slate builds on. Weather by [Open-Meteo](https://open-meteo.com), under CC BY 4.0.

Slate is part of Project Graphite and is released under the [MIT licence](LICENSE).
