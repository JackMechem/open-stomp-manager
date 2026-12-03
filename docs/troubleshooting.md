# Troubleshooting

Fixes for common problems with Open Stomp Manager: finding the pedal, Bluetooth, editing, and starting the app on each system.

## Quick fixes

| Symptom | Try |
|---|---|
| *Searching for pedal…* forever | See [Pedal not found](#pedal-not-found) |
| Connected, but nothing can be edited | **Listen only** is on, or the status says *Listening (no output)*. On Windows, quit the official app |
| *No reply from pedal to …* in the log | A read timed out (after 1 s). Usually harmless; **⟳** reads everything again |
| The header says *Waiting for the pedal…* after syncing | The pedal had unsaved edits when the app connected; change preset once |
| Global EQ looks wrong | It was changed on the pedal itself, which isn't reported over USB; press **⟳** |
| Bluetooth connects, then loops on *Bluetooth connection lost* (Linux) | See [Bluetooth on Linux](#bluetooth-on-linux) |
| An import says *Converted, but the pedal isn't connected: nothing was uploaded.* | The pedal disconnected during the conversion; reconnect and import again |
| An export says models *went in by name only* | Connect with **Listen only** off and export again (see [Backup and restore](/manager/backup#export)) |

## Pedal not found

1. Check the USB cable and that the pedal is on.
2. Pick the port by hand in the top bar's port list (**JME STOMPBOX**).
3. **Windows:** quit the official Stomp Manager. Only one program can use the pedal's MIDI port at a time.
4. **Linux:** run `amidi -l`. It should list **JME STOMPBOX**. If it doesn't, the system can't see the pedal; try another cable or USB port.
5. **Bluetooth:** check the pedal's **Wireless** setting is on, and that the app may use Bluetooth (macOS: **System Settings → Privacy & Security → Bluetooth**).

::: info Linux permissions
On most desktop distributions your user can use MIDI devices without setup. If `amidi -l` needs `sudo` to list the pedal, add yourself to the `audio` group (`sudo usermod -aG audio $USER`) and log in again.
:::

## Bluetooth on Linux

On some distributions (for example Ubuntu and Kubuntu 26.04 with BlueZ 5.85) the app connects to **JME STOMPBOX (Bluetooth)**, gets no reply, and loops:

```text
-- Connecting to JME STOMPBOX (Bluetooth) …
-- Connected to JME STOMPBOX (Bluetooth)
-- No reply from pedal to F0 00 21 7A 00 F7 …
-- No reply from pedal to F0 00 21 7A 60 F7 …
-- Bluetooth connection lost
```

**Cause:** BlueZ's own MIDI plugin claims the pedal's BLE-MIDI service as soon as it connects. BlueZ then lets other apps read it but refuses every write (`org.bluez.Error.NotAuthorized`), so the app's first message never reaches the pedal.

**Fix:** start `bluetoothd` without its MIDI plugin.

1. Find the current command line:

   ```sh
   systemctl cat bluetooth | grep ExecStart
   ```

2. Open a systemd override:

   ```sh
   sudo systemctl edit bluetooth
   ```

3. Put this in it. Use the `bluetoothd` path and any flags from step 1, and add `--noplugin=midi`:

   ```ini
   [Service]
   ExecStart=
   ExecStart=/usr/libexec/bluetooth/bluetoothd --noplugin=midi
   ```

   The empty `ExecStart=` line is needed: it clears the original before setting the new one.

4. Restart Bluetooth:

   ```sh
   sudo systemctl restart bluetooth
   ```

The app then connects over Bluetooth and syncs normally. The only thing you lose is BlueZ's own ALSA MIDI port for Bluetooth MIDI devices.

::: warning Not recommended: ExportClaimedServices
Setting `ExportClaimedServices = read-write` under `[GATT]` in `/etc/bluetooth/main.conf` would also let writes through, but it is untested. With the plugin still active, BlueZ adds its own ALSA port for the pedal, and the app would probably switch to that port and drop the Bluetooth link.
:::

::: details More detail
- The pedal shows up as two devices in the system's Bluetooth settings: a Classic audio device (headset icon) and an LE device with the BLE-MIDI service. The app uses the LE one, which is correct.
- With older BlueZ versions, which don't show claimed services to other apps at all, the same setup would probably fail as "the pedal has no BLE-MIDI characteristic" instead.
- The full investigation, with a `btmon` capture, is in [issue #15](https://github.com/JackMechem/open-stomp-manager/issues/15).
:::

## Other Bluetooth problems

- **The sync takes about 20 seconds.** That's normal over Bluetooth; every reply takes about 0.1 s.
- **An import says done, but the slot hasn't changed yet.** Over Bluetooth the upload takes about 10 seconds after the dialog says done. Leave the pedal connected.
- **The app moved to USB.** It always prefers USB when the cable is plugged in.
- **macOS:** if you refused Bluetooth permission, allow it in **System Settings → Privacy & Security → Bluetooth**.

## Starting the app

| System | Problem | Fix |
|---|---|---|
| Linux | The window stays blank or flickers | Usually NVIDIA with Wayland: start the app with `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
| macOS | *Unidentified developer*, or the app won't open | **System Settings → Privacy & Security → Open Anyway** (or right-click → **Open** on macOS 14 and older). See [Install](/manager/install#macos) |
| macOS | *The app is damaged* | `xattr -dr com.apple.quarantine "/Applications/Open Stomp Manager.app"`, then open it again |
| Windows | *Windows protected your PC* | Click **More info**, then **Run anyway** |
| Windows | The portable app doesn't start | It needs Microsoft's WebView2 runtime; the `-setup.exe` installs it |

## Still stuck?

[Open an issue](https://github.com/JackMechem/open-stomp-manager/issues) with your app version, system, pedal firmware and connection. Paste the [activity log](/manager/activity-log) (its Copy button copies it as text).
