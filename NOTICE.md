# Notices

## PhoneBox

Slate replaces [PhoneBox](https://github.com/ersinkoc/phonebox) by Ersin KOÇ and is built on its ideas. Most of Slate's features follow PhoneBox's, and these parts are adapted from its code:

- **Devices:** Razer, Corsair, Sonix and Bluetooth batteries, Corsair device names, MSI Afterburner's shared memory, pairing over wireless debugging, and the subnet check of Wake-on-LAN.
- **People:** Discord and Steam friends.
- **Sound and media:** lyrics matching, spectrum bars, OBS sign-in, lowering music while you talk, sound profiles, the sleep timer and photo folders.
- **Time and control:** prayer times, the word clock, time gone, Pomodoro, the pet's moods, stacks and the rule engine.
- **Look:** the tones, and ideas for templates and appearance.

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

- obs-websocket 5, and the Immich and Spotify Web APIs.
- The Windows display scale request, as described by [windows-DPI-scaling-sample](https://github.com/lihas/windows-DPI-scaling-sample).
- The moon's phase, after Jean Meeus, *Astronomical Algorithms*.
- How loud a sound is, after ITU-R BS.1770, with the filter design of [libebur128](https://github.com/jiixyj/libebur128) (MIT). Slate contains none of its code.

## Sensor modules

`agent/assets/pawnio` holds `IntelMSR.bin` and `AMDFamily17.bin`, unchanged from release 0.2.12 of [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) by namazso, under LGPL-2.1-or-later (the text is in `COPYING` beside them; the source is in that repository). They run inside the [PawnIO](https://pawnio.eu) driver, which Slate does not include.

The meaning of the processor and AMD temperature registers was learned from [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) (MPL-2.0). Slate contains none of its code.

## Screen driver

`agent/assets/vdd` holds `MttVDD.inf`, `MttVDD.dll` and `MttVDD.cat`, unchanged from release 26.12.3 of [Virtual Display Driver](https://github.com/VirtualDrivers/Virtual-Display-Driver) by MikeTheTech and its contributors, under the MIT licence (the text is in `LICENSE` beside them). `vdd_settings.xml` is adapted from the same release: Slate lists its own resolutions there. Slate installs the driver only when you ask for it.

## Speech

`agent/assets/speech` holds `transcribe.dll`, `ggml.dll`, `ggml-base.dll` and the `ggml-cpu` libraries, unchanged from release 0.6.0 of [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), under the MIT licence. They contain [ggml](https://github.com/ggml-org/ggml) (MIT), miniz (MIT) and Silero VAD (MIT); the texts are in `LICENSE` beside them. `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll` are Microsoft's Visual C++ runtime, which those libraries need, distributed under the terms of Visual Studio's redistributable files.

The speech model is Cohere Transcribe 2.0 nano by Cohere, under Apache-2.0, in the form [handy-computer](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf) publishes. Slate does not include it: it downloads the file once, when you ask for it.

`agent/src/collect/voice/everyday.txt`, the everyday words that voice typing leaves alone, was counted from five books in the public domain that [Project Gutenberg](https://www.gutenberg.org) publishes: *Alice's Adventures in Wonderland*, *Pride and Prejudice*, *The Adventures of Sherlock Holmes*, *The Adventures of Tom Sawyer* and *Dracula*. Modern words were added by hand.

## Services

Forecasts and place search come from [Open-Meteo](https://open-meteo.com), under CC BY 4.0. Lyrics come from [LRCLIB](https://lrclib.net).

## Libraries

- Agent: ring, rustls, serde, serde_json, ureq, windows and winresource.
- App: AndroidX, Jetpack Compose, Kotlin, kotlinx.coroutines and kotlinx.serialization.

Each keeps its own licence. Their texts are in `LICENCES.txt` beside the installed `Slate.exe`, collected by `scripts/licences.ps1`.
