# Pedal settings

The pedal's global settings that Open Stomp Manager shows and changes: input trim, global EQ, wireless and USB loopback. They are in the **Device and system settings** card at the bottom of the middle column.

## The Device column

| Field | Shows |
|---|---|
| **Product** | The pedal's product name |
| **Firmware** | Its firmware version |
| **Model ID** | The pedal's model ID |
| **App** | The app version and the open-stomp library version |

**Check for updates** sits under the app version (see [Updates](/manager/updates)).

## Settings

| Setting | Range | What it does |
|---|---|---|
| **Input trim** | −10 to +10 dB | The pedal's input level |
| **Wireless** | On / off | Bluetooth MIDI and audio. Needed to [connect over Bluetooth](/manager/connect#over-bluetooth) |
| **Loopback** | On / off | USB audio loopback |
| **Global EQ:** Bass, Mid, Treble | ± around 0 | A tone control that applies to every preset |

- Drag along a slider, click it, scroll over it, or focus it and use the arrow keys.
- The controls are greyed out until the settings have been read, and when you aren't connected with **Listen only** off.

::: warning Global EQ can be out of date
The pedal doesn't report global EQ changes made on the pedal itself over USB. The app's values can be stale until you read the pedal again with **⟳** in the top bar.
:::

## How changes are written

- Each change writes the whole settings record, starting from the record the pedal sent, so values the app doesn't understand are kept.
- Changes made quickly one after another are combined: only the newest settings are written.

::: warning Not yet confirmed on hardware
Settings writes match the official app byte for byte but haven't yet been run on hardware from this app. Back up first: **Export…** → *Everything* (see [Backup and restore](/manager/backup)).
:::

## User slots

The same card lists the 10 user AMP (NAM) and 10 user IR slots. See [NAM models and IRs](/manager/nam-and-irs) to import into them or rename them.

## Restoring settings from a backup

A whole-pedal backup includes the system settings. When you import it, tick **Also restore the system settings** to put them back (see [Backup and restore](/manager/backup#system-settings)).
