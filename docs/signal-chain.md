# Signal chain and effects

How to switch effect blocks on and off, pick models, turn knobs and reorder the chain. Everything here acts on the live sound of the active preset.

## The chain

The **Signal chain** card shows every block of the active preset, in chain order:

1. the eight effect blocks, Gate included, in the preset's order
2. then **Looper** and **Drum**, which always sit after the chain

Each block shows its model and whether it is on. Switched-on blocks are coloured.

| Action | How |
|---|---|
| Open a block below the chain | Click it, or focus it and press Enter or Space |
| Switch a block on or off | Click the power light in its top-left corner |
| Go back to following the pedal | Click the open block again |
| Move a block | Drag it, or focus it and press Alt+← / Alt+→ ([below](#reorder-the-chain)) |

Opening a block also makes the pedal's display jump to that block's page, as the official app does.

## Reorder the chain

*New in 0.9.3.* You can change the order of the eight effect blocks, Gate included.

- **Drag** a block to another place in the chain. The card title says *Drag blocks to reorder* when you can.
- **Keyboard:** focus a block (Tab) and press **Alt+←** or **Alt+→** to move it one place.

The pedal reorders the live preset straight away. Moves made on the pedal show up in the app too.

::: warning Save to keep the order
A new order is a live edit, like a knob turn. Save the preset to keep it; selecting another preset first discards it.
:::

Looper and Drum can't be moved.

## The block detail

The card below the chain shows one block.

- By default it **follows the pedal**: whatever you touch on the pedal, or the pedal page you open, is shown.
- Once you click a block in the chain it is **pinned**. The chain shows *Pinned · click again to follow the pedal*.
- **Follow pedal** in the card's header returns to following.

For effect blocks the header holds:

- **Model name**, with its number (`#08`): click it to open the list of the block's models. The AMP and CAB lists include your user NAM and IR slot names.
- **On / Bypassed:** switches the block on or off.

Looper and Drum open their own controls (see [Tuner, looper and drums](/manager/tuner-looper-drums)); the Drum one also has the pattern picker.

## Knobs

| To | Do this |
|---|---|
| Turn a knob | Drag up or down, or scroll over it |
| Make fine steps | Hold **Shift** while dragging |
| Reset to the middle | Double-click: 50, or 0 on centred knobs such as EQ bands (they show ±) |
| Step with the keyboard | Focus the knob, then arrow keys (±1) or Page Up / Page Down (±10) |

**Choice parameters** (CAB mic and position, the Boost switch, some modulation shapes) show every option as a button; click one.

Every change is sent at once as a live MIDI message, so you hear it right away, like turning the pedal's own knobs. It isn't stored until you [save the preset](/manager/presets#save).

## EQ views

The EQ block can be shown three ways. Pick one with the switch in the top right of its panel; the app remembers your choice.

| View | What it shows |
|---|---|
| **Curve** | The frequency response from 20 Hz to 20 kHz, with a point for each band |
| **Faders** | A row of vertical faders, one per band, like a graphic EQ |
| **Knobs** | A knob per band, like the other blocks |

In the curve and fader views:

- **Move a band:** drag up or down. On the curve, drag anywhere in the graph: the nearest band follows the pointer.
- **Nudge a band:** scroll over it, or focus it and use the arrow keys (±1) or Page Up / Page Down (±10). On the curve, Left and Right move between bands.
- **Reset a band to 0:** double-click it.
- **The 10-band EQ's Gain and Volume** stay as knobs beside the bands.

::: info The curve is an estimate
The pedal doesn't say how many dB a band's −50…+50 steps are worth. The curve assumes ±12 dB, which only affects how wide a boost looks and how neighbouring bands blend. The points always sit at the exact values.
:::

## Preset volume

**Volume** in the preset header sets the preset volume. Click or drag along it, scroll over it, or focus it and use the arrow keys.

## When you can't edit

Blocks, knobs and the volume are greyed out when:

- the app isn't connected, or **Listen only** is on (see [Connect your pedal](/manager/connect#listen-only))
- the active preset isn't known yet (*Waiting for the pedal…*)
- a capture is replaying
