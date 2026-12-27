# Slate

Somewhere in your home there's probably a tablet that used to be exciting. Put it next to your keyboard with Slate on it and it stops being a coaster.

![Slate on a tablet: turning the volume down, starting a recording from a key, moving a fader beside the lyrics, looking at the PC's readings, and the agenda](.images/tour.webp)

The things you keep switching windows to check stay in front of you: what's playing, how loud everyone is, how hard the PC is working, your calendar, and which wireless thing is about to run out. And you can touch them. Drag a fader and Discord gets quieter, tap a key and the app opens on your PC.

It started with a swipe. I was using [PhoneBox](https://github.com/ersinkoc/phonebox) by Ersin KOÇ on my Galaxy Tab A7, and I'd swipe to the next page only for a volume fader to grab my finger and come along for the ride. A reasonable person would have learned to swipe somewhere else. I rebuilt the whole thing, on a lot of PhoneBox's ideas and some of its code. [NOTICE.md](NOTICE.md) says which.

| ![A page with the widgets of the Coding agents mod: a request to run a command with Deny and Hold to allow, the running sessions and the plan limits](.images/agents.png) | ![The always-on display: a large clock with the date, the weather, the song that is playing, the next event and a mouse at 17 percent](.images/aod.png) |
| --- | --- |
| Coding agents have a gift for asking something the moment you look away. With the [Coding agents mod](#more-mods) you read the request and hold to allow it. | Leave it alone and it turns into a clock that still knows your next event, and that your mouse is at 17%. |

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

To remove Slate, use **Installed apps** in Windows Settings. Uninstalling closes Slate and removes its program, shortcut, start with Windows entry and the mods you added, which first put back what they changed. A mod that cannot do that stays, and Slate says why. If you set up CPU temperature, installed the screen driver or allowed Slate through the firewall, Windows asks for administrator permission to remove the scheduled task, its copy in Program Files, the driver and the firewall rules, and Slate says what stays if you refuse. Your settings and pairings in `%LOCALAPPDATA%\Slate` are kept unless you choose to delete them.

## The window on the PC

Click the tray icon, or start Slate again from the Start menu, to open its window. It shows the device's screen live, or draws any page at another screen size, and you can move, resize, add and set up widgets there, copy and paste them (Ctrl+C and Ctrl+V), edit pages and keys, undo and redo (Ctrl+Z and Ctrl+Y, also for changes made on the device), and back up or restore the whole layout. It works with no device connected too, and the device gets your changes when it connects. It also pairs, renames and forgets devices and holds every integration under **Mods**. **Devices** has each device's settings, pairing and the cable, **Automations** has Senses, voice commands, layouts, routines and your own commands, and **This PC** has start with Windows, what the last actions did and how messages look.

**Screen sizes.** The grid follows the window. On a screen too small or the wrong way round for a page, Slate arranges its widgets into fewer or more columns and scrolls when needed. The saved page stays as it is until you edit it at that size, and that arrangement is then kept beside it. A phone starts with its own first layout. The size picker in the window shows and edits these arrangements.

The window is a Microsoft Edge app window on a page that Slate serves to this PC only, and only while the window is open. The device sends pictures of its screen only while you look at **Board** there.

**Where the board lives.** The PC keeps the board of every paired device: pages, widgets, keys, settings, saved pages, pictures and your own font, in the `boards`, `pictures` and `fonts` folders of the settings folder, with the previous version of each board beside it. A device sends its board the first time it connects, shows the PC's board from then on, and takes the PC's version when both changed. While the PC is away the device shows the last board it got and does not change it: turning pages, timers, notes and unlocking with the PIN still work. A newly paired device can start from the layout of another, under **Copy the layout of** in the window. The PC and the app must be the same version.

### Mods

Every feature is a mod: one row under **Mods** with its state in plain words and a switch. Open a mod to connect its accounts, change its settings, check that it works and see the widgets, keys and rule values it adds. **Clipboard** also has your snippets there, **Network tools** the addresses to watch and the devices to wake, and **Batteries** the name, warning and visibility of each wireless device. A mod that is off costs nothing: the PC stops reading it, closes its connections and refuses its actions, and its widgets and keys leave the lists on your devices. A widget already on a page says so, with a button that switches the mod back on.

What works with another app, such as Spotify, Discord, Steam, SteelSeries Sonar and OBS Studio, is off on a new install. When Slate finds the app, it offers it once, in one sentence on your devices and at the top of **Mods**: **Switch on**, or **Not now**, after which it does not ask again. Until you say yes, Slate only looks whether the app is installed.

| App | What you do | What Slate reads, and from where |
| --- | --- | --- |
| Steam | Switch it on | Your friends list, from Steam's own file on this PC. See [Steam friends](#steam-friends) |
| SteelSeries Sonar | Switch it on | Its channels, from SteelSeries GG on this PC |
| OBS Studio | Switch it on | The port and password of OBS's WebSocket server, from OBS's settings on this PC. If that server is off, a button turns it on and opens OBS. An OBS on another PC takes its address and password under **Mods** |
| Spotify, Discord | An application of your own, which both ask for. See [Spotify](#spotify-and-lyrics) and [Discord](#discord) | |

A widget that cannot show anything says in one line what is missing and has the button for it: open the app, sign in, try again, or go on at the PC, where Slate opens at the right place. When the app was closed and opened again, or its password changed, Slate connects again by itself.

Settings on a device also has **Mods**, to see each state and switch one on or off. That needs full access for the device.

### More mods

Some things are not part of Slate. They are programs of their own that you add if you want them, under **Mods**, **More mods**, and remove again in the same place:

| Mod | What it adds | Download |
| --- | --- | --- |
| Assistant | Say it in your own words, ask about your PC or anything else, go on talking. See [Assistant](#assistant) | 250 MB |
| Coding agents | What Claude Code, Codex, Antigravity and others are doing on this PC, how much of each plan is used, and answering their requests from a device | 1.5 MB |
| Beacon | Live sessions, requests and prompts from [Beacon](https://github.com/Project-Graphite/beacon) | 1.5 MB |
| Lattice | Stored sessions, tokens and plan limits from [Lattice](https://github.com/Project-Graphite/lattice), and starting a session | 1.5 MB |
| Strata | Events, tasks and notes kept in [Strata](https://strata.project-graphite.com) | 1 MB |

The list comes from the release of the Slate you run, on GitHub. Slate asks for it when you open **Mods** and not otherwise, and checks the SHA-256 of what it downloads. **Get** downloads a mod and starts it. Slate and the pages of your devices stay as they are. An added mod runs as a program of yours on the PC, only while it is switched on. What each one does and changes on the PC is in its own README: [Assistant](mods/assistant/README.md), [Coding agents, Beacon and Lattice](mods/agents/README.md) and [Strata](mods/strata/README.md).

You can also write one. A mod is a folder with a `mod.json` that brings keys for an app of yours, or a program with widgets, keys and settings of its own. Slate notices it when you put it into its folder, and runs nothing of it until you switch it on. See [Mods of your own](docs/mods.md).

## Widgets

| Widget | What it does |
| --- | --- |
| Now playing | Cover, draggable position, controls, the player's own volume and a picker when several apps play. With Spotify signed in, Spotify's own volume, like, a checklist of the playlists a song is in, queue, search, playlists, albums, artists and devices. While music plays, the sound of the PC moves softly in it, in the colour of the cover, or in that of the theme while **Covers and app icons** are grey; **Moving sound bars** in the widget's settings hides that |
| Lyrics | The words of what is playing, following the song. Tap a line to jump there |
| Windows mixer | A fader and mute for every app you heard in the last ten minutes, from every output. The sound moves inside the fader, which dims when the app is silent and turns hollow when it is muted. A count at the end, such as **+3**, opens the quiet ones. Tap an app to solo it, move it to another output or hide it; tap a device to change it |
| Sonar mixer, Sonar routing | SteelSeries Sonar's channels with their live level and their apps, which drag between channels. The button beside the chat mix centres it. Sheets hold a draggable equaliser, smart volume, microphone processing, presets with search, outputs, Media and Aux, and streamer mode. Changes are saved into the selected preset |
| Keys | Apps, hotkeys, web links, media, mutes of the whole PC or one channel, recording, the camera, leaving a call, lock, displays off, sleep and your own commands, with names or as icons only, up to 20 across. A key lights up while what it controls is on |
| Discord | Your call with who is speaking, mute, deafen and leave, and your channels to join. Behind it: servers, people's volume, the soundboard, voice settings, notifications and screen sharing |
| Batteries | Every wireless device, lowest or pinned first, with a warning on every page when one runs low, level history, time left, and a name, icon and warning level for each |
| Reading, Graph, Disks, Processes | CPU, GPU, VRAM, memory, network and disk activity, CPU temperature and power, fan speed, every graphics card, longer graphs, per-core load, disk health, and ending, prioritising or restarting a process |
| Power | Sleep, restart or shut down the PC, now or later, with how long it is on and a waiting restart. **Shows**, in the widget's settings, leaves the keys out |
| Agenda, Month | Events from your calendar links, read by the PC, in one list, with a reminder and a countdown to the next one. **Only the next, large**, in the settings of Agenda, shows one event with its countdown, and a small Agenda does so by itself. With the **Strata** mod, also tasks, and everything can be added, changed, moved and deleted |
| Trackpad, Typing | The device as the PC's touchpad and keyboard |
| Couch remote | Play, skip, volume and a pointer for the film on the PC, in the widget or over the whole device. See **Hands-on tools** |
| Extra screen | The device as one more screen of the PC, with touch. See **Extra screen** |
| Part of a window | One corner of a window on the PC, live: a build, a render bar, a stream chat. See **Part of a window** |
| Power | Sleep, restart, shut down or sign out, now or later |
| Open windows | Every window with its app and screen: bring to front, minimise, maximise, close, snap, move to another screen and keep on top |
| Steam friends | Who is online and what they play, chat or join on the PC, and word when a chosen friend comes online |
| Monitors | Brightness and contrast of each screen that answers DDC/CI, every screen on its own. With a mod that can turn one monitor off, such as Stagehand, also that |
| Network | Connection, ping history and loss, your own targets, and waking devices by MAC address |
| Microphone and camera | Which app is listening or watching, mute, leave the call, and bring the app to front |
| Clipboard | The PC's copied text or picture, a button that copies its text to the device, text you type there for the PC, and saved snippets. What password managers copy is never shown |
| Games | Installed games from Steam, Xbox and the Microsoft Store, Epic, GOG, Ubisoft Connect, EA, Battle.net and Riot, and everything else in the NVIDIA app's library, last played first, with covers, search, launch, and what is running. The last spot opens the full list |
| Downloads | What Steam, Epic Games, the Microsoft Store and your browsers are downloading or installing, soonest to finish first, with speed and time left. When something is done, start the game or open the file from there. Small, it shows the total. See **Downloads** below |
| Voice typing | One icon: hold it, or tap it, and speak, and the PC types it into the window in front. A panel at the top shows your words, with undo and Enter. See **Voice commands** |
| App keys | Keys and a dial that follow the app in front on the PC, with ready-made sets for common programs that you can change |
| Weather | Current weather, sunrise, sunset and rain, with hours, days, air quality and saved places behind it |
| Senses | What the device notices right now, and which of its automations are on, with **When you leave** first. See **Senses** |
| Voice commands | A big button to hold while you speak a command. Your words, and what the PC did, appear in it. See **Voice commands** |
| Web page | Any web page by its address |
| Pet | A small companion that reacts to the PC |
| From a mod | A widget that one of your added mods brings, such as the sessions of your coding agents. See **More mods** |
| Photo frame | Pictures from folders on the PC or an Immich album, shrunk on the PC before they are sent |
| Clock | The time and date |
| Focus | 25, 50 or 90 minutes or an open end, in which messages wait. See **Time and notes** |
| Timer, Note, Prayer times | Kept and run on the PC, the same on every device. See **Time and notes** |
| In use | The widgets for what is going on now, such as a Discord call, the recording keys during a game, the song that plays, a running download or the keys of the app in front. |
| Title, Stack, Page buttons | A heading, several widgets taking turns in one place, and buttons that open your pages |
| OBS Studio | Scenes, sources, sound, recording, streaming, replay and the virtual camera |
| Sound devices, Microphone | Levels, mute and the default output and microphone, audio profiles, and one microphone with hold to talk |
| Soundboard | Your own sounds as large keys, played on the PC. See **Soundboard** |
| Rules | What your rules do right now, with a pause |

Tap a widget to open what is behind it. Tap the pencil to edit a page, or hold a page's bubble in the dock to rename it and choose its icon. Drag a widget to move it and pull its corner to resize it. The others make room while you drag, an outline shows where it will land, and a red edge means that it does not fit there. On a page that scrolls, hold a widget for a moment before you drag it. **Undo** in the dock takes back the last changes to your pages.

Sideways swipes turn the page. Only a mixer with more faders than fit scrolls first. A drag that starts on the handle of a slider moves it, at a slant too. Next to the handle, a wide slider and the position of a song leave a swipe to the page, and so do the mixer's faders on a page that scrolls; on any other page a drag anywhere on a fader moves it from where it is. A tap on the position of a song jumps there. The mixer keeps its order while you touch it and for two seconds after. Ending a process, sleeping, restarting or shutting down the PC and forgetting it all need a hold.

The dock also shows what happens on the other pages. A page that glows green has something on, such as the extra screen, music or a call. Three moving dots mean that something works there, such as a timer or a download. An orange dot means that something needs you: a timer that rings, a processor at 90 °C or a graphics card at 85 °C. A mouse pointer means that the PC's mouse is on the extra screen.

Swipe along the dock to turn the page, also where the page itself takes your swipes. When not all pages fit in the dock, a swipe scrolls it instead. In the device's settings, **Dock and pages** shows the dock where it sits: tap the place you want. **Floating** gives the page the whole screen and lays a small bar on top of it, which moves nothing on the page; its last button brings the full dock for a few seconds. **Hidden** leaves only that button. **Hides after 5 seconds** lets the dock leave by itself once nobody has touched the device that long, and gives its place to the page. Touch the page, turn it or swipe from the dock's edge, and it is back once your finger is away.

A second, **small dock** floats next to the dock when a button fits the moment, and leaves when none does. It has up to five, the most fitting first:

| Button | When it is there |
|---|---|
| Answer | A mod asked something and you put its card away |
| Mute, Leave call | You are in a Discord call, or an app holds a call and uses the microphone |
| Pause or play, couch remote | A film or video fills the screen. The couch remote is there only when the dock itself does not show its button |
| Save clip | A game runs and instant replay is on |
| Eject | You plugged in a USB drive within the last hour, while the device was connected |
| Open download | A download finished within the last ten minutes |
| Game page | A game runs and you closed its page |
| Game guides | A game runs. It opens the guides that players wrote for it on the Steam community, without an account, over the page you were on |

It moves nothing on the page, and it only comes, changes or leaves while no finger is on the device. Where the dock leaves no room beside it, such as on a phone, it lies on the page right above it. When the dock hides by itself, the small one hides with it, and a new button brings both back. Hold a button to keep that kind away for good. **Dock and pages** in the settings brings it back, and **Buttons for the moment** there switches the whole small dock off.

Swipe down from the top edge, on any page, for the **control centre**. It sorts itself, so there is nothing to set up. On a tablet it has three columns, on a phone one:

- **Always in the same place**: keys for mute, microphone, snip, desktop, lock, displays off, sleep, power and voice typing of the PC, and night light (warmer colours), the always-on display and screen off on the device, then the volumes with the output and the apps that play, then the brightness of each monitor and of the device. The arrow next to the device's own brightness gives it back to Android.
- **What you are doing**: the Discord call and who speaks, an app that listens or looks, a recording or stream, the game with its time, the couch remote while a film fills the screen, what plays, a USB drive you just plugged in, running and finished downloads. With none of these, your Discord channels, your last games and the open windows.
- **What waits for you**: a planned shutdown, a request of a mod that you put aside, timers, warnings, the next event, a mod with something going on, notifications of the last hour, the rest of today and tomorrow, the PC's readings, batteries, the weather of the next hours.

A card appears when it has something to say and leaves when that ends. The order is always the same, what goes on gets its room first, and nothing moves while you touch it. Warnings come for a low battery, a processor at 90 °C or a graphics card at 85 °C, memory or a drive that is nearly full, and a PC without internet or waiting for a restart. What you do not have or have switched off on the PC takes no room, and without the PC you still see timers, events, batteries and the weather. Any page except the home page can take the control centre's place: choose **Drop this page from the top** for it, and it leaves the dock.

Swipe up from the bottom edge for the **apps of the PC**. What you most likely came for is at the top:

- **Open now**: every window on the PC, the one in front first. Tap it to bring it to the front, or its cross to close it. Most apps with unsaved work ask on the PC first.
- **Favourites**, in the order you chose them.
- **Likely next**: up to four apps you often open around this time of day, or along with the app in front. It appears once Slate has seen enough.
- **Recent**: the apps you used last that are not open now.
- **Games**, with their covers, last played first.
- **All apps**, in **Apps**, **Games**, **System** and **Extras** (help files, web links and uninstallers).

One search looks through all of these, your pages, the settings of the device and everything a key can do. Hold an app or a game to make it a favourite or to hide it from the panel. **Hidden apps**, at the very end of the panel and in the search, shows them again. Favourites and hidden apps belong to the device.

A swipe that starts on a button of the dock opens the panel too, once it goes well above the dock; shorter ones and sideways ones stay with the dock.

The device's settings are five pages, and each shows what it changes while you change it:

- **Look**: a small page of yours in the colours, cards, font and text size you choose, and the picture behind it. Hold a page's bubble in the dock to give that page a look of its own.
- **Dock and pages**: where the dock sits, how pages turn, and what comes by itself: the small dock and the game page.
- **When nobody touches it**: the always-on display, when the screen goes off, and the night clock.
- **Messages and sound**: where messages show, and what you hear and feel.
- **This device**: the PC, direction, brightness, units, locks, **Saved pages** and a backup.

Next to them are **When you leave**, Senses, Voice commands, Rules, Layouts and Mods. The window on the PC has the same five pages under **Devices**. What belongs to one thing is on that thing: the level at which a battery counts as low is behind the Batteries widget, bits or bytes behind Network. A choice from an earlier version that has no setting any more stays in force, apart from how long a result shows: **This device** lists it under **As you set it earlier**, with a way back to usual.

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

Spotify control beyond play, pause and skip needs an app of your own at Spotify, made by an account with Premium, because Spotify allows an app like Slate only a handful of users. **Mods**, **Spotify** opens the page for it with the redirect address on your clipboard. Copy the client ID there, press **Paste** in Slate, and sign in on the page of Spotify that opens. Slate then uses the Spotify Web API for volume, like, playlists, queue and search, signs in with PKCE and keeps the token in Windows Credential Manager. Spotify allows some of these only with Premium, and does not let other apps remove a song from the queue or start a radio.

An app of your own can control Spotify instead, through [a mod](docs/mods.md#spotify).

Lyrics come from [LRCLIB](https://lrclib.net). The PC asks only while a device shows lyrics, sends the song's title, artist, album and length, and names itself `Slate`, nothing else.

### Calendars

The PC is the only source. The device shows what the PC reads and asks the PC to change it; it uses none of its own calendars and asks for no calendar permission.

- **Any calendar** (Google, Outlook, iCloud and others) comes from its private ICS link, added under Mods, Calendar. These are read only.
- **[Strata](mods/strata/README.md)**, one of the [mods you can add](#more-mods), makes a calendar you can also change from the device.

**Calendars and reminders** in the month sheet, or **Mods**, **Calendar** in the window, chooses the calendars that show and their colours, how long before an event to be reminded and whether it makes a sound. These are kept on the PC. The PC reminds once, on Windows and on every connected device.

An event that is in two calendars is shown once.

### Your own commands

A device can only start commands that you list on the PC. Add them under **Automations**, **Commands** in the window on the PC, where you can also test them. They are kept in `config.json` in the settings folder:

```json
"commands": {
  "Back up photos": { "path": "C:\\Tools\\backup.exe", "args": ["--photos"] }
}
```

They appear under **Action** when you add a key.

### Layouts

**Layouts**, in a device's settings, behind the **Open windows** widget and under **Automations** in the window on the PC, puts windows back where they were. It draws your screens with the windows on them as they are now.

- **Keep how your windows are now** is the one tap it takes. Slate names the layout after the largest windows, and you can rename it. A key or a rule that knew the old name still finds it.
- Tap a kept layout, and the picture shows each window move to its place, before anything on the PC moves. A dashed frame is a window whose app is not open: Slate opens no apps. **Put them there** then does it.
- **Screens** keeps which screens are on, their size and their speed, for example only the TV. After a change the old ones come back by themselves unless you keep the new ones.
- **How hard the PC works** changes the power plan of Windows, and **Desktops**, on a device, goes to another virtual desktop, opens one or closes one.

Each of them can also be a key, and a rule can use it.

### Calls

**Leave the call** is a key, and a button in the **Microphone and camera** widget. It is grey while there is no call and lit during one, with the name of the app. It knows Discord, Teams, Zoom, Slack, WhatsApp, Telegram, Signal, Webex, Viber, LINE, WeChat, Element, Mattermost and RingCentral, and Google Meet and other calls in a browser. When two apps are in a call, it asks which one to leave.

Slate takes an app to be in a call while it uses the microphone or the camera. It then looks in that app's window for the button that leaves the call, by its name in about 30 languages, and presses it. When it finds no such button, or cannot tell which one it is, it presses nothing and says so. It never closes an app and never ends a meeting for everybody. With Discord connected, Slate asks Discord itself. A browser that uses the microphone on a page Slate does not know has a key that is not lit but still works.

### Discord

Slate talks to the Discord app on the PC, with an application of your own, because Discord lets a program join your call only through one. **Mods**, **Discord** and **Connect Discord** in the menu of the tray icon lead through it:

1. Press **Open the page**, and create an application. Any name will do.
2. Copy its application ID, and press **Paste** in Slate. The application's OAuth2 page opens, with the redirect address `http://127.0.0.1` on your clipboard.
3. Paste it under **Redirects** and save. Copy the client secret, and press **Paste** in Slate again.

Discord asks once. Press **Authorize**. If you connected Discord with an older Slate and the device asks, disconnect and connect again to read channel chat. Slate cannot send messages, because Discord gives apps no way to. Windows Credential Manager keeps the application and the sign-in, and the device never sees them. If you refuse, Slate does not ask again until you press **Try again**.

**Push to talk** opens your mic for as long as the button or key is held and then puts your mute and input mode back. Keys can also join a channel or play a soundboard sound.

**Share a screen** asks on the device what to share: a whole screen or an open app. Discord gives other programs no way to share a whole screen, so Slate opens Discord's share window on the PC and presses that screen in it. **Choose on the PC** only opens that window.

Discord lets one program at a time change voice settings, and undoes the changes when that program disconnects. So turn voice control off in any other program that does the same, and expect Slate to stay connected after it has changed one.

### Steam friends

Slate needs no key and no sign-in. It reads your friends list from the file in which Steam keeps it on this PC, for the account signed in to Steam there, and asks for each friend the small public card that Steam's website shows of a profile: the name, the picture, whether they are online and what they play. For more than ten friends it first asks for the public friends page of your own profile, which answers for all of them at once. The requests carry these public profile numbers and the name `Slate`, and no sign-in of yours. Slate asks only while a device shows the widget, and one page at a time, so the first look can take a few seconds.

A friend whose profile is private shows as offline, because Steam's website shows no more to a stranger. A Steam Web API key of your own, under **Mods**, **Steam friends**, adds away and busy, when a friend was last seen, what they played lately and joining their game.

### Soundboard

Every sound file in one folder on the PC is a key of the **Soundboard** widget. The folder is `Sounds` in your Music folder until you choose another. What you put there, rename or delete changes on every device at once, and a folder inside it is a group. Slate plays MP3, WAV, M4A, AAC, WMA and FLAC files and shows up to 500 of them. When there are no sounds yet, the widget and the window on the PC offer to add five short ones, which Slate makes itself.

Press a key to play its sound and press it again to stop it. An option of the widget starts it again instead. Several sounds can play together, and the cross stops them all. Slate measures how loud each file is and turns loud ones down and quiet ones up.

Hold a key to change the volume, name, icon, place or group of the sound, or to delete it. In the window on the PC, under **Mods**, **Soundboard**, you can also drop files in, listen to them, drag them into order and choose the output of each. All of this is kept on the PC and stays with a file that you rename or move to another group. A deleted file goes to the recycle bin, and **Undo** brings it back within half a minute. Sounds that you set up with a path in an older Slate are shown with the others, and their files stay where they are.

**Who hears the sounds** is only you, until you choose **You and the call**. Programs reach a call only through its microphone, so this choice needs a virtual microphone on the PC: that of SteelSeries Sonar, VoiceMeeter or VB-Cable. The call has to use it as its microphone. Slate does not install one.

### Recording

Record, Save clip, Instant replay, Screenshot and Performance overlay drive NVIDIA ShadowPlay through the NVIDIA app. Their keys show what ShadowPlay is really doing: Record lights up with a running timer, and Save clip offers to turn instant replay on while it is off.

Without the NVIDIA app, Record, Save clip and Screenshot use the Windows Game Bar, and the keys say so. Game Bar records an app or a game, not the desktop, and Save clip needs background recording, switched on in Windows Settings under Gaming, Captures. Instant replay and Performance overlay are only there with NVIDIA.

**Games** lists what is installed on the PC: a game whose files are gone is not shown. Games from outside a store come from the NVIDIA app's library: to add one, add it there. Hide or rename an entry in Slate on the PC, under Mods, Games. Last played comes from Steam, the NVIDIA app and Windows, and otherwise from what Slate has seen running or started. A cover comes from Steam's folder on the PC or the Steam store. A game that neither has shows the icon of its program.

While you play, the **game page** takes the place of your page: the clock, your call, the game's volume, the temperatures, friends who play the same game on Steam and the recording keys, on the blurred cover of the game. What the PC cannot tell is left out. It comes within about two seconds after the game starts, also from the always-on display, and keeps the device lit until you quit. Then your page is back exactly as you left it. It waits while you touch the device, arrange a page, have settings open or use the extra screen.

Swipe the game page sideways or turn to a page in the dock to put it away until the next game. Its **Close** button also switches it off for that game or for all games, and **Dock and pages** in the settings takes that back, with **A page for each game**. A rule of yours that turns this device to a page for the game wins: the game page then stays away.

**Downloads** needs no setup. Steam and the Microsoft Store say what they do and how far they are. A browser download counts while Chrome, Edge, Firefox, Brave or another browser writes it to your Downloads folder. Its full size is only known to the browser, so Slate shows what has come so far and the speed, and no time left. An Epic Games install shows once its folder grows. Downloads of GOG, Ubisoft Connect, EA, Battle.net and Windows Update are not shown.

The key **Pause downloads** pauses and resumes what the Microsoft Store is installing, and in the widget each app from there has the same button. Steam, Epic Games and browsers offer other programs no way to pause them, and the key says so. Steam holds its downloads by itself while you play, unless you allow them in its settings.

When something of 1 GB or more is done, Slate says so once, if a device showed it while it came in. Switch that off in Slate on the PC, under Mods, Downloads.

## Hands-on tools

- **Trackpad.** Move, tap to click, tap with two fingers for right click, scroll with two, pinch to zoom, and press and hold to drag. Three fingers swipe to task view and between desktops. Its options set speed, scroll direction and tap to click. The page does not turn while you touch it.
- **Couch remote.** For a film from the sofa: a large pointer area, play and pause, back and forward, subtitles, the next episode, the sleep timer, the keyboard, the brightness of the screen that shows the film, and the PC's volume. Upright, the keys lie under the pointer area; sideways, beside it, on the side you choose. It is black, and the device dims 20 seconds after the last touch without losing the next one. Open it at any time with the sofa button in the dock, in the control centre or on the trackpad, with its key, from its widget, or by asking the Assistant. **Opens by itself**, on the page, shows it on this device when a film fills the screen and closes it when that ends. It is off at first, and a remote you closed stays closed until the next film.
  The keys are the ones each player has: YouTube, Netflix, Prime Video and Disney+ in a browser, VLC, mpv, MPC-HC, Kodi, Plex and the Media Player of Windows. What a player has no key for is left out, and the page says so. In other players Slate uses the media controls of Windows, so subtitles are missing there. Slate knows a site by the title of its window, and presses keys only while the player is in front.
- **Typing.** What you type on the device goes to the PC's front window, with arrows, latching modifiers, media keys and a number pad.
- **Keys.** **Columns** sets how many keys stand side by side, up to 20; **Automatic** fills the widget. Smaller keys get a smaller name, and the smallest show only the icon. **Icons only**, under **Keys show**, leaves the names out: hold a key to read its name. No key gets smaller than a fingertip, so a small screen shows fewer side by side, and the keys scroll when they do not all fit. In the widget's settings, tap a key to change it, and hold and drag it to move it.
- **More that a key can do.** **Camera on this device** opens Android's camera, and Back returns to Slate. While the device is locked to Slate, the camera stays closed and Slate says so. **Camera on the PC** opens the Camera app of Windows. Keys can also type a saved text, run several steps with waits between them, alternate between two actions, hold a key down for as long as your finger stays, or open a folder of more keys. A run of steps stops at the first one that fails and says which.
- **Power.** A delayed sleep, restart, shut down or sign out shows a countdown on every page, with a way to cancel it. A planned restart or shutdown does not force apps to close.
- **Focus.** Tap 25, 50, 90 or the open end on the widget and a focus runs; **End**, or the same key of a deck, ends it. Meanwhile Slate's own messages wait, on the devices and on the PC, and come as one card at the end. Alarms, timers, reminders, questions and calls still come. Slate also deafens Discord, if it is connected, and starts the music you chose once: a Spotify playlist or what played last. At the end it undeafens Discord, and pauses the music if nothing played before. What you changed yourself in the meantime stays as you left it, and a restart of the PC or the device changes nothing. Tap the widget to choose all this, to pause, or to add breaks, which makes it a Pomodoro. Windows lets no other program switch on its do not disturb, so that stays yours to do; the sheet opens its settings on the PC.
- **Time and notes.** Stopwatch, countdowns to a date, alarms, several timers that can run a PC action when they end, notes and checklists, and prayer times. All of it lives on the PC, which also rings: it shows a notification and plays a sound, and every connected device shows the same ring with Stop, Snooze and Start again. The device sets no Android alarms and rings only while Slate is open and connected. An alarm can wake a sleeping PC if Windows allows wake timers. While the PC is away, widgets show the last known state. **Time and notes** in the window on the PC changes everything with no device connected.
- **Pages that follow the PC.** Make a rule under **Automations**, **Routines** with **An app is in front** or **An app fills the screen** and the action **Turn to a page**. It can turn back when the rule ends.

The PC releases held keys and mouse buttons when the device disconnects or stops answering.

## Extra screen

The device becomes one more screen of the PC. Drag windows onto it and use them with up to ten fingers. It works over the USB cable and over Wi-Fi.

1. In the window on the PC, under **Mods**, **Extra screen**, press **Install**. Windows has no way to add a screen without a driver, so Slate brings [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) along, which is signed and open source. Windows asks for administrator permission once, and may ask whether you trust SignPath Foundation, which signed it.
2. Add the **Extra screen** page on the device and press **Start**.

Slate picks the resolution and text size that fit the device, and leaves your other screens as they are. The new screen appears to the right of them the first time. Move it in the display settings of Windows, and it comes back to that place.

**Full screen** fills the device with the picture; the small tab at the left edge or Back leaves it. The screen stays on when you turn to another page, and its page glows green in the dock meanwhile. It stops when you remove the last extra screen from your pages. The device does not dim while it shows the picture, unless the PC is locked or asleep. When you press **Stop**, or the device is gone for 15 seconds, Windows takes the screen away and moves its windows to the others.

**Apps do not open there.** A window that opens on the extra screen, or that Windows puts there, goes back to your own screens at once. What you put there yourself stays: a window you drag, move with Windows+Shift+arrow or from the device, or put back with a layout. Slate cannot move the window of an app that runs as administrator.

**The mouse goes there only while its page is open on the device.** While another page is open, the mouse stops at the edge of the extra screen, and a mouse that was there returns to where it was before. A switch under **Mods**, **Extra screen** lets it go there at any time, and a pointer on the page in the dock then shows that it is there.

One device at a time can be the extra screen. **Remove** in the same place takes the driver away again.

## Part of a window

Add the widget **Part of a window**, tap one of the small pictures of your open windows, and drag a frame over the part you want. **Keep a part of it on this page**, behind every window in **Open windows**, does the same from there. You can have several.

- **It films that one window**, so it goes on when the window moves, changes its size or lies behind others. A minimised window has no picture; the widget says so, and a tap opens it. Some programs do not let their windows be shown, which it says too. Browsers, and apps built like one, may stop drawing a window that others cover completely, and the picture then stands still: leave a strip of it free.
- **It finds the window again** when the program was closed and opened: by its program and title, also when the title changed a little, or by the program alone if that had only one window when you chose it. Until then the widget says that the window is closed.
- **A tap brings the window to the front** on the PC.
- The PC sends a new picture only when something in the part changed, at most five times a second and no larger than the widget, and nothing while the widget is not visible.

It belongs to **Open windows** under **Mods**, and needs a device that may do everything.

## PC and device

Each of these is off until you turn it on.

- **Following the PC.** The device dims when the PC locks, sleeps or is idle, and can wake a sleeping PC over the network. **Off with the PC**, under **When nobody touches it** in its settings, turns the screen off at once when the PC shuts down, restarts or sleeps, or also when it is locked, and on again when Slate is back on the PC. Android asks once to let Slate lock the screen. It works while Slate is on the screen, comes back by itself while the device is charging, also when **The screen goes off** had turned it off before, and a device with a PIN asks for it. When the PC disappears without a word, the screen goes off after a minute without a touch.
- **USB cable.** Switch on **USB cable** once in the window on the PC, under **Devices**. From then on Slate uses the cable by itself while a device is plugged into the PC, and Wi-Fi when it is not. It needs `adb` on the PC and USB debugging allowed on the device. The dock on the device shows **USB cable** or **Wi-Fi**, and **Devices** on the PC says the same. A new device can be paired over the cable too. Under **Mods**, **USB cable** ignores single devices and installs `Slate.apk` from the folder of `Slate.exe` on a device without Slate.
- **What a device may do.** Under **Devices**, each one may do everything, control only media and sound, or only look. A device limited to media plays sounds of the soundboard and sets their volume, but does not change, add or delete them. The card with which a mod asks something, such as a command a coding agent wants to run, comes only to devices that may do everything. A widget shows its content on every device you put it on.

## Updates

Once a day Slate asks GitHub for its newest release and says so when there is one. It installs one only when you choose to, under **This PC**, after checking the file's SHA-256. Switch **Look for updates** off there and it never asks.

The PC hands the new app to your devices too: when the one on a device is older, the device offers **Update now**, and **Devices** on the PC has **Update the app**. Android asks once whether Slate may install apps, and may ask you to confirm an update.

## Results

The PC checks that an action really happened before it says so. The device then shows the result, such as “Recording saved” or the reason it failed, and **Messages and sound** in its settings keeps the list under **What was done**. Choose there whether results show on the device, on the PC or on both. With neither, only problems show.

On the device, everything that pops up is the same small card as on the PC: results, news, a question from a mod, a timer that rings, a calendar reminder and the answer to a voice command. A card stays as long as its text takes to read, at least six seconds for news and problems, and its time runs only while the page is lit. One that asks something, or rings, stays until you answer it. During a focus, news waits for the end of it. Up to four show at once, the oldest nearest the edge, and a newer message from the same sender takes the place of the older. Tap a card or swipe it sideways to put it away. A card never appears where your finger is; it waits until you lift it. Routine news, such as a change from Wi-Fi to the cable, and problems with work that runs by itself go only to the list.

Under **Messages and sound**, tap one of six places on a small picture of your page to choose where the cards show, top middle at first. They keep clear of both docks and of open settings.

On the PC, results, reminders and other news from Slate show as a small card over your windows, not as a Windows notification. The cards are [the ones every Graphite app shows](https://github.com/Project-Graphite/modules/tree/main/notifications), so those of Lattice, Beacon and Duet share their place and settings. Drag one to where you want them, or click it away. The window on the PC also chooses the place, the screen, how long a short one stays and whether they show over full-screen games and videos, under **This PC**, **Notifications**. What arrives while the PC is locked or its screens are off shows when you are back. The cards show while Windows' Do Not Disturb is on, too.

## Senses

A device on your desk can see and feel. **Senses**, under **Automations** in the window on the PC and in a device's settings, starts with **When you leave** and then lists ready automations in groups: when you leave and come back, looking after you, what you do at the desk, and keeping watch. The mod is off until you switch it on, and then every automation starts off too. None of them listens, so music and shows on your speakers start nothing.

### When you leave

Walk away, and within the time you chose Slate pauses the music, switches off the lights that a mod offers, locks the PC and turns the screens off. Come back, and the screens, the lights and the music are as they were. It resumes and switches on only what it switched off itself, and it never unlocks the PC. It is off until you switch it on, in the device's settings under **Automations** or on the PC under **Senses**.

- **How long after you are gone:** 10 seconds, 30 seconds, 1 minute or 5 minutes; 30 seconds at first.
- **What happens:** tap what you do not want. At first everything is chosen.
- **Try it now** counts down on your device and then says what would have happened, and whether the camera could tell. Nothing is done.

Before anything happens, the device shows **Leaving in 5** with **Stay**. **Stay**, a touch anywhere on the device, a key or the mouse stops it.

Two things have to agree: nobody uses the PC or touches the device, and the front camera saw you go. For the camera you are gone when somebody moved, then nothing did, and the picture no longer looks as it does with you in it, or when your seat was already empty for the first 15 seconds it looked. If you sit still and read, the picture stays the same, so nothing happens. When the camera cannot tell, because it is dark, the device lies on its face, or it has not seen you in your seat yet, nothing happens either. During a call, and while a film plays on the whole screen, it waits. After **Stay** the camera believes you until it has seen you in your seat again.

A key, the mouse or a touch brings everything back at once. For the camera you are back after about four seconds of movement, but not in the first 20 seconds, because lights and screens that go off look like movement too. With 10 seconds the camera stays on while Slate is on the device's screen. With the other times it starts when nobody has used the PC for 4 seconds, 10 seconds or a minute, and for up to a minute at the start, to learn how it looks when you are there. A device can only notice you while it shows Slate.

### Ready automations

Pausing the music, switching lights off, locking and turning the displays off when you leave used to be automations of their own. One that you have on stays in the list until you switch it off.

- **Your own times and choices** are on the PC under each automation, and on the device behind the button beside it: how long you must be away before the PC sleeps, what two or three knocks do, whether it waits while an app fills the screen, and whether it is undone when you are back.
- **Try** does an automation once, at once and for real.
- **Look without doing anything** shows what the chosen sensors notice for five minutes, to see whether your knock is recognised before you switch anything on.
- **How easily a sensor reacts** goes from 1 to 5 for each sensor.
- A sensor is used only while something that is on needs it, or while you look. The camera for **You are at the desk** starts once nobody has used the PC or the device for 12 seconds, and stops when somebody does. It works while Slate is on the device's screen. The camera needs Android's permission, asked for on the Senses page of the device.

You count as being at the desk while you use the PC or touch the device, or while its camera sees you move, so you can turn away from it to watch something. You count as gone only when the camera saw you leave; sitting still is not leaving. A light that goes on or off is no movement. In a room that is almost dark the camera cannot tell, and nothing changes until it can or you use the PC.

The device can also wake from its dimmed page or its clock when you look at it. It stays lit until 15 seconds after you look away, or up to two minutes if you choose so, and then goes back, unless you touched it. It needs to see your face turned to it for about half a second, so a glance with only your eyes is not enough, and it cannot wake a screen that is switched off. Knocks do not count while you touch the device, hold it or type on it.

The device finds faces and movement itself and sends only what it noticed, such as “two knocks” or “somebody is there”. Pictures leave it in three cases: when somebody moves the device while the PC is locked and that automation is on, when you scan, and in a time-lapse. The PC keeps them in **Pictures, Slate**; a scan is read and not kept. Time at the desk is kept in `desk.json` on the PC, and when it last saw you in `seen.txt`, so that it knows after a restart how long you were away.

**Scan** in a device's Senses page reads text with the back camera, in English or Arabic when Windows has that language, into the clipboard or a note, finds the total of a receipt, or searches the web for the title of a book or film. It can also take a time-lapse.

Slate does not record what the sensors read, and has no switch for it. For work on Senses itself you can add `"record": true` to `senses` in your own `config.json` while Slate is closed. It then uses every sensor and the front camera all the time, while Slate is on the device's screen, and keeps the numbers in `sensed`, in the settings folder on that PC. Nothing sends them anywhere. Pictures and sound are never part of it: of the camera it keeps how bright 16 by 12 spots are, once a second. At 2 GB the oldest days are deleted. The Senses page then shows a switch and **Delete**.

- `<day>-<device>.jsonl.gz` has one line a second: the time, what the device noticed, the mean force, the strongest jolt and turn, the light, magnetic and other sensors, the camera's spots, and how many of its pictures showed movement or a face. Around a jolt it also has every reading of the accelerometer (`forces`, steps of 1/500 m/s²) and the gyroscope (`turns`, steps of 1/1000 rad/s) as groups of four 16-bit numbers: milliseconds, x, y, z.
- `<day>-pc.jsonl` has a line whenever something changes on the PC: in use, somebody at the desk, automations that are on now, locked, playing, volume, full screen, in a game. It names no song, window or game.

What the sensors notice can start your own rules as well: choose **A device senses something**, **You are at the desk** and the others as the condition.

**The camera can recognise things** when [Understanding](https://github.com/Project-Graphite/modules/tree/main/understanding), a module of Project Graphite, is installed on the device. In a rule, choose **A device is in some state** and write what the camera has to see: `sees cup`, `sees cat`, `sees person`, or `sees people` for more than one. It knows 80 everyday things and looks only while a rule needs it: every three seconds while the picture changes, otherwise twice a minute. Something counts as seen, or as gone, when two looks agree. **Teach the camera what you do** in the device's Senses page adds your own, such as “reading”, from ten pictures each. Say “what do you see” and the device shows what it recognises. The pictures stay on the device and are not kept.

## Voice commands

Hold **Win + `` ` ``** on the PC, or hold the **Voice commands** widget, and say what the PC should do: “next song”, “volume 30”, “open Chrome”, “timer 10 minutes”, “remind me to call Sam in half an hour”, “lock the PC”. Let go when you are done. While you hold, a short pause is enough for the PC to act, so you can say one command after another. Say “help” for the whole list.

The device only lends its microphone. The PC understands every word with one speech model of its own, about 530 MB, which you download once under **Automations**, **Voice**, in the window on the PC. The PC's own microphone is never used.

- **It listens only when you ask it to** and stops by itself: after the command or the answer, after 6 seconds without a word, and after 15 seconds of talk or noise. Only a question it asked you keeps it listening, for up to 12 seconds, and never longer than 30 seconds in all. It does not answer with a voice.
- **A keyword** can start it too, and none is set at first. Choose a word under **Voice** on the PC or under **Voice commands** in a device's settings, then say it and the command in one go: “slate, open Slack”. Or say only the word, wait until the device shows that it listens, and then say the command. The word has to come first, with nothing but “hey” or “okay” before it: a word that only sounds like it, or the word in the middle of a sentence, starts nothing. The device's microphone stays on for this while Slate is on its screen, and Android shows that with a green dot. Loud talk or music near the device can hide it.
- **A short press works too**: press the shortcut once, or tap the widget or the microphone in the dock, and it stops when you stop talking. A key on the deck, two or three knocks in Senses and any rule can start it the same way.
- **Dictation** types what you say into the window in front, with capitals and punctuation. Hold **Win + Shift + `` ` ``** while you speak, press it once to start and once to stop, use the **Voice typing** widget, or say “dictate”. “New line”, “new paragraph”, “scratch that” and “stop dictating” do what they say. It stops by itself after 30 seconds without a word.
- **Your names and words** can be taught to voice typing, under **Voice** on the PC, with **Your words** in the panel that shows while you speak, or with **Voice typing** under **Voice commands** in a device's settings. Write a name once, spelled right, and what sounds like it is typed that way. When a word still comes out wrong, open it and say it three times: Slate remembers what it heard as that word. Or tap the wrong word in the sentence that was just typed and write the right one. Everyday words are left alone unless you say otherwise. The people in your Discord call and the artist that is playing are recognised by themselves. In a command, your words are used only for the text you dictate in it, or when the command is not understood without them.
- **The shortcuts** are under **Automations**, **Voice**, in the window on the PC. Windows Terminal uses Win + `` ` `` for its drop-down window: whichever program starts first keeps it, and Slate tells you when it did not get the shortcut.
- **Your own words.** **Voice**, under **Automations** in the window on the PC, and **Voice commands** in a device's settings list every ready command with a switch and the words that start it, except those of a mod that is switched off. Change the words, one way of saying it on each line.
- **Your own commands** do one or several things, the same ones a rule can do, and can ask before they do it: open an app, a group of web pages or a folder, press keys, type text, change the sound, turn to a page, or use anything you have connected. **Add an action** sorts them by kind and has a search. Parts that change go in braces: `{number}`, `{time}`, `{clock}`, `{text}`, `{app}`, `{page}`, `{game}` and `{routine}`. “search recipes for {text}” can open a link that has `{text}` in it.
- **It stays out of the way.** A small microphone at the top of the page shows that the device listens, and a tick that the command was done. Text comes only with a number you did not say, such as the new volume after “louder”, and with a problem or a question. When it hears nothing, it goes without a word.
- **It asks first** before it puts the PC to sleep, restarts it or shuts it down. When nothing fits what it heard, or two commands fit equally well, it shows the nearest ones, if there are any, and can make what you said a new command.
- **The apps on the PC get quieter** while you speak and go back up right after, unless you switch that off. A program that is recording, such as a call, keeps its volume.
- **Try it without speaking** in the window on the PC does what you type.

It understands English and works without the internet after the download. The sound goes from the device to your PC over the same encrypted connection as everything else, is understood there and is not kept or sent anywhere. The last 20 things heard are kept as text until Slate closes on the PC, the last six sentences typed for ten minutes, and neither is written to a file. The model uses the processor, not the graphics card, and about 500 MB of memory that Windows takes back when it needs it. Uninstalling Slate removes it.

The model is [Cohere Transcribe 2.0 nano](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf), run by [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp).

### Assistant

With the **Assistant** added under [More mods](#more-mods), you need not know the words. You can talk to Slate about nearly everything it does and shows:

- **Say it your way.** “Put the sound on the other speaker”, “make a checklist called packing, and add socks to it”, “wake me at half past six on weekdays”. It looks at how things are before it acts. The next speaker, for example, is another command with SteelSeries Sonar than without it, and another one again in Sonar's streamer mode.
- **Ask anything.** “Why is the sky blue”, “explain ray tracing”, “what is 15 percent of 240”. For that it uses a larger language model, 700 MB, which it offers to get the first time you ask. It answers in one or two sentences, from memory and without the internet, so it can be wrong; the device says so under each such answer. “Look it up” opens the question in the browser of the PC. Sums are worked out, not guessed.
- **Ask about your PC.** “How hot is the graphics card”, “how much space is left on D”, “which device needs charging”, “who sings this”. The PC reads the answer aloud, and the device shows it. A command that is only carried out stays silent. Under **My voice** in the widget **Assistant** you choose one of six voices, or **No voice**. Saying “only write your answers” does the same.
- **Go on.** For two minutes it remembers what you spoke about, so you can start it again and say only “and the processor”, “make that two hours”, “undo that” or “call it pasta”. It stops listening after each answer. When something is missing, it asks and waits for your answer.
- **See what it understood.** The device shows what it heard and what it did, with **Undo** where that is possible and **No, I meant…** with the likeliest others. What you choose there is remembered for the same words. The Assistant widget lists what you taught it, to forget it again.
- **Find your way.** Say “what can you do”, or ask for one part, such as “what can you do with Discord”. The device opens a list of areas: what each is good for, how things are there right now, and what is switched off. **Voice commands** in the device's settings opens the same list. When you say nothing for two seconds, the device suggests three things that fit the page and what is running.

What it says about your PC is read from Slate and never made up. It cannot send messages, buy things or find files, and says so. The lights in the PC case need a mod that brings keys for them. When something you ask for is switched off, it names what to switch on. When it is not sure, it shows what you may have meant or says that it did not understand, and it asks before anything that cannot be undone, is sent to somebody or ends the session. The phrases above keep working at once. It runs on the PC's processor, takes about 500 MB of memory from the first word until ten minutes after the last, and 700 MB more for two minutes when you ask it something general. Your words never leave the PC. [Its README](mods/assistant/README.md) says how it works and what it is built from.

## Lock the device

**Lock to Slate**, under **This device** in the settings, keeps the device in Slate: Home opens Slate, and Recents and notifications stop working. A swipe from an edge that brings up Android's own bars opens Slate's instead, and the bars go away again. A PIN is optional and is the only way to unlock it when set. Unlocking while the PC is away lasts until the PC connects again.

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

The PC only reads what a device is showing. With no device connected, nothing is read at all. The device connects only while Slate is open, or follows the PC while you have switched that on, keeps to the visible page and to whether Discord and OBS are there, reads what the control centre shows only while it is open, and on battery asks less often and turns the live meters off. For the small dock and the game page it also reads which game runs, and for the small dock the app in front, the microphone, Discord, downloads and new USB drives. Temperatures, the volume, the recorder and Steam friends are added only while you play. Switch both off, and none of it is read.

When nobody touches the device it switches to an always-on display: a large clock with the date, the weather, the next event, what is playing, a running timer and low batteries. It redraws about once a minute, more often with the album wall or moving sound bars, moves a little to spare the screen, and comes sooner when the PC is locked. The moon button shows it right away, and a touch brings the page back. The button next to it turns the screen off completely, until you wake the device the way you always do. **The screen goes off**, under **When nobody touches it** in its settings, does the same by itself when nobody has touched the device for 5 minutes to an hour. The screen stays on while you use the PC, with the mouse, the keyboard, a game or a video, and comes back when you start to use the PC again. Looking at the device counts as a touch while Senses wakes it that way, and the screen stays on while it is in use as an extra screen, takes a time-lapse or is the couch remote of a film. A timer or alarm turns it on again. Android asks once to let Slate lock the screen; to uninstall Slate later, switch that off in Android's settings first. The same settings have its delay and brightness, or the dimmed page instead, and a small picture shows how it will look.

**Behind the clock**, there too, puts a picture there: one of your own from the device or the PC, or the folder of the photo frame with another picture every five minutes. **Album wall**, in the same place and behind the player, fills the whole device with the song that plays: the cover, sharp and large on a background made from it, the title, a thin line for the position and, with Spotify, the next songs. It drifts slowly. **Moving sound bars** draws the sound of the PC along the bottom of any of these; it is off until you switch it on. While the device runs slower on battery, the wall stays still and the bars stay away. Slate darkens a bright picture until the clock can be read, and **On the picture** can leave the clock and the rest away. Without a picture to show, such as when the music stops, the clock on black is back.

On an OLED screen black costs nothing, and a picture lights every pixel. It uses more battery for as long as it shows, the more the brighter it is, and one picture that stays for hours every day can burn in, even though Slate moves it a little each minute. A folder or covers that change are gentler, and so is a low **Brightness**. An LCD screen lights its whole panel either way, so there a picture costs almost nothing.

The **night clock** is dimmer still: only the time, in dark red. It comes at the times you set, when the room is dark or when the PC is away. All three are off at first. When the device is lit and charging late in the evening, Slate offers it once, and in the first minutes after the device started it offers once to open by itself from then on. After an answer, or when you leave the card, neither is offered again.

The time zone, 12 or 24 hour clock, first day of the week, country and units follow the PC. **Weather in** and **Clock**, under **This device** in the settings, choose others.

When an action fails, `slate.log` in the settings folder keeps the reason too.

## Sound and pictures on the device

Voice, the extra screen and each part of a window use a connection of their own to the PC that pairs and encrypts like the first. Voice stops when Slate leaves the screen.

## Security

- The connection is TLS 1.3 or 1.2 to a certificate the device pins when it pairs. The code on both screens proves nobody is in between.
- The PC answers only paired devices on the local network. It keeps a hash of each device's token, and seals its own key with Windows data protection. The device seals its token with the Android Keystore.
- Unless you limit it, a paired device can move the mouse, type, press keys, and open installed apps and web links. That is as much as someone sitting at the PC can do, so pair only devices you trust and forget the ones you no longer use.
- It can also read the clipboard, see pictures of your open windows, close them and use the mods you added.
- Pictures of windows go only to the paired device that shows them. Neither the PC nor the device saves them, and added mods cannot ask for them.
- An added mod is a program with the rights of your account. The ones under **More mods** come from this repository. Add one from elsewhere only if you trust who made it.
- For **Recent** and **Likely next**, the PC keeps the last four weeks of which installed apps were in front, and in which hours, in `recent.json` in the settings folder. It keeps no window titles and no web pages, and reads the last start of an app from Windows. **Recent apps** under **Mods** switches it off and forgets it all. A paired device sees when an app was last used.
- Snippets are kept in `config.json` as plain text. A Steam game without a local cover is looked up on the Steam store by its number, any other game by its name. An app the Microsoft Store installs for the first time is looked up by its number in the store's public catalogue, for its name. The covers in Spotify's queue and lists come from Spotify's servers; the PC loads them for its devices. The guides of a game are looked up only when you press their button: the device then opens the game's page on `steamcommunity.com`, and the PC first asks the Steam store for the number of a game that is not from Steam.
- The names of your downloads go only to your paired devices. They are not written to the log, and added mods cannot read them.

## Build from source

You need [Rust](https://rustup.rs) and the Android SDK.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
cd android; .\gradlew.bat assembleDebug
adb install app\build\outputs\apk\debug\app-debug.apk
```

The first line builds the tray program, installs it for your account and starts it. `scripts\mods.ps1 -Install` builds the mods of `mods/` and hands them to that Slate, which puts them in place when it starts again. The Assistant's two models and llama.cpp are downloaded for it once, from the addresses in `mods/assistant/files.txt`.

A release build of the app is smaller and faster than the debug build. Without a signing key of your own, `-PdebugKey` signs it with this computer's debug key:

```powershell
.\gradlew.bat assembleRelease -PdebugKey
adb install -r app\build\outputs\apk\release\app-release.apk
```

It installs over an earlier build signed with the same debug key and keeps its pairing. Android does not install a build over one signed with another key, so uninstall the app first when you change between your own build and a published release.

## Development

```powershell
cd agent; cargo test
cd mods; cargo test
cd android; .\gradlew.bat testDebugUnitTest
```

A release is a `v<version>` tag that matches `version` in `agent/Cargo.toml`. It publishes the installer, `Slate.exe`, `Slate.apk`, the mods with `mods.json`, and their checksums, and `Slate.exe` is what a running Slate updates itself from. The app is signed with a key kept in the repository's Actions secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`; without them nothing is published. `scripts/setup.ps1` makes the same files locally with [Inno Setup](https://jrsoftware.org/isinfo.php) and the same variables, or `ANDROID_KEYSTORE_PATH` for a keystore file.

`Slate.exe --bind 127.0.0.1` keeps the agent off the network, and an Android emulator still reaches it. `SLATE_HOME` moves its settings folder.

The agent listens on TCP 47830 for JSON lines and on UDP 47831 for devices looking for it.

## Credits

[NOTICE.md](NOTICE.md) lists the work Slate builds on. Weather by [Open-Meteo](https://open-meteo.com), under CC BY 4.0.

Slate is part of Project Graphite and is released under the [MIT licence](LICENSE).
