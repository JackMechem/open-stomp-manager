# Architecture

How Open Stomp Manager is put together, for anyone changing it. Everything about the pedal itself (MIDI messages, records, state tracking, the connection engine) lives in the [open-stomp library](/library/).

The app is a [Tauri](https://tauri.app) program in two halves:

- **Rust** (`app/src-tauri/src/`) owns the library's `Device` engine and the pedal state.
- **React** (`app/src/`) draws the interface in the system's web view.

## Source files

### Rust: `app/src-tauri/src/`

| File | What it holds |
|---|---|
| `main.rs` | Command line, version strings, the Tauri commands, startup |
| `hub.rs` | The hub thread: owns the `Device` engine and the `DeviceState`, applies updates, runs commands (`Cmd`), emits `state` events |
| `view.rs` | The state cut into JSON sections for the frontend |
| `log.rs`, `logbook.rs` | The activity log: rows, merging knob sweeps, filtering, text export, and the rows the frontend asks for |
| `import.rs` | NAM and IR conversion on a worker thread, with progress and cancel |
| `backup.rs` | Preset files (`.ospreset`) and the app's copy of each imported model ([below](#backups)) |
| `update.rs` | The update check, download and install ([below](#updates)) |
| `fw.rs`, `fw/` | Pedals running the Open Stomp firmware: the worker thread, its jobs and the state the frontend shows ([below](#open-stomp-pedals)) |
| `fw/link.rs` | The serial link: finding the pedal's port, reading lines and the status line, sending commands and files |
| `fw/screen.rs` | Screen mirroring and the PNG it is turned into |
| `fw/flash.rs` | The jobs that read and write the pedal's flash directly: data backups, preset export and import |
| `fw/doom.rs` | Doom: sends the game (`src-tauri/doom/`) and the player's WAD to the looper's memory, starts and stops it. While it runs (`FwState.doom`) nothing else is asked of the pedal |
| `fw/shells.rs` | Shells (`.osshell`, the pedal's interfaces): the list, install, choose, remove, settings |
| `fw/light.rs` | Making the Amp's fitted filters and writing them beside their model |
| `fw_proto.rs` | The firmware's replies parsed, and checks on what may be sent. Pure functions, tested against the firmware's exact formats |
| `fw_ble.rs` | The same byte stream over Bluetooth, tunnelled in BLE-MIDI SysEx and paced by the pedal's credits |
| `fw_convert.rs` | NAM models and IRs converted to the firmware's slot images (ports of the firmware's `nam2os.py` and `ir2os.py`) |
| `fw_pack.rs` | Finding and naming the files of NAM and IR packs for a bulk import (a port of the firmware's `oslink.py import`) |
| `fw_data.rs` | The data backup file (`.osdata`) |
| `fw_layout.rs` | A backup from firmware with one storage, laid out the way older firmware stores things (fixed places) |
| `fw_presets.rs` | Preset export files (`.ospreset`, `.ospresets`), the import plan, the firmware's preset and slot formats |
| `fw_light.rs` | The fitted-filter fit: the firmware's NAM engine run here, and the fit of the two filters and the curve |
| `fw_fx.rs` | Effect module files (`.osfx`) and the `fxlist` / `fxinfo` replies |
| `fw_shell.rs` | Shell files (`.osshell`) and the `shlist` / `shinfo` / `shget` replies |
| `fw_release.rs` | The newest firmware releases on GitHub, downloaded into the Firmware folder |
| `install.rs` | Installing the firmware: the stock pedal's flash backup, checking an update file, update mode, flashing (the safety logic is the firmware repo's `open-stomp-flash` crate) |
| `fx_library.rs` | The effects library: its index, downloads checked against it, the copy bundled with the Manager |
| `passthrough.rs`, `passthrough_dsp.rs` | Passthrough (Settings > Audio): the audio devices (`cpal`), the thread that owns the two streams and watches them, and the signal path between them: a lock-free ring, resampling, clock-drift control, volume ([below](#passthrough)) |

The Tauri commands in `main.rs`:

| Command | Does |
|---|---|
| `snapshot` | Every section's latest value |
| `command` | Runs a `Cmd` on the hub |
| `log_rows` | Rows `start..start + count` of the filtered log |
| `log_export` | The filtered log as text |
| `read_preset_file` | What importing a preset file would do (a `backup::Plan`); waits on the hub through `Hub::call` |
| `export_presets` | Reads the models from the pedal and writes a preset file; waits on the hub through `Hub::call` |
| `open_link` | Opens a user guide page (`https://open-stomp.dev/…`) or a GitHub page in the browser; other addresses are refused |
| `read_theme`, `write_theme` | Read the custom theme file, or save the starter theme; only `.css` files |
| `audio_devices`, `passthrough_start`, `passthrough_stop`, `passthrough_volume`, `passthrough_state` | Passthrough: the inputs and outputs, start (returns once both streams run, or why not), stop, volume, state; changes also come as `passthrough` events |

### TypeScript: `app/src/`

| File | What it holds |
|---|---|
| `store.ts` | The frontend's copy of the sections. `useStore` subscribes a component to just what it reads; `send` runs a command |
| `types.ts` | The JSON shapes from `view.rs` and the commands in `hub::Cmd`. Keep them in step |
| `ui.ts` | UI-only state: the open dialog (and the one to return to) or Settings section, the tool popup, whether the activity log shows |
| `prefs.ts` | Preferences kept on this computer: the theme and the custom CSS file, and the starter theme |
| `passthrough.ts` | Passthrough's state (from the `passthrough` events), the device lists, and the chosen devices and volume, kept on this computer |
| `controls.ts` | What the knobs, sliders, faders and EQ curves share: `useLiveValue` (show the user's value while they move it, send at most one change per frame, show the pedal's value again 300 ms after they let go, so the echo has arrived) and `useWheel` (scrolling changes the value instead of the page) |
| `dialogs.ts` | Questions and notices in the app's own dialogs (`window.confirm` doesn't block in Tauri) |
| `fw.ts` | Open Stomp pedals: the state and status line from `fw.rs`, `fwJob` / `fwSet` to send jobs, the chain read from the status line |
| `fwParams.ts` | The Open Stomp firmware's blocks, parameters and settings with its own names, ranges and lists; mirrors the firmware's `blocks.h`, `chain.h` and `main.c` |
| `fwShells.ts` | Which shell is in use, which can run, what is said about one that can't, and the Shells page's Library (the shells in `src-tauri/shells/`) |
| `fwSlots.ts`, `fwModules.ts`, `fwEq.ts`, `fwLevels.ts` | Model / Variant names, installed effect modules and their knobs, the EQ's response curve (a port of the firmware's `eq_design.h`), the level meters |
| `fwPresets.ts`, `fwData.ts` | Preset exports and imports, pedal data backups: the dialogs' state; the work is `fw` jobs |
| `install.ts`, `fwRelease.ts` | The Install page's state (kept outside React so it survives the pedal switching firmware), the newest firmware releases |
| `fxLibrary.ts` | The effects library on the Modules page |
| `text.ts` | Display names of the blocks, title-casing the library's capitalised names, the user guide's address |
| `App.tsx` | Layout, the shortcuts (Ctrl+M, Ctrl+, and Ctrl+L), `STOMP_DEV` flags |
| `components/` | The top bar, side panel and pages (`TopBar`, `SidePanel`, what pages put in it with `SideContent`, `PresetList`, `Editor` with `CurrentPreset`, `Chain` and `Detail`), `Models` (the user slots popup), `Tools` (the tuner, looper and drum popups, opened when the pedal brings them up), `Settings`, `LogPanel`, `UpdateBanner`, `Dialogs`, and the controls (`Modal`, `Menu`, `Knob`, `Slider`, `ModelPicker`), each with its own `.css` |
| `styles/global.css` | The themes (one set of colour tokens each, picked by `data-theme` on `<html>`), radii, the font, shared buttons and switches, the highlight animation |
| `styles/layout.css` | The page grid and how it adapts to narrow windows |

## Data flow

```text
 pedal ◀──▶ open-stomp Device engine thread (port scan, connect, sync, request queue)
                 │ Update (+ wake-up)                   ▲ Device helpers: select_preset, set_head,
                 ▼                                      │ set_param, set_chain, save_preset, write_settings, …
            hub thread (hub.rs) ─────────────────────────┘
              Message → DeviceState::apply → Event → activity log, highlights
              every ≤16 ms: rebuild sections (view.rs), emit the changed ones
                 │ "state" event {seq, sections, activity, rx, tx}      ▲ invoke("command", Cmd)
                 ▼                                                      │
            store.ts ── useStore ──▶ components ── user input ── send ──┘
```

1. **Start.** `Hub::spawn` starts the engine with `Device::spawn_with_waker`, whose wake-up sends a message to the hub's channel. Frontend commands arrive on the same channel, so they run in order with the pedal's updates.
2. **Updates.** The hub drains the engine's `Update`s:

   | Update | Hub does |
   |---|---|
   | `Message` | Applies it to the `DeviceState`, which returns an `Event` (category, subject, value). The event goes to the activity log and, unless redundant, becomes an `activity` entry that lights up the block, knob or preset header |
   | `Reset` | A new session: replaces the `DeviceState` with a fresh one |
   | `Status`, `Sync`, `Ports` | Updates the `conn` section |
   | `Mark`, `Info` | Adds notes to the log |

3. **Emit.** After a batch, at most once per frame (16 ms), the hub rebuilds every section, compares each with what it last sent, and emits only the changed ones as one `state` event. A knob sweep sends the `live` section, not the 99 presets.
4. **Snapshot.** On start, the frontend subscribes to `state`, then asks for a `snapshot` of every section. Each section carries the number of the event that last set it, so a snapshot that arrives late can't overwrite newer data.

### Sections

| Section | Contents | Changes when |
|---|---|---|
| `conn` | Connection status, ports, sync progress, listen-only, `editable`, `canEditSound`, the default replay path | Connecting, syncing, replay progress |
| `presets` | All 99 names, the active preset, whether it's edited | Preset changes, saves, sync |
| `live` | The live sound: chain order, every block's model, on/off and parameters, volume, the followed block | Every edit |
| `models` | Model names per module, with user slot names | User slots change |
| `extras` | Tuner, looper, drum machine | Those change |
| `device` | Product, firmware, system settings, user slot names | Sync, settings writes, imports, renames |
| `log` | Row count and a generation number | Every message |
| `import` | The NAM/IR conversion in progress and the last outcome | Import progress |
| `restore` | The preset-file import in progress and the last outcome | Restore progress |
| `export` | Replies received / expected while an export reads models | Export progress |
| `update` | The update check or install state | Update checks |
| `catalog` | Drum patterns, `STOMP_DEV` flags, versions | Never |

## Editing

### Why edits don't touch the state

The pedal doesn't echo what the host sends. Instead the engine reports every message it sends as an `Update::Message` with `Origin::Host`, and the hub applies those exactly like pedal messages.

- A knob turned in the app updates `DeviceState` through the same path as a knob turned on the pedal.
- The log shows it as a Host row.
- There is one source of truth.
- Anything sent while listen-only or disconnected is refused by the engine, and the hub doesn't send it in the first place.

Knobs and sliders show their own value while you turn them and send at most one change per animation frame. When you let go they show the pedal's value again once its echo has arrived.

### Rules

- **`editable`:** connected and not listen-only.
- **`canEditSound`:** also needs the live preset to be known, because one head CC carries model and on/off together, so switching a block on needs its current model. The hub checks the same rules before sending.
- **Saving** uses the live sound (the edit buffer with all edits) with the chosen slot and name, through `Device::save_preset`.
- **Settings** changes start from the record the pedal sent, change the given fields and `write_settings` the whole record. The engine collapses queued settings writes into the newest.
- **Moving presets:** `MovePreset { from, to }` takes the records of the slots from `from` to `to` (`backup::moved`, which needs them all read), gives each its new index and writes them through the restore's writer, so the progress, acks and the read-back afterwards are the same as for an import. The active preset is selected again where it went.
- **Chain order:** `Chain.tsx` sends the eight effect modules, GATE included, as `SetChain`; the hub calls `Device::set_chain`. The block shows the sent order until the pedal's state matches it (at most 2 s).
- **Opening a block** in the chain also sends the pedal-page CC, as the official app does.
- **Preset knob:** after a preset change from the pedal, its messages are held until it has been quiet for 0.15 s (at most 5 s), then applied together. Turning the preset knob several clicks then jumps instead of stepping through every preset.

## The activity log

The log stays on the Rust side (`log.rs`, `logbook.rs`), so the frontend never holds 50,000 rows. The panel asks for the rows on screen (`log_rows`, with a few extra above and below) whenever the `log` section's generation, the filter or the scroll position changes.

- **Merging:** an event with a `coalesce` key merges into a recent row with the same key (within 2.5 s, looking back past up to 12 hidden plumbing rows). It updates the row's value, keeps the starting value (`from`) and counts messages (`×4`).
- **Filtering:** the chips and search go to the hub (`SetLogFilter`). The visible-row index list is cached by (log generation, filter).
- **Cap:** 50,000 rows.

## Backups

`backup.rs` handles `.ospreset` files: export, the import plan, and rewriting presets to follow their models.

- **Export** (`Call::Export`): the hub reads each user slot back from the pedal, then writes the file. It gives up if the pedal is silent for 5 s.
- **Plan** (`Call::Plan`): which models the pedal already has (same name) and where the others go by default.
- **Restore** (`Cmd::StartRestore`): convert any model without converted data, queue the writes (models, presets, settings), count the acks, then re-read the pedal. A restore that hears no ack for 8 s is taken as finished.
- **`Library`:** the source file of each model the app imported, in `user-slots/` in the app data folder. An entry only counts while the pedal's slot still has its name.

## Updates

`update.rs` checks the newest release's `latest.json` at startup and on **Check for updates**.

- **Can install** (release builds on macOS, and Windows copies with `uninstall.exe` next to the app): download, then install once no import, restore or export is running (the hub decides when), then restart.
- **Can't** (Linux, the portable Windows zip, anything in `/nix/store`, debug builds): report the newer version and link to its release page.
- A failed check at startup says nothing; a failed manual check, download or install shows in the `update` section.

Signing and `latest.json` are covered in [Releasing](/manager/releasing#updater-signing).

## Passthrough

Passthrough plays an input device (the pedal's USB audio) on an output device. It only uses the computer's audio
devices, through [`cpal`](https://github.com/RustAudio/cpal), never the pedal's MIDI link.

- **Audio system:** cpal's default host: PulseAudio (also PipeWire's PulseAudio server) on Linux when it runs, so
  the pedal stays shared with recording programs, ALSA otherwise; CoreAudio on macOS, WASAPI on Windows.
- **Streams:** each device at its own rate and channel count (the system's settings aren't changed), asking for
  256-frame buffers. A thread owns both streams and stops them on a stream error, on a device that stops calling back
  for 2 s, and on a device no longer listed (PulseAudio would move the stream to another device).
- **Signal path** (`passthrough_dsp.rs`): the input callback pushes stereo frames into an `rtrb` ring; the output
  callback reads them through a Catmull-Rom (cubic Hermite) resampler. A slow PI control nudges the ratio (at most
  ±0.2 %) to keep the ring at one input buffer + one output buffer + 1.5 ms, following the clocks' drift without
  clicks; an underrun fades out and adds 2 ms to the target. The volume glides, and the sound fades in on start.
- **Latency** in the state is the devices' own (from their timestamps) plus the ring's fill. On Linux through
  PipeWire it is about 50 ms, mostly PipeWire's buffers.

## Open Stomp pedals

A pedal running the Open Stomp firmware has a USB serial port (and, over Bluetooth, the same stream tunnelled through
BLE-MIDI). The stock firmware has none, so at most one of the hub and the `fw` worker is connected to a pedal. The
protocol is text lines: commands and their replies, and a status line the pedal sends every 200 ms.

- **One worker thread** (`fw.rs`, `Worker`) owns the link. The frontend sends jobs (`fw_job`, a `Job`); the worker
  takes everything queued at once (`batch`). A job that a later one of the same kind makes pointless (a knob being
  swept, a colour being dragged: `Job::supersedes`) is dropped, so a fast sweep doesn't queue up behind the pedal.
  **Why one thread:** the pedal answers one command at a time, and replies have no ids; only one sender can tell
  which reply is whose.
- **Changes are sent together.** A batch's parameter and setting changes go out as one write, then their replies are
  read (`run_sets`). The pedal takes one command per main-loop pass, so this costs one wait instead of one per change.
- **The status line is the truth** for the sound: an edit shows the sent value from its `ok` until the next status
  line confirms it (`override_status`). Lists and settings are read again when the status line shows they may have
  changed (a save on the pedal, another theme, a finished button learn: `pass_status`, `due`), and settings every
  5 s anyway (30 s over Bluetooth).
- **A reply that doesn't come** isn't taken as "nothing there": the effect module list (`fxlist`, `fxinfo`) is asked
  for again, up to `READ_TRIES` times. The first read after the pedal restarts can be slow; taking that for "no
  modules" once hid the Modules page until a Refresh.
- **Shells** (`fw/shells.rs`): firmware that answers `? shlist` has none, and the page then keeps the New Interface's old
  settings. The list and the shell in use are asked for again every 5 s (30 s over Bluetooth), because a shell can be
  chosen, or stopped after failures, on the pedal. Names and authors come from other people's files: they are cut to
  length, control characters are taken out, and the page shows them as text.
- **Long jobs** (bulk import, data backup and restore, preset export and import, fitted filters) report
  `show_progress` and check the cancel flag between steps; between steps they keep reading the link, so the status
  line keeps coming. A job's outcome becomes the `message` the page shows.
- **Bluetooth** (`fw_ble.rs`): the module moves about 1.5 KB/s, so every reply's wait is stretched
  (`Link::patience`), and the screen and the data jobs are USB only.
- **Screen mirroring** (`fw/screen.rs`): while the Screen page is open, the worker asks for the checksums of the
  framebuffer's 30 bands (8 rows each) and reads only the bands that changed, consecutive ones in one command. A
  still screen costs one short line per round.
- **Writing flash** (`fw/flash.rs`): `datawrite` sends a block with its CRC-32 and the pedal checks it before writing;
  a damaged block is sent once more. A data restore compares each 16 KB block's CRC with the pedal's first and writes
  only the ones that differ, then checks everything again. After a restore the pedal must be switched off and on, and
  the worker refuses other jobs until then: its memory still holds the old data and would save it back.
- **Fitted filters** (`fw/light.rs`): the fit takes seconds to minutes, so it runs on its own thread while the worker
  keeps the link up; the result is written into the last 4 KB of the model's slot (build 195 on: sent with `lightput`, the pedal finds a place).

### Installing the firmware

`install.rs` wires the firmware repository's `open-stomp-flash` crate, which holds the safety logic, to the app. The
Install page goes step by step: the backup, the file and its check, update mode, the flash.

- **Backup first.** The stock pedal's whole flash is read through the stock firmware over the hub's own MIDI link:
  the hub lends it (`Lease`) and stops its own traffic meanwhile, so the two never talk to the pedal at once. Backups
  go to Documents/Open Stomp/Backups with a JSON sidecar (its SHA-256 and the regions' CRCs) and are never
  overwritten. **Why:** the backup is the only way back to the stock firmware's exact state on that unit. It can be
  skipped (the page asks which model the pedal is, and the check then runs against that), but a restore needs one.
- **Check, then flash with a token.** The check runs the crate's gate on the update file against the chosen backup
  and returns a summary with a token naming the file's SHA-256 and that choice. The flash takes the file and backup
  again, compares the token and approves the file once more before it opens the update-mode device. **Why:** what
  is flashed is exactly what was checked and shown, even if a file changed on disk in between.
- **One owner of the update-mode device.** The watcher (is a pedal in update mode?) and the flash share one bus
  behind a mutex, so nothing probes the device while it is being written.
- **Which backup is this pedal's:** a pedal on Open Stomp answers `flashcrc` for the regions that identify a unit,
  and the backups whose CRCs match are marked as its own.

### Firmware releases and the effects library

- **Releases** (`fw_release.rs`): the newest stable firmware release (and a newer beta, if there is one) is looked
  up at startup. The stable one is downloaded into the Firmware folder when the pedal runs an older one or the
  Install page is open; a beta only when asked. A download must match the release's SHA-256 and be an Open Stomp
  update file of that version. Nothing is installed from here: installing stays the Install page's, with the pedal
  put into update mode by hand. A release names the oldest Manager that can install it (`minManager`: older ones
  refuse) and the one that supports all of it (`recommendedManager`: older ones warn).
- **Effects library** (`fx_library.rs`): effects that don't come with the firmware, built into module files by the
  library's CI and published with an index. The Modules page lists the ones the pedal doesn't have and installs a
  download as it installs a picked file, after checking it against the index's SHA-256. The index follows the
  Manager's update channel (Stable: the library's newest release, Beta: its main branch); offline, the copy bundled
  with the Manager at build time is used.

## Highlights

Each `activity` entry bumps a counter in the store, keyed by module, parameter or preset header. A component renders `<span key={counter} className="glow" />`; a new key remounts the element, which replays its CSS animation. The **In** / **Out** lights in the top bar work the same way with the `rx` / `tx` counts.

## Screenshots and tests

`tools/dev/webdriver.py` drives the real app through `WebKitWebDriver` (Linux). Debug builds expose the store as `window.__stomp`, so scripts can wait for the pedal state instead of guessing timings. `tools/dev/shot.py` uses it for the docs' screenshots (see [Building](/manager/building#driving-the-app-from-scripts-linux)).

## Adding a feature

| You want to | Do this |
|---|---|
| Support new pedal behaviour (a message, a record field, a command) | Add it to the library first, with a test against a capture if possible, then use it here |
| Show something new | Add it to a section in `view.rs` (or a new section), mirror it in `types.ts`, and read it with `useStore` in a component |
| Send something new | Add a `Cmd` variant in `hub.rs` that calls a `Device` helper (so listen-only and the log keep working), mirror it in `types.ts`, and `send` it. The hub's tests parse the frontend's JSON for the trickier commands |
| Style something | Use the variables in `global.css`. A block's colour comes from `data-module="amp"` and is read as `var(--mod)` |
