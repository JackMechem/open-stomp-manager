# Presets

How to pick, save, rename, move and export presets in Open Stomp Manager with SORAN's firmware on the pedal. The preset list is on the left of the window; the active preset's header is at the top of the middle.

With the Open Stomp firmware the list works differently (100 presets, delete, rename): see [Sound and presets](/manager/open-stomp-sound#the-preset-list).

## The preset list

The list shows all 99 presets, P01–P99, with the names read from the pedal.

- The **active preset** is highlighted and scrolled into view when it changes on the pedal.
- A **dot** next to it, in the theme's accent colour, means its live sound has unsaved changes. The header says **Unsaved changes** too.
- A preset not read yet shows `—` as its name.
- The presets can't be clicked until the app is connected with **Listen Only** off.

| Action | How |
|---|---|
| Select a preset on the pedal | Click it |
| Save the current sound into a preset | **⋯** (or right-click) **> Save Current Sound Here…** ([Save as](#save-as)) |
| Move a preset to another number | Drag it onto another preset, or **⋯ > Move To…** ([Move](#move-a-preset)) |
| Export one preset to a file | **⋯ > Export to File…** ([Export](/manager/backup#export)) |
| Back up the whole pedal | **Export All…** under the list ([Backup and restore](/manager/backup)) |
| Put presets back from a file | **Import…** under the list ([Backup and restore](/manager/backup#import)) |
| Search | Type in **Search presets** above the list, or press Ctrl+F (⌘F) |

The **⋯** button shows when you hover a preset. Right-clicking a preset opens the same menu. Use the arrow keys to move through the menu, Enter to pick, Esc to close. A greyed item says why when you hover it, or to a screen reader when you reach it.

From the keyboard, Tab goes to the list once, and once more to that preset's **⋯**. The up and down arrows, Page Up, Page Down, Home and End move through the presets; Enter selects.

::: warning Unsaved changes
Selecting another preset discards unsaved changes to the current one, exactly as on the pedal itself. The app doesn't ask first.
:::

### Search

- Search filters by name or by number: `lead`, `5`, `p5`, `P05` and `05` all work.
- **Enter** selects the first match on the pedal. **Esc** clears the search.
- While the list is filtered, presets can't be dragged.

## The preset header

The header above the chain shows:

- the preset number (`P05`), and **Unsaved changes** with a dot when the live sound differs from what is stored
- the preset name (**Untitled** if it has none)
- **Save As…** and **Save**
- **Preset Volume**: click or drag along it, scroll over it, or focus it and use the arrow keys, Page Up, Page Down, Home and End

## Save

**Save** (or Ctrl+S, ⌘S on macOS) stores the live sound in the active preset under its current name.

- It can only be pressed when there are unsaved changes.
- Every edit you make is heard at once but stays in the pedal's edit buffer until you save.

## Save as

**Save As…** opens the **Save Preset** dialog, where you can rename the preset and store it in another slot.

1. Click **Save As…** in the header, or **⋯ > Save Current Sound Here…** on a preset in the list (the dialog then opens with that slot chosen).
2. Change the **Name** if you like: up to 16 characters, plain ASCII. Other characters become `?`, and the dialog says so.
3. Pick the **Slot**. Saving to another slot warns which preset it overwrites: *This overwrites P12 "…".*
4. Click **Save**, or press Enter in the name field.

- The saved slot becomes the active preset.
- Saving sends the exact sequence the official app sends: the name, the preset record, then selecting the saved slot.

::: tip Rename a preset
To rename the active preset, use **Save As…**, change the name and keep the same slot.
:::

## Move a preset

You can move a preset to another number. The presets in between shift one place to make room, as when you drag an item in a list.

- **Drag** a preset in the list and drop it on another one. While you drag, a label shows *name → P12*. Near the top or bottom of the list it scrolls.
- **⋯ > Move To…** opens the **Move Preset** dialog: pick the number in **Move P05 "…" To**, then click **Move**. The dialog says which presets move up or down one place, and how many are rewritten on the pedal.

- Moving rewrites every preset between the two numbers on the pedal. A bar under the list shows *Moving P05 to P12…* with progress, then the result for a few seconds.
- The active preset stays selected.
- If the move touches the active preset while it has unsaved changes, the dialog opens first and warns: *The active preset is reloaded, so its unsaved changes will be lost.*
- You need to be connected with **Listen Only** off, and the whole pedal must have been read. Moving isn't possible while an import or a move is running.

## Export a preset

You can save a single preset to an `.ospreset` file and put it back later, on this pedal or another one: **⋯ > Export to File…** on the preset. The [Backup and restore](/manager/backup) page covers the export dialog, whole-pedal backups and importing.
