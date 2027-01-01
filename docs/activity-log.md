# Activity log

The activity log lists everything that happens on the pedal, as readable lines: on Open Stomp what the pedal reports, on SORAN's firmware every MIDI message to and from it. This page also covers replaying a recorded session, which plays back through the same log.


## Open the log

- Press **Ctrl+L** (⌘L on macOS), which also moves the keyboard focus to the log, or turn on **App Settings > Advanced > Activity Log**.
- Close it with the same shortcut, the same switch, or the **×** in its header.
- The app remembers whether it was open.
- In a window narrower than about 1000 px it slides over the page instead of taking a column.
- With nothing logged yet it says *Nothing yet. Press a footswitch or turn a knob on the pedal.*

## A pedal on Open Stomp

Each row says when, about what, and what happened. Turning a knob is one row, from the first value to the last. Rows about something that went wrong are red.

| Chip | Shows | Default |
|---|---|---|
| **Problems** | Dropouts, a restart, saved crashes, a shell that stopped, a model that didn't load, and what the Manager couldn't do | On |
| **Presets** | Presets and scenes | On |
| **Sound** | Blocks, their controls, models and IRs. Loading a preset is one row | On |
| **Looper** | The looper, drums and tempo | On |
| **Tuner** | The tuner and the notes it hears | On |
| **System** | Connecting, the pedal's messages, its screens and settings | On |
| **Power** | Battery and charging | On |
| **USB** | USB power, audio and MIDI | On |
| **Bluetooth** | The link, and errors on it | On |
| **Readings** | Once a second: DSP load, levels, timings, battery voltage | Off |
| **Commands** | Every command to the pedal and its reply, with the time it took | Off |

What is off is still logged, so you can switch it on later. The **{ }** button shows the pedal's own text under each row.

- **Save** (the disk) writes the whole log to a text file, whatever the chips show, with the Manager's and the firmware's version at the top.
- **Record to File** (the circle) writes every line to and from the pedal to a file until you stop it, five status lines a second included. That is up to about 60 MB an hour over USB. In the browser the file is downloaded when you stop.

The log has only what happened while the Manager was connected. Crashes are saved on the pedal too: see the Crash Log on its [Status & Backup page](/manager/open-stomp-pedal#status).

The rest of this page is about SORAN's firmware.

## Reading a row

Each message to or from the pedal is one row:

```text
12:04:31  Pedal  Amp  Mar J800 · GAIN  51 → 64 ×4
```

| Part | Meaning |
|---|---|
| Time | When it happened |
| **Pedal** / **App** | From the pedal, or sent by this app (in a replay: by the official app) |
| Category | Presets, Amp, Looper, … |
| Subject | What changed |
| `51 → 64` | The starting value and the new value |
| `×4` | How many messages the row merges |

- **Knob sweeps merge:** consecutive changes to the same control within 2.5 s become one row showing *from → to* and the message count.
- **Notes** from the app appear as rows with an info or warning sign, for example *No reply from pedal to …* or an import result.
- **Marks** from a capture's `# MARK` lines appear as purple rows with a flag.
- Hover a row to see its raw bytes, and for a merged row its first and last value. You can also select and copy text from the rows.

The log keeps the latest 50,000 rows.

## Filters and search

The chips under the header show or hide categories:

| Chip | Shows | Default |
|---|---|---|
| **Presets** | Preset changes, saves and preset volume | On |
| **Effects** | Blocks: models, on/off and knobs | On |
| **Looper** | Looper state and levels | On |
| **Drums** | Drum machine | On |
| **Tuner** | Tuner readings | On |
| **Device** | System settings, device info, pedal page changes, and anything not recognised | On |
| **SysEx** | Request/reply plumbing: sync reads, acks, uploads | Off |
| **Redundant** | Values the pedal re-sends after a preset change that were already known | Off |
| **From Pedal** | Messages from the pedal | On |
| **From App** | Messages sent to the pedal | On |

- The search box under the chips (*Filter, for example gain, looper or P05*) searches the text.
- Notes and marks ignore the chips; only the search filters them.
- When nothing matches it says *Nothing matches the filter*.
- The chips go back to their defaults each time the log is opened.

## Header buttons

| Button | Action |
|---|---|
| Follow (arrow down) | Scroll along with new events at the bottom. Scrolling up stops it; scrolling back to the bottom starts it again |
| Raw bytes (braces) | Show the raw MIDI bytes under each row |
| Copy | Copy the visible (filtered) log as text |
| Clear (bin) | Clear the log |
| Hide (×) | Close the panel |

The number next to **Activity Log** is how many rows match the filter.

## Replaying a capture

**Replay Capture…** plays a recorded session (a capture log) as if a pedal were connected. The whole window follows it, which is handy for trying the app without a pedal, and for bug reports.

1. Open **App Settings > Advanced** and click **Replay Capture…**.
2. In the **Replay Capture** dialog, click **Choose File…** and pick a capture log (`.log` or `.txt`). When the app runs from the repository it starts on `captures/logs/01-main-session.log`.
3. Pick a **Speed**: 1×, 2×, 4× (default), 8× or 16×.
4. Click **Replay**.

- The status in the top bar shows **Replaying 40%**, with a stop button beside it. **App Settings > Advanced > Stop Replay** ends it too.
- The middle of the window says **Replaying a Capture** until the capture's first preset change.
- A replay disconnects the pedal. Afterwards, pick it in **App Settings > Pedal > Port** to connect again.
- Gaps longer than 1.5 s are shortened.
- Editing is off while replaying.
- You can also start a replay from the command line: `open-stomp-manager --replay <capture.log> --speed 8`.

Sample captures are in the repository's [`captures/logs`](https://github.com/JackMechem/open-stomp-manager/tree/main/captures/logs). To record your own, see [Capturing traffic](/protocol/capturing).

## Reporting a problem

When you [open an issue](https://github.com/JackMechem/open-stomp-manager/issues) (also **App Settings > Help > Report a Problem**), copy the log with the Copy button and paste it into the issue's activity log field.
