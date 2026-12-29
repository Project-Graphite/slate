# The screen, battery and lock

## Lock the device

Enable **Lock to Slate** under **Device** to make Slate the Home app and block Recents and notifications. If you set a PIN, you’ll need it to unlock Slate. An offline unlock lasts only until the PC reconnects.

Allow both Android prompts to set Slate as Home and pin it. Unlocking restores your previous Home app.

By default, Android app pinning lets you briefly unpin Slate by holding Back and Recents. Enable **Ask for PIN before unpinning** under **Security, Pin app** to lock the device when you do this.

To disable unpinning entirely, give Slate control of the current Android user profile using the steps below.

1. On the device, remove every account under **Settings, Accounts and backup**. Android allows the next step only on a profile without accounts.
2. On the PC, with USB debugging on:

   ```powershell
   adb shell dpm set-profile-owner --user current com.projectgraphite.slate/.Keeper
   ```

3. Add the accounts back.

Profile management applies only to the current user. End it under **Lock to Slate** before uninstalling Slate.

## Battery and speed

On battery, Slate requests updates less often and turns off live meters. The visible page and open control centre request the data they need. The small dock and game page also check for games and other activity when enabled.

Tap the moon to show the always-on display. Touch the screen to return. A swipe on the clock also moves the page under it. On a dimmed page, the first touch already works. Under **Screen and idle**, choose the clock or a dimmed page and adjust the delay and brightness. Touch the music, weather, next event, batteries or clock in the preview to show or hide them.

**Screen off** turns the display off automatically after 5 to 60 minutes of inactivity. PC activity, an active extra screen, a time-lapse or the couch remote during a film can keep it awake. Timers and alarms can wake it.

Android asks for permission to lock the screen. Revoke that permission in Android settings before uninstalling Slate.

Choose **Behind the clock** for a photo or rotating folder, **Album wall** for cover art or **Moving sound bars** for audio levels. **On the picture** controls whether the clock appears. On battery, the album wall stays still and the bars are hidden.

On OLED screens, bright images use more battery and static images can cause burn-in even with slight movement. Lower **Brightness** and rotate pictures to reduce the risk.

The **night clock** shows the time in dim red. Drag the ends of the bar to set a schedule, or enable it when the room is dark or the PC is unavailable. All three options start off. Slate may also offer to start automatically when the device starts.

Time zone, clock format, first day of the week, country and units follow your PC. Change them under **Device** in **Weather units** and **Clock**.

For error details, check `slate.log` in the settings folder.
