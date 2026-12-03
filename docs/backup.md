# Backup and restore

How to save presets, or a backup of the whole pedal, to an `.ospreset` file and put them back, on this pedal or another one. Any computer with Open Stomp Manager can open the file.

## What a file can hold

| | Single preset | Everything (backup) |
|---|---|---|
| Presets | The one preset | All 99 |
| User models | The user AMP and IR slots that preset uses | Every user AMP (NAM) and IR slot in use |
| System settings | No | Yes: input trim, global EQ, wireless, loopback |

- Each preset is stored as the pedal's raw record, so settings the app doesn't understand yet are kept too.
- Each model is stored as the **converted data the pedal plays**, read back from the pedal. That's not the original `.nam` or WAV file (those never reach the pedal), so importing it puts the slot back exactly as it was, with no conversion. The official app can't read models back.
- Models you imported with Open Stomp Manager also carry their **original file** (see [The app's copy of your models](/manager/nam-and-irs#app-copy)).

::: tip Back up before you experiment
Make a full backup before trying new firmware, or before relying on preset and settings writes.
:::

## Export

1. Open the **Export presets** dialog:
   - **Export…** under the preset list: one preset or everything.
   - Hover a preset in the list and click its export button, or click **Export…** in the preset header: that preset.
2. In **Export**, pick *Everything: all presets, user slots and settings*, or one preset.
3. Check the list of user AMP and IR slots the file will include.
4. Click **Export…** and choose where to save the file.

- A single preset's file is named after it (`P05 Big Muff Lead.ospreset`); a backup is named `Open Stomp backup <date>.ospreset`.
- Exporting reads each model back from the pedal: about a second for all twenty slots over USB, longer over Bluetooth. The dialog shows *Reading the models from the pedal…* with a progress bar.
- When it's done the dialog says what it saved, for example *Saved 99 presets and 6 models to …*.
- Exporting from the header while the preset has unsaved edits saves the preset as stored, without the edits.

::: warning Models by name only
To read the models you must be connected with **Listen only** off. Otherwise they go into the file by name only, and can only be used on a pedal that already has a slot with that name. The dialog lists any model that went in by name only.
:::

The dialog also waits until the app has finished *Reading the pedal…*.

## Import

1. Click **Import…** under the preset list.
2. Click **Choose file…** and open an `.ospreset` file (the picker also accepts `.json`). The dialog shows which app made it and when.
3. Choose what to put back ([below](#presets)).
4. Click **Import**.

You need to be connected with **Listen only** off, and the app must have finished *Reading the pedal…*.

### Presets

- **A single preset** goes to the slot you pick in **Save to**. The dialog warns which preset it replaces.
- **A backup** lists every preset, ticked. **All** and **None** tick or clear them all. Each ticked preset goes back to its own number, replacing what's there.

### Models

For each model in the file, the dialog shows a slot choice.

| Case | What happens by default |
|---|---|
| The pedal already has it (a user slot with the same name) | Used where it is: *already there* |
| It's new to the pedal | Goes into its old slot if that's empty, else the first empty one |
| No empty slot, or you don't want it | Pick a slot by hand (it says what it replaces), or **Don't import** |
| The file has only its name | *Not available: no copy in the file*; only usable where a same-named slot exists |

- After new firmware, a backup goes back exactly where everything was.
- The presets are changed to point at wherever their models end up.
- **Don't import** leaves a model out; presets that use it then play whatever is in that slot. The dialog warns how many presets that affects.
- Two models can't go into the same slot; the dialog says so.
- If a choice replaces a model on the pedal, the dialog warns that presets already using that slot will play the new model.

::: details How "the same name" is matched
A model matches a pedal slot when their names are equal as the pedal stores them: ASCII (other characters become `?`), at most 31 characters, trimmed. Default names (`USER AMP 03`) and empty slots never match. A model looks at its own old slot first, so two slots with the same name each keep theirs.
:::

### System settings

Backups only: tick **Also restore the system settings (input trim, global EQ, wireless, loopback)** to put those back too. It is off by default.

### What the import does

1. **Converts** any model the file has no converted copy of (about a minute each for NAM). This step shows a progress bar and can be cancelled with **Cancel import**; nothing is written until it's done.
2. **Writes** the models, then the presets, then the settings. The dialog counts the writes the pedal confirms. Keep the pedal connected; **Hide** closes the dialog while it finishes.
3. **Selects the preset that was active** before, then **reads everything back** from the pedal.

The result, for example *Imported 99 presets and 6 models, and the system settings.*, appears in the dialog and the [activity log](/manager/activity-log). It also says if a model couldn't be uploaded, or if the pedal confirmed fewer writes than were sent (then check the presets).

## File format

::: details What's inside an .ospreset file
An `.ospreset` file is JSON (`"format": "open-stomp-presets"`, version 1). It holds:

- `createdBy` and `created`: the app version and local time that made it
- `device`: the pedal's product name and firmware
- `presets`: each preset's slot (`index`, 0-based), `name`, and its 110-byte `record` in hex (the record is authoritative)
- `models`: each user slot's `kind` (`amp` or `ir`), `slot`, `name`, the converted data (`converted`: 2048 floats, base64, and the slot factor) and, when the app has it, the original file (`source`, base64, with the conversion options)
- `settings`: the 17-byte system settings record in hex (backups only)

A file made by a newer version of the app asks you to update before opening it.
:::
