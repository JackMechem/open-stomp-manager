# Open Stomp Manager

Open Stomp Manager is a free desktop editor and live monitor for the SORAN Dual Stomp Lite, Dual Stomp and Tiny Stomp, for Linux, macOS and Windows. These pages show you how to install it and use everything in its window.

It also installs the [Open Stomp firmware](/firmware/), free replacement firmware for these pedals, and edits a pedal that runs it: see [Open Stomp firmware](open-stomp.md).

![Open Stomp Manager editing a pedal on SORAN's firmware (here replaying a capture of one)](./images/main-window.png)

## What it does

It does what the vendor's *Stomp Manager* does, and also runs on Linux.

- **Connects by itself** over USB or Bluetooth, with no driver, and reads all 99 presets, the settings and the user slots.
- **Live view** of the active preset, the signal chain, every block's parameters, the tuner, looper and drum machine. Changes you make on the pedal show up at once.
- **Editing:** pick models, switch blocks on and off, turn knobs, reorder the chain, set the preset volume, run the looper and drum machine.
- **Save and rename** presets, and change the pedal's system settings (input trim, global EQ, wireless, USB loopback).
- **Import NAM models and cab IRs** into the user slots, with conversions that sound closer to the original than the official app's ([results on hardware](/nam/#re-amp-comparison)).
- **Back up** one preset or the whole pedal, user models included, to a file you can put back on any pedal.
- **Activity log** of everything happening on the pedal, in plain English, with filters and search.
- **Listen-only mode** that never sends anything, and **capture replay** to try the app without a pedal.

::: info Compatibility
Tested on the Dual Stomp Lite, Dual Stomp and Tiny Stomp (V1.1.1) and the Strich Master Tone (V1.1.0). See [Compatibility](/compatibility) for details and how to report your pedal.
:::

## Start here

1. [Install the app](/manager/install) for your system.
2. [Connect your pedal](/manager/connect) over USB or Bluetooth.
3. Learn the window:
   - [Presets](/manager/presets): select, save, rename and export presets.
   - [Signal chain and effects](/manager/signal-chain): blocks, models, knobs and chain order.
   - [NAM models and IRs](/manager/nam-and-irs): fill the user AMP and IR slots.
   - [Tuner, looper and drums](/manager/tuner-looper-drums)
   - [Backup and restore](/manager/backup): `.ospreset` files.
   - [Pedal settings](/manager/settings): input trim, global EQ, wireless, loopback.
   - [Activity log](/manager/activity-log): what the pedal is doing, and capture replay.
   - [Updates](/manager/updates)
4. Stuck? See [Troubleshooting](/manager/troubleshooting).

## The window at a glance

| Area | What's there |
|---|---|
| Top bar | Connection status, port picker, re-sync, **Listen only**, **Replay capture…**, **Activity** |
| Left | The preset list, P01–P99, with search, **Import…** and **Export…** |
| Middle | The active preset, the signal chain, the open block, the tuner, looper and drum cards, then device info, system settings and user slots |
| Right | The activity log, hidden until you open it with **Activity** or Ctrl+L (⌘L on macOS) |

- In a narrow window the top-bar buttons show only their icons; hover one for its name.
- In a window narrower than about 1000 px the activity log slides over the page instead of taking a column.
- Anything that changes on the pedal glows briefly where it is shown: the preset header, the block in the chain, the knob, the log row.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+L (⌘L) | Show or hide the activity log |
| Ctrl+F (⌘F) | Search the presets; Enter selects the first match, Esc clears |
| Alt+← / Alt+→ | Move the focused chain block one place left or right |
| Enter or Space | Open the focused chain block |
| Arrow keys, Page Up/Down | Turn the focused knob or slider |
| Esc | Close a dialog or the model list |

## Command line

```sh
open-stomp-manager [--replay <capture.log>] [--speed <x>] [--version] [--help]
```

| Option | Effect |
|---|---|
| `--replay <file>` | Start replaying a capture log right away, without connecting to the pedal |
| `--speed <x>` | Replay speed (default 4) |
| `-V`, `--version` | Print the version, git commit and library version |
| `-h`, `--help` | Print usage |

## Elsewhere

- Source code and issues: [JackMechem/open-stomp-manager](https://github.com/JackMechem/open-stomp-manager)
- What changed in each version: [Changelog](/manager/changelog)
- The pedal's protocol and the library behind the app: [Protocol](/protocol/) and [Library](/library/)
