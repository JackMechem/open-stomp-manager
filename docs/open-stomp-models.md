# Models, IRs and modules (Open Stomp)

The **Models & IRs** and **Modules** pages, with a pedal running the [Open Stomp firmware](/manager/open-stomp). Which files work and how the pedal plays them is in the firmware's guide: [Your own amp models and IRs](/firmware/amp-models-and-irs) and [Effect modules](/firmware/effect-modules).

## Models & IRs

Open it with its tab in the top bar, or Ctrl+M (⌘M on macOS).

![Models & IRs: the amp models and cab IRs on the pedal, grouped by model](./images/open-stomp-models.png)

The page has two lists:

- **Amp Models**: NAM A2 captures (the Manager sends their A2-Lite part), played by the Amp block.
- **Cabinet IRs**: impulse responses up to 85 ms, played by the Cab block.

Each row is an amp or a cab. Under its name are its variants or its slot, the presets that use it (over the USB cable) and the room it takes. An amp with several variants opens with a click on its name. **Search models and IRs** over the lists finds amps, cabs and variants. With build 196 or later the page says how much of the pedal's storage is free: click it for [Storage › Manage](/manager/open-stomp-pedal).

The **⋯** button has what can be done with an amp, a cab or one variant: **Rename…**, **Replace with a File…**, **Make Fitted Filter** and **Delete…**.

Files are converted on this computer and sent to the pedal. Importing works over Bluetooth too, more slowly.

### Import files

1. Click **Import Model…** or **Import IR…** and pick one or more files: `.nam` for models, WAV for IRs. Several files go through [Import Packs](#import-packs).
2. For one file, **Amp** (or **Cab**) has the name from the file: change it if you like, or choose one that is on the pedal to add to it. **Variant** is optional: a gain setting or a microphone, for example.
3. **Slot** is the first free one. Choose another if the number matters to you.
4. Click **Import**.

**Replace with a File…** puts a new file in the same slot: presets that use it play the new one.

The bar at the top of the page shows *Converting …*, then *Saving …*, then the result: *Saved … (A2-Lite, … channels, … layers, loudness … dB).*

### Rename an amp

*Open Stomp build 139 or later.*

**⋯ > Rename…** on an amp has its name and the names of all its variants in one window. Change the amp's name once and every variant gets it. The models, IRs and fitted filters stay, and so do the presets that use them.

On the pedal the names are `Amp | Variant`, 47 characters at most: the window says when one is too long.

### Delete or group several

**Select** shows a box on every row. Tick amps, cabs or single variants, then:

- **Delete** removes them from the pedal, after asking. The question says which presets use them; those play without them.
- **Group…** puts them under one amp or cab, as its variants.

### Try a File

**Try a File…** loads a `.nam` or WAV file into the pedal without saving it to a slot: it plays at once, and is gone after a power cycle. Use it to hear a file before you import it.

- The result says *Playing … (…). Not saved: it's gone after a power cycle.*
- The page's description lists what you tried this session (*Tried this session: …*), and on the Sound page the Amp or Cab shows it as **USB**.
- A preset that uses it can't take it along in an export.

### Import packs

A pack is a zip, or a folder of files: it is saved as one model with its files as variants.

- **Import Pack ▾ > From Zip Files…** takes one or more `.zip` files, or loose `.nam` and `.wav` files.
- **Import Pack ▾ > From a Folder…** takes folders. A folder holding files is one pack; a folder holding only folders and zips is a pack each.

The **Import Packs** dialog first shows what would happen: *5 to save, 2 already on the pedal, 1 with the same name as another file here, 3 won't fit*, then one row per file:

| Row says | Meaning |
|---|---|
| **new** | Saved (older firmware: **→ slot 12**, the free slot it goes to) |
| **already on the pedal** | One there has that name: skipped (older firmware: **already in slot 12**) |
| **same name as row 3** | Two files would get the same name: only the first is saved |
| **won't fit** | Firmware before build 199: no free slot of that kind is left |

- Names are `Model | Variant` for a pack with more than one file of a kind, shortened to fit the pedal. **Model name** (or **Model names**, one per pack) sets the model part.
- Notes above the rows say what can't be read, for example *pack.zip: not a zip* or *notes.txt: not a .nam / .wav file, a .zip or a folder*.
- Click **Import 5** to start, or **Cancel**.

### Browse TONE3000

**Browse TONE3000 ▾** has **Amp and Pedal Captures (NAM)…** and **Cabinet IRs…**. Pick a tone on tone3000.com in your browser (*Pick a tone on TONE3000 in your browser. This waits until you do.*); it comes back with its creator and licence (*by … · …*). Tick the files to bring and click **Import 3…**: they go through the **Import Packs** dialog as a pack.

While a pack import runs, the bar says *Importing 3 of 5: …* with progress and **Stop**. Files are converted as they're sent; one that can't be used is reported at the end: *Imported 4 of 5 (1 IR with leading silence trimmed), 1 failed (…).*

## Fitted filters

*Open Stomp build 73 or later, over the USB cable.*

A fitted filter is a lighter version of a NAM model, fitted to it on this computer and saved in the model's slot. The Amp's **Fitted Filter** engine plays it with about a quarter of the processor. What it is and how close it gets: [Fitted filters](/firmware/amp-models-and-irs#fitted-filters).

- Each NAM slot shows **Fitted filter** when it has one, or **Make Fitted Filter** to make it.
- **Make Fitted Filters (5)**, under the Amp Models title, makes every missing one, one after another.
- The Sound page offers **Make Fitted Filter** for the Amp's model too.

How it is made: the Manager reads the model from the pedal, plays its test signal through the pedal's own NAM engine, fits the filter to that on this computer and writes it beside the model. It takes about 10 to 60 seconds per model, depending on the computer; once one is made, the page says how long one takes here.

- The bar shows *Making the fitted filter for "…"* with progress, and **Stop**. Stopping abandons the one in progress; those already made stay.
- The result says how close it is: *Saved a fitted filter for "…" in slot 12 (made in 24 s). Its difference from the model on the test signal: … dB (lower is closer).*
- Replacing the model in the slot leaves the old fitted filter unused: make it again.
- Over Bluetooth the page says *Making one needs the USB cable.*

To choose the engine, see the Amp's **Engine** on the [Sound page](/manager/open-stomp-sound#the-block). **Pedal Settings > Amp and Cab > New Amp: Engine** sets what a new Amp starts with.

## Modules

*Open Stomp build 77 or later.* The **Modules** tab only shows when the pedal has effect modules.

Every OD/FX, Mod, Delay and Reverb type is an effect module: the ones that come with the firmware (built in) and any you install, written by anyone with the firmware's effect SDK and shared as `.osfx` files. What they are and what the pedal checks: [Effect modules](/firmware/effect-modules).

The page has two tabs, each with its count: **On the Pedal** and **Library**. Above the list, **All** or a block narrows it, and **Search effects** filters it. Each row shows:

- **Effect**: its name
- **Block**, **Channels** (Stereo or Mono), **Size**, and **DSP**: about how much of the pedal's processing one block of it takes
- on **On the Pedal**, where it comes from: **Built-in**, **From a file**, **Not installed** (a deleted built-in effect) or **Replaced** (a module from a file with the same ID plays instead of this built-in one)

Click a row for the effect's own page: what it does, its version and author, and its knobs. **Back to Modules** (or Esc) returns.

Under the **On the Pedal** list: how full the pedal's module store is (*Modules from files use 3 of 8 slots, … free. Built-in ones use none.*). With firmware build 194 or later, installed effects and shells (from build 195 on the models and IRs too) share one storage and each takes only the room it needs: the line then says how many are installed and how much is free.

### Install a module

1. Click **Install from File…** and pick an `.osfx` file.
2. The **Install Effect Module** dialog shows what it is: **Name**, **Block**, **ID**, **Author**, **Version**, **Sound** (Stereo or Mono), **Knobs**, **Size**, **Processor** and **File** (**From** for one from the library).
3. It says what installing does:
   - a new module: *Anyone can build and share a module: install only files you trust to sound right. A module can't harm the pedal.*
   - the same ID as an installed one: *Replaces version 1 on the pedal. Presets that use it keep their settings.*, or a warning when the pedal's copy is newer than the file
   - a built-in effect's ID (`os.chorus`, …): *The pedal uses it instead of its factory Chorus.* It then shows as **Replaced**
4. Click **Install**. The result: *Installed … (version 2). It's in the Mod Type lists now.*

Installing works over USB, and over Bluetooth with firmware build 191 or later. A file that can't be installed says why: *This file can't be installed: …*, for example a module format newer than the firmware's (update the firmware), a file too large for a place in the store, or a full store (delete a module installed from a file first).

### From the library

The **Library** tab lists the effects in the [Open Stomp effects library](https://github.com/JackMechem/open-stomp-effects).

- **Install** downloads one, checks it against the library's SHA-256 and opens **Install Effect Module** for it. **Update to …** shows when the library has a newer version than the pedal's; **On the Pedal** when the pedal has it.
- **Library channel**: **Follow the Manager** (the Manager's [update channel](/manager/updates#update-channel-stable-or-beta)), **Stable** (the library's newest release) or **Beta** (also the effects added since, from its main branch).
- **Refresh Library** reads the library again. Without a network the Manager uses the copy it was built with (*Offline copy, from when this Manager was built.*).

### Delete and reinstall

- The bin on a row (or **Delete from Pedal** on the effect's page) removes a module, after asking. Presets that use it play that block without it until it's installed again. Deleting an installed module that replaced a built-in one brings the built-in one back.
- A deleted built-in effect stays listed as **Not installed**. Its **Install** puts it back with no file needed (it comes with the firmware). **Install All 3 Built-in Effects** puts back every one.
- A module without an ID (an older module format) can't be deleted: the pedal can't tell it apart.

On the Sound page, an installed module comes after the built-in types in its block's **Type** list, with its own knobs. A preset that uses a module the pedal doesn't have shows **Missing** and the module's number; see [The block](/manager/open-stomp-sound#the-block).

Without modules (a build before 77) the page says *This pedal's firmware has no effect modules: they come with Open Stomp build 77. Update the firmware to install effects.*
