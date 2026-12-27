# Senses

Open **Automations** > **Senses** on the PC or **Senses** on your device. Enable the mod, then choose individual automations. All start off and none uses the microphone.

## When you leave

Enable **When you leave** to pause music, switch off supported lights, lock the PC and turn off displays. When you return, Slate restores only what it paused or switched off. It never unlocks the PC.

- Choose a delay of 10 seconds, 30 seconds (default), 1 minute or 5 minutes.
- Deselect any actions you don’t want. All start selected.
- **Try it now** tests camera detection and previews the actions without running them.

When **Leaving in 5** appears, select **Stay**, touch the device or use the keyboard or mouse to cancel.

Slate waits for inactivity on both devices and checks the front camera for an empty seat. Sitting still doesn’t count as leaving. Detection pauses during calls, full-screen video or when the camera can’t tell.

Touch the device or use the PC to restore your settings immediately. Camera detection resumes after 20 seconds and looks for about four seconds of movement.

Keep Slate visible. With the 10-second delay, the camera stays on. For longer delays, it starts after 4 seconds, 10 seconds or 1 minute of PC inactivity respectively, and may run for a minute at startup.

## Ready automations

Older individual actions for music, lights, locking and displays stay listed until you disable them.

- **Customise an automation** on the PC or tap the button beside it on Android to change timing, triggers and return actions.
- **Try** runs the action immediately.
- **Look without doing anything** previews sensor readings for five minutes without running actions.
- **How easily a sensor reacts** sets sensitivity from 1 to 5 for each sensor.
- Allow camera access on Android’s Senses page. During normal use, sensors run only for active features or previews. **You are at the desk** uses the camera after 12 seconds of inactivity while Slate is visible. Using either device stops it.

Look directly at the device to wake a dimmed page or clock. The screen must still be on. It stays lit for 15 seconds to two minutes after you look away. Slate ignores knocks while you hold, touch or type on the device.

Senses detects faces and movement on the device and sends the PC the results. It sends images only for scans, time-lapses or an enabled automation that detects device movement while the PC is locked.

The PC saves photos in **Pictures, Slate** and discards scans after reading them. It stores desk time in `desk.json` and your last detected presence in `seen.txt`.

Use **Scan** in Senses to copy text to the clipboard or a note, find a receipt total or search the web for a book or film title. Text recognition uses the rear camera and requires English or Arabic support in Windows. You can also record a time-lapse.

Sensor recording is off by default. To enable it for development, close Slate and add `"record": true` to `senses` in `config.json`. While Slate is visible, all sensors and the front camera run continuously.

The PC keeps readings locally in `sensed`. It saves a 16 × 12 grid of brightness values each second, without images or audio. At 2 GB, Slate deletes the oldest days first. Use the switch or **Delete** on the Senses page to stop recording or clear the data.

- `<day>-<device>.jsonl.gz` records time, detections, motion, light, magnetic readings, camera brightness and movement and face counts each second. Around jolts it includes accelerometer (`forces`, 1/500 m/s²) and gyroscope (`turns`, 1/1000 rad/s) samples as four 16-bit values (milliseconds, x, y, z).
- `<day>-pc.jsonl` records changes to activity, presence, automations, lock state, playback, volume, full-screen mode and gaming. It excludes song, window and game names.

Use **A device senses something** or **You are at the desk** as a rule condition.

**Object recognition** requires [Understanding](https://github.com/Project-Graphite/modules/tree/main/understanding) on Android. Choose **A device is in some state** and enter `sees cup`, `sees cat`, `sees person` or `sees people` for more than one person. Recognition runs only when a rule needs it.

Use **Teach the camera what you do** in Senses to add activities with ten pictures each. Say “what do you see” to check the result. Images stay on the device and aren’t saved.
