# Open Stomp Manager

Open Stomp Manager is a free desktop editor and live monitor for the SORAN Dual Stomp Lite, Dual Stomp and Tiny Stomp, for Linux, macOS and Windows. These pages show you how to install it and use everything in its window.

It also installs the [Open Stomp firmware](/firmware/), free replacement firmware for these pedals, and edits a pedal that runs it: see [Open Stomp firmware](/manager/open-stomp).

![Open Stomp Manager editing a pedal on SORAN's firmware (here replaying a capture of one)](./images/main-window.png)

## What it does

With SORAN's own firmware on the pedal, it does what the vendor's *Stomp Manager* does, and also runs on Linux.

- **Connects by itself** over USB or Bluetooth, with no driver, and reads all 99 presets, the settings and the user slots.
- **Live view** of the active preset, the signal chain and every block's parameters. Changes you make on the pedal show up at once.
- **Editing:** pick models, switch blocks on and off, turn knobs, reorder the chain, set the preset volume.
- **Tuner, looper and drum machine** in popups that open by themselves when you bring them up on the pedal.
- **Save, rename and move** presets, and change the pedal's system settings (input trim, global EQ, Bluetooth, USB loopback).
- **Import NAM models and cab IRs** into the user slots, with conversions that sound closer to the original than the official app's ([results on hardware](/nam/#re-amp-comparison)).
- **Back up** one preset or the whole pedal, user models included, to a file you can put back on any pedal.
- **Activity log** of everything happening on the pedal, in plain English, with filters and search.
- **Passthrough:** hear the pedal's USB audio through your computer's speakers or another output.
- **Listen-only mode** that never sends anything, and **capture replay** to try the app without a pedal.
- **Themes**, including your own colours and CSS.

With the Open Stomp firmware on the pedal, it shows that firmware's own pages instead: the sound with scenes and free chains, 100 NAM and 100 IR slots, effect modules, the pedal's settings, its screen and data backups. See [Open Stomp firmware](/manager/open-stomp).

::: info Compatibility
Tested on the Dual Stomp Lite, Dual Stomp and Tiny Stomp (V1.1.1) and the Strich Master Tone (V1.1.0). See [Compatibility](/compatibility) for details and how to report your pedal.
:::

## Start here

1. [Install the app](/manager/install) for your system.
2. [Connect your pedal](/manager/connect) over USB or Bluetooth.
3. Learn the window. With SORAN's firmware:
   - [Presets](/manager/presets): select, save, rename, move and export presets.
   - [Signal chain and effects](/manager/signal-chain): blocks, models, knobs and chain order.
   - [NAM models and IRs](/manager/nam-and-irs): fill the user AMP and IR slots.
   - [Tuner, looper and drums](/manager/tuner-looper-drums)
   - [Backup and restore](/manager/backup): `.ospreset` files.
   - [Settings](/manager/settings): the App Settings window, and the pedal's input trim, global EQ, Bluetooth and loopback.
   - [Passthrough](/manager/passthrough): hear the pedal through your computer's speakers.
   - [Activity log](/manager/activity-log): what the pedal is doing, and capture replay.
4. With the Open Stomp firmware:
   - [Open Stomp firmware](/manager/open-stomp): what the Manager does with it, updates and betas.
   - [Install the Open Stomp firmware](/manager/install-firmware): the Install page, step by step, and going back to stock.
   - [Sound and presets](/manager/open-stomp-sound), [Models, IRs and modules](/manager/open-stomp-models), [Pedal settings, screen and status](/manager/open-stomp-pedal).
5. Everywhere: [Updates](/manager/updates) and [Themes](/manager/themes).
6. Stuck? See the [FAQ](/manager/faq) and [Troubleshooting](/manager/troubleshooting).

## The window at a glance

| Area | What's there |
|---|---|
| Top bar | SORAN's firmware: **Tuner**, **Looper**, **Drums**, **Models & IRs**, the connection status and the **App Settings** gear. Open Stomp: the pages (**Sound**, **Models & IRs**, **Modules**, **Pedal Settings**, **Screen**), **Tuner**, **Looper**, **Drums**, **Mixer**, the DSP load, the battery, the pedal and its **Open Stomp** version, a refresh button and the **App Settings** gear |
| Left | The preset list, with search and a **⋯** menu on each preset |
| Middle | SORAN's firmware: the active preset, its signal chain and the selected block. Open Stomp: the page chosen in the top bar, or **Status & Backup** |
| Right | The activity log, hidden until you open it with Ctrl+L (⌘L on macOS) or **App Settings > Advanced > Activity Log** |

- Click the connection status in the top bar to open its settings (**App Settings > Pedal**); with Open Stomp it opens the **Status & Backup** page.
- In a window narrower than about 900 px the top-bar buttons show only their icons; hover one for its name.
- In a window narrower than about 1000 px the activity log slides over the page instead of taking a column.
- Anything that changes on the pedal glows briefly where it is shown: the preset header, the block in the chain, the knob.
- With no pedal connected, the middle says **Connect Your Pedal**, with **Connection Guide** (this site) and **Connection Settings** (**App Settings > Pedal**).

## The Beta layout

**App Settings > Appearance > Layout** chooses between **Legacy**, the layout above, and **Beta**, which has a side panel. With **Beta**:

- The pages are a strip of icons down the left side, with **Tuner**, **Looper**, **Drums** and **Mixer** at its bottom. Point at an icon for its name.
- Beside the strip are the presets or, on **Models & IRs**, **Modules**, **Shells** and **Pedal Settings**, that page's search, lists and categories. The presets are on **Sound** and **Screen**. **Effect Builder** is there on **Modules**.
- Drag the panel's edge to make it wider or narrower (or focus it and press the left and right arrow keys); double-click it for the usual width.
- **«** collapses the panel. Then point at the menu button at the top left to see it over the page, or click that button to keep it open again.
- The top bar's **DSP** is a bar in the blocks' colours. Point at it for each block's share, or click it for **DSP and Resources**: every block with what it plays, the last minute with its peaks, the effects' code and memory, how many slots are used, and counters such as **Dropouts** since the pedal started. Each block's share needs firmware 1.2.2-beta.5 or newer.
- Ctrl+F searches the page on **Models & IRs** and **Modules**, and the presets elsewhere.

The Manager remembers the layout, the panel's width and whether it's collapsed. Phones have a layout of their own. Both layouts work from the keyboard and with a screen reader; F6 goes between the page and the panel.

## Keyboard shortcuts

On a Mac, use ⌘ for Ctrl. **App Settings > Help** lists the main ones too.

| Keys | Action |
|---|---|
| Ctrl+, | Open App Settings |
| Ctrl+M | Open the models: the **Models & IRs** popup (SORAN's firmware) or the **Models & IRs** page (Open Stomp) |
| Ctrl+L | Show or hide the activity log |
| F6 | Go between the page and the presets or side panel |
| Ctrl+\ | **Beta** layout: collapse the side panel, or keep it open again |
| Ctrl+F | Search the presets; Enter loads the first match, Esc clears the search |
| Ctrl+S | Save the changes into the active preset. On the Open Stomp **Screen** page: save a screenshot |
| Alt+← / Alt+→ | Move the focused chain block one place left or right |
| Enter or Space | Open the focused chain block |
| Delete | Take the focused block out of an Open Stomp free chain |
| Arrow keys, Page Up/Down | Turn the focused knob or slider |
| Shift while dragging a knob | Turn it in fine steps |
| Double-click a knob | Back to its middle (or 0 on centred knobs) |
| Esc | Close a dialog, a menu or the model list |
| R, S, U, Delete | In the Open Stomp **Looper** popup: Record / Play / Overdub, Stop / Play, Undo, Clear |

On the Open Stomp **Screen** page the keyboard also works the pedal: see [Screen](/manager/open-stomp-pedal#screen).

## Command line

```sh
open-stomp-manager [--replay <capture.log>] [--speed <x>] [--version] [--help]
```

| Option | Effect |
|---|---|
| `--replay <file>` | Start replaying a capture log right away, without connecting to the pedal |
| `--speed <x>` | Replay speed (default 4) |
| `-V`, `--version` | Print the version, git commit and library version |
| `-h`, `--help` | Print usage |

## Elsewhere

- Source code and issues: [JackMechem/open-stomp-manager](https://github.com/JackMechem/open-stomp-manager)
- What changed in each version: [Changelog](/manager/changelog)
- The pedal's protocol and the library behind the app: [Protocol](/protocol/) and [Library](/library/)
