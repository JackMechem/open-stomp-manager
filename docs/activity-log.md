# Activity log

The activity log lists everything that happens on the pedal, as readable lines. This page also covers replaying a recorded session, which plays back through the same log.

## Open the log

- Click **Activity** in the top bar, or press **Ctrl+L** (⌘L on macOS).
- Close it with the same shortcut or the **×** in its header.
- In a window narrower than about 1000 px it slides over the page instead of taking a column.

## Reading a row

Each message to or from the pedal is one row:

```text
12:04:31  Pedal  Amp  Mar J800 · GAIN  51 → 64 ×4
```

| Part | Meaning |
|---|---|
| Time | When it happened |
| **Pedal** / **Host** | From the pedal, or sent by this app (in a replay: by the official app) |
| Category | Presets, Amp, Looper, … |
| Subject | What changed |
| `51 → 64` | The starting value and the new value |
| `×4` | How many messages the row merges |

- **Knob sweeps merge:** consecutive changes to the same control within 2.5 s become one row showing *from → to* and the message count.
- **Notes** from the app appear as rows with an info or warning sign, for example *No reply from pedal to …* or an import result.
- **Marks** from a capture's `# MARK` lines appear as purple rows with a flag.
- Hover a row to see its raw bytes. You can also select and copy text from the rows.

The log keeps the latest 50,000 rows.

## Filters and search

The chips under the header show or hide categories:

| Chip | Shows | Default |
|---|---|---|
| **Presets** | Preset changes, saves and preset volume | On |
| **Effects** | Blocks: models, on/off and knobs | On |
| **Looper** | Looper state and levels | On |
| **Drum** | Drum machine | On |
| **Tuner** | Tuner readings | On |
| **Device** | System settings, device info, pedal page changes, and anything not recognised | On |
| **SysEx** | Request/reply plumbing: sync reads, acks, uploads | Off |
| **Redundant** | Values the pedal re-sends after a preset change that were already known | Off |
| **From pedal** | Messages from the pedal | On |
| **From host** | Messages sent to the pedal | On |

- The **Filter…** box searches the text, for example `gain`, `looper` or `P05`.
- Notes and marks ignore the chips; only the search filters them.

## Header buttons

| Button | Action |
|---|---|
| Follow (arrow down) | Scroll along with new events at the bottom. Scrolling up stops it |
| Raw bytes (braces) | Show the raw MIDI bytes under each row |
| Copy | Copy the visible (filtered) log as text |
| Clear (bin) | Clear the log |
| Hide (×) | Close the panel |

The number next to **Activity** is how many rows match the filter.

## Replaying a capture

**Replay capture…** plays a recorded session (a capture log) as if a pedal were connected. The whole window follows it, which is handy for trying the app without a pedal.

1. Click **Replay capture…** in the top bar.
2. Click **Choose file…** and pick a capture log (`.log` or `.txt`). When the app runs from the repository it starts on `captures/logs/01-main-session.log`.
3. Pick a **Speed**: 1×, 2×, 4× (default), 8× or 16×.
4. Click **Replay**.

- The status shows *Replaying · 40%*. **Stop replay** ends it.
- Gaps longer than 1.5 s are shortened.
- Editing is off while replaying.
- You can also start a replay from the command line: `open-stomp-manager --replay <capture.log> --speed 8`.

Sample captures are in the repository's [`captures/logs`](https://github.com/JackMechem/open-stomp-manager/tree/main/captures/logs). To record your own, see [Capturing traffic](/protocol/capturing).

## Reporting a problem

When you [open an issue](https://github.com/JackMechem/open-stomp-manager/issues), copy the log with the Copy button and paste it into the issue's activity log field.
