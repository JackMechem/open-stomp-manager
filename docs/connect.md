# Connect your pedal

How Open Stomp Manager finds the pedal over USB or Bluetooth, what it reads when it connects, and where the connection settings are.

## Over USB

1. Plug the pedal in over USB and start the app, in either order.
2. The app finds the pedal by its MIDI port name, **JME STOMPBOX**, and connects by itself.
3. Wait for the status in the top bar to change from **Reading Pedal** (with a percentage) to **Connected**. Over USB this takes well under a second.

- If you unplug and replug the pedal, the app reconnects by itself.
- No driver is needed on any system.

::: warning Windows
A MIDI port can be open in only one program at a time. Quit the official Stomp Manager first.
:::

## Over Bluetooth

1. On the pedal, turn on its **Wireless** setting (you can also do this in the app: **App Settings > Pedal > Bluetooth**).
2. Start the app. It finds the pedal without pairing.
3. The status shows a Bluetooth sign, and **App Settings > Pedal > Port** shows **JME STOMPBOX (Bluetooth)**.

Everything works as over USB: editing, presets, saving, settings, looper, drums, tuner and imports. The differences:

| | USB | Bluetooth |
|---|---|---|
| Startup sync | Under a second | About 20 seconds (every reply takes about 0.1 s) |
| Knob drags | Every change sent | At most one message every 15 ms; when the link is busy only a drag's latest value is kept |
| NAM / IR upload | Under a second | About 10 seconds |

- **USB wins:** if you plug the cable in while connected over Bluetooth, the app moves to USB. Auto-connect and the port list prefer USB.
- **Imports over Bluetooth:** the official app doesn't offer them; this one does. The import dialog says done when the upload is queued, so leave the pedal connected for those seconds.
- **Backing up the pedal for the Open Stomp firmware** needs a USB cable (see [Install the Open Stomp firmware](/manager/install-firmware)).
- **macOS:** the app asks for Bluetooth permission the first time. If you refuse, or Bluetooth is off, it carries on with USB only.
- **Linux:** on distributions whose BlueZ has its MIDI plugin, the app sends through the plugin's port and says so in the activity log. If that fails, see [Bluetooth on Linux](/manager/troubleshooting#bluetooth-on-linux).

## What the app reads

On connect the app reads everything the official app reads:

- the firmware version and product name
- the system settings
- the names of the user NAM and IR slots
- all 99 presets
- the live edit buffer (the sound you hear now, with any unsaved edits)

While it reads, the top bar says **Reading Pedal** with a percentage, and the middle of the window says **Reading Your Pedal** with a progress bar. **App Settings > Pedal > Read the Pedal Again** reads everything again.

::: info Waiting for the pedal
If the pedal had unsaved edits when the app connected, the app can't tell which slot is active: the pedal has no way to report it. The middle of the window then says **Waiting for the Pedal** until you change preset on the pedal.
:::

## The connection status

The status sits in the top bar, left of the **App Settings** gear.

| Status | Meaning |
|---|---|
| **No Pedal** | Nothing connected. The app keeps looking |
| **Disconnected** | You pressed Disconnect. The app doesn't look until you press **Connect** |
| **Reading Pedal 40%** | Connected, reading presets and settings |
| **Connected** | Ready. **SORAN pedal** is shown before it (every SORAN model reports the same name), and **USB** or **Bluetooth** after it |
| **Listen Only** | Connected, but the app sends nothing ([below](#listen-only)) |
| **Replaying 40%** | Playing back a capture instead of a pedal, with a stop button beside it ([Replaying a capture](/manager/activity-log#replaying-a-capture)) |

- The plug button beside it disconnects: the Manager lets go of the pedal, so another program can use it, and leaves it alone until you press **Connect**. If the pedal is in the middle of an import or a save, that finishes first. The next time you start the Manager it connects by itself again.
- Hover the status to see the port. Click it to open **App Settings > Pedal**.
- In a window narrower than about 1100 px, **USB** / **Bluetooth** is hidden; the icon stays.
- A pedal running the Open Stomp firmware shows a different status: see [Open Stomp firmware](/manager/open-stomp#connecting).

## Connection settings

**App Settings > Pedal > Connection** (the gear at the top right, or Ctrl+,):

| Control | What it does |
|---|---|
| The sentence under **Connection** | *Connected over USB.*, *Connected over Bluetooth, listening only.* or *No pedal found…* (while replaying, the note above says *Replaying a capture: nothing is sent to the pedal…*) |
| **Port** | Every MIDI input port, and the pedal over Bluetooth. Pick one to connect to it |
| **Not connected** (in the port list) | Disconnects, and stops auto-connect until you pick a port again |
| **Read the Pedal Again** | Read presets and state from the pedal again (shown when connected) |
| **Connect Over** | **Auto** (USB when the cable is plugged in, otherwise Bluetooth), **USB** or **Bluetooth**. Only for pedals on the Open Stomp firmware; kept between runs |

The rest of **App Settings > Pedal** is the pedal's own settings: see [Settings](/manager/settings#pedal).

## Listen only

**App Settings > Advanced > Listen Only** makes the app completely passive: no startup reads, no edits, nothing sent. Use it to watch what the pedal, or another editor, does without any interference.

- Turning it off reads everything from the pedal again.
- The app also falls back to listening when it can open the pedal's input but not its output. The status then says **Listen Only** even with the switch off; on Windows this usually means the official app has the port.
- Editing, saving, imports, moves and renames all need you to be connected with Listen only off. Dialogs say *If it is connected, turn off Listen Only in Settings* when that is what stops them.

## After a replay

Replaying a capture disconnects the pedal and stops auto-connect. When the replay ends, pick the pedal in **App Settings > Pedal > Port** to connect again.

## Next

- [Presets](/manager/presets)
- Connection problems: [Troubleshooting](/manager/troubleshooting)
