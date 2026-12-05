# Presets

How to pick, save, rename and export presets in Open Stomp Manager. The preset list is on the left of the window; the active preset's header is at the top of the middle column.

## The preset list

The list shows all 99 presets, P01–P99, with the names read from the pedal.

- The **active preset** is highlighted and scrolled into view when it changes on the pedal.
- A **dot** next to it, in the theme's accent colour, means its live sound has unsaved edits. The heading above the chain says **Unsaved Changes** too.
- A preset not read yet shows `—` as its name.

| Action | How |
|---|---|
| Select a preset on the pedal | Click it |
| Save the current sound into a preset | Right-click it ([Save as](#save-as)) |
| Export one preset to a file | Hover it and click its export button ([Export](#export-a-preset)) |
| Search | Type in **Search presets** above the list, or press Ctrl+F (⌘F) |

::: warning Unsaved edits
Selecting another preset discards unsaved edits to the current one, exactly as on the pedal itself. The activity log notes it.
:::

### Search

- Search filters by name or by slot: `lead`, `5`, `p5`, `P05` and `05` all work.
- **Enter** selects the first match. **Esc** clears the search.

## The preset header

The header shows the preset number, its name and a few chips.

| Chip | Meaning |
|---|---|
| `● Edited` | The live sound differs from what is stored in this slot |
| `Saved` | The live sound is what is stored |
| `3/8 blocks on` | How many effect blocks are switched on |
| `Pedal shows Amp` | The page the pedal's display is on |

**Volume**, on the right, is the preset volume. Click or drag along it, scroll over it, or focus it and use the arrow keys.

If the header says *Waiting for the pedal…*, the pedal had unsaved edits when the app connected; change preset once (see [Connect your pedal](/manager/connect#what-the-app-reads)).

## Save

When you can edit, the header has **Save**, **Save as…** and **Export…**.

- **Save** stores the live sound in the active slot under its current name.
- It is highlighted when there are unsaved edits.

Every edit you make is heard at once but stays in the pedal's edit buffer until you save.

## Save as

**Save as…** opens the **Save preset** dialog, where you can rename the preset and store it in another slot.

1. Click **Save as…** in the header, or right-click a preset in the list (the dialog opens with that slot chosen).
2. Change the **Name** if you like: up to 16 characters, plain ASCII. Other characters become `?`.
3. Pick the **Slot**. Saving to another slot warns which preset it overwrites.
4. Click **Save**, or press Enter in the name field.

- The saved slot becomes the active preset.
- Saving sends the exact sequence the official app sends: the name, the preset record, then selecting the saved slot.

::: tip Rename a preset
To rename the active preset, use **Save as…**, change the name and keep the same slot.
:::

::: warning Back up first
Settings writes match the official app byte for byte but haven't yet been run on hardware from this app. Preset writes have (through preset import). Back up your presets before relying on them: **Export…** → *Everything* (see [Backup and restore](/manager/backup)).
:::

## Export a preset

You can save a single preset to an `.ospreset` file and put it back later, on this pedal or another one.

- **From the list:** hover the preset and click its export button.
- **From the header:** click **Export…**. With unsaved edits, this exports the preset as saved, without the edits.

The [Backup and restore](/manager/backup) page covers the export dialog, whole-pedal backups and importing.
