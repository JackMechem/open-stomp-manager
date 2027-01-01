# Open Stomp firmware

Open Stomp Manager 0.11 and newer install the [Open Stomp firmware](/firmware/) and edit a pedal that runs it: the
Dual Stomp Lite, the Dual Stomp and the Tiny Stomp.

## Installing it

**App Settings > Firmware** opens the **Install Firmware** page. Read the firmware's [Install](/firmware/install) first: it is
unofficial firmware, at your own risk. The page walks you through:

1. **A backup of the pedal's flash**, read from the pedal's stock firmware (SORAN's V1.1.1, or another stock version) (16 MB, a few minutes, nothing is written).
   It is your way back to stock, and the safety check is made against it. Keep it private: it holds your unit's
   identifiers.
2. **The firmware file.** The page downloads the newest Open Stomp release into `Documents/Open Stomp/Firmware` and
   marks it **newest release** in the list. When there's a newer [beta](#betas), a second box offers it. Any other
   file in that folder (or one you choose) works too.
3. **The safety check**: the update is replayed against your backup, and the install only goes ahead if it changes
   nothing but the app.
4. **Update mode**: power the pedal off, hold both footswitches, and power it on.
5. **The install** (a few seconds), then power-cycle the pedal.

On Linux the AppImage needs USB access set up once: the page offers **Set up USB access** (the .deb and .rpm do it
when they install).

Every step, button and message of the Install page, skipping the backup, and what to do when an install stops:
[Install the Open Stomp firmware](/manager/install-firmware).

## Updates

The Manager looks for a new Open Stomp release when it starts, and when you press **Check for Updates** (App Settings >
About). When the pedal runs an older one, the top bar says so next to the firmware version (**1.2.0 available**), and
an arrow button opens the Install page. The file is downloaded into the Firmware folder and checked against the
release's SHA-256 first.

Nothing is ever installed by itself: installing always takes the Install page and the pedal in update mode. If a
release needs a newer Manager, the top bar says that instead.

### Betas

New firmware features come out first as **betas** (pre-releases, versions like `1.2.1-beta.1`), for anyone who wants
to try them early and report problems. A beta may have bugs, and you can go back to the stable release at any time.

- **Install page:** when there's a beta newer than the stable release, a second box shows it with **Download the
  Beta**. It's then in the Firmware folder, marked **beta**, and installs like any other file.
- **Top bar:** a new beta is mentioned there only on the **Beta** [update channel](/manager/updates#update-channel-stable-or-beta)
  (App Settings > About). A new stable release is mentioned to everyone.
- **Going back:** install the stable release from the Install page the same way. Your presets stay; settings and
  effects only the beta has are ignored by the older firmware.

A beta's file carries the plain version and its build number (`1.2.1 build 160` for `1.2.1-beta.1`): the build number
tells betas and the final release apart.

### Firmware newer than the Manager

When the pedal runs firmware newer than this Manager was made for, the top bar says **newer than this Manager** next
to the firmware version, with a warning button that takes you to App Settings > About to update the Manager. Everything
the Manager already knows keeps working, but newer features may not show or work until you update it. A firmware
release says which Manager it was made for; installing it with an older Manager is allowed, with the same warning.

## The pages

With a pedal on Open Stomp connected, the Manager shows its own pages instead of the editor for SORAN's firmware,
with the pedal's presets beside them. The page tabs are in the top bar, followed by **Tuner**, **Looper**, **Drums**
and **Mixer**, which open popups.

![The Sound page: a free chain of eleven blocks, the Amp's controls below](./images/open-stomp-sound.png)

- **Sound**: the preset in use, its chain in order and the selected block's controls. Click a block to edit it,
  click its light to switch it on or off, drag it to move it. Free chains: add and remove blocks here. Scenes switch
  in place, and **Save** stores all four. The Amp shows **Engine** (Native NAM A2 Lite or Fitted Filter) when its model has a
  fitted filter, otherwise a **Make Fitted Filter** link; the Cab has **Length** (Full, 43, 21, 11 or 5 ms; the pedal
  itself labels Full with the IR's length and lists only the shorter ones).
- **Mixer** (Open Stomp build 92 or later): a popup with the levels side by side, from **Mixer** in the top bar. See [Mixer](#mixer) below.
- **Tuner**, **Looper** and **Drums**: popups from the top bar, like the pedal's own pages. The Looper popup is on the [Sound](/manager/open-stomp-sound#looper) page's guide.
- **Presets** (beside every page): the presets in use; click one to load it. **New Preset** at the foot makes one in
  the first empty number. Right-click or **⋯** to save the current sound there, rename, export or delete.
  **Import…** and **Export All…** sit under the list. An export takes the preset's NAM model and IR with it, so it can
  go onto another pedal.
- **Models & IRs**: the 100 NAM slots and 100 IR slots, grouped by model. Import, replace or empty a slot, **Try a
  File** to hear one without saving it, or **Import Pack** (a zip or a folder) into the free slots. Which files work:
  [Your own amp models and IRs](/firmware/amp-models-and-irs).

  ![Models & IRs: the amp models and cab IRs on the pedal, grouped by model](./images/open-stomp-models.png)

  **Fitted filters** (Open Stomp build 73 or later, over USB): the Amp's **Fitted Filter** engine plays a lighter
  version of a model, fitted to it and saved in the model's slot, with about a quarter of the processor. Each NAM slot
  says **Fitted filter** when it has one, and its **⋯** menu has **Make Fitted Filter** when not; **Make Fitted Filters** makes every missing
  one, one after another (**Stop** abandons the one in progress; those already made stay). The Manager reads the model
  from the pedal, plays its test signal through the pedal's own NAM engine, fits the filter to that on this computer
  (10 to 60 seconds per model, depending on the computer) and writes it beside the model. Replacing the model in the
  slot leaves the old fitted filter unused: make it again. What it is and how close it gets: [Fitted
  filters](/firmware/amp-models-and-irs#fitted-filters).

- **Modules** (Open Stomp build 77 or later): the effects the OD/FX, Mod, Delay and Reverb blocks can be. See
  [Effect modules](#effect-modules) below.
- **Pedal Settings**: everything in the pedal's Settings, grouped the same way, with the Global EQ's curve, the
  custom theme's colours and the MIDI CC maps. Changes apply at once. **Audio > Output** (build 77): **Mono** sends
  the same sound to both outputs, as before; **Stereo** keeps a stereo effect's left and right apart. **Drums**:
  **Start** / **Stop**, the **Tempo** (40 to 240 BPM) and **Tap Tempo**: click **Tap** in time, at least twice.
  **Expression pedal**: from build 124 (firmware 1.2.0) a card for each pedal, with what it drives (control, **At
  heel**, **At toe** in % of its range, and **Where**: Global or This preset), **Calibrate** and **Remove Pedal**;
  **Add a Pedal** adds one, and **This preset: Follow Global** sits above them. Older builds (full Dual Stomp) show
  **Slot A** and **Slot B**, with **Map on the Pedal** (build 89 or later) and **Clear**.
- **Screen**: the pedal's screen, live, with its knob, buttons and footswitches on screen (or on your keyboard and
  mouse wheel). **Save Screenshot** saves the screen as a picture in `Pictures/Open Stomp`, with an optional note
  beside it. Over USB only, with the pedal's **Screen Sharing** on (the page offers to turn it on).
- **Status & Backup** (click the pedal's name in the top bar): the pedal's Info, a console for its text commands, and
  pedal data backups.

Each page in detail:

- [Sound and presets](/manager/open-stomp-sound): the Sound page, the preset list, and preset exports.
- [Models, IRs and modules](/manager/open-stomp-models): Models & IRs, packs, fitted filters, and the Modules page.
- [Pedal settings, screen and status](/manager/open-stomp-pedal): Pedal Settings, Screen, Status & Backup and pedal data backups.

What each block, setting and footswitch does on the pedal itself is in the firmware's guide:
[The blocks](/firmware/blocks), [Settings](/firmware/settings), [Presets and scenes](/firmware/presets-and-scenes).

## Connecting

The Manager finds a pedal running Open Stomp by itself, over USB first (the pedal's own USB serial port), then over
Bluetooth (the pedal shows up as **Open Stomp**; turn on **Pedal Settings > Bluetooth > Bluetooth**). It doesn't use
the MIDI port list in **App Settings > Pedal**: that is for SORAN's firmware. **Connect Over** (in **App Settings >
Connection** once it is connected) chooses **Auto** (USB when the cable is plugged in, otherwise Bluetooth), **USB**
only or **Bluetooth** only.

The top bar then shows, after the page tabs and the popup buttons:

- **DSP** and a percentage: the pedal's processor load (highlighted from 90 %).
- The battery (**Battery** or **Charging** and a percentage), with a charging sign while it charges (highlighted at
  10 % or less). Hover it: *Charging*, *Charging paused (computer)* or *Battery*.
- The pedal's model (**Dual Stomp**, **Dual Stomp Lite** or **Tiny Stomp**), **Open Stomp** and its version, and
  **USB** or **Bluetooth**. Click it to open the **Status & Backup** page.
- An arrow button when a newer release is out ([Updates](#updates)), or a warning button when the firmware is newer
  than this Manager ([below](#firmware-newer-than-the-manager)).

The refresh button (**Read the Pedal Again**), left of the **App Settings** gear, reads the slots, presets and
settings from the pedal again.

While the Manager works on the pedal (an import, a save, a backup), a bar at the top of the page says what it is doing, with
progress, and **Stop** when it can be stopped. Afterwards it shows the result until you close it with **×**. Most
buttons are greyed out while the pedal is busy.

Over Bluetooth the pedal reports once a second instead of five times, and these need the USB cable: the
[Screen](/manager/open-stomp-pedal#screen) page, [pedal data](/manager/open-stomp-pedal#pedal-data) backups and
restores, [preset exports and imports](/manager/open-stomp-sound#export-and-import),
[fitted filters](/manager/open-stomp-models#fitted-filters), [installing a module](/manager/open-stomp-models#modules) on
firmware before build 191, installing a shell and [installing firmware](/manager/install-firmware). Everything else works over Bluetooth.

On Linux the Manager needs permission to open the pedal's USB port. If it doesn't have it, a box says *This computer
doesn't let the Manager use the pedal's USB connection* and offers **Set up USB access**: see
[Troubleshooting](/manager/troubleshooting#usb-access-on-linux).

## Mixer

From Open Stomp build 92 **Mixer** in the top bar opens a popup that sets the level of each sound the pedal mixes, one fader each:

- **This Preset > Level**: the preset's own volume, -24 to +12 dB in half dBs. It is saved with the preset (the preset
  shows as edited until you save it) and also sets the level of USB recording when **Record** is Processed. Old
  presets play at 0 dB. With no preset loaded the fader is greyed. The Sound page shows it beside the preset's
  number when it isn't 0 dB.
- **Every Preset > Guitar**: the chain's sound to the outputs, -40 (**Off**: muted) to +6 dB. It doesn't change what USB records
  or what the looper records.
- **Every Preset > Playback** (USB and Bluetooth audio), **Looper** and **Drums**: the same settings as in **Pedal Settings** (USB,
  Looper and Drums).

The master knob still sets the volume of everything. Drag a fader's cap, click its groove, scroll over it or use the
arrow keys (Page Up and Page Down for bigger steps); a double-click puts it back to its usual value, marked by the
line across its groove. The pedal has the same levels in **Settings > Mixer**, and **Pedal Settings > Buttons > Mixer**
can give the pedal's Mixer page a button of its own.

**Level meters** (also **Pedal Settings > Display > Level meters**) shows a meter beside each fader: the chain's
output for This Preset and Guitar, and playback, the loop and the drums for the others; an **Input** meter, the
pedal's input after its trim, shows first. The bars run from -48 to
0 dBFS: green, yellow above -12 and red above -3, with the highest level held for a second. On the **Sound** page each
block's tile then has two slim bars at its right edge, its input and its output (dim while the block is off). The
pedal shows the same bars on its screen.

## Effect modules

All about the Modules page: [Models, IRs and modules](/manager/open-stomp-models#modules).

From Open Stomp build 77 every OD/FX, Mod, Delay and Reverb type is an effect module: the ones that come with the
firmware (built in) and any you install, written by anyone with the firmware's effect SDK and shared as `.osfx` files. What they
are and what the pedal checks: [Effect modules](/firmware/effect-modules).

The **Modules** page has two tabs. **On the Pedal** lists every module on the pedal, with its block, mono or stereo,
its size, about how much of the pedal's processor it takes, and where it comes from (**Built-in**, **From a file**,
**Not installed** or **Replaced**). **Library** lists the effects in the
[Open Stomp effects library](https://github.com/JackMechem/open-stomp-effects). Click an effect for its own page, with
its knobs. The page shows only when the pedal has modules.

- **Install from File…** takes an `.osfx` file. The Manager reads it first and shows what it is (name, block, ID,
  author, version, knobs); **Install** sends it, over USB only. Installing a module with the same ID as one on the
  pedal replaces it; the dialog warns when the pedal's copy is a newer version than the file. A module with a built-in
  effect's ID (`os.chorus`, ...) plays in that built-in effect's place (it shows as **Replaced**).
- On the **Library** tab, **Install** downloads an effect, checks it against the library's SHA-256 and then shows it as
  **Install from File…** shows a file. When the library has a newer version of one on the pedal, it offers **Update to
  …**; one the pedal has says **On the Pedal**. **Library channel** picks the list: **Follow the Manager** (the
  Manager's [update channel](/manager/updates#update-channel-stable-or-beta)), **Stable** (the library's newest
  release) or **Beta** (also the effects added since, from its main branch). Without a network the Manager uses the
  copy of the stable library it was built with, and says so under the list. **Refresh Library** reads the library
  again.
- Delete removes any module, built-in ones too (the bin on its row, or **Delete from Pedal** on its page). A deleted
  built-in effect stays on the page as **Not installed**: its **Install** puts it back with no file needed (it comes
  with the firmware), and **Install All N Built-in Effects** puts back every one.

On the Sound page an installed module comes after the built-in types in its block's **Type** list, and its own knobs
show below it, with its author and version. A preset that uses a module the pedal doesn't have shows **Missing** and
the module's number: the block lets the sound through unchanged until you install the module or pick another type.

## Pedal data backups

**Back Up Data** (on the Status & Backup page and the Install page) saves the pedal's NAM and IR slots, presets,
settings, installed effects and shells into one `.osdata` file in `Documents/Open Stomp/Data`. **Restore from File…** puts one back, over USB. More:
[Pedal data](/manager/open-stomp-pedal#pedal-data).

The Install page asks for one before you go back to SORAN's firmware, because the stock firmware overwrites part of
Open Stomp's storage, and offers to put it back when you return to Open Stomp.

## Going back to stock

On the Install page, choose **Restore the Original Firmware** to put back everything the stock firmware uses,
exactly as it is in your flash backup, or install SORAN's official update file the same way as Open Stomp. See
[Going back to stock](/manager/install-firmware#going-back-to-stock).
