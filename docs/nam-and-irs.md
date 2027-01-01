# NAM models and IRs

How to put your own amp captures (`.nam` files) and cab impulse responses (WAV files) into the pedal's user slots with SORAN's firmware on the pedal, and how to rename those slots. You need to be connected with **Listen Only** off.

With the Open Stomp firmware the pedal keeps as many of each as fit, and they have their own page: see [Models, IRs and modules](/manager/open-stomp-models).

## The Models popup

The pedal has **10 user AMP slots** for NAM models and **10 user IR slots** for cab IRs. Open them with **Models & IRs** in the top bar, or Ctrl+M (⌘M on macOS).

The popup has two lists, **Amp Models** and **Cabinet IRs**, each with how many of the 10 are used (*3 of 10 slots used*). **Guide to Models & IRs** at the top opens this page.

- Each slot shows its number and its name, **Empty**, or `–` if it hasn't been read yet.
- A slot counts as empty when it has no name, a name starting with `--`, or the pedal's default name (`USER AMP 03`, `USER IR 07`).
- Each slot has **Rename** and **Import…** (**Replace…** when the slot is in use).
- **Import…** and **Rename** open over the popup and come back to it when they close.
- Without a pedal the lists say *Connect your pedal to see these slots.*

In a preset, the user slots are models 31–40 of the AMP and CAB blocks, listed in the block's model list as `USER AMP NN` and `USER IR NN` with the slot's name.

## Import a NAM model

1. Open **Models & IRs** and click **Import…** (or **Replace…**) on a slot in **Amp Models**.
2. In the **Import NAM Model** dialog, click **Choose File…** and pick a `.nam` file.
3. Check the **Slot**. It starts on the slot you clicked. The dialog warns before you replace a slot in use: *This replaces "…" in User Amp 03.*
4. Choose the **Conversion** and whether to **normalise the level** ([options below](#nam-import-options)).
5. Click **Import**.

- The slot is named after the file, without its extension, like the official app does.
- The conversion runs in the background, with a progress bar and the elapsed time. **Cancel Import** stops it; the slot only changes once the conversion has finished.
- You can close the dialog while it runs (*You can close this; it keeps going.*). The result also appears in the [activity log](/manager/activity-log), for example *Imported "JCM800 Crunch" into USER AMP 03 (optimised, 1:02).*
- When the upload is done, the pedal selects the new model on the AMP block of the live preset as **USER AMP NN**, switched on. Save the preset to keep it there.

### NAM import options

| Option | What it does | Time |
|---|---|---|
| **Optimised: closest to the model** (default) | Open Stomp fits the pedal's two filters through a simulation of the pedal until it sounds like the model. On hardware this is much closer to the real model than the official app's conversion ([results](/nam/#re-amp-comparison)) | About a minute |
| **Official app's algorithm** | The same conversion as the official Stomp Manager | A few seconds |
| **Normalise the level, like NAM plugins** (on by default) | Every model plays at the same volume, whatever level it was captured at. Only the volume changes, not the tone | No extra time |

Without normalising, an import keeps the model's own level, as the official app's imports do, and that is often quiet.

While an optimised import runs, the dialog shows *Measuring the model and rendering the test signal…*, then *Fitting the pedal to the model: step N of 300*. The official algorithm shows *Measuring the model…*.

## Import an IR

1. Open **Models & IRs** and click **Import…** (or **Replace…**) on a slot in **Cabinet IRs**.
2. In the **Import IR** dialog, click **Choose File…** and pick a WAV file.
3. Check the **Slot** (same rules as for NAM).
4. Choose the **Conversion**.
5. Click **Import**.

- **Any WAV works:** 16, 24 or 32-bit, or float, at any sample rate (it is resampled to 48 kHz). For a stereo file, the first channel is used.
- The slot is named after the file: its first 16 characters, without the extension, like the official app does.
- While it runs the dialog says *Converting the IR…*.
- When the upload is done, the pedal shows the CAB page and selects the IR on the CAB block of the live preset as **USER IR NN**, switched on. Save the preset to keep it there.

### IR import options

| Option | What it does |
|---|---|
| **Optimised: fitted to the 8 ms the pedal plays** (default) | The pedal only plays the first 384 samples (8 ms) of an IR, so Open Stomp fits those 384 samples to the whole IR. Much closer on the pedal, especially for IRs with a long tail or a delayed start |
| **Official app's algorithm (the IR's first 42.7 ms)** | Exactly what the official Stomp Manager sends. IRs with a long tail or a delayed start come out 35–45 dB too quiet |

## Over Bluetooth

Imports work over Bluetooth too, which the official app doesn't offer.

- The upload takes about 10 seconds instead of under one.
- The dialog says done when the upload is queued, so leave the pedal connected for those seconds.

## Rename a user slot

1. Open **Models & IRs** and click **Rename** on a slot.
2. Type the new **Name**: up to 16 characters, ASCII only (other characters become `?`, and the dialog says so).
3. Click **Rename**.

- Only the name changes; the slot's sound stays exactly as it is.
- **Rename** is greyed out for an empty slot, and when you aren't connected with **Listen Only** off.
- The official app can't do this.

## The app's copy of your models {#app-copy}

Every model you import with Open Stomp Manager is also kept, with its original `.nam` or WAV file, in the app's data folder (`user-slots/`).

- [Backups](/manager/backup) include that original file, so the model can be converted again later.
- A copy only counts while the pedal's slot still has the same name; renaming in the app keeps it in step.

::: details Where the data folder is
The folder is the app's data directory for the identifier `io.github.jackmechem.open-stomp-manager`:

| System | Folder |
|---|---|
| Linux | `~/.local/share/io.github.jackmechem.open-stomp-manager/user-slots/` |
| macOS | `~/Library/Application Support/io.github.jackmechem.open-stomp-manager/user-slots/` |
| Windows | `%APPDATA%\io.github.jackmechem.open-stomp-manager\user-slots\` |
:::

## Learn more

- How the pedal plays NAM models and IRs, and why the optimised conversions sound closer: [NAM & IR research](/nam/)
- Measured results on hardware: [NAM and IR conversion](/nam/)
- Import problems: [Troubleshooting](/manager/troubleshooting#stock-imports-and-exports)
