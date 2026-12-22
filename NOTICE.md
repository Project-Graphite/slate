# Notices

## PhoneBox

The idea of the panel, the way Slate reads Razer and Bluetooth batteries, the way it talks to Discord, and the way it reads the Steam library and several PC integrations are adapted from [PhoneBox](https://github.com/ersinkoc/phonebox).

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

Lyrics matching follows PhoneBox's `LyricsService`.

## Device protocols

- The Razer battery request was worked out by the [OpenRazer](https://github.com/openrazer/openrazer) project.
- The Logitech PRO X 2 LIGHTSPEED battery request was worked out by the [HeadsetControl](https://github.com/Sapd/HeadsetControl) project.

Slate contains no code from either.

## Services

Forecasts and place search come from [Open-Meteo](https://open-meteo.com), under CC BY 4.0. Lyrics come from [LRCLIB](https://lrclib.net).

## Libraries

- Agent: ring, rustls, serde, serde_json, ureq, windows and winresource.
- Tablet: AndroidX, Jetpack Compose, Kotlin, kotlinx.coroutines and kotlinx.serialization.

Each keeps its own licence.
