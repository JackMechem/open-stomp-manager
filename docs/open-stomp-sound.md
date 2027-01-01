# Sound and presets (Open Stomp)

The **Sound** page and the preset list, with a pedal running the [Open Stomp firmware](/manager/open-stomp). What each block and its controls do on the pedal is in the firmware's guide: [The blocks](/firmware/blocks) and [Presets and scenes](/firmware/presets-and-scenes).

![The Sound page: a free chain of eleven blocks, the Amp's controls below](./images/open-stomp-sound.png)

Some of what is here needs a newer firmware build; the Manager shows only what the pedal has.

## The preset header

At the top of the Sound page:

- **P05** (or *No preset loaded*), **Volume** with the preset's own volume when it isn't 0 dB (set in the [Mixer](/manager/open-stomp#mixer)), and **Unsaved changes** with a dot when the sound differs from what is saved.
- The preset's name (or *Unsaved sound* when no preset is loaded).
- **Scene** **1** to **4** ([Scenes](#scenes)), beside **Save As…**.
- **Save As…** and **Save**. **Save** (or Ctrl+S, ⌘S on macOS) stores the sound in the loaded preset; it is highlighted when there are changes. **Save As…** opens **Save Preset** ([below](#save-rename-and-delete)).

Under the header, what is playing now:

- **Master**: the pedal's master knob, which isn't part of presets (set it on the pedal).
- **Input**: the input peak over the last 0.2 s, in dB, or *Silent*. It is highlighted above −1 dB: turn the input trim down (**Pedal Settings > Audio > Input trim**).
- **Looper** ([below](#looper)).
- **Footswitches**: what the footswitches do now (*Scenes*, *Stomp*, …).

## Scenes

A preset holds four scenes: four versions of its sound, switched without a gap. The amp model, the IR and the chain are shared.

- Click **1** to **4** to switch. Edits go to the scene in use; **Save** stores all four.
- Hover **Scene** to see how many values scenes 2–4 hold (*12 values are saved in scenes 2–4.*).
- Scenes 2–4 are saved as the values that differ from scene 1. If they differ in too many, saving fails with *scenes 2–4 differ from scene 1 in more values than a preset can hold*: make them differ less and save again.

More: [Presets and scenes](/firmware/presets-and-scenes#scenes).

## Looper

Beside the **Input** meter: the looper's state (*Empty*, *Recording*, *Playing*, *Overdubbing*, *Stopped*), a bar for where it is in the loop, and the time (*3.2 s / 8.0 s*).

| Button | Does what |
|---|---|
| **Record** / **Play** / **Overdub** | The left looper footswitch: what it does next |
| **Stop** / **Play** | The right looper footswitch |
| **Undo** / **Redo** | Undo or redo the last overdub (holding the left looper footswitch) |
| **Clear** | Clear the loop (holding the right looper footswitch) |

After recording, the first button plays or overdubs as **Pedal Settings > Looper > After recording** says. The looper's settings: [Pedal Settings > Looper](/manager/open-stomp-pedal#pedal-settings). How the looper works: [Tuner, Looper and Drums](/firmware/tuner-looper-drums).

**Looper** in the top bar opens the full looper in a popup: the same buttons and its settings, and from build 140 **Undo** and **Redo** apart, **½ Half Speed**, **Reverse**, the loop's waveform, and over USB **Save WAV** and **Load WAV**. With the popup open, R records / plays / overdubs, S stops or plays, U undoes and Delete clears (after asking).

## The signal chain

**Signal Chain** shows the preset's blocks in order. Each tile shows the block's name, a light that is lit when it is on, and its type, model or main setting (the Gate shows its threshold, the Split how many blocks each row holds).

| Action | How |
|---|---|
| Edit a block | Click it, or focus it (Tab) and press Enter or Space |
| Switch a block on or off | Click its light |
| Move a block | Drag it, or focus it and press Alt+← / Alt+→ |

- The order is saved with the preset.
- The selected block follows the pedal: when you open a block's page on the pedal, the Manager shows it.
- A changed tile glows briefly when the change came from the pedal.

With firmware 1.2.2-beta.5 or newer, a block that is on also shows how much of the pedal's processor it takes (**DSP**), on its tile and in its panel. The figures are averages over half a second, and come to less than the total in the top bar, which counts the pedal's own work too. The pedal's screen shows them as well: **Pedal Settings > Display > DSP on blocks**.

### Fixed or free

**Fixed** / **Free**, beside the title, is the preset's chain mode (also on the pedal's Preset page).

- **Fixed:** the eight blocks once each (Gate, OD/FX, Amp, Cab, EQ, Mod, Delay, Reverb), each on or off, plus the Wah while **Pedal Settings > Chain > Wah in fixed chains** is on.
- **Free:** up to 12 blocks in any order, copies included: one Gate, Wah and Split, two Amps and two Cabs (build 139; one before), up to three OD/FX, EQ, Mod and Delay, and two Reverbs. Copies are numbered (**Delay 1**, **Delay 2**) while more than one is in the chain.

Switching asks first when blocks would change: **Make the Chain Free?** (a free chain starts with the blocks that are on, so the ones that are off leave it) or **Make the Chain Fixed?** (a fixed chain drops copies and brings missing blocks back switched off).

In a free chain:

- **N of 12 blocks** beside **Fixed** / **Free** counts them.
- **Add Block** at the end lists every kind, with how many are in the chain (*Delay (2 of 3)*, *Amp (in the chain)*). A new block goes at the end, switched on. When the chain holds 12 it says **Full (12)**.
- **×** on a tile, **Remove** in the block's header, or Delete on a focused tile takes a block out. Its settings are kept for when it comes back.
- **Clear Chain** takes every block out, after asking (**Clear the Chain?**). An empty chain passes the input straight to the output.

### The Split

In a free chain you can add one **Split**. It plays two rows of blocks side by side and mixes them back.

- The rows show in a box under the Split's tile, row **A** above row **B**.
- Drag blocks into a row, out of it or between rows: up to four per row. The Gate can't go in a row, nor the Amp and Cab before build 139.
- Each row has its own **+** (**+ Add to row A** when it is empty).
- The Split's page has **Level A**, **Pan A**, **Level B** and **Pan B**. With **Pedal Settings > Audio > Output** on **Stereo**, A hard left and B hard right give one row per side; on **Mono** the two are mixed. Off, the signal passes by both rows.
- While the chain has a Split, each block that can go in a row has **Path**: **Main**, **Row A** or **Row B**.
- Removing the Split keeps its rows' blocks in the chain.

## The block

Below the chain: the selected block's name, then what it plays, its **On** / **Off** switch, and its controls.

- **Type** (OD/FX, EQ, Mod, Delay, Reverb) or **Model** (Wah): click the name to pick from the list. With effect modules (build 77), installed modules come after the built-in types, and the block shows *Effect module by …, version …* with the module's id; a preset that uses a module the pedal doesn't have shows **Missing** and the module's number, and the block lets the sound through unchanged until you **Install it** or pick another type ([Modules](/manager/open-stomp-models#modules)).
- **Amp** and **Cab**: the model or IR, picked from the pedal's slots. A model with several variants shows how many (*Mesa Rectifier (3)*) and a **Variant** list beside it. A file tried with **Try a File** shows as **USB**. If the slots are empty: *Nothing saved yet. Import NAM models* (or **Import IRs**), which opens Models & IRs. If the pedal couldn't load the slot: *The pedal couldn't load this model. Try another slot, or import it again.*
- **Amp: Engine** (**Native NAM A2 Lite** or **Fitted Filter**) shows when the model has a fitted filter, as on the pedal. Otherwise the block offers **Make Fitted Filter** ([Fitted filters](/manager/open-stomp-models#fitted-filters)).
- **Amp: Normalize** (firmware 2.0.0 on): the model's level, -24 to +24 dB from the level stored in its file, as a knob
  next to Input and Output. It is saved to the model, not the preset: every preset that plays the model uses it, and
  presets and scenes don't change it. **Learn Normalize** sets it from your playing: click it and play normally for 8
  seconds (the button shows how far along it is; click again to stop). Pedal Settings › Amp and Cab › **Normalize
  level** sets how loud learning makes models and moves every normalized model together.
- **Cab: Length** (**Full**, 43, 21, 11 or 5 ms). The pedal itself labels Full with the IR's own length and lists only the shorter ones.
- **EQ: Preset**: the pedal's curves for this EQ type. It shows the one the values match, or **Custom**. The EQ also has a curve: drag a point (frequency and gain on the Parametric type, gain on the graphic ones), scroll over a peak to change its Q, double-click it for 0 dB.
- **Delay: Sync** (build 86): **Tempo** or **Own**. On Tempo, once there is a tempo (tap tempo or MIDI clock), **Time** is greyed: the tempo times **Tap note** sets it. On Own, the delay keeps its own **Time** and **Tap note** goes. The note under the controls says where the tempo comes from.
- **Output** (**Stereo** / **Mono**): on Mod, Delay and Reverb (and OD/FX with a stereo module) while **Pedal Settings > Audio > Output** is **Stereo**.
- **Wah**: the note under it says how to move **Position**. On firmware 1.2.0 and later any pedal in **Pedal Settings >
  Expression Pedal** can move it (the full Dual Stomp's own, a pedal in the Tiny Stomp's Exp / Ctrl jack, a MIDI
  pedal); before that, the full Dual Stomp's pedal (slot B). A MIDI CC mapped in **Pedal Settings > MIDI CCs** works too.

Knobs work as everywhere in the app: drag up or down (Shift for fine steps), scroll, arrow keys and Page Up / Page Down, double-click for the default. Choices show as buttons or a list. Every change is heard at once and marks the preset **Unsaved changes** until you save.

## The preset list

The pedal's presets, P01–P100, are on the left of every Open Stomp page. Only the presets in use are listed; a search for a number shows that preset even when it is empty.

- Click a preset to load it. If the sound has unsaved changes, the Manager asks first: **Discard Your Changes?** (*Loading P12 “…” loses the changes to the current sound: they aren't saved.*), with **Load Preset**.
- **New Preset** at the foot of the list opens **New Preset P12** for the first empty number: **Free chain** (no blocks yet) or **Fixed chain** (the eight blocks), every value at its default, then **Create Preset** (build 138; before that, **Save Current Sound Here…**). Clicking an empty preset opens it too. When all 100 are used it is greyed out.
- The loaded preset is highlighted, with a dot while it is edited.
- **Search presets** (Ctrl+F) filters by name or number (`lead`, `5`, `p5`, `P05`). Enter loads the first match; Esc clears.

**⋯** on a preset (or right-click it):

| Item | Does what |
|---|---|
| **Save Current Sound Here…** | Opens **Save Preset** with that preset chosen |
| **Rename…** | Opens **Rename P05** |
| **Export to File…** | Saves the preset with its model and IR to a file ([below](#export-and-import)) |
| **Delete** | Empties the preset, after asking: **Delete Preset?** (*P05 “…” is deleted from the pedal. This can't be undone.*) |

A greyed item says why when you hover it (*An empty preset has no name*, *Needs the USB cable*, …).

### Save, rename and delete

- **Save Preset** has **Name** (up to 23 characters, plain ASCII; others become `?`) and **Preset** (the number). Saving over another preset warns: *This overwrites P12 "…".* Without a name the pedal keeps the loaded preset's name (or the target's, else *Preset 12*).
- **Rename** changes only the name. A preset needs a name.
- **Delete** empties the preset number.

The result shows in the bar at the top of the page: *Saved preset 5: …*, *Preset 5 is now "…".*, *Preset 5 deleted.*

## Export and import

Open Stomp exports take a preset's NAM model and IR with it, so it plays the same on another Open Stomp pedal. They need the USB cable, and Open Stomp build 66 (export) or 67 (import) or later.

These files are not the same as the `.ospreset` files of SORAN's firmware ([Backup and restore](/manager/backup)): each kind can only be imported by its own firmware's pages.

### Export

- **One preset:** **⋯ > Export to File…** on it. The file is an `.ospreset`.
- **Every preset:** **Export All…** under the preset list. The file is an `.ospresets`, each model and IR in it once.
- The save dialog starts in `Documents/Open Stomp/Presets`.
- The result says what was saved, and notes anything left out: a model that is the last **Try a File** upload, or a slot that is empty.

### Import

1. **Import…** under the preset list, and pick an `.ospreset` or `.ospresets` file.
2. The **Import Presets** dialog checks the file and the pedal's slots (*Checking the file and the pedal's slots…*), then lists each preset, where it goes, and its model and IR: *already in slot 12* (the same model is on the pedal) or *saved to empty slot 40*.
3. Choose where the presets go:
   - one preset: **Preset number**
   - several: **Into the empty preset numbers**, or **At the numbers they had**
4. If presets on the pedal would be replaced, the dialog lists them in red; tick **Replace it.** (or **Replace them.**).
5. Click **Import**.

If something stops the import, the dialog says so in red and nothing is written, for example *The pedal has 3 empty preset numbers; the file holds 8 presets. Delete some presets, or put them at the numbers they had.* or *There's no empty NAM model slot for "…". Delete a NAM model from the pedal first.*

The result: *Imported 8 presets into the pedal. 2 new models and IRs saved, 3 already on the pedal.*
