# Troubleshooting

Fixes for problems with Open Stomp Manager, and what each message it can show means. Messages are quoted in *italics*; `…` stands for a name, number or system error the message fills in.

- [Quick fixes](#quick-fixes)
- SORAN's firmware: [Pedal not found](#pedal-not-found), [Bluetooth on Linux](#bluetooth-on-linux), [Other Bluetooth problems](#other-bluetooth-problems), [Editing and presets](#editing-and-presets), [Imports and exports](#stock-imports-and-exports)
- Open Stomp firmware: [Connecting](#open-stomp-not-found), [USB access on Linux](#usb-access-on-linux), [Messages on the Open Stomp pages](#open-stomp-messages), [Installing firmware](#installing-firmware)
- Everywhere: [Updates](#updates), [Themes](#themes), [Starting the app](#starting-the-app)

## Quick fixes

| Symptom | Try |
|---|---|
| **No Pedal** in the top bar for good | See [Pedal not found](#pedal-not-found) |
| Connected, but nothing can be edited | **Listen Only** is on (**App Settings > Advanced**), or the app can't send to the pedal: the status says **Listen Only** either way. On Windows, quit the official app |
| A dialog says *If it is connected, turn off Listen Only in Settings* | Connect the pedal, and turn off **App Settings > Advanced > Listen Only** |
| *No reply from pedal to …* in the activity log | A read timed out (after 1 s). Usually harmless; **App Settings > Pedal > Read the Pedal Again** reads everything again |
| The middle says **Waiting for the Pedal** after reading | The pedal had unsaved edits when the app connected; change preset once on the pedal |
| Global EQ looks wrong | It was changed on the pedal itself, which isn't reported over USB; **App Settings > Pedal > Read the Pedal Again** |
| The app doesn't reconnect after a replay | A replay stops auto-connect: pick the pedal in **App Settings > Pedal > Port** |
| Bluetooth connects, then loops on *Bluetooth connection lost* (Linux) | See [Bluetooth on Linux](#bluetooth-on-linux) |
| An import says *Converted, but the pedal isn't connected: nothing was uploaded.* | The pedal disconnected during the conversion; reconnect and import again |
| An export says models *went in by name only* | Connect with **Listen Only** off and export again (see [Backup and restore](/manager/backup#export)) |
| The Open Stomp pages show nothing but *Waiting for the pedal's status…* | The pedal is connecting; if it stays, unplug it and plug it in again |
| A red box: *Done. Switch the pedal off and on now…* | A data restore finished: switch the pedal off and on before anything else |
| An Open Stomp button is greyed out | Hover it: it says why (*Needs the USB cable*, *Needs Open Stomp build 66 or later*, …) |

## Pedal not found

1. Check the USB cable and that the pedal is on. Some USB cables only charge: try another.
2. Pick the port by hand in **App Settings > Pedal > Port** (**JME STOMPBOX**). If you picked **Not connected** earlier, auto-connect is off until you pick a port.
3. **Windows:** quit the official Stomp Manager. Only one program can use the pedal's MIDI port at a time.
4. **Linux:** run `amidi -l`. It should list **JME STOMPBOX**. If it doesn't, the system can't see the pedal; try another cable or USB port.
5. **Bluetooth:** check the pedal's **Wireless** setting is on, and that the app may use Bluetooth (macOS: **System Settings → Privacy & Security → Bluetooth**).
6. **Windows, after installing Open Stomp firmware (or going back):** if the pedal isn't found, Windows may still be using what it remembered about the pedal from the other firmware. Open **Device Manager**, right-click the pedal (**JME STOMPBOX** or **Open Stomp**), choose **Uninstall device**, then unplug the pedal and plug it back in.

The activity log (Ctrl+L) says what the app tried:

| Log line | Meaning |
|---|---|
| *Connecting to … ,* then *Connected to …* | Fine |
| *Could not connect: …* | The port couldn't be opened; on Windows, another program has it |
| *No MIDI output to the pedal: listening only* | The app can hear the pedal but not send to it; on Windows, another program has the output |
| *MIDI is unavailable on this system (could not create a MIDI client)* | Linux: ALSA MIDI isn't available (the `snd-seq` kernel module); macOS / Windows: restart the computer |
| *Bluetooth is unavailable: …* | No Bluetooth adapter, Bluetooth off, or no permission. USB still works |
| *Not sent: listen-only mode, or no MIDI output to the pedal* | An edit was dropped; see the quick fixes |
| *Send failed: …* | The pedal went away while the app sent to it; reconnect |

::: info Linux permissions
On most desktop distributions your user can use MIDI devices without setup. If `amidi -l` needs `sudo` to list the pedal, add yourself to the `audio` group (`sudo usermod -aG audio $USER`) and log in again.
:::

## Bluetooth on Linux

Many distributions (Ubuntu and Kubuntu 26.04, NixOS and others) build BlueZ with its own MIDI plugin. The plugin claims the pedal's Bluetooth MIDI connection as soon as it comes up, and BlueZ then refuses messages from other apps (`org.bluez.Error.NotAuthorized`).

**Since 0.10.1 the app handles this itself.** It sends through the MIDI port the plugin makes for the pedal, so Bluetooth works with no system changes. The activity log shows:

```text
-- Connected to JME STOMPBOX (Bluetooth)
-- BlueZ's MIDI plugin has claimed the pedal: sending through its MIDI port instead
```

Up to 0.10.0 the app instead connected, got no reply, and looped:

```text
-- Connected to JME STOMPBOX (Bluetooth)
-- No reply from pedal to F0 00 21 7A 00 F7 …
-- No reply from pedal to F0 00 21 7A 60 F7 …
-- Bluetooth connection lost
```

Update the app to fix that.

### If the log says the plugin's port wasn't found

The app then stops reconnecting. Start `bluetoothd` without its MIDI plugin:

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

5. In the app, pick **JME STOMPBOX (Bluetooth)** again in **App Settings > Pedal > Port**: after this error it waits for you instead of reconnecting.

The only thing you lose is BlueZ's own ALSA MIDI port for Bluetooth MIDI devices.

::: details More detail
- The pedal shows up as two devices in the system's Bluetooth settings: a Classic audio device (headset icon) and an LE device with the BLE-MIDI service. The app uses the LE one, which is correct.
- While the app is connected, the plugin's port appears in MIDI port lists as **JME STOMPBOX Bluetooth**. It belongs to the Bluetooth connection, so the app doesn't treat it as USB.
- The app keeps receiving the pedal's messages through its own Bluetooth connection; only what it sends goes through the plugin.
- The full investigation, with a `btmon` capture, is in [issue #15](https://github.com/JackMechem/open-stomp-manager/issues/15).
:::

## Other Bluetooth problems

- **The sync takes about 20 seconds.** That's normal over Bluetooth; every reply takes about 0.1 s.
- **An import says done, but the slot hasn't changed yet.** Over Bluetooth the upload takes about 10 seconds after the dialog says done. Leave the pedal connected.
- **The app moved to USB.** It always prefers USB when the cable is plugged in.
- **macOS:** if you refused Bluetooth permission, allow it in **System Settings → Privacy & Security → Bluetooth**.
- *Bluetooth connection lost: …* in the log: the pedal went out of range or was switched off. The app reconnects when it comes back.
- *Bluetooth: a connection to "…" was already pending: cancelling it and trying again*: harmless.

## Editing and presets

With SORAN's firmware on the pedal.

| Message or symptom | What to do |
|---|---|
| Blocks, knobs and **Save** are greyed out | Connect, turn off **Listen Only**, and wait for **Waiting for the Pedal** to go (change preset on the pedal once). Nothing can be edited during a replay |
| **Save** is greyed out though connected | It only works when there are unsaved changes; use **Save As…** to save anyway |
| *Connect to the pedal to save. If it is connected, turn off Listen Only in Settings.* | As it says |
| *Only ASCII characters can be stored; others become "?".* | Use plain letters, digits and punctuation in names |
| *Not now: the pedal's firmware is being backed up.* (log) | The Install page is reading the pedal; wait until it is done |
| *Connect to the pedal (with Listen only off) to move presets.* | As it says |
| *Wait until the pedal has been read.* | The app hasn't read every preset yet; wait for the top bar to say **Connected** |
| **Move To…** is greyed out | Connect with Listen Only off, wait until the pedal has been read, and wait for any import or move to finish |
| Presets can't be dragged | Clear the search first: a filtered list can't be reordered |
| A move says the pedal confirmed fewer writes than were sent | Check the presets that moved; **Read the Pedal Again** shows what the pedal holds |

## Stock imports and exports

NAM and IR imports into the user slots ([NAM models and IRs](/manager/nam-and-irs)), and `.ospreset` files ([Backup and restore](/manager/backup)).

### NAM and IR imports

| Message | What to do |
|---|---|
| *Couldn't convert the model: …* or *Couldn't convert the IR: …* | The file can't be read as a NAM model or a WAV. Check the file plays in a NAM plugin, or re-export the WAV |
| *Converted, but the pedal isn't connected: nothing was uploaded.* | Reconnect and import again |
| *Upload failed: …* | The pedal went away during the upload; reconnect and import again |
| *Import cancelled; the slot was not changed.* | You pressed **Cancel Import** |
| *Couldn't keep a copy of USER AMP 03 for backups: …* | The import worked, but the app couldn't save the original file in its data folder (disk full, no permission). Backups then hold the converted model only |
| *Rename failed: …* | The pedal didn't take the new name; reconnect and try again |
| **Import** is greyed out | Choose a file, and connect with Listen Only off |

### Exports

| Message | What to do |
|---|---|
| *Connect to the pedal and wait until it has been read.* | As it says; the dialog needs every preset and slot name |
| *… went in by name only: …* | Export again connected, with Listen Only off |
| *The pedal stopped answering while its models were being read (3 of 20 replies). Nothing was saved.* | Reconnect (USB if you can) and export again |
| *The pedal hasn't been read yet; wait for "Reading the pedal…" to finish.* | Wait, then export again |
| *Wait for the current import, export or backup to finish.* | As it says |

### Imports

| Message | What to do |
|---|---|
| *This isn't an Open Stomp preset file.* | The file isn't an `.ospreset` made by this app for SORAN's firmware. Files exported from the Open Stomp firmware's pages are a different kind: import them with a pedal on Open Stomp ([Sound and presets](/manager/open-stomp-sound#export-and-import)) |
| *This file was made by a newer Open Stomp Manager; update the app to open it.* | [Update the app](/manager/updates) |
| *The preset file is damaged (preset "…").* | The file was changed or cut short; use another copy |
| *The file changed since it was opened; open it again.* | Choose the file again |
| *Two models can't both go into User Amp 03.* | Pick different slots for the two models |
| *The file has no copy of "…", so it can't go into …* | The model went into the file by name only; choose **Don't import** for it, or put a model of that name on the pedal first |
| *Two presets can't both go into P05.* | Choose different numbers |
| *The file has no system settings.* | Untick **Also restore the system settings**; only whole-pedal backups have them |
| *N presets use a model that won't be imported, and will play whatever is in that slot.* | A warning: pick a slot for the model, or accept it |
| *Couldn't convert "…": …. Nothing was written to the pedal.* | That model's original file can't be converted; choose **Don't import** for it |
| *The pedal disconnected before the import could be written; nothing was changed.* | Reconnect and import again |
| *Import cancelled; nothing was written to the pedal.* | You pressed **Cancel Import** during the conversion |
| *… Couldn't upload: ….* | Those models didn't reach the pedal; import again, choosing just them |
| *… The pedal confirmed only N of M writes; check the presets.* | Some writes may not have arrived; check the presets, and import again if needed |

## Open Stomp not found

With the Open Stomp firmware on the pedal, the top bar shows the pedal's model and **Open Stomp** with the firmware version. If it doesn't:

1. Check the cable and that the pedal is on (and not in update mode: start it normally).
2. **Linux:** if a box says *This computer doesn't let the Manager use the pedal's USB connection*, see [USB access on Linux](#usb-access-on-linux).
3. **Windows:** see step 6 of [Pedal not found](#pedal-not-found).
4. **Bluetooth:** with **Connect Over** on **Auto** (**App Settings > Pedal**), the Manager looks for **Open Stomp** over Bluetooth only when no pedal is on USB; on **Bluetooth** it uses Bluetooth even with the cable plugged in. Check **Pedal Settings > Bluetooth > Bluetooth** is on.
5. **A box says *Another program has the pedal open*:** probably another Open Stomp Manager window. Close it, and this one connects to the pedal by itself.

| Message | What to do |
|---|---|
| *Found the pedal at … but couldn't open it: …* | Another program has the port, or (Linux) the Manager has no permission. Close other programs that use serial ports; on Linux set up USB access |
| *The pedal disconnected.* | Plug it in again; the Manager reconnects by itself |
| *The pedal isn't connected with the custom firmware.* | The pedal went away, or runs SORAN's firmware |
| *No pedal with the Open Stomp firmware is connected.* | Connect it, then try again |
| *Couldn't read the slots: …* or *Couldn't read the presets: …* | Click the refresh button in the top bar (**Read the Pedal Again**); unplug and plug in if it persists |

## USB access on Linux

On Linux, the Manager needs a udev rule to open the pedal's USB port with the Open Stomp firmware, and the pedal in update mode. The `.deb` and `.rpm` packages install it. Otherwise (the AppImage, a build from source, NixOS), a box offers it: on the Open Stomp pages (*This computer doesn't let the Manager use the pedal's USB connection*) or in step 3 of the Install page (*No permission to open the pedal's update-mode device.*).

- **Most distributions:** click **Set up USB access**. The system asks for your password (through `pkexec`), and the box says *USB access is set up. Unplug the pedal and plug it in again.*
- **No `pkexec`:** the box shows the rule. Save it as `/etc/udev/rules.d/70-open-stomp.rules` (as root), run `sudo udevadm control --reload-rules`, then unplug the pedal and plug it in again. **Copy** copies the lines.
- **NixOS:** the box shows lines for your configuration (`services.udev.packages = [ … ]`). Add them, run `sudo nixos-rebuild switch`, then unplug the pedal and plug it in again.
- **Rules installed, still refused:** the box says so. Unplug the pedal and plug it in again; if that doesn't help, log out and back in, or restart the computer.

| Message | What to do |
|---|---|
| *USB access was not set up: the password wasn't given.* | Click again and give your password |
| *Couldn't run pkexec: …* | Set the rule up by hand, as above |
| *Setting up USB access failed: …* | Set the rule up by hand, as above |

The firmware's [Install](/firmware/install#usb-access-on-linux) page has the rules file and a note on ModemManager.

## Open Stomp messages

Results and errors show in the bar at the top of the Open Stomp page; close one with its **×**.

### Anything

| Message | What to do |
|---|---|
| *… needs the USB cable: it isn't possible over Bluetooth.* | Connect the USB cable |
| *… needs Open Stomp build 66 or later; this pedal runs …. Install a newer build first.* | [Update the firmware](/manager/install-firmware#updating-open-stomp) |
| *A change didn't go through: …* | Try again; click the refresh button in the top bar to see what the pedal holds |
| *The pedal didn't take it: …* (buttons, MIDI CCs) | The firmware refused the change; check the firmware version |
| *Not sent: "…" isn't a parameter and a number.* | A console line was wrong; see `help` |

### Presets

| Message | What to do |
|---|---|
| *Couldn't save preset 5: the pedal's flash isn't available* | Switch the pedal off and on; if a data restore just ran, that is required anyway |
| *Couldn't save preset 5: scenes 2–4 differ from scene 1 in more values than a preset can hold…* | Make scenes 2–4 differ less from scene 1, then save again. The preset is unchanged |
| *A preset needs a name.* | Type a name when renaming |
| *Couldn't load preset 5: …*, *Couldn't rename …*, *Couldn't delete …* | Try again; click the refresh button in the top bar |
| *The pedal has no presets to export.* / *Preset 5 is empty.* | Nothing to export there |
| *Preset 5 "…" has a value … that isn't a number; it can't be exported.* | Save the preset again on the pedal, then export |
| *Its NAM model is the last USB upload; not included.* | The preset uses a **Try a File** model: import the file into a slot, pick it, save, then export |
| *Its NAM model slot 12 is empty; not included.* | The preset points at an empty slot |
| *That file can't be imported: not a preset export (not a zip…)* | The file isn't an Open Stomp export. An `.ospreset` from SORAN's firmware's pages is a different kind and can't be imported here |
| *That file can't be imported: format 2 (this Manager reads format 1)* | [Update the Manager](/manager/updates) |
| *There's no empty NAM model slot for "…". Delete a NAM model from the pedal first.* | Empty a slot on **Models & IRs** |
| *The pedal has 3 empty preset numbers; the file holds 8 presets…* | Delete presets, or choose **At the numbers they had** |
| *This import replaces presets on the pedal; confirm that first.* | Tick **Replace them.** |
| *Importing stopped: …. No preset was written.* | A model couldn't be saved; nothing changed. Try again |
| *Importing stopped at "…": …* / *The pedal refused preset 5 "…": …* | Presets before it were imported; check the list and try again |

### Models, IRs and packs

| Message | What to do |
|---|---|
| *….nam: unsupported architecture … (needs an A2 model)* | Only NAM A2 models work: see [Which files work](/firmware/amp-models-and-irs#which-files-work) |
| *….nam: … not supported* (layers, activations, head) | The model's layout isn't one the pedal plays; use an A2 model |
| *….wav: the IR is silent* | The WAV holds nothing but silence |
| *the pedal refused …: …* / *saving to slot 12 failed: …* | Try again; empty the slot first if it keeps failing |
| *No .nam or .wav files there.* | The pack or folder holds no model or IR |
| *…, 3 didn't fit (the pedal's storage is full: …)* | Firmware build 195 or later: delete models, IRs, effects or shells you don't use, then import the pack again |
| *…, 3 didn't fit (every slot of their kind is used)* | Empty some slots, then import the pack again: files already on the pedal are skipped |
| *…, 1 failed (…)* | That file couldn't be converted or saved; the reason follows |

### Fitted filters

| Message | What to do |
|---|---|
| *Making fitted filters needs the USB cable…* / *…needs Open Stomp build 73 or later…* | Connect the cable, or update the firmware |
| *Every saved model already has a fitted filter.* | Nothing to do |
| *NAM slot 12 is empty.* | Import a model first |
| *Couldn't make a fitted filter for "…" (slot 12): …* | The reason follows: *it is too large for the pedal*, *the pedal doesn't play models with … channels*, *the model plays nothing usable on the training signal*, *the fit went wrong*. That model keeps playing on the Native engine |
| *Stopped: no fitted filter was made.* | You pressed **Stop** |

### Modules

| Message | What to do |
|---|---|
| *….osfx: not an Open Stomp effect module (.osfx).* / *the file is cut short* | The file is damaged or isn't a module |
| *This file can't be installed: it's in module format …, newer than this firmware's…* | Update the firmware |
| *This file can't be installed: … more than a place in the pedal's store holds* | The module is too large for the pedal |
| *This file can't be installed: the pedal's module store is full: delete a module first* | Delete a module you don't use |
| *… there isn't enough room on the pedal…* / *the pedal's storage (for effects and shells) is full* | Delete an effect or a shell you don't use; with firmware build 195 or later also a model or an IR: they all share the storage. An update needs room for the new version before the old one goes |
| *This pedal's firmware can't install effect modules: that needs build 77 or later.* | Update the firmware |
| *The pedal didn't install …: …* / *The pedal didn't delete …: …* | The firmware refused it; the reason follows |

### Shells

| Message | What to do |
|---|---|
| *….osshell: not an Open Stomp shell (.osshell).* / *the file is damaged* / *It's damaged or cut short* | Download the file again |
| *it was made for newer firmware* | Update the firmware |
| *it was made for older firmware* | Get a newer version of the shell from its author |
| *it wasn't made for this pedal* | Get a version made for your pedal |
| *the pedal's shell store is full* | Remove a shell you don't use |
| *there isn't enough room on the pedal…* | Remove a shell or an installed effect you don't use: they share the pedal's storage |
| *Installing a shell needs the USB cable.* | Connect the cable; installing doesn't work over Bluetooth |
| *The connection was lost while installing …* | Connect again. If the shell isn't in the list, install it again |
| *… stopped: it failed.* | Press **Use Again**. If it stops again, tell the shell's author |
| *The pedal can't use …: it didn't start.* | Try again, or use another shell |

### Pedal data

| Message | What to do |
|---|---|
| *Data backup cancelled; nothing was saved.* | You pressed **Stop** |
| *Reading the pedal's data failed at …. Nothing was saved.* | Reconnect and back up again |
| *What was read doesn't match what the pedal holds… Nothing was saved; try again.* | Back up again; try another cable if it repeats |
| *One thing doesn't go back* / *6 things don't go back* | The backup is from newer firmware than the pedal's and is converted for it. What the older firmware has no room for is listed, and stays in the backup. Update the pedal's firmware and put the backup back to have it all |
| *That data backup can't be used: …* | The file is damaged (*its SHA-256 differs*), from a newer Manager (*format …*), or not a data backup |
| *This data backup was made on another pedal. Confirm that it should go on this one to put it back.* | Tick **Put it on this pedal anyway.** if you are sure |
| *The pedal refused the block at …* / *The pedal didn't say what it holds at …* | Switch the pedal off and on, then restore again |
| *The check after writing failed: the pedal doesn't hold the backup's data. Restore again.* | Restore again; switch the pedal off and on first |
| *The pedal already holds exactly this data; nothing was written.* | Nothing to do |

### Screen

See [Screen](/manager/open-stomp-pedal#screen) for the messages the Screen page shows instead of the screen.

## Installing firmware

The Install page: [Install the Open Stomp firmware](/manager/install-firmware).

### The backup

| Message | What to do |
|---|---|
| *The backup failed: …. Nothing was saved.* | Unplug and plug in the pedal, then back up again. Try another cable or USB port |
| *The backup failed: no reply from the pedal for …* (on stock firmware other than V1.1.1) | That firmware may not allow the read. Update with SORAN's app to V1.1.1 first, or choose a backup you made before |
| *The backup failed: the pedal did not answer as a Dual Stomp, Dual Stomp Lite or Tiny Stomp* | The Manager found nowhere to read on this firmware. Update with SORAN's app to V1.1.1 first |
| *The backup needs a USB cable: over Bluetooth it would take hours.* | Use the cable |
| *Wait for the current import or export to finish.* | As it says |
| *Can't be used: …* on a backup | The file is damaged or isn't a full 16 MB backup of one of these pedals. Use another |
| *The backup … is not the file that was saved (its size or SHA-256 differs). Use another backup.* | The file changed since it was made; use another copy |
| *A backup is being read: wait for it or cancel it.* | As it says |

### The file and the check

| Message | What to do |
|---|---|
| *This file can't be installed on this pedal* | The reasons are listed. Nothing was sent. Choose another file, for the right model |
| *without a backup only an Open Stomp update or SORAN's official update file can be installed* | Without a backup, only those two kinds of file pass |
| *Putting back the original firmware needs a backup of this pedal.* | **Restore the Original Firmware** works only with a backup |
| *Couldn't look up the newest Open Stomp release: …* | No network, or GitHub didn't answer. **Try Again**, or download the file from the [releases page](https://github.com/JackMechem/open-stomp-firmware/releases) into the Firmware folder |
| *Couldn't download Open Stomp …: the download doesn't match the release's SHA-256* | The download was damaged; **Try Again** |
| *Open Stomp … needs Open Stomp Manager … or newer: update the Manager first.* | [Update the Manager](/manager/updates) |
| *The file, the backup or the model is not the one that was checked. Check the file again.* | Something changed after the check; use the file again |

### Update mode and the install

| Message | What to do |
|---|---|
| *Waiting for the pedal in update mode…* stays | Switch the pedal off, hold both footswitches, switch it on. Use a USB cable, not Bluetooth |
| *No permission to open the pedal's update-mode device.* | Linux: [USB access on Linux](#usb-access-on-linux) |
| *2 pedals are in update mode…* | Unplug all but the one you install on |
| *No pedal in update mode was found.* | Put it in update mode again |
| *The pedal is being flashed.* | Wait until it is done |
| *The update stopped at record … of …: …* | Don't just switch the pedal on. Power it on with **both footswitches held**, so it starts in update mode, then **Try Again** (or restore the backup). Update mode is never written by an update, so it should still work |
| *The flash stopped before it started.* | Nothing was written; start again from step 3 |

After an install the pedal isn't found: switch it off and on normally (without holding anything). On Windows, see step 6 of [Pedal not found](#pedal-not-found).

## Updates

| Message | What to do |
|---|---|
| *Couldn't check for updates: …* | No network, or GitHub didn't answer. Try later, or look at the [releases page](https://github.com/JackMechem/open-stomp-manager/releases) (**Releases**) |
| *Couldn't download 0.9.4: …* / *Couldn't install 0.9.4: …* | Click **Releases** and install that version by hand ([Install](/manager/install)) |
| The bar says the update waits for pedal work | It installs when the import, restore or export is done |
| No update offered on Linux, Nix or the portable Windows zip | Those copies don't update themselves: the bar's **Get it** opens the release page |
| **newer than this Manager** next to the firmware version | Update the Manager: **App Settings > About > Check for Updates** |
| *… needs a newer Manager* next to the firmware version | Update the Manager before installing that firmware |

## Themes

| Message | What to do |
|---|---|
| *Only .css files can be used as a theme.* | Choose a `.css` file |
| *Couldn't read …: …* | The CSS file was moved, renamed or deleted: choose it again in **App Settings > Appearance > CSS File**. The app keeps the built-in theme meanwhile |
| *Couldn't write …: …* | Save the starter file or theme somewhere you may write |
| The app looks wrong after an update | Your CSS may use class names that changed: **App Settings > Appearance > Reset All**, or **Remove** the CSS file. See [Themes](/manager/themes#beyond-colours) |

## Starting the app

| System | Problem | Fix |
|---|---|---|
| Linux | The window stays blank or flickers | Usually NVIDIA with Wayland: start the app with `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
| macOS | *Unidentified developer*, or the app won't open | **System Settings → Privacy & Security → Open Anyway** (or right-click → **Open** on macOS 14 and older). See [Install](/manager/install#macos) |
| macOS | *The app is damaged* | `xattr -dr com.apple.quarantine "/Applications/Open Stomp Manager.app"`, then open it again |
| Windows | *Windows protected your PC* | Click **More info**, then **Run anyway** |
| Windows | The portable app doesn't start | It needs Microsoft's WebView2 runtime; the `-setup.exe` installs it |

## Still stuck?

[Open an issue](https://github.com/JackMechem/open-stomp-manager/issues) (also **App Settings > Help > Report a Problem**) with your app version (**App Settings > About**), system, pedal firmware and connection. With SORAN's firmware, paste the [activity log](/manager/activity-log) (its Copy button copies it as text). With Open Stomp, say what the bar at the top of the page said, and add a screenshot from the [Screen](/manager/open-stomp-pedal#screen) page if it helps. Never attach a flash backup: it holds your unit's identifiers.
