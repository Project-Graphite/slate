# Work on Slate

## Build from source

You need [Rust](https://rustup.rs) and the Android SDK.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
cd android; .\gradlew.bat assembleDebug
adb install app\build\outputs\apk\debug\app-debug.apk
```

The first command builds, installs and starts Slate for your Windows account. Run `scripts\mods.ps1 -Install` to build and stage the mods in `mods/`. Restart Slate to load them. The Assistant build downloads its models and llama.cpp from the sources in `mods/assistant/files.txt`.

For a local release build without your own signing key, use `-PdebugKey` to sign with this PC’s debug key.

```powershell
.\gradlew.bat assembleRelease -PdebugKey
adb install -r app\build\outputs\apk\release\app-release.apk
```

Installing over a build signed with the same key keeps your pairing. If the keys differ, uninstall the current app first, then install the other build and pair again.

## Development

```powershell
cd agent; cargo test
cd mods; cargo test
cd android; .\gradlew.bat testDebugUnitTest
```

A `v<version>` tag matching `version` in `agent/Cargo.toml` publishes the installer, `Slate.exe`, `Slate.apk`, mods, `mods.json` and checksums. Windows updates use `Slate.exe`.

Publishing requires the Actions secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD` to sign the Android app. For local builds, `scripts/setup.ps1` uses [Inno Setup](https://jrsoftware.org/isinfo.php) and the same variables. Use `ANDROID_KEYSTORE_PATH` for a keystore file.

`Slate.exe --bind 127.0.0.1` limits access to this PC and its Android emulator. Set `SLATE_HOME` to change the settings folder.

The agent uses TCP port 47830 for JSON lines and UDP port 47831 for discovery.
