# Models, IRs and modules (Open Stomp)

The **Models & IRs** and **Modules** pages, with a pedal running the [Open Stomp firmware](/manager/open-stomp). Which files work and how the pedal plays them is in the firmware's guide: [Your own amp models and IRs](/firmware/amp-models-and-irs) and [Effect modules](/firmware/effect-modules).

## Models & IRs

Open it with its tab, or Ctrl+M (⌘M on macOS).

![Models & IRs: the amp models and cab IRs on the pedal, grouped by model](./images/open-stomp-models.png)

The page has two lists:

- **Amp Models**: NAM A2 captures (the Manager sends their A2-Lite part), played by the Amp block.
- **Cabinet IRs**: impulse responses up to 85 ms, played by the Cab block.

Each list says how many slots are used and how many models it holds (*34 of 100 used · 12 models*).

- Slots named `Model | Variant` are grouped under the model: click the model's row (*3 variants*) to show or hide them.
- **Empty slots** at the end opens the list of free slots.
- Each slot has **Empty** and **Import** (**Replace** when it is in use).

Files are converted on this computer and sent to the pedal. Importing works over Bluetooth too, more slowly.

### Import one file

1. Click **Import** on an empty slot (or **Replace** on a used one).
2. Pick a `.nam` file (Amp Models) or a WAV file (Cabinet IRs).
3. **Replace** asks first: *Replace … in slot 12?*

The bar under the page tabs shows *Converting …*, then *Saving … to NAM model slot 12*, then the result: *Saved … to NAM model slot 12 (A2-Lite, … channels, … layers, loudness … dB).* The slot is named after the file.

### Empty a slot

**Empty** asks first: *Empty NAM model slot 12 (…)? Presets that use it then load nothing there.*

### Try a File

**Try a File** loads a `.nam` or WAV file into the pedal without saving it to a slot: it plays at once, and is gone after a power cycle. Use it to hear a file before you import it.

- The result says *Playing … (…). Not saved: it's gone after a power cycle.*
- The page's description lists what you tried this session, and on the Sound page the Amp or Cab shows it as **USB**.
- A preset that uses it can't take it along in an export.

### Import packs

A pack is a zip, or a folder of files: it is saved as one model with its files as variants, into the free slots.

- **Import Pack (zip)…** takes one or more `.zip` files, or loose `.nam` and `.wav` files.
- **Import Pack (folder)…** takes folders. A folder holding files is one pack; a folder holding only folders and zips is a pack each.

The **Import Packs** dialog first shows what would happen: *5 to save, 2 already on the pedal, 1 with the same name as another file here, 3 won't fit*, then one row per file:

| Row says | Meaning |
|---|---|
| **→ slot 12** | Saved to that free slot |
| **already in slot 12** | A slot already has that name: skipped |
| **same name as row 3** | Two files would get the same name: only the first is saved |
| **won't fit** | No free slot of that kind is left |

- Names are `Model | Variant` for a pack with more than one file of a kind, shortened to fit the pedal.
- Notes above the rows say what can't be read, for example *pack.zip: not a zip* or *notes.txt: not a .nam / .wav file, a .zip or a folder*.
- Click **Import 5** to start, or **Cancel**.

While it runs, the bar says *Importing 3 of 5: …* with progress and **Stop**. Files are converted as they're sent; one that can't be used is reported at the end: *Imported 4 of 5 (1 IR with leading silence trimmed), 1 failed (…).*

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

The page lists the modules by block (**OD/FX**, **Mod**, **Delay**, **Reverb**, and **Other** for a kind no block takes), each with how many are installed and not installed. Each module shows:

- its name, and **Installed**, **Not installed** or **Replaced** (an installed module with the same id plays instead of this built-in one)
- its version, author, *Comes with the firmware* for built-in ones, **Stereo** or **Mono**, its size, and about how much of the DSP it takes
- its id (`os.chorus`); hover it for its number

The description at the top says how full the pedal's module store is (*Store: 7 of … places used, … free.*).

### Install a module

1. Click **Install Module…** and pick an `.osfx` file.
2. The **Install Effect Module** dialog shows what it is: **Name**, **Block**, **Id**, **Author**, **Version**, **Sound** (Stereo or Mono), **Knobs**, **Size**, **Processor** and **File**.
3. It says what installing does:
   - a new module: *Anyone can build and share a module: install only files you trust to sound right. A module can't harm the pedal.*
   - the same id as an installed one: *Replaces version 1 on the pedal. Presets that use it keep their settings.*, or a warning when the pedal's copy is newer than the file
   - a built-in effect's id (`os.chorus`, …): *The pedal uses it instead of its factory Chorus.* It then shows as **Replaced**
4. Click **Install**. The result: *Installed … (version 2). It's in the Mod Type lists now.*

Installing needs the USB cable. A file that can't be installed says why: *This file can't be installed: …*, for example a module format newer than the firmware's (update the firmware), a file too large for a place in the store, or a full store (delete a module first).

### Delete and reinstall

- **Delete** removes a module, after asking. Presets that use it play that block without it until it's installed again. Deleting an installed module that replaced a built-in one brings the built-in one back.
- A deleted built-in effect stays listed as **Not installed**. Its **Install** puts it back with no file needed (it comes with the firmware). **Reinstall Built-in Effects** puts back every one.
- A module without an id (an older module format) can't be deleted: the pedal can't tell it apart.

On the Sound page, an installed module comes after the built-in types in its block's **Type** list, with its own knobs. A preset that uses a module the pedal doesn't have shows **Missing** and the module's number; see [The block](/manager/open-stomp-sound#the-block).

Without modules (a build before 77) the page says *This pedal's firmware has no effect modules: they come with Open Stomp build 77. Update the firmware to install effects.*
