# FAQ

Short answers to common questions about Open Stomp Manager, with links to the full pages.

## The app

### Which pedals does it work with?

The SORAN Dual Stomp Lite, Dual Stomp and Tiny Stomp, with SORAN's firmware V1.1.1 or with the Open Stomp firmware. The Strich Master Tone on V1.1.0 works too. See [Compatibility](/compatibility).

### Do I need a driver?

No. The pedal is a class-compliant USB device on every system. On Linux, the Open Stomp firmware and update mode need USB access set up once: see [USB access on Linux](/manager/troubleshooting#usb-access-on-linux).

### Can I use it next to SORAN's Stomp Manager?

Quit SORAN's app first: on Windows a MIDI port can be open in only one program at a time. See [Connect your pedal](/manager/connect).

### Can I try it without a pedal?

Yes: replay a recorded session from **App Settings > Advanced > Replay Capture…**. See [Replaying a capture](/manager/activity-log#replaying-a-capture). The [Try it](/demo) page runs the Open Stomp firmware in the browser.

### Where does the app keep its files?

In `Documents/Open Stomp`: `Backups` (flash backups), `Data` (Open Stomp pedal data), `Presets` (Open Stomp preset exports) and `Firmware` (firmware files). Screenshots go to `Pictures/Open Stomp`. Its own settings: [Where the app keeps its own settings](/manager/settings#where-the-app-keeps-its-own-settings).

### How do I update the app?

It checks at startup; **App Settings > About > Check for Updates** checks now. On macOS and with the Windows installer it updates itself; elsewhere it links to the release. See [Updates](/manager/updates).

### How do I get beta versions?

**App Settings > About > Updates > Update Channel > Beta**. See [Update channel](/manager/updates#update-channel-stable-or-beta).

### Can I change the colours?

Yes: **App Settings > Appearance** has the themes, your own colours, and your own CSS. See [Themes](/manager/themes).

### Where are the keyboard shortcuts?

On the [home page](/manager/#keyboard-shortcuts).

## SORAN's firmware

### Why can't I edit anything?

**Listen Only** is on (**App Settings > Advanced**), the app can't send to the pedal (Windows: another program has the port), or the app is still reading the pedal. See [Quick fixes](/manager/troubleshooting#quick-fixes).

### How do I put my own NAM models on the pedal?

**Models & IRs** in the top bar (Ctrl+M), then **Import…** on a user slot. The pedal has 10 AMP and 10 IR user slots. See [NAM models and IRs](/manager/nam-and-irs).

### How do I back up my presets?

**Export All…** under the preset list saves the whole pedal, user models included, as an `.ospreset` file; **⋯ > Export to File…** on a preset saves just that one. See [Backup and restore](/manager/backup).

### Can I put a preset file from another pedal on mine?

Yes, if it is an `.ospreset` made by this app with SORAN's firmware. See [Import](/manager/backup#import).

### Why does the global EQ look wrong?

Changes made on the pedal itself aren't reported over USB. **App Settings > Pedal > Read the Pedal Again**. See [Settings](/manager/settings#pedal).

### Bluetooth connects and drops again on Linux

See [Bluetooth on Linux](/manager/troubleshooting#bluetooth-on-linux).

## The Open Stomp firmware

### How do I install it?

**App Settings > Firmware**, then follow the four steps: backup, file, update mode, install. See [Install the Open Stomp firmware](/manager/install-firmware).

### Is it safe?

It is unofficial firmware, at your own risk. The Manager checks every file against your pedal's backup and never writes the update loader, so update mode stays available. See the firmware's [Install](/firmware/install).

### Can I go back to SORAN's firmware?

Yes: **Restore the Original Firmware** on the Install page, or SORAN's own update file. Back up the pedal's data first if you want to come back. See [Going back to stock](/manager/install-firmware#going-back-to-stock).

### The install stopped halfway. Is the pedal lost?

No. Power it on with both footswitches held so it starts in update mode, then install again. See [If the update stops](/manager/install-firmware#if-the-update-stops).

### Can I install without a backup?

Yes, with **Skip the backup…**, but then nothing can put back this pedal's own firmware and data. See [Skip the backup](/manager/install-firmware#skip-the-backup).

### How do I update Open Stomp?

When a new release is out the top bar says so, and its arrow button opens the Install page, which downloads the release. Then install it as before, choosing the same backup. See [Updating Open Stomp](/manager/install-firmware#updating-open-stomp).

### Why can't I use the Screen page, or export presets?

Those need the USB cable, and some need a newer firmware build: hover the greyed-out button to see why. See [Connecting](/manager/open-stomp#connecting).

### Which NAM models work?

NAM A2 captures. See [Which files work](/firmware/amp-models-and-irs#which-files-work) and [Models & IRs](/manager/open-stomp-models#models-irs).

### My preset uses too much DSP

Try the Amp's **Fitted Filter** engine, or a shorter Cab **Length**. See [Fitted filters](/manager/open-stomp-models#fitted-filters) and [DSP load](/firmware/dsp-load).

The top bar's **DSP** readout shows a warning sign when the pedal is near its limit: its peak load has stayed above
92% for 2 s (**Warning: after** in Pedal Settings, **Warn After** on the pedal), and a little more makes it drop out. With **Overload protection** on **Lighten first** (Pedal Settings ›
Audio), the pedal does those two steps by itself after an overload, before it switches any block off.

### Can I move my SORAN presets to Open Stomp?

No. Presets from SORAN's firmware can't be converted or imported into Open Stomp: the two firmwares store presets differently, so make the sound again on Open Stomp. Presets you export with SORAN's firmware can only be imported on SORAN's firmware.

### Are Open Stomp preset files the same as the stock ones?

No. Both end in `.ospreset`, but each can only be imported with the firmware it was made with. See [Export and import](/manager/open-stomp-sound#export-and-import).

### How do I add effects?

Install an effect module (`.osfx`) on the **Modules** page. See [Modules](/manager/open-stomp-models#modules).

### How do I change how the pedal's screen looks?

Pick a theme in **Pedal Settings > Display**, or another interface in **Shells**. Shells other people made are `.osshell` files. See [Shells](/manager/open-stomp-pedal#shells).

### How do I back up everything on an Open Stomp pedal?

**Status & Backup > Pedal Data > Back Up Data**. See [Pedal data](/manager/open-stomp-pedal#pedal-data).

## Still stuck?

See [Troubleshooting](/manager/troubleshooting), or [open an issue](https://github.com/JackMechem/open-stomp-manager/issues) (**App Settings > Help > Report a Problem**).
