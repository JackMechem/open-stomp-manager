# In the browser

Open Stomp Manager also runs as a web page, with nothing to install: <a href="https://open-stomp.dev/app/" target="_self">open-stomp.dev/app</a>. It is new and still being tested; the [desktop app](/manager/install) is the one to rely on.

## What it needs

- **Chrome, Edge or a recent Firefox** on a computer, or **Chrome on an Android phone** (connect with Bluetooth).
- Not Safari, or any ordinary browser on an iPhone or iPad: they don't let a page use USB, Bluetooth or MIDI devices. The [MIDIWeb Browser](https://midiweb.app/) app for iPhone and iPad does; the Manager in it, over Bluetooth, is untested.
- The desktop app closed: only one program can use the pedal at a time.

## Connect

The page asks how you want to connect. Choose one, then pick the pedal in the browser's list:

- **USB Cable**: a pedal on the Open Stomp firmware, on a USB cable.
- **Bluetooth**: a pedal on the Open Stomp firmware, without a cable.
  Chrome and Edge are easiest. Firefox can only use a pedal that is already connected to the computer as a Bluetooth MIDI device (on a Mac: **Audio MIDI Setup > Window > Show MIDI Studio > Bluetooth**). Restart Firefox after connecting it. Without a MIDI device Firefox refuses and never asks for permission.
- **SORAN Firmware**: a pedal on SORAN's firmware.
- **Update Mode**: a pedal started in update mode, for installing firmware. Not in Firefox.

## What's different

- **Installing firmware from the browser is untested and not recommended.** Use the desktop app.
- **Files stay in the browser.** Exports and backups are also downloaded. Clearing the site's data removes the browser's copies, so keep the downloads.
- Making a fitted filter takes longer than in the desktop app.
