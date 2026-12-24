# Notices

## PhoneBox

Slate replaces [PhoneBox](https://github.com/ersinkoc/phonebox) by Ersin KOÇ and is built on its ideas. Most of Slate's features follow PhoneBox's, and these parts are adapted from its code:

- **Devices:** Razer, Corsair, Sonix and Bluetooth batteries, Corsair device names, MSI Afterburner's shared memory, login codes in notifications, battery care, pairing over wireless debugging, and the subnet check of Wake-on-LAN.
- **Agents:** where each coding agent keeps its sessions and how their state is read, plan limits, the approval hooks, llama-swap and Hermes.
- **People and work:** Discord, mail, Slack, Trello, Gitea, GitHub stars and workflows, and Steam friends.
- **Home:** Home Assistant and Assist, MQTT, and Klipper, Bambu Lab and OctoPrint printers.
- **Sound and media:** lyrics matching, spectrum bars, OBS sign-in, lowering music while you talk, sound profiles, radio, the sleep timer, Plex queues, Jellyfin, photo folders, camera streams and the microphone buffer.
- **Web:** stocks, stock forums, feeds, website checks, pushed values and exchange rates.
- **Time and control:** prayer times, the word clock, time gone, breathing, quotes, Pomodoro and focus history, the pet's moods, stacks, the rule engine, command values and jobs.
- **Look:** the tones, ideas for templates and appearance, and the translations.

```text
MIT License

Copyright (c) 2026 Ersin KOÇ

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Device protocols

- The Razer battery request was worked out by the [OpenRazer](https://github.com/openrazer/openrazer) project.
- The Logitech PRO X 2 LIGHTSPEED battery request was worked out by the [HeadsetControl](https://github.com/Sapd/HeadsetControl) project.

Slate contains no code from either.

The SteelSeries Arctis, HyperX, Corsair Void and Logitech Centurion battery requests follow what [HeadsetControl](https://github.com/Sapd/HeadsetControl) worked out, and the Sony controller report layout is the one the Linux `hid-playstation` driver documents. Slate contains none of their code.

## Protocols and formulas

Slate follows the published descriptions of these and contains none of their code, unless the line says so:

- obs-websocket 5, the Voicemeeter Remote API, the Plex, Jellyfin, Immich and Spotify Web APIs, ONVIF, and RFC 2617 sign-in for cameras.
- The Windows display scale request, as described by [windows-DPI-scaling-sample](https://github.com/lihas/windows-DPI-scaling-sample).
- The moon's phase, after Jean Meeus, *Astronomical Algorithms*.

## Sensor modules

`agent/assets/pawnio` holds `IntelMSR.bin` and `AMDFamily17.bin`, unchanged from release 0.2.12 of [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) by namazso, under LGPL-2.1-or-later (the text is in `COPYING` beside them; the source is in that repository). They run inside the [PawnIO](https://pawnio.eu) driver, which Slate does not include.

The meaning of the processor and AMD temperature registers was learned from [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) (MPL-2.0). Slate contains none of its code.

## Screen driver

`agent/assets/vdd` holds `MttVDD.inf`, `MttVDD.dll` and `MttVDD.cat`, unchanged from release 26.12.3 of [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) by MikeTheTech and its contributors, under the MIT licence (the text is in `LICENSE` beside them). `vdd_settings.xml` is adapted from the same release: Slate lists its own resolutions there. Slate installs the driver only when you ask for it.

## Speech

`agent/assets/speech` holds `transcribe.dll`, `ggml.dll`, `ggml-base.dll` and the `ggml-cpu` libraries, unchanged from release 0.6.0 of [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), under the MIT licence. They contain [ggml](https://github.com/ggml-org/ggml) (MIT), miniz (MIT) and Silero VAD (MIT); the texts are in `LICENSE` beside them. `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll` are Microsoft's Visual C++ runtime, which those libraries need, distributed under the terms of Visual Studio's redistributable files.

The speech model is Cohere Transcribe 2.0 nano by Cohere, under Apache-2.0, in the form [handy-computer](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf) publishes. Slate does not include it: it downloads the file once, when you ask for it.

## Services

Forecasts and place search come from [Open-Meteo](https://open-meteo.com), under CC BY 4.0. Lyrics come from [LRCLIB](https://lrclib.net), and radio stations from [Radio Browser](https://www.radio-browser.info).

## Libraries

- Agent: ring, rustls, serde, serde_json, ureq, windows and winresource.
- App: AndroidX, Jetpack Compose, Kotlin, kotlinx.coroutines and kotlinx.serialization.

Each keeps its own licence.
