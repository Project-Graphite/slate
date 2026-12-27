# Slate

Turn your Android tablet or phone into a control panel for your Windows PC.

![Slate on a tablet: turning the volume down, starting a recording from a key, moving a fader beside the lyrics, looking at the PC's readings, and the agenda](.images/tour.webp)

Turn down Discord, open an app or check your next meeting without switching windows.

| ![A page with the widgets of the Coding agents mod: a request to run a command with Deny and Hold to allow, the running sessions and the plan limits](.images/agents.png) | ![The always-on display: a large clock with the date, the weather, the song that is playing, the next event and a mouse at 17 percent](.images/aod.png) |
| --- | --- |
| Review requests from the [Coding agents mod](docs/pc.md#more-mods). Hold to approve or tap Deny. | The always-on display shows the time, your next event and low batteries. |

The screenshots use fictional PC and music data.

## What you can do

- **Play and mix.** Control music, follow synced lyrics and give every app its own volume fader.
- **Launch things.** Open apps, games and links, or run a whole sequence from one key.
- **Watch your PC.** See the processor, graphics card, memory, network, downloads and battery levels.
- **Join in.** Mute, deafen or leave a Discord call, and answer your coding agents from the tablet.
- **Plan the day.** Keep your calendar, timers, notes and weather in view.
- **Take control.** Use the device as a trackpad, keyboard, extra screen or voice remote.

The Android app connects directly to Slate on your PC over your local network or USB. No Slate account or relay server is required.

## Install

You need 64-bit Windows 10 or 11 and Android 8 or later. For Wi-Fi pairing, connect both devices to the same network.

1. On your PC, run `Slate-Setup-<version>.exe` from the [latest release](https://github.com/Project-Graphite/slate/releases/latest). It installs for your account without administrator rights. Clear the startup option if you prefer to start Slate manually.

   The installer is unsigned. Compare `Get-FileHash <file> -Algorithm SHA256` with `SHA256SUMS.txt` from the release. If the hashes match and you trust the download, select **More info**, then **Run anyway** if SmartScreen shows **Windows protected your PC**.

   Allow network access when Windows prompts you. If the firewall still blocks pairing, open **Devices** in Slate and follow the prompts.

2. On Android, scan the QR code on **Devices** or download `Slate.apk` from the same release. Open the file and allow your browser to install apps when prompted.

   For USB installation, enable USB debugging on Android and install `adb` on your PC. Turn on **USB cable** under **Devices**, connect the cable, then select **Install Slate** under **Mods** > **USB cable**.

3. Open Slate on Android and select your PC. If it’s missing, enter the address shown under **Devices**. Select **Pair** on the PC only if the six-digit codes match.

To add another device, choose **Pair a device** under **Devices** or from the tray menu. The tray menu also has **Start with Windows** and **Forget**.

Check **Devices** on your PC for optional setup, such as weather and voice commands.

## Read more

[Widgets](docs/widgets.md) · [The window on your PC](docs/pc.md) · [Voice commands](docs/voice.md) · [Senses](docs/senses.md) · [Screen, battery and lock](docs/device.md) · [Your own mods](docs/mods.md)

[Security](docs/security.md) · [Work on Slate](docs/develop.md) · [Project page](https://project-graphite.com/slate)

## Credits

Slate builds on ideas and code from [PhoneBox](https://github.com/ersinkoc/phonebox) by Ersin KOÇ. See [NOTICE.md](NOTICE.md) for details. It also lists the other work Slate builds on. Weather by [Open-Meteo](https://open-meteo.com), under CC BY 4.0.

Slate is part of Project Graphite and is released under the [MIT licence](LICENSE).
