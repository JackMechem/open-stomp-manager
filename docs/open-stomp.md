# Open Stomp firmware

Open Stomp Manager 0.11 and newer install the [Open Stomp firmware](/firmware/) and edit a pedal that runs it: the
Dual Stomp Lite, the Dual Stomp and the Tiny Stomp.

## Installing it

**Settings > Firmware** opens the **Install** page. Read the firmware's [Install](/firmware/install) first: it is
unofficial firmware, at your own risk. The page walks you through:

1. **A backup of the pedal's flash**, read from SORAN's firmware V1.1.1 (16 MB, a few minutes, nothing is written).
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

## Updates

The Manager looks for a new Open Stomp release when it starts, and when you press **Check for Updates** (Settings >
About). When the pedal runs an older one, the top bar says so next to the firmware version (**1.1.0 available**), and
an arrow button opens the Install page. The file is downloaded into the Firmware folder and checked against the
release's SHA-256 first.

Nothing is ever installed by itself: installing always takes the Install page and the pedal in update mode. If a
release needs a newer Manager, the top bar says that instead.

### Betas

New firmware features come out first as **betas** (pre-releases, versions like `1.1.0-beta.1`), for anyone who wants
to try them early and report problems. A beta may have bugs, and you can go back to the stable release at any time.

- **Install page:** when there's a beta newer than the stable release, a second box shows it with **Download the
  Beta**. It's then in the Firmware folder, marked **beta**, and installs like any other file.
- **Top bar:** a new beta is mentioned there only on the **Beta** [update channel](/manager/updates#update-channel-stable-or-beta)
  (Settings > About). A new stable release is mentioned to everyone.
- **Going back:** install the stable release from the Install page the same way. Your presets stay; settings and
  effects only the beta has are ignored by the older firmware.

A beta's file carries the plain version and its build number (`1.1.0 build 82` for `1.1.0-beta.1`): the build number
tells betas and the final release apart.

### Firmware newer than the Manager

When the pedal runs firmware newer than this Manager was made for, the top bar says **newer than this Manager** next
to the firmware version, with a warning button that takes you to Settings > About to update the Manager. Everything
the Manager already knows keeps working, but newer features may not show or work until you update it. A firmware
release says which Manager it was made for; installing it with an older Manager is allowed, with the same warning.

## The pages

With a pedal on Open Stomp connected, the Manager shows its own pages instead of the editor for SORAN's firmware,
with the pedal's 100 presets beside them.

![The Sound page: a free chain of eleven blocks, the Amp's controls below](./images/open-stomp-sound.png)

- **Sound**: the preset in use, its chain in order and the selected block's controls. Click a block to edit it,
  click its light to switch it on or off, drag it to move it. Free chains: add and remove blocks here. Scenes switch
  in place, and **Save** stores all four.
- **Presets** (beside every page): click to load. Right-click or **⋯** to save the current sound there, rename,
  export or delete. An export takes the preset's NAM model and IR with it, so it can go onto another pedal.
- **Models & IRs**: the 100 NAM slots and 100 IR slots, grouped by model. Import, replace or empty a slot, **Try a
  File** to hear one without saving it, or **Import Pack** (a zip or a folder) into the free slots. Which files work:
  [Your own amp models and IRs](/firmware/amp-models-and-irs).

  ![Models & IRs: the amp models and cab IRs on the pedal, grouped by model](./images/open-stomp-models.png)

- **Pedal Settings**: everything in the pedal's Settings, grouped the same way, with the Global EQ's curve, the
  custom theme's colours and the MIDI CC maps. Changes apply at once.
- **Screen**: the pedal's screen, live, with its knob, buttons and footswitches on screen (or on your keyboard and
  mouse wheel). **Save Screenshot** saves the screen as a picture in `Pictures/Open Stomp`, with an optional note
  beside it. Over USB only, with the pedal's **Settings > USB > Screen sharing** on (the page offers to turn it on).
- **Status**: the pedal's Info, a console for its text commands, and pedal data backups.

The Manager connects to Open Stomp over USB or Bluetooth (the pedal shows up as **Open Stomp**). Over Bluetooth the
pedal reports less often, the Screen page doesn't work, and data backups can't be put back.

## Pedal data backups

**Back up data** (on the Status page and the Install page) saves the pedal's NAM and IR slots, presets and settings
into one `.osdata` file in `Documents/Open Stomp/Data`. **Restore data…** puts one back, over USB.

The Install page asks for one before you go back to SORAN's firmware, because the stock firmware overwrites part of
Open Stomp's storage, and offers to put it back when you return to Open Stomp.

## Going back to stock

On the Install page, choose **Restore the original firmware** to put back everything the stock firmware uses,
exactly as it is in your flash backup, or install SORAN's official update file the same way as Open Stomp.
