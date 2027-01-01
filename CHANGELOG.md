# Changelog

All notable changes to Open Stomp Manager (named Dual Stomp Manager / `stomp-manager` up
to 0.2.0). The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

For Open Stomp firmware 2.0.0-beta.4, which needs this Manager: older ones say to update first.

### Added

- **Beta**, a new layout with a side panel, to try: **App Settings › Appearance › Layout**. The layout you know stays the usual one, as **Legacy**. With
  a pedal on Open Stomp the pages are a strip of icons down the side, with Tuner, Looper, Drums and Mixer at the bottom. Beside them are the
  presets or what the page needs: Pedal Settings' categories, the Modules page's lists and blocks, or the shells.
  Drag the panel's edge to resize it, or collapse it with **«** (Ctrl+\) and point at the menu button to see it.
- **DSP and Resources**, in the Beta layout: the top bar's DSP load is a bar in the blocks' colours. Point at it for each block's
  share, or click it for a popup with the blocks, the last minute's load and peaks, the effects' memory, the slots used and the audio's
  counters.
- **Disconnect** lets go of the pedal without closing the Manager, so another program can use it: the plug button in the top bar, or **App
  Settings > Connection**. The Manager then leaves the pedal alone until **Connect**, or until it is started again. In the browser too.
- **Update Mode** on **Status & Backup**: whether the pedal's update mode is whole. If it is damaged, **Repair Update Mode…** puts the pedal's spare copy in its place;
  the install page says so too. Needs Open Stomp firmware build 202.
- **More storage**, with Open Stomp firmware 2.0.0-beta.4: 13.3 MB instead of 8. Data backups hold all of it, and a backup from it can go back onto older
  firmware: what doesn't fit there is listed first.
- **The activity log works with Open Stomp** (Ctrl+L): what changes on the pedal, its messages, dropouts, restarts, Bluetooth and USB, and every
  command and reply, with chips to choose from. **Save** writes it to a file, and **Record to File** keeps every line to and from the pedal.
  ([#63](https://github.com/JackMechem/open-stomp-manager/issues/63))
- **Crash Log** on **Status & Backup**: the crashes and hangs saved on the pedal, to copy into a bug report or save. Needs firmware build 171 or
  later. ([#55](https://github.com/JackMechem/open-stomp-manager/issues/55))
- **As many models and IRs as fit**, with Open Stomp firmware 2.0.0-beta.3 (build 199) on: importing goes on until the pedal's storage is full, not
  until 100 of each. There is no slot to choose any more: a new one just goes in. Effects and shells have no limit of their own either.
- **One storage for models, IRs, effects and shells**, with Open Stomp firmware 2.0.0 on: each takes only the room it needs, anywhere in
  it, and what one kind doesn't use the others can. Nothing has to be moved for it.
  - **Models & IRs**, **Modules** and **Shells** say how much is free, and a file that doesn't fit is refused before it's sent.
  - **Pedal Settings › Storage › What Is Where** shows every model, IR, fitted filter, effect and shell where it is stored, by name and to
    scale, the free space between them, and what takes the most. In the Beta layout the top bar has a **Storage** bar beside the DSP's, which
    opens it as a popup.
  - **Pedal Settings › Storage › Manage** lists everything you put on the pedal, what takes the most first, and which presets use it. Tick
    what you don't need and delete it in one go. When something doesn't fit, this page opens, says how much room it needs, and installs it
    once there is enough.
  - Going back to an older firmware, the Install page asks for a backup of the pedal's data first. Afterwards **Put Your Things Back** converts
    that backup for the older firmware and puts it on the pedal; what can't go there (more than 63 effects, for example) is listed before
    anything is written. Restoring from Pedal Settings does the same.
- **F6** goes between the page and the presets or side panel, for the keyboard and screen readers.
- **DSP on each block**: the chain shows what every block takes of the pedal's processor, and so does the block's own panel.
  **DSP on blocks** in Pedal Settings › Display shows or hides it on the pedal. For Open Stomp firmware build 185 on.
- **The New Interface's settings** in Pedal Settings › Display: Use New Interface, Style, Colours, Ask Before Losing Edits, and
  Live as a Home Screen; also Block Controls and Dial Position. For Open Stomp firmware 2.0.0.
- **Font** for the New Interface, in the same place: Auto (the style's own), Pixel or Smooth. For Open Stomp firmware build
  181 on.
- **Shells**, a page of its own beside Modules: a shell is an interface for the pedal's screen, and anyone can make one. Choose the
  one the pedal uses, change its settings and remove it. **Library** installs shells without a file: **Big Stage** and
  **Dashboard**, and **Experimental** (the firmware's own, by psicojimi; it was called New Interface) after you removed it. Others install
  from a file (`.osshell`, USB only), up to 10. The Manager checks a file before sending it and says why one can't be used. For
  Open Stomp firmware with shells; with older firmware the New Interface's settings stay in Pedal Settings › Display.
- **Doom** in Pedal Settings: sends the game to the pedal's memory over USB, with your own game file such as the free shareware `doom1.wad`.
  Quitting it, or switching the pedal off and on, brings Open Stomp back. For Open Stomp firmware 1.2.2-beta.7 on
  ([guide](https://open-stomp.dev/firmware/doom)).
- **Storage** in Pedal Settings: what fills the pedal's 16 MB of flash memory, to scale. **Overview** lists it by kind, **Map**
  shows it in its real order, and what an Open Stomp update or going back to SORAN's official firmware writes over.
  **Firmware** shows what the firmware's code space holds and how much of it the preset's effects take.
- **Bluetooth Name** in Pedal Settings › Bluetooth: up to 12 characters after "Open Stomp", to tell several pedals apart.
  For Open Stomp firmware build 178 on.
- **Effect Builder**: make your own effects without writing code. Draw them from boxes and wires (filters, delays, LFOs,
  drives, a reverb and more), hear them in the Manager, then install them on the pedal as an effect module or save the
  module to share. In the bar at the top without a pedal, and on the Modules page with one ([guide](docs/effect-builder.md)).
- **Normalize** on the Amp block (and the second Amp's), for Open Stomp firmware 2.0.0 on: a knob for the model's
  level, saved to the model rather than the preset, and a **Learn Normalize** button that sets it from your playing.
  Pedal Settings › Amp and Cab › **Normalize level** sets how loud learning makes models
  ([firmware #98](https://github.com/JackMechem/open-stomp-firmware/issues/98)).
- **Why a block went off**: when the pedal keeps a block off to protect the sound, switches one off, or an effect stops,
  the Manager now shows the pedal's message (it was only on the pedal's screen). For Open Stomp firmware 1.2.2-beta.3 on
  ([firmware #94](https://github.com/JackMechem/open-stomp-firmware/issues/94)).
- **The Manager in the browser** (new, still being tested): the same app as a web page, at
  [open-stomp.dev/app](https://open-stomp.dev/app/), for Chrome, Edge and recent Firefox, with a layout for Android phones. Installing firmware
  from it is untested; use the desktop app for that.
- **A clear notice that SORAN presets can't be moved to Open Stomp**: in the stock firmware's Export Presets window and
  before installing Open Stomp. Importing a preset file made on the other firmware now says so too.
- **Screen brightness** in Pedal Settings › Display, for the same firmware
  ([firmware #104](https://github.com/JackMechem/open-stomp-firmware/issues/104)).
- **For screen readers and the keyboard** ([#91](https://github.com/JackMechem/open-stomp-manager/issues/91), from BlindRyan's review), with a pedal on either firmware:
  - Connecting, imports, installs, results and errors are announced, and progress bars say how far they are
    ([#93](https://github.com/JackMechem/open-stomp-manager/issues/93)).
  - The lists of models, types, slots and EQ presets work from the keyboard: arrows, Home, End, typing a name, Enter,
    Escape ([#94](https://github.com/JackMechem/open-stomp-manager/issues/94)).
  - The buttons on each model and IR slot say which slot they are for ([#95](https://github.com/JackMechem/open-stomp-manager/issues/95)).
  - A block's on/off switch has the block's name, and that name is a heading ([#96](https://github.com/JackMechem/open-stomp-manager/issues/96), [#100](https://github.com/JackMechem/open-stomp-manager/issues/100)).
  - The chain's blocks and their lights are separate buttons, and moving a block says its new place
    ([#97](https://github.com/JackMechem/open-stomp-manager/issues/97), [#98](https://github.com/JackMechem/open-stomp-manager/issues/98)).
  - The focus stays in a dialog when an import starts, and goes back to the button a menu or dialog was opened from
    ([#99](https://github.com/JackMechem/open-stomp-manager/issues/99)).
  - **Speak Tuning** in the Tuner popup says the note, and how flat or sharp it is. Loading a preset, saving one on SORAN's
    firmware, the looper's state while its popup is open, and how many presets a search finds are announced too.
  - The preset list is one place to Tab to: the arrow keys, Page Up, Page Down, Home and End move through it.
  - Knobs and sliders take Page Up, Page Down, Home and End, and knobs can be read while they can't be changed.
  - The focus is no longer lost after Save, while the pedal is busy, after Back, or when a dialog opened from another closes;
    Ctrl+L moves it into the activity log. A menu's unavailable items can be reached, and say why.
  - Names for the search boxes, the MIDI CC, expression and Per Preset fields, and Choose File…; the log's buttons say
    whether they are on; questions and the firmware warning are read when they open.

### Changed

- **Models & IRs** is redone: each amp and cab is a row with its variants under it, the presets that use it and its size.
  - **Rename** changes an amp's name once for all its variants, and the variants' names in the same window.
  - **Select** deletes several at once, or groups them as one amp or cab.
  - **Import Model…** and **Import IR…** put a file in the first free slot, with its amp and variant to fill in. The lists of empty slots are gone.
- The search on **Modules** and **Models & IRs** is over the list, in both layouts.
- **Pedal data backups hold the installed effects and shells too**, besides the slots, presets and settings. Older backups still go back; an
  older Manager can't read the new ones.
- New icons for Drums, Mixer and Pedal Settings, and shorter page names on a phone, so none is cut off.
- Names of models and IRs have more room: **Empty** only takes some on the row pointed at.
- **Effect modules install over Bluetooth**, on the desktop, in the browser and on Android phones: from the library, a file or the Effect
  Builder. For Open Stomp firmware build 191 on; before that it takes the USB cable.
- With firmware build 191 on, an install or a delete no longer reads the pedal's whole effect list again, only what changed (over Bluetooth
  that took half a minute with many effects).

### Fixed

- **Loading a WAV file into the looper** failed for loops longer than about a third of a second. The loop now goes in smaller pieces, which every
  firmware with this feature takes.
- Web: choosing **USB Cable** or **Bluetooth** when connecting also sets Connect Over, which could keep the pedal from connecting.
- The Manager in the browser: Bluetooth on Android stayed at "Connecting…" when the phone gave the pedal no name, or its
  old one. A Bluetooth connection that fails now says why.
- Over Bluetooth the preset names show as soon as they are read, before the models, settings and effects (which can take
  over half a minute the first time). A list whose reply gets lost is asked for again: the preset list stayed at "Reading
  the presets…".
- Over Bluetooth, a reply that came late was taken for the next command's, and every one after it too: the presets, models
  or settings stayed empty or wrong. The Manager now gets back in step with the pedal.
- The Manager in the browser: Bluetooth was several times slower than it had to be.
- The Status page opened scrolled down to its Console instead of at the top.

## [0.13.1] - 2026-12-17

For Open Stomp firmware 1.2.0 and 1.2.1-beta.1.

### Fixed

- **Firmware 1.2 no longer shows as newer than this Manager** when its release can't be looked up (no network, or a
  build that isn't a release): the newest firmware the Manager knows of was still 1.1
  ([#109](https://github.com/JackMechem/open-stomp-manager/issues/109)).
- Texts that described older firmware: the Wah's note (any pedal in Pedal Settings › Expression Pedal moves it), the
  free chain's limits (two Amps and two Cabs), and where Screen sharing is on the pedal (Settings › USB and
  Bluetooth). **Open Firmware Folder** in Title Case.

## [0.13.0] - 2026-12-17

For Open Stomp firmware 1.2.0. Everything that needs the new firmware shows only on a pedal that has it.

### Added

- **The Performance Home's settings** (custom firmware 1.2.0 and later): **Settings > Display** has **Home
  screen** (Performance, or Chain as before) and **Tile labels** (icons, or names as before); **Knob and lists** has
  **Turning on Home loads** (where you stop, or each one as before).
- **New Preset** (custom firmware): the preset list shows only the presets in use, with **New Preset** at its foot. It
  makes a preset in the first free place, as the pedal does: a free chain with no blocks or the fixed chain, every
  value at its default (firmware build 138 or later; before that, it offers to save the current sound there).
  Searching a number (`12`, `P12`) still shows that place when it's empty.
- **Browse TONE3000** on Models & IRs (custom firmware, [#24](https://github.com/JackMechem/open-stomp-manager/issues/24)):
  pick a tone in TONE3000's library in your browser (A2 NAM captures, or cabinet IRs), tick the models to bring, and
  they go through Import Packs (slots and names to check first). The tone's creator and licence are shown. Nothing
  from TONE3000 is kept on the computer after the import, and no sign-in is stored. Powered by TONE3000.
- **Looper** with the custom firmware: a button in the top bar (lit while the loop runs) opens the looper: its state
  in colour (red recording, red / green overdubbing, green playing), a bar showing where the loop is, big Record /
  Play / Overdub and Stop buttons, Undo / Redo, Clear (asks first), and the looper's settings. Keys while it's open:
  R, S, U and Delete.
- **Drums** with the custom firmware: a button in the top bar (lit while they play) opens the drum machine: Play /
  Stop, the pattern, tempo with Tap, and level.
- **Name models and IRs before importing them**: importing into a slot asks for the name first (the model's own,
  else the file's), and says before anything is sent when a file can't be used. Import Packs can rename each pack's
  model. **Rename** renames a slot on the pedal in place: the model or IR, and a model's fitted filter, stay
  (firmware build 139 or later).
- **The looper's new features** (firmware build 140 or later):
  - **Undo** and **Redo** buttons, for several levels.
  - **Half Speed** and **Reverse**.
  - The loop's **waveform**, with the part played so far lit.
  - The **Armed** state.
  - **Save WAV** and **Load WAV** (USB): save the loop as a 48 kHz mono WAV file, or load a WAV file (any rate, mixed
    to mono) as the loop, for example a backing track.
  - The new settings in the Looper popup: **Stop**, **Record starts**, **Sync to drums**, **Overdub decay** and
    **Undo**.
- **Two Amps and two Cabs** (firmware build 139 or later): a free chain's **+ Add** offers a second Amp and a second
  Cab, each with its own model or IR, Engine, levels, cuts and Length; Amps and Cabs can go in the Split's rows, for
  two amps side by side. A Per Preset footswitch can flip the second Amp's model or Cab's IR. Preset exports carry
  the second Amp's model and Cab's IR while they are in the preset's chain (older Managers import the preset and the
  first model and IR). With older firmware the chain editor keeps the old limits.
- **Settings > Connection > Connect Over**: Auto (USB when the cable is plugged in, otherwise Bluetooth), USB only, or
  Bluetooth only, for pedals on the Open Stomp firmware. Kept between runs; changing it switches straight away.
- **Tuner** with the custom firmware: a button in the top bar switches the pedal's tuner, and a popup shows the note,
  cents, Hz and a needle while it is on, also when it was switched on with the footswitches (closing it switches the
  tuner off).
- What Open Stomp firmware build 122 adds (firmware [#63](https://github.com/JackMechem/open-stomp-firmware/issues/63),
  [#64](https://github.com/JackMechem/open-stomp-firmware/issues/64)):
  - Settings › Expression pedal on the **Tiny Stomp** (its Exp / Ctrl jack): **Exp / Ctrl jack** (Auto, Off,
    Expression, Footswitch), **Wiring** (Auto, Tip, Ring), **Footswitch** and **Footswitch 2 (ring)**, and the slots'
    mappings as on the full Dual Stomp.
  - **This preset: Follow Global** (Settings › Expression pedal and MIDI CCs): on, the loaded preset uses only the
    global mappings; off, its own take over for their CC or slot. The slot rows show the mappings in use.
- What Open Stomp firmware builds 124 and 125 add (firmware
  [#66](https://github.com/JackMechem/open-stomp-firmware/issues/66)): Settings › Expression pedal lists the pedal's
  **pedals** (up to 8: the full Dual Stomp's built-in pedal, the Tiny Stomp's jack, MIDI pedals and footswitches), a
  card each: where it is now, its **States** and each state's controls (add one: control, at heel, at toe, where), its
  **Footswitches** (Next State, Toggle Controls with their own Off / On controls, a footswitch job; **Add a
  Footswitch**, then press it), **Calibrate** (rock it, then Done) and **Remove**. **Add a Pedal** listens on the pedal
  (move the pedal or press the footswitch); a new pedal is then calibrated and asked for its footswitch, as on the
  pedal. The page shows on every pedal; with older firmware it stays as it was. The MIDI CC list names a pedal's
  mappings (P1 S2: pedal 1's state 2).
- **Library channel** on the Modules page (Library tab, [#79](https://github.com/JackMechem/open-stomp-manager/issues/79)):
  **Follow the Manager** (as before: the update channel's list), **Stable** or **Beta**. It changes only which list of
  the effects library the tab shows; Manager updates and firmware keep the update channel. The choice is remembered.

- What Open Stomp firmware 1.2.0 adds ([#72](https://github.com/JackMechem/open-stomp-manager/issues/72)):
  - **Per Preset footswitches** (Settings › Footswitches): the loaded preset's, set or cleared here. Pick the setting
    a Per Preset footswitch flips (a block's On / Off, Type or any control, the Amp's model, the Cab's IR) and its two
    values. Saving the preset keeps it.
  - The new Stomp jobs: **OD/FX 2** and **3**, **EQ 2** and **3**, **Mod 2** and **3**, **Delay 2** and **3**,
    **Reverb 2**, **Wah on/off** and **Per Preset**.
  - Settings › MIDI: **Send on**, **PC offset**, a switch for each message the pedal sends, **USB MIDI**, **Bluetooth
    MIDI** and **MIDI thru**. Settings › MIDI CCs: each mapping's **Channel**.
  - Settings › Menu (Tiny Stomp): **Double press opens it**.
  - **Reset all settings** follows the firmware's new defaults: Charge from computer on, the right footswitch Per
    Preset.
- **Overload protection** (Settings › Audio, Open Stomp firmware with the overload options,
  [firmware #49](https://github.com/JackMechem/open-stomp-firmware/issues/49)): three choices instead of on/off.
  **Lighten first** (the pedal's default) sets the Amp's Engine to Fitted Filter and shortens a long Cab before
  switching blocks off; **Switch blocks off** is the old way; **Off** only says so. With older firmware it stays an
  on/off switch. **DSP limit warning** switches the pedal's near-the-limit message on or off.
- The overload settings of firmware build 101 and later: **Guard: limit** and **Wait: length** (Settings › Chain),
  **Protection: act after** and **Warning: after** (Settings › Audio). They show only when the pedal has them.
- The top bar's **DSP** readout warns when the pedal is near its limit: the peak load above 92% for 2 s, or the
  pedal's **Warning: after** (a little more and the pedal drops out). Its tooltip says what to lighten. It follows
  the pedal's **DSP limit warning** switch.

### Changed

- **Back up a pedal on any stock firmware**, not only SORAN's V1.1.1: on another version (the Strich Master Tone's
  V1.1.0) the Manager first looks for where that firmware lets it read, then reads the whole flash as before. It only
  reads, and stops if the pedal doesn't answer.

- **Try a File…** (was Audition a File…) on Models & IRs.
- **Quicker and steadier over Bluetooth** ([#84](https://github.com/JackMechem/open-stomp-manager/issues/84)):
  - The pages show the pedal's status as soon as it comes, not after everything has been read on connecting (no more
    long "Waiting for the pedal's status").
  - With firmware build 131 or later: the preset list and settings are read again only when the pedal says they
    changed (undoing an edit no longer re-reads the whole preset list), and the effect list is kept, also between runs,
    and read again only when it changes (it took ~30 s over Bluetooth).
  - A whole status line from the pedal (build 131) replaces the status kept, so fields that went away go.
  - With firmware build 133 or later: a frame the link damaged or lost is asked for again alone; before, it was sent
    again with everything after it (about 1 frame in 20 over BlueZ, each costing seconds on a long reply).
  - A preset picked in the list shows a spinner until the pedal has loaded it; over Bluetooth it becomes the current
    one when its sound has arrived, not at the pedal's first answer.
  - With firmware build 135 or later: commands go checked and numbered, and the pedal answers each; one damaged or
    lost on the way is sent again (before, it was run as something else or never answered).
  - With firmware build 136 or later: the pedal's short control messages are checked too; a damaged one is dropped
    and asked for again rather than read wrong.
  - With firmware build 137 or later: the Manager confirms what it receives and the pedal holds back the rest, so
    the pedal's Bluetooth module is never given more than it can send (it overwrote waiting packets: most of the
    "damaged" text, and lost answers to the Manager's sync).
  - A connection that went silent (nothing from the pedal for 15 s, e.g. after the computer's Bluetooth was switched
    off and on) is taken as lost and connected again, instead of waiting for ever.
  - The **Activity Log** shows the Bluetooth link: commands and replies with how long they took, large status
    updates, frames asked for again, and a summary every 10 s.
- **Firmware** is back at the bottom of the App Settings list, where it was before the redesign (it had moved to an
  **Install Firmware…** button under Connection).

- A redesign of the whole app after a series of UI/UX reviews. Fills instead of borders, one type scale and three text
  greys that are readable on every theme. A page per module, with a table where only the list scrolls. The Sound
  page fits its panel, and gain knobs draw from 0 dB. Status & Backup shows the pedal first. Disabled controls say why.
  Arrow keys move through every tab row and choice group, and focus stays inside dialogs. Clearer, shorter wording
  throughout. ([#61](https://github.com/JackMechem/open-stomp-manager/issues/61))
- A cleanup pass over the code, with no change in what the app does: repeated code written once (the knobs',
  sliders' and faders' shared behaviour, the Open Stomp pedal link's steps), the Open Stomp side split into parts with
  one job each, and the architecture docs now covering the Open Stomp side.
  ([#59](https://github.com/JackMechem/open-stomp-manager/issues/59))

### Fixed

- **Importing a model or IR no longer changes the sound**: the Amp's model and the Cab's IR in use are put back after
  the import (the pedal selects what it saves; from firmware build 139 it doesn't switch at all). Try a File still
  plays the file.
- The top bar's pages no longer run into the Tuner and Mixer buttons in a narrow window: the bar measures what fits,
  and shows the pages, then the tools, as icons when it runs out of room.
- A preset with no blocks no longer blanks the window (the Sound page failed to draw an empty chain).
- A full module store is explained ([#80](https://github.com/JackMechem/open-stomp-manager/issues/80)): installing
  says how many slots are used and that only modules installed from a file use one (deleting a built-in module frees
  none); the Library tab says so before you try, and On the Pedal's Source column says which modules use a slot.
- Install Firmware's **Install Custom Firmware at Your Own Risk** dialog covers the whole window again and sits in
  its middle: the page's column width cut its backdrop to 920 px and pushed the dialog to the left. Every dialog is
  now drawn over the app, outside the page that opens it.
- Install: the update-mode steps now say the USB cable must be plugged in when the pedal turns on (the Dual Stomp
  and the Tiny Stomp enter update mode only with USB power, never from the battery alone), and to keep holding both
  footswitches for a second or two after it is on. (firmware #33)
- **Screen page: the turn buttons** ([#56](https://github.com/JackMechem/open-stomp-manager/issues/56)): ◀ Turn and
  Turn ▶ (and the arrow keys, the mouse wheel) did nothing. The pedal read a turn sent without a count as a turn of
  none; the Manager now always sends the count, so it works with every firmware.
- **Settings › Pedal with Open Stomp** ([#57](https://github.com/JackMechem/open-stomp-manager/issues/57)): said
  "No pedal found" while the pedal was connected. With a pedal on Open Stomp the page now shows that connection (port
  and firmware) and points to the pedal's own settings pages; the stock firmware's settings stay for stock pedals.
- **A second Manager window** ([#52](https://github.com/JackMechem/open-stomp-manager/issues/52)): when another
  program (usually another Manager window) has the pedal's USB connection open, the app now says so, instead of
  showing the pedal as a stock SORAN pedal as if its firmware were gone.

## [0.12.2] - 2026-12-12

### Fixed
- **Effects library "can't be reached"** ([#50](https://github.com/JackMechem/open-stomp-manager/issues/50)): the
  Modules page's **Available** list sometimes said the library couldn't be reached, and **Check Again** worked only
  some of the time. On some networks, about half the IPv6 connections to the library's server are cut off right
  after connecting. When a download breaks off, the Manager now tries again over IPv4, then once more. When the
  library still can't be reached, the message says why.

## [0.12.1] - 2026-12-12

For Open Stomp firmware 1.1.0. Everything that needs the new firmware shows only on a pedal that has it.

### Added
- **Mixer** (Open Stomp firmware 1.1.0): a page with five faders:
  - **This preset**: the preset's own volume, saved with it, apart from the master knob.
  - **Guitar**: down to Off.
  - **Playback**, **Looper** and **Drums**.

  Double-click a fader for its usual value. **Level Meters** shows an Input meter and a meter beside each fader, with
  the peak held for a second, and two slim bars (input and output) on each block of the Sound page's chain. The
  Sound page shows the preset's volume beside its number when it isn't 0 dB. **Pedal Settings** has the pedal's
  **Mixer** group, **Display > Level meters** and a **Mixer** button action.
- **Effects library** ([#32](https://github.com/JackMechem/open-stomp-manager/issues/32)): the **Modules** page's
  new **Available** list.
  - It lists the effects in the [Open Stomp effects library](https://github.com/JackMechem/open-stomp-effects) that
    the pedal doesn't have, with **Install**, and **Update** when the library has a newer version.
  - Install downloads the effect, checks it against the library's SHA-256, then installs it like a picked file.
  - The Stable update channel lists the library's newest release; Beta also lists its main branch.
  - Release builds carry a copy of the stable library, for installing without a network.
- **Split** (firmware 1.1.0): the Free chain's **Add** offers the Split.
  - Its two rows show in a box under its tile, row A above row B. Drag blocks into a row, out of it or between rows,
    up to four per row. The Gate, Amp and Cab can't go in a row. Each row has its own **+**.
  - The Split's page has its **Level** and **Pan** for each row. Removing the Split keeps its rows' blocks in the
    chain.
  - A block's page has **Path** (Main, Row A, Row B) while the chain has a Split.
  - Mod, Delay and Reverb (and OD/FX with a stereo module) have **Output** (Stereo or Mono) while **Pedal Settings
    > Audio > Output** is Stereo.
- **Delay Sync** (firmware 1.1.0): each Delay's **Sync**, **Tempo** or **Own**.
  - On Tempo, once there is a tempo, **Time** is greyed: the tempo sets it.
  - On Own, **Tap note** goes.
  - **Pedal Settings > MIDI > Delays at a load**: take the tempo, or keep the saved time as before.
- **Pedal Settings > Expression pedal**: each slot's mapping, editable there (control, at heel, at toe, global or
  this preset), with **Map on the Pedal** and **Clear**.
- **Pedal Settings > Chain > Tails across presets**: Ring out, Cut or As before.
- **Passthrough** (Settings > Audio, [#14](https://github.com/JackMechem/open-stomp-manager/issues/14)): plays the
  pedal's USB audio, or any other input, live on another output such as the computer's speakers, until you switch it
  off.
  - Choose the input and output and set the volume; the app remembers them.
  - It converts between sample rates and channel counts and follows the two devices' clocks.
  - **Passthrough** shows in the top bar while it plays. Unplugging the pedal or the output stops it with a message.
  - It works with either firmware: it only uses the computer's audio devices.
- **Pedal Settings > Drums**: **Tempo** is a slider (40 to 240 BPM) instead of a long list, and **Tap Tempo** sets it
  from clicks.
- **User guide**: every feature of the app is documented, with five new pages and an FAQ, on
  [open-stomp.dev](https://open-stomp.dev/manager/).

## [0.12.0] - 2026-12-12

For Open Stomp firmware 1.1.0 (its first beta, 1.1.0-beta.1, is out now) and the new Beta channel. Everything that
needs the new firmware shows only on a pedal that has it.

### Added
- **Fitted filters** (Open Stomp firmware 1.1.0, over USB): the Manager makes a NAM model's fitted filter, the
  lighter version the Amp's **Fitted Filter** engine plays with about a quarter of the processor. **Models & IRs**
  shows which slots have one, with **Make Fitted Filter** per slot and **Make Fitted Filters** for every missing one
  (progress and **Stop**). The fit runs on this computer against the pedal's own NAM engine, in about 10 to 60 s per
  model, and is written beside the model in its slot.
- **Sound:** the Amp's **Engine** (shown when the model has a fitted filter, as on the pedal) and the Cab's
  **Length**. **Pedal Settings > Amp and Cab:** **New Amp: Engine** and **New Cab: Length**, what a new preset or a
  block added to a free chain starts with. Shown only on firmware that has them.
- **Effect modules** (Open Stomp firmware 1.1.0): a **Modules** page lists the effects on the pedal by block
  (built in or installed, and built-in ones deleted, with author, version, id, mono or stereo, size and processor share).
  **Install Module…** reads an `.osfx` file, shows what it is and warns before replacing a newer version, then sends
  it over USB; **Delete** removes any module, built-in ones too, which stay listed as **Not installed** with an
  **Install** button (no file needed); **Reinstall Built-in Effects** puts every one back. The blocks' **Type**
  lists (the Free chain's copies too) are the pedal's, with each installed module's own knobs; a preset using a module the pedal hasn't shows **Missing**. Older firmware keeps the fixed lists.
- **Pedal Settings > Audio > Output** (firmware 1.1.0): Stereo or Mono.
- **Update channel: Stable or Beta** (Settings > About > Updates, #28). On Beta the Manager offers pre-releases too,
  and moves on to the next stable version once it's newer than your beta. Nix: follow the `unstable` branch.
- **Beta firmware** (#29): the Install page shows the newest Open Stomp beta, when it's newer than the stable release,
  with **Download the Beta**. On the Beta channel the top bar says when a new beta is out.
- **Firmware newer than the Manager** (#30): the top bar says so, with a button to update the Manager. Firmware made
  for a newer Manager can be installed, with that warning; only a release the Manager can't install at all is refused.

### Fixed

- **Confirmations ask again.** Deleting a preset, emptying or replacing an amp or IR slot, resetting settings or
  buttons, clearing or switching the chain and loading over unsaved changes went ahead without asking since the move
  to Tauri (the dialog never showed); they now wait for your answer.

## [0.11.0] - 2026-12-11

### Added
- **Open Stomp firmware support.** The Manager installs the [Open Stomp firmware](https://open-stomp.dev/firmware/),
  free custom firmware for the Dual Stomp Lite, Dual Stomp and Tiny Stomp, and edits a pedal that runs it. See
  [Open Stomp firmware](https://open-stomp.dev/manager/open-stomp). Everything for SORAN's firmware works as before.
  - **Install** (**Settings > Firmware**): backs up the pedal's flash first, checks the update file against that
    backup (it must leave the boot program and the update loader alone), and flashes it with the pedal in update
    mode. **Restore the original firmware** puts SORAN's firmware back from the backup.
  - **Sound**: the preset in use, its chain and the selected block's controls. Free chains: add, remove and drag
    blocks. Scenes, the looper and the drums.
  - **Presets**: load, save, rename, delete, and export a preset with its NAM model and IR to put on another pedal.
  - **Models & IRs**: the 100 NAM slots and 100 IR slots, grouped by model. Import NAM A2 models (their A2-Lite part)
    and cab IRs (up to 85 ms), packs as a zip or a folder, and **Try a File** without saving it.
  - **Pedal Settings**: everything in the pedal's Settings, the Global EQ, the custom theme's colours and MIDI CC maps.
  - **Screen**: the pedal's screen, live, with its knob, buttons and footswitches on screen, and screenshots.
  - **Status**: the pedal's info, a console for its text commands, and **pedal data backups** (presets, slots and
    settings) you can put back.
  - Connects over USB or Bluetooth. On Linux the .deb and .rpm set up USB access for the pedal; with the AppImage
    the Install page offers **Set up USB access**.
- **Open Stomp firmware updates:** the Manager looks up the newest Open Stomp firmware release on GitHub at startup
  (and with **Check for Updates**). When the pedal runs an older one, the top bar says so by the firmware version and
  the file is downloaded into the Firmware folder; the Install page downloads it too and marks it. It is checked
  against the release's SHA-256 and must be an Open Stomp file of that version. Nothing is installed by itself:
  installing stays the Install page's, with the pedal put into update mode by hand. A release that needs a newer
  Manager says so instead.

### Changed
- **Library 0.8.0.**
- **Docs:** the Dual Stomp and Tiny Stomp are now tested. The Dual Stomp's expression pedal isn't sent over USB, so
  the app can't show its position or switch its volume/wah mode.
- **Docs:** new screenshots, and a page on the Open Stomp firmware.

## [0.10.2] - 2026-12-05

### Added
- **EQ views:** the EQ block can be shown as a frequency curve with a draggable point per band, as a row of faders,
  or as knobs as before. Pick one in the EQ panel's header; the choice is remembered. In the curve and fader views,
  drag, scroll or use the arrow keys to move a band, and double-click to reset it. The 10-band EQ's Gain and Volume
  stay as knobs beside the bands.

### Changed
- On wide windows the preset editor is centred and can grow to 1320 px, instead of staying 1200 px wide against the
  left edge.

## [0.10.1] - 2026-12-05

### Fixed
- **Bluetooth on Linux** when BlueZ is built with its MIDI plugin (Ubuntu and Kubuntu 26.04, NixOS;
  [#15](https://github.com/JackMechem/open-stomp-manager/issues/15)). The app connected to the pedal, got no reply
  and reconnected in a loop, because BlueZ refused its writes. It now sends through the MIDI port the plugin makes
  for the pedal, so Bluetooth works with no system changes, and the startup sync takes about 10 seconds. If that
  port can't be found, the activity log says why and links to the `--noplugin=midi` workaround, and the app stops
  reconnecting. Library 0.7.1.

## [0.10.0] - 2026-12-04

A redesigned interface, themes, and moving presets.

### Added
- **Settings** (the gear at the top right, or Ctrl+,): the theme, the pedal's connection and system settings, links
  to every page of the user guide on open-stomp.dev, keyboard shortcuts, Listen only, the activity log, replaying a
  capture, and the version with **Check for updates**.
- **Themes**: Match System (the default), Graphite, Slate, Midnight, Valve, Oxblood, Haze, Daylight, Tweed and High
  Contrast. The default accent and the app icon are now blue; the effect blocks keep the colours the pedal lights
  them in.
- **Customise the theme** in Settings → Appearance: change any colour with colour pickers, or write CSS in a text
  editor that applies as you type, and save it as a file. Or load a CSS file you edit elsewhere; it reloads when
  the app's window comes to the front. **Save a Starter File…** writes one with every colour to change.
- **Move presets** (#13): drag a preset in the list onto another slot, or use **Move To…** in its ⋯ menu. The
  presets in between shift one place; the app rewrites them on the pedal and keeps the active preset selected.
- **Tuner, looper and drum machine popups**: each opens by itself when you bring it up on the pedal (the tuner
  switched on, the display turned to the looper or drum page) and closes when the pedal leaves it. The top bar's
  Tuner, Looper and Drums buttons open them from the app, with a light while each one is running; closing the
  tuner popup switches the pedal's tuner off.
- **Ctrl+S** saves the changes into the active preset; **Ctrl+M** opens the models.

### Changed
- **Redesigned interface**: one page with the active preset, the signal chain and the selected block, instead of
  one long page of cards. **Models** in the top bar opens the ten user amp (NAM) and cab (IR) slots in a popup,
  with Import and Rename on each; those come back to it when they close. The top bar holds the Tuner, Looper,
  Drums and Models buttons, the connection (which opens its settings) and Settings; Listen only, replaying a
  capture and the activity log moved into Settings → Advanced. Each preset has a **⋯** menu (or right-click) with
  *Save Current Sound Here…*, *Move To…* and *Export to File…*. Clicking a block selects it and the selection follows the pedal; there is no
  pinning any more. Titles and labels are no longer in capitals, and the app uses the Archivo typeface.
- **Docs:** the user guide is split into one page per part of the app (install, connecting, presets, signal chain,
  NAM and IRs, backups, settings, troubleshooting…) on the new docs site, with building, releasing and
  architecture in their own pages. Troubleshooting covers the Linux BlueZ MIDI-plugin Bluetooth problem (#15).

## [0.9.3] - 2026-12-03

### Added
- **Reorder the signal chain**: drag a block (GATE included) to another place in the chain, or focus it and press
  Alt+←/→. The pedal reorders the live preset straight away; save the preset to keep the order. Moves made on the
  pedal show up in the app too.

## [0.9.2] - 2026-11-24

### Added
- **Updates**: the app checks for a newer release when it starts, and with **Check for updates** in the device
  card. On macOS, and on Windows when installed with the setup program, it downloads the update, installs it
  (after any import, restore or export in progress) and restarts. On Linux, the Windows zip and Nix it says a newer
  version is out and links to the release.

## [0.9.1] - 2026-11-24

### Added
- **Export and import presets** (*Export…* / *Import…* under the preset list): save one preset, or a backup of the
  whole pedal (all 99 presets, the user AMP and IR slots, and the system settings), to an `.ospreset` file, and put it
  back on this pedal or another one. On import, models the pedal already has (same name) are used where they are; the
  others go into slots you pick, and the presets follow them. Each preset in the list has its own export button
  (on hover), and the preset header has *Export…*.
- Exports read each user slot's model back from the pedal (the converted data the pedal plays; the official app
  can't do this), so a backup restores every NAM and IR slot exactly, whatever app imported it. The app also keeps
  the original file of every model it imports, and exports include it.
- **Start / stop the tuner** from the Tuner card ([#4](https://github.com/JackMechem/open-stomp-manager/issues/4)).

### Fixed
- The tuner showed every note three semitones sharp (G as A#, E as G)
  ([#5](https://github.com/JackMechem/open-stomp-manager/issues/5)).

### Changed
- Built against open-stomp-lib 0.6.3 (reads user slots back from the pedal, tuner fixes).
- README install notes: opening the unnotarized app on macOS 15 and newer (*Open Anyway* in Privacy & Security),
  and getting past Windows SmartScreen's warning for the unsigned app.

## [0.9.0] - 2026-10-25

### Added
- Release channels: the `stable` branch follows the newest release and `unstable` the newest release or pre-release
  (`vx.y.z-beta.n` tags, published as GitHub pre-releases). Follow one from Nix or cargo instead of a version tag.
- License files: dual-licensed under MIT or Apache-2.0, at your option.
- A contributing guide (`CONTRIBUTING.md`) and issue and pull request templates.

### Changed
- **New interface.** The app is now built with [Tauri](https://tauri.app): the same Rust engine, with a React
  interface in the system's web view (WebKitGTK on Linux, WebView2 on Windows, WKWebView on macOS) instead of egui.
  Everything the egui app did is still there; the window is laid out the same way and adapts to narrow windows.
- **New downloads:** `.deb`, `.rpm` and `.AppImage` on Linux, a `.dmg` (and the zipped app) on macOS, and an
  installer (plus a portable `.zip`) on Windows. On Linux the app now needs WebKitGTK 4.1; the packages pull it in.
- Rewrote the README to be shorter and easier to follow.
- Developing: `pnpm tauri dev` in `app/` reloads the window as you edit the interface (docs/building.md). The Nix dev
  shell has Node, pnpm and WebKitGTK; `tools/dev/shot.py` takes screenshots through WebDriver, headless.

### Removed
- The egui interface (`crates/open-stomp-manager`). Its `STOMP_SCREENSHOT` hook is replaced by `tools/dev/shot.py`,
  and `tools/dev/watch.sh` by `pnpm tauri dev`.

## [0.8.1] - 2026-10-24

### Changed
- Built against open-stomp-lib 0.6.1 (a CI-only patch; no library behaviour change from 0.6.0).

## [0.8.0] - 2026-10-23

### Added
- Built against open-stomp-lib 0.6.0 (Bluetooth).
- Wireless: with the pedal's Wireless setting on, the app also finds and connects to it over Bluetooth LE MIDI, with
  no pairing (open-stomp `ble` feature). It is listed in the port menu as "JME STOMPBOX (Bluetooth)" with a Bluetooth
  sign, the header says "· Bluetooth", and everything works as over USB except that the sync takes about 20 s.
  Auto-connect and the port menu prefer USB. NAM/IR imports work over Bluetooth too (about 10 s per upload), which
  the official app doesn't offer.

### Changed
- macOS: the bundle's Info.plist has a Bluetooth usage description (macOS kills an app that uses Bluetooth without one).
- Linux: building needs the D-Bus headers (`libdbus-1-dev`) too.
- Turning the pedal's preset knob several clicks jumps to where it stopped instead of stepping through every preset
  on the way: after a preset change from the pedal, its messages are held until it has been quiet for 0.15 s (at
  most 5 s), then applied together. Over Bluetooth each click's data trickles in for a few tenths of a second.
- The edit-buffer read is padded like the official app's (open-stomp fix), so it can't return a stale record.

## [0.7.1] - 2026-10-22

### Added
- **Rename…** on user AMP and IR slots (right-click a slot under User slots): changes only the name, the sound stays
  (open-stomp-lib 0.5.1's `rename_user_amp` / `rename_user_ir`; the official app can't rename). `STOMP_DEV=rename`
  opens the dialog at startup.

### Changed
- Built against open-stomp-lib 0.5.1 (0.5.0 brought the NAM low-end fix, 0.5.1 rename). NAM imports (optimised) are much closer to the model in the low end: the fit
  now weights every octave equally instead of leaving the bass almost unweighted. Re-amping a bass DI through the
  pedal, the error against the model and IR drops from 5.2 to 3.3 dB at 40–160 Hz and from 3.5 to 2.1 dB overall,
  together with the optimised IR import, whose fit now covers 30 Hz – 16 kHz.

## [0.7.0] - 2026-10-22

### Added
- Built against open-stomp-lib 0.4.0.
- Import NAM model: **Normalise level** (on by default), every model at the same volume like NAM plugins, instead of
  the often quiet level the model was captured at. A pure volume change.
- **Import IR…** (menu, the user slots list, or right-click a user IR slot): pick a WAV impulse response and a slot;
  it is converted with open-stomp's optimised IR conversion (default: fitted to the 384 samples the pedal plays,
  much closer to the real IR on the pedal) or exactly like the official app, and uploaded.
- `STOMP_DEV=import-ir` opens the Import IR dialog at startup.

## [0.6.0] - 2026-10-21

### Added
- **Import NAM model…** (menu, the user slots list, or right-click a user AMP slot): pick a `.nam` file and a slot;
  the model is converted in the background (progress bar, cancel) and uploaded. The default is open-stomp's
  optimised conversion (about a minute, closer to the real model than the official app's on hardware); the official
  algorithm is the fast alternative. Native file dialogs via `rfd` (XDG portal on Linux through a runtime-loaded libdbus, no
  GTK; the Nix package and dev shell provide libdbus).
- `STOMP_DEV=import` opens the import dialog at startup (for screenshots).

### Changed
- Built against open-stomp-lib 0.3.0 (optimised NAM conversion).
- Debug builds compile the open-stomp library and `rustfft` optimised, so the NAM conversion stays usable.

## [0.5.0] - 2026-10-21

### Added
- Preset search above the preset list: filter by name or slot (`lead`, `5`, `P05`); Ctrl+F (⌘F) focuses it, Enter
  selects the first match, Esc clears it.
- The open-stomp library version is shown in the version chip's tooltip, the menu, `--version` and `--help`.

### Changed
- The top bar is down to the app name, the status pill and one menu button. The menu holds the port picker,
  connect/disconnect, re-sync, listen only, replay and the activity log toggle.
- Calmer look: sentence-case headings and labels instead of all caps, and borders only on what should stand out
  (the active preset, the selected block, focused fields). The menu has proper padding.
- No monospace text: everything is set in Inter, with tabular digits built into the bundled font so changing
  numbers stay put. JetBrains Mono is no longer bundled.
- The activity log is hidden by default; open it from the menu or with Ctrl+L (⌘L on macOS), close it from its
  header.
- Builds against open-stomp-lib v0.2.0 (CI, releases and the Nix flake). The flake now locks
  the library input instead of fetching the library's latest `main`.

## [0.4.0] - 2026-10-21

### Changed
- The protocol library and the connection engine moved to a separate repository and crate,
  [open-stomp](https://github.com/JackMechem/open-stomp-lib) (`open_stomp`), which the app now uses.
  It replaces `crates/stomp-proto` and the app's own `device` module, carries the full protocol
  documentation plus a library guide, and the capture-driven tests. Building the app now needs a
  checkout of `open-stomp-lib` next to this repository (CI, the release workflow and the Nix
  flake fetch it; CI and releases pin open-stomp-lib v0.1.0).
- Documentation split: the protocol and reverse-engineering docs (01–09) now live in
  [open-stomp-lib](https://github.com/JackMechem/open-stomp-lib/tree/main/docs) and this
  repository links there. Its own docs are about the app: a [user guide](docs/user-guide.md),
  [building](docs/building.md) and [architecture](docs/architecture.md), and the README is
  rewritten around the app.

## [0.3.0] - 2026-10-21

### Changed
- **Renamed** the project and app to **Open Stomp Manager**, to keep clear of the vendor's
  *Stomp Manager* name. The binary and crate are now `open-stomp-manager` (was `stomp-manager`),
  the macOS app is `Open Stomp Manager.app`, the Linux desktop entry and icon are
  `open-stomp-manager`, and the repository is
  [JackMechem/open-stomp-manager](https://github.com/JackMechem/open-stomp-manager).

### Fixed
- Repository and release links pointed at the wrong GitHub account.
- The declared minimum Rust version is now 1.95 (what egui 0.36 requires; 1.88 never built).

## [0.2.0] - 2026-10-21

### Added
- **Editor**: control the pedal from the app.
  - Select presets; **Save** and **Save as…** (rename and/or store in another slot) using the official
    app's exact message sequence.
  - Pick effect models, switch blocks on/off, turn knobs (drag, scroll wheel, Shift for fine
    steps), set preset volume.
  - Looper transport (rec/play/dub, stop, undo/redo, clear), levels, sync and mode; drum
    play/stop, pattern and level.
  - System settings: input trim, global EQ, wireless, loopback.
- Opening a block in the app shows its page on the pedal, like the official app.
- `stomp-proto`: preset and settings encoders (`Preset::to_raw`, `Settings::to_raw`) and the
  `midi::host` command builders, tested byte-for-byte against the capture.
- **Cross-platform releases**: CI on Linux, macOS and Windows; tag-triggered release builds
  (Linux tarball, universal macOS `.app`, Windows `.exe`); app icons for every platform.
- Version display in the app (and the window title), `--version`, and this changelog.

### Fixed
- macOS: the pedal is detected when plugged in after the app starts (CoreMIDI hotplug
  notifications need a run loop on the MIDI thread).
- Windows: `--help` / `--version` print to the terminal in release builds.

### Protocol findings
- Host → pedal CCs `0x40` (drum pattern) and `0x42`/`0x43` (loop levels) confirmed on hardware.
- The first byte of the `0x12` preset-name write is the active preset.

## [0.1.0] - 2026-10-21

### Added
- `stomp-proto`: protocol library (8-in-7 packing, SysEx framing, catalogue, preset/settings
  records, state tracker), tested against the capture logs.
- `stomp-manager`: live monitor GUI with auto-connect, read-only sync, active preset, signal
  chain, parameters, tuner/looper/drum, coalescing activity log and capture replay.

[Unreleased]: https://github.com/JackMechem/open-stomp-manager/compare/v0.13.1...HEAD
[0.13.1]: https://github.com/JackMechem/open-stomp-manager/compare/v0.13.0...v0.13.1
[0.13.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.12.2...v0.13.0
[0.12.2]: https://github.com/JackMechem/open-stomp-manager/compare/v0.12.1...v0.12.2
[0.12.1]: https://github.com/JackMechem/open-stomp-manager/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.10.2...v0.11.0
[0.10.2]: https://github.com/JackMechem/open-stomp-manager/compare/v0.10.1...v0.10.2
[0.10.1]: https://github.com/JackMechem/open-stomp-manager/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.9.3...v0.10.0
[0.9.3]: https://github.com/JackMechem/open-stomp-manager/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/JackMechem/open-stomp-manager/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/JackMechem/open-stomp-manager/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/JackMechem/open-stomp-manager/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/JackMechem/open-stomp-manager/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/JackMechem/open-stomp-manager/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/JackMechem/open-stomp-manager/releases/tag/v0.1.0
