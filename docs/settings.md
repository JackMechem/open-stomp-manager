# Settings

Open Stomp Manager's **App Settings** window, and the pedal's own settings it shows when SORAN's firmware is on the pedal: input trim, global EQ, Bluetooth and USB loopback.

A pedal running the Open Stomp firmware has its settings on its own page: see [Pedal Settings](/manager/open-stomp-pedal#pedal-settings).

## The App Settings window

**App Settings** opens with the gear at the top right, or Ctrl+, (⌘, on macOS). The sections are listed on its left; **Esc**, the **×** or a click outside closes it.

| Section | What's in it |
|---|---|
| **Appearance** | The theme, the layout (**Beta**, with a side panel, or **Legacy** with the pages and tools in the top bar), your own colours and CSS, and a CSS file: see [Themes](/manager/themes) |
| **Pedal** | The connection, and the pedal's system settings ([below](#pedal)). Called **Connection** when the pedal runs the Open Stomp firmware ([below](#with-the-open-stomp-firmware)) |
| **Audio** | **Passthrough**: hear the pedal's USB audio through this computer's speakers or another output ([Passthrough](/manager/passthrough)) |
| **Help** | **User Guide**: links to the main pages of this guide. **Keyboard Shortcuts**. **Something Wrong?** with **Report a Problem**, which opens the project's issues on GitHub |
| **Advanced** | **Pedal Communication**: **Listen Only** ([Connect your pedal](/manager/connect#listen-only)) and **Activity Log** ([Activity log](/manager/activity-log)). **Confirmations**: **Ask Again** brings back every question you turned off with *Don't ask again*. **Replay a Capture**: **Replay Capture…** / **Stop Replay** ([Replaying a capture](/manager/activity-log#replaying-a-capture)) |
| **About** | The app and library versions, the update channel and **Check for Updates** ([Updates](/manager/updates)), and links: **Website**, **What's New** (the changelog) and **Source Code** |
| **Firmware** | At the bottom of the list: opens the Install page, to install the Open Stomp firmware or put the original firmware back ([Install the Open Stomp firmware](/manager/install-firmware)) |

## Pedal

**App Settings > Pedal**, or click the connection status in the top bar.

### Connection

The port, **Not connected**, **Read the Pedal Again** and **Connect Over**: see [Connect your pedal](/manager/connect#connection-settings).

### With the Open Stomp firmware

The section is called **Connection**. **Pedal** shows how it is connected, the **Model**, **Port** and **Firmware**, and **Connect Over**. **Pedal Settings** and **Status & Backup** open those pages ([Pedal settings, screen and status](/manager/open-stomp-pedal)).

### The pedal's settings

| Group | Setting | Range | What it does |
|---|---|---|---|
| **Input** | **Input Trim** | −10 to +10 dB | How hot the signal into the pedal is. Turn it down if loud pickups clip |
| **Global EQ** | **Bass**, **Mid**, **Treble** | −50 to +50 | A tone control that shapes every preset, for the room or amp you play through |
| **Wireless & USB** | **Bluetooth** | On / off | Bluetooth MIDI and audio (the pedal's **Wireless** setting). Needed to [connect over Bluetooth](/manager/connect#over-bluetooth) |
| | **USB Loopback** | On / off | USB audio loopback |

- Drag along a slider, click it, scroll over it, or focus it and use the arrow keys.
- The controls are greyed out until the settings have been read, and when you aren't connected with **Listen Only** off. The section then says *Connect your pedal to change these settings.*
- Changes apply at once.

::: warning Global EQ can be out of date
The pedal doesn't report global EQ changes made on the pedal itself over USB. The app's values can be stale until you read the pedal again with **Read the Pedal Again**.
:::

### Device

**Product**, **Firmware** and **Model ID**: what the pedal reported. The app's own version is in **App Settings > About**.

### How changes are written

- Each change writes the whole settings record, starting from the record the pedal sent, so values the app doesn't understand are kept.
- Changes made quickly one after another are combined: only the newest settings are written.

::: warning Not yet confirmed on hardware
Settings writes match the official app byte for byte but haven't yet been run on hardware from this app. Back up first: **Export All…** under the preset list → *Everything* (see [Backup and restore](/manager/backup)).
:::

## User slots

The pedal's 10 user AMP (NAM) and 10 user IR slots are in the **Models & IRs** popup (top bar). See [NAM models and IRs](/manager/nam-and-irs) to import into them or rename them.

## Restoring settings from a backup

A whole-pedal backup includes the system settings. When you import it, tick **Also restore the system settings** to put them back (see [Backup and restore](/manager/backup#system-settings)).

## Where the app keeps its own settings

The theme, your colours and CSS, the CSS file you chose, the EQ view, whether the activity log is open and the
passthrough's devices and volume, the effect **Library channel** and the questions you turned off with *Don't ask again* are kept by the app on this computer. The update channel and **Connect Over** are kept in the app's config folder. None of them are stored on the pedal.
