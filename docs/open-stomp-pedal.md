# Pedal settings, screen and status (Open Stomp)

The **Shells**, **Pedal Settings**, **Screen** and **Status & Backup** pages, with a pedal running the [Open Stomp firmware](/manager/open-stomp), and pedal data backups.

## Shells

A shell draws the pedal's screens. The sound and your presets stay the same with any of them. **Shells** in the top bar shows with firmware that has shells; with older firmware the New Interface's settings are in **Pedal Settings > Display**.

**On the Pedal** lists **Original** (always there), **Experimental** (by psicojimi, part of the firmware) and the shells you installed.

- **Use** switches to a shell. **In Use** marks the one on the pedal's screen.
- The bin removes a shell. If it was in use, the pedal shows Original.
- A click on a shell opens its page: a picture, details, and its settings, which you can change while it is in use. **Reset These Settings** puts them back to how the shell starts. **Reset All Settings** in Pedal Settings leaves shells and their settings alone.

**Library** has the shells you can install without a file: **Experimental** again after you removed it, and two that come with the Manager, **Big Stage** and **Dashboard**. **Update** shows when the Manager has a newer version than the pedal.

**Install from File…**: pick an `.osshell` file. The Manager checks it and shows its name, author, version and settings, or says why it can't be installed. A shell with the same ID is replaced and keeps its settings. Installing needs the USB cable; everything else, and installing Experimental again, works over Bluetooth too.

- A shell that fails is stopped, and the pedal shows Original. **Use Again** tries it once more. The pedal also tries it again when you switch it on, but not after three failures.
- A shell made for older or newer firmware, or for another pedal, stays in the list but can't be used.

## Pedal Settings

The settings in the pedal's own **Settings**. What each setting does: [Settings](/firmware/settings) in the firmware's guide.

The Manager keeps the groups and names the pedal had before firmware 1.2.0, so they don't always match the pedal's newer cards (**Sound**, **Appearance**, **DSP and Overloads**, …): **Audio > Overload protection** here is **DSP and Overloads > Overload Protection** on the pedal, for example.

::: warning The newest settings aren't in the Manager yet
The Manager doesn't show these firmware settings yet. Change them on the pedal:

- 1.2.0: **Exact Battery Level** (**Power**)
- 1.2.1-beta.1: **Input De-emphasis** (**Sound**), **Block Controls** and **Dial Position** (**Appearance**), **Double Press Resets** (**Knob and Buttons**), and on the Tiny Stomp **Settings + Save Icons** (**Knob and Buttons**)
:::

- Pick a group on the left. The page shows only the groups this pedal has: the Tiny Stomp has **Menu** and no **Footswitch Lights** or **Buttons**; **Expression Pedal** shows on every pedal from build 124 (firmware 1.2.0), and before that while the pedal has one in use (the full Dual Stomp); groups a newer build adds show once the pedal reports them.
- Changes apply at once. The pedal writes them to its memory a second after the last change: meanwhile the page says *Writing to the pedal's flash a second after the last change…*, and a dot marks each setting not written yet.
- Settings are greyed out while the Manager reads them (*Reading the pedal's settings…*) and while the pedal is busy.

| Group | In the Manager |
|---|---|
| **Footswitches** | Mode, Tap both, Hold both, Hold time, the cycle, Looper, After a preset, Stomp: left / right, Wrap around, At power-on, and the loaded preset's **Per Preset** footswitches ([below](#per-preset)) |
| **Menu** | Tiny Stomp only: how the knob opens the menu, the footswitches in menus, Double press opens it |
| **Mixer** | Guitar, Playback, Looper and Drums levels, and Level meters (build 92). The **Mixer** popup in the top bar has them too, with the preset's own level |
| **Footswitch Lights** | Lights, Colours (by mode or yellow), each mode's colour, Looper lights, Tuner lights, Brightness, Unlit lights |
| **Buttons** | What each button does, alone or together ([below](#buttons)) |
| **Chain** | Overload guard, Guard: limit, Overload: wait after switch, Wait: length, Wah in fixed chains, Tails across presets |
| **Amp and Cab** | New Amp: Engine and New Cab: Length, what a new preset or a block added to a free chain starts with. Saved presets keep their own. Normalize level (firmware 2.0.0 on): how loud Learn Normalize sets models; changing it moves every normalized model |
| **Expression Pedal** | From build 124 (firmware 1.2.0): **This preset: Follow Global**, then a card for each pedal with what it moves (**At heel**, **At toe**, **Where**), **Calibrate** and **Remove Pedal**, and **Add a Pedal**. Older builds: on or off, which slot it moves now, its button, the heel and toe ends, and **Slot A** / **Slot B** with **Map on the Pedal** and **Clear**. On the Tiny Stomp (build 122): the **Exp / Ctrl jack**, **Wiring**, **Footswitch** and **Footswitch 2 (ring)** |
| **Looper** | Position, After recording, Loop level, how the buttons and footswitches reach it, Stop, Record starts, Sync to drums, Overdub decay, Undo |
| **Drums** | **Start** / **Stop** and their state, then Pattern, **Tempo** (a slider, 40 to 240 BPM), Level, Tempo follows tap, Delay + Reverb buttons and how they start, and **Tap Tempo**: click **Tap** in time, at least twice |
| **Tuner** | Output while tuning, Reference A4 |
| **Global EQ** | An EQ on the output, after every preset ([below](#global-eq)) |
| **Display** | Theme, preset name size, chain tiles, Home screen (Performance or Chain) and tile labels (icons or names; firmware 1.1.2-beta.4 and later), the footswitch bar, DSP load, DSP on blocks, battery, and more |
| **Theme Colours** | The colours of the pedal's screen ([below](#theme-colours)) |
| **Knob and Lists** | Knob direction, fast turning, hold to move a block, how lists load and open, what turning on the Performance Home loads |
| **Audio** | Input trim, Overload protection (Off, Lighten first or Switch blocks off; on / off with older firmware), Protection: act after, DSP limit warning, Warning: after, Pedal sound to outputs, Output (Mono or Stereo) |
| **MIDI** | Receive on, Send on, PC offset, Clock sets the tempo, Delays at a load, Send the pedal's changes, each message it sends (**Send:** Program change, Scenes, Blocks, Tuner, Tap tempo, MIDI clock, Mapped CCs), USB MIDI, Bluetooth MIDI, MIDI thru |
| **MIDI CCs** | The CC maps and MIDI Learn ([below](#midi-ccs)) |
| **Bluetooth** | Bluetooth, Bluetooth audio, and the pedal's Bluetooth name: up to 12 characters after "Open Stomp", to tell several pedals apart (firmware build 178 and later). Saving it restarts the pedal's Bluetooth |
| **USB** | What USB audio records and its level, playback level, Playback follows knob, Screen sharing |
| **Power** | Charge from computer, Low battery warning |
| **Info** | What the pedal reports, as on the Status & Backup page ([below](#status)) |
| **Storage** | What fills the pedal's flash memory. **Manage** (firmware build 194 or later): everything you put on the pedal, what takes the most first, with the presets that use it. Tick what you don't need and click **Delete**. It opens by itself when something doesn't fit, says how much room that needs, and installs it once there is enough. **Overview**: by kind, to scale. **What Is Where** (firmware build 196 or later): each NAM model, fitted filter, IR, effect and shell where it is stored, by name, the room between them, and what takes the most. **Map**: in its real order, and what an Open Stomp update or SORAN's official firmware writes over. **Firmware**: what its code space holds, and the effects loaded in this preset. Only **Manage** changes the pedal |
| **Doom** | Play Doom on the pedal, with your own game file (USB, firmware 1.2.2-beta.7 and later): [controls and how it works](https://open-stomp.dev/firmware/doom). Quitting it, or switching the pedal off and on, brings Open Stomp back |
| **Reset All Settings** | ([below](#reset-all-settings)) |

### Global EQ

**Global EQ** switches it on or off. **Curve** has a **Preset** list of the pedal's curves (it shows the one the values match, or **Custom**) and the EQ's curve: drag a point, scroll over a peak to change its Q, double-click a point for 0 dB. The bands' controls follow.

### Per Preset

A footswitch whose Stomp job is **Per Preset** (the right footswitch's default from firmware 1.1.2-beta.2, so 1.2.0) flips one setting of the loaded preset between two values. Under the footswitch settings, each Per Preset footswitch has a row: pick the setting (a block's On / Off, its Type, any of its controls, the Amp's model or the Cab's IR), then its **1st** and **2nd** values. **Not mapped (Hold to map)** shows until one is picked. The mapping is part of the preset: the preset shows as edited, and saving it keeps the mapping. On the pedal, hold the footswitch to map it there.

### MIDI CCs

Any CC number to any control: one map for the whole pedal, and one per preset.

- Each row is one entry: **CC** (0–127), **Control**, **At 0** and **At 127** (the value at CC 0 and 127, in % of the control's range; the range turns round when At 0 is higher), **Channel** (firmware 1.1.2-beta.2 and later, so 1.2.0: **Receive** listens on the pedal's Receive on channel, or a channel of its own) and **Where**: **Global** or **This preset**. The bin removes it.
- The last row adds an entry: fill it in and click **+**.
- A preset's entries for a CC replace all of the global map's for that CC while the preset is loaded; they are saved with the preset. **Nothing** in a preset entry silences the global map's CC.
- **MIDI Learn**: select a control on the pedal's screen, then move a knob on your controller. **Stop MIDI Learn** ends it. **MIDI learn on the pedal adds to** sets which map it fills.
- Before build 124, the full Dual Stomp's expression pedal is mapped the same way, as **Exp A** (128) and **Exp B** (129), or learnt by moving the pedal while MIDI Learn is on. At 0 is the heel, At 127 the toe. From build 124 it has its own cards in **Expression Pedal**.
- With nothing assigned, the page says the fixed CCs still work (80–87 blocks, 64 tap, 68 tuner, 69 scene, …). See [MIDI, Bluetooth and USB audio](/firmware/midi-bluetooth-usb).

### Buttons

What each of the pedal's buttons does, or several pressed together. The footswitches are under **Footswitches**.

- Each action (Back, Settings, Save, Global EQ, Home page, Looper, Drums, Tuner, Tap tempo, presets, scenes, Footswitch mode, each block's page and on/off) shows its buttons, for example **EQ + Mod**, or **None**.
- **Listen on the Pedal**: the pedal waits for you to press the button or buttons for this action (*Press the button(s) on the pedal…*). **Stop** ends it.
- **Choose…**: tick the buttons here, then **Set** (or **Cancel**).
- A set of buttons another action has is swapped with it. **Back** and **Settings** always keep a button.
- **Block buttons**: whether a block's button opens its page or switches it on and off.
- **Reset the Buttons** puts every button back as the pedal came, after asking. Beside it: how many differ.

### Drums

**Drums** shows *Playing* or *Stopped*, with **Start** / **Stop**, then the drum settings. See [Tuner, Looper and Drums](/firmware/tuner-looper-drums).

### Theme Colours

The colours of the pedal's screen, and which theme is in use.

- Click a colour to change it. Changing one makes a **Custom** theme from the one in use.
- The block colours (Gate to Reverb) show **Default** while they keep their usual colour; their **Default** button puts that back.
- **Copy the Theme in Use to Custom** makes the theme in use the Custom theme, to edit it.
- Pick the theme itself in **Display > Theme** (on the pedal: **Appearance**).

### Reset all settings

**Reset All Settings** puts every setting back to how the firmware starts, after asking. Presets, models and IRs stay; the theme and its custom colours are reset too. The page says how many differ now.

## Screen

The pedal's screen, live, with its controls. *Over USB only.*

- The pedal must have **Screen sharing** on (**Pedal Settings > USB**, or on the pedal: **Settings > USB and Bluetooth > Screen Sharing**). If it is off, the page says *Screen sharing is off.* with **Turn On Screen Sharing**.
- The screen sits in a drawing of your pedal. Click its knob, buttons and footswitches to work the pedal, or drag round the **EDIT** knob to turn it; hold the knob down to hold it (moves a block on Home). Clicking both footswitches taps them; holding them holds them. The block buttons light to show which blocks are on, but can't be pressed from here: switch blocks on the Sound page.
- On the Tiny Stomp, **On the Tiny Stomp's screen** adds **Back**, **Hold**, **System**, **Save** and **EQ**.
- The keyboard works the pedal while this page is shown (not while you type a note):

| Key | On the pedal |
|---|---|
| ← or ↑ | Turn the knob left |
| → or ↓ | Turn the knob right |
| The mouse wheel over the screen | Turn the knob |
| Enter | Press the knob |
| H | Hold the knob |
| Backspace or Esc | Back |
| [ and ] | Press the left or right footswitch |
| \\ | Tap both footswitches |

### Screenshots

**Screenshot**, beside the pedal: write a note if you like, then **Save Screenshot** (or Ctrl+S). The picture goes to `Pictures/Open Stomp` (your home folder's `Open Stomp` without a Pictures folder) as `Open Stomp <date> <time>.png`, with the note beside it as a `.txt` that also records the firmware version.

**Your Screenshots** lists them, newest first, with their notes. **Open Folder** opens the folder; **Delete** deletes one, after asking.

When the screen can't be shown the page says why:

| It says | Do this |
|---|---|
| *The screen can be shown over USB only.* | Connect the USB cable |
| *Screen sharing is off.* | **Turn On Screen Sharing** |
| *This version of the Open Stomp firmware can't share its screen…* | Update the firmware |
| *The pedal can't share its screen right now. Restart it and try again.* | Switch the pedal off and on |
| *The pedal's screen couldn't be read. Reconnect it and try again.* | Unplug and plug it in |

## Status

The **Status & Backup** page: click the pedal's name in the top bar, or **Status & Backup** in **App Settings > Connection**. **Back to …** returns to the page you came from.

**Crash Log** lists the crashes and hangs the pedal has saved (firmware build 171 or later), the newest first: which build, how long it had run and the DSP load. **Copy for Bug Report** copies them as the pedal tells them, so you don't have to photograph its screen; **Save…** writes them to a file, and **Delete…** empties the list on the pedal.

**Update Mode** (firmware build 202 or later) says whether the pedal's update mode is whole: the pedal checks it at each start. If it is damaged, repair it here before you install any firmware. The pedal has a spare copy of it, puts that in its place and checks the result. It needs the USB cable and takes a few seconds.

### Pedal

What the pedal reports: **Connected on** (USB or Bluetooth and the port), **Firmware**, **Uptime**, **Battery** (% and volts), **Charging** (*Yes*, *No* or *Paused (computer)*), **USB power**, **Computer**, **USB audio**, **DSP load** (now and the highest), **Overloads**, **Input peak**, **Presets saved**, **Amp model**, **Cab IR**, **Looper** and **Bluetooth** (its state, and errors, resent and lost messages). Warnings appear when something failed: *Input converter: Calibration failed*, *Memory settings: Not applied (error)*, *Screen buffer: Unavailable*.

### Pedal data

A copy of the pedal's NAM and IR slots, presets, settings, installed effects and shells, in one `.osdata` file in `Documents/Open Stomp/Data`. SORAN's firmware erases most of them, so back up before installing it and put the data back after returning to Open Stomp ([Your data when you switch firmware](/manager/install-firmware#your-data-when-you-switch-firmware)).

The section is **Pedal Data**. It needs the USB cable, and Open Stomp build 66 (back up) or 67 (put back) or later; the section says so when they are missing.

- **Back Up Data** reads the pedal into a new file: *Reading the pedal's data: 40%*, then *Checking what was read*, then *Saved the pedal's data to …*. **Stop** cancels it; nothing is saved.
- **Open Data Folder** opens the folder.
- **Backups on This Computer** lists the newest three (**Show All** for the rest): when, the model, **This pedal** for this pedal's own, how many presets, NAM models, IRs, effects and shells, the firmware and the file, with **Restore…** and **Show in Folder**. A file that can't be used says why.

To put a backup back:

1. Click **Restore…** on a backup in the list, or **Restore from File…** for another `.osdata`.
2. The panel shows **File**, **Made**, **Pedal** and **Holds**: *This replaces all of the pedal's NAM and IR slots, presets and settings, and its installed effects and shells, with the backup's. Blocks that are already the same are left alone.* A backup made before 0.13.2 has no effects and shells: the panel then says what happens to those on the pedal. One made with firmware build 196 or later also goes on a pedal with older firmware: it is converted first, and the panel lists what can't go there.
3. A backup of another pedal, or of another model, is said in a warning; tick **Put it on this pedal anyway.** to go on. So is one the pedal can't say is its own.
4. Click **Put the data back**. The bar shows *Putting the data back: 40 blocks written, 12 already the same*, then *Checking the pedal's data*.
5. When it says **Done. Switch the pedal off and on now, before changing anything on it.**, do that. Until it restarts the pedal doesn't save its settings, and the Manager sends it nothing else.

**Choose Another** picks another file; **Cancel** closes the panel.

### Remote

The pedal's knob, buttons and footswitches as buttons, as on the [Screen](#screen) page, with the name of the page the pedal shows now.

### Display Speed (Advanced)

Under **Diagnostics**: how the pedal draws and sends its screen, for testing: **Framebuffer memory**, **Delay line memory**, **Panel DMA** and **Send only changed pixels** (saved like settings but not on the pedal's Settings page), what is in use, and timings. **Read perf** asks the pedal for its figures; **Run bench** turns the edit knob on the screen shown back and forth (**Bench steps** times) and times each redraw; **Clear worst** resets the worst times kept while the page is open. **Counters** lists audio, USB and battery counters.

Leave these alone unless you are asked for them in an issue.

### Console

Sends a line of the pedal's text protocol (`help` lists it) and shows the replies. Type a line and press Enter or **Send**; ↑ and ↓ go through what you sent before. Most users never need it.
