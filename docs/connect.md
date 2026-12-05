# Connect your pedal

How Open Stomp Manager finds the pedal over USB or Bluetooth, what it reads when it connects, and the connection controls in the top bar.

## Over USB

1. Plug the pedal in over USB and start the app, in either order.
2. The app finds the pedal by its MIDI port name, **JME STOMPBOX**, and connects by itself.
3. Wait for the status to change from *Reading the pedal…* to *Connected*. Over USB this takes well under a second.

- If you unplug and replug the pedal, the app reconnects by itself.
- No driver is needed on any system.

::: warning Windows
A MIDI port can be open in only one program at a time. Quit the official Stomp Manager first.
:::

## Over Bluetooth

1. On the pedal, turn on the **Wireless** setting (you can also do this in the app's [settings](/manager/settings)).
2. Start the app. It finds the pedal without pairing.
3. It shows up in the port list as **JME STOMPBOX (Bluetooth)**, and the status shows a Bluetooth sign.

Everything works as over USB: editing, presets, saving, settings, looper, drums, tuner and imports. The differences:

| | USB | Bluetooth |
|---|---|---|
| Startup sync | Under a second | About 20 seconds (every reply takes about 0.1 s) |
| Knob drags | Every change sent | At most one message every 15 ms; when the link is busy only a drag's latest value is kept |
| NAM / IR upload | Under a second | About 10 seconds |

- **USB wins:** if you plug the cable in while connected over Bluetooth, the app moves to USB. Auto-connect and the port list prefer USB.
- **Imports over Bluetooth:** the official app doesn't offer them; this one does. The import dialog says done when the upload is queued, so leave the pedal connected for those seconds.
- **macOS:** the app asks for Bluetooth permission the first time. If you refuse, or Bluetooth is off, it carries on with USB only.
- **Linux:** on distributions whose BlueZ has its MIDI plugin, the app sends through the plugin's port and says so in the activity log. If that fails, see [Bluetooth on Linux](/manager/troubleshooting#bluetooth-on-linux).

## What the app reads

On connect the app reads everything the official app reads:

- the firmware version and product name
- the system settings
- the names of the user NAM and IR slots
- all 99 presets
- the live edit buffer (the sound you hear now, with any unsaved edits)

While it reads, the status says *Reading the pedal…* with a progress bar. The **⟳** button in the top bar reads everything again.

::: info Waiting for the pedal
If the pedal had unsaved edits when the app connected, the app can't tell which slot is active: the pedal has no way to report it. The preset header then says *Waiting for the pedal…* until the next preset change.
:::

## The top bar

| Control | What it does |
|---|---|
| Status | *Searching for pedal…*, *Reading the pedal…*, *Connected*, *Connected · listen only*, *Listening (no output)* or *Replaying · 40%*, with the firmware version once connected. Hover it to see the port |
| **In** / **Out** lights | Blink for every message received from and sent to the pedal |
| Port list | Every MIDI input port, and the pedal over Bluetooth. Pick one to connect to it |
| *Not connected* (in the port list) | Disconnects, and stops auto-connect until you pick a port again |
| **⟳** | Read presets and state from the pedal again (shown when connected) |
| **Listen only** | Never send anything to the pedal ([below](#listen-only)) |
| **Replay capture…** / **Stop replay** | Play back a recorded session instead of a pedal ([Replaying a capture](/manager/activity-log#replaying-a-capture)) |
| **Activity** | Show or hide the [activity log](/manager/activity-log) (also Ctrl+L, ⌘L on macOS) |

In a narrow window the buttons show only their icons; hover one for its name.

## Listen only

**Listen only** makes the app completely passive: no startup reads, no edits, nothing sent. Use it to watch what the pedal, or another editor, does without any interference.

- Turning it off reads everything from the pedal again.
- The app also falls back to listening when it can open the pedal's input but not its output. The status then says *Listening (no output)*; on Windows this usually means the official app has the port.
- Editing, saving, imports and renames all need you to be connected with Listen only off.

## Next

- [Presets](/manager/presets)
- Connection problems: [Troubleshooting](/manager/troubleshooting)
