# Signal chain and effects

How to switch effect blocks on and off, pick models, turn knobs and reorder the chain with SORAN's firmware on the pedal. Everything here acts on the live sound of the active preset.

With the Open Stomp firmware the chain can hold more blocks, copies and a Split: see [Sound and presets](/manager/open-stomp-sound#the-signal-chain).

## The chain

**Signal Chain** shows the eight effect blocks of the active preset (Gate, Drive/FX, Amp, Cab, EQ, Mod, Delay and Reverb) in the preset's order. Each block shows its name, its model and a light that is lit, in the block's colour, when it is on.

The looper and drum machine aren't in the chain: they open from the top bar (see [Tuner, looper and drums](/manager/tuner-looper-drums)).

| Action | How |
|---|---|
| Open a block below the chain | Click it, or focus it (Tab) and press Enter or Space |
| Switch a block on or off | Click the light in its top-left corner |
| Move a block | Drag it, or focus it and press Alt+← / Alt+→ ([below](#reorder-the-chain)) |

- Opening a block also makes the pedal's display jump to that block's page, as the official app does.
- The selection follows the pedal: when you open a block's page on the pedal, the app shows that block.
- When you can't edit, the hint beside the title says *Click a block to see its settings.*; you can still look at every block.

## Reorder the chain

You can change the order of the eight effect blocks, Gate included.

- **Drag** a block to another place in the chain. The hint beside the title says *Drag to change the order.* when you can.
- **Keyboard:** focus a block (Tab) and press **Alt+←** or **Alt+→** to move it one place.

The pedal reorders the live preset straight away. Moves made on the pedal show up in the app too.

::: warning Save to keep the order
A new order is a live edit, like a knob turn. Save the preset to keep it; selecting another preset first discards it.
:::

## The block

The panel below the chain shows the selected block.

- The block's name, in its colour, then its **model**. Where the block has more than one model, the model name is a button: click it to open the list of models, numbered as on the pedal, and pick one. Esc or a click outside closes the list. The Amp and Cab lists include your user NAM and IR slots by name.
- **On** / **Off**, top right: switches the block on or off. An off block's panel is dimmed.
- The block's parameters, as knobs or choices. A model without parameters says *This model has no settings.*

## Knobs

| To | Do this |
|---|---|
| Turn a knob | Drag up or down, or scroll over it |
| Make fine steps | Hold **Shift** while dragging or scrolling |
| Reset to the middle | Double-click: 50, or 0 on centred knobs such as EQ bands (they show ±) |
| Step with the keyboard | Focus the knob (Tab), then arrow keys (±1) or Page Up / Page Down (±10) |

- While you turn a knob it shows the number you are setting; once you let go it shows the value as the pedal displays it.
- **Choice parameters** (CAB mic and position, the Boost switch, some modulation shapes) show every option as a button; click one.
- Every change is sent at once as a live MIDI message, so you hear it right away, like turning the pedal's own knobs. It isn't stored until you [save the preset](/manager/presets#save).

## EQ views

The EQ block can be shown three ways. Pick one with **Curve**, **Faders** or **Knobs** in the top right of its panel; the app remembers your choice.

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

**Preset Volume** in the preset header sets the preset volume. Click or drag along it, scroll over it, or focus it and use the arrow keys.

## When you can't edit

Block lights, models, knobs and the volume are greyed out when:

- the app isn't connected, or **Listen Only** is on (see [Connect your pedal](/manager/connect#listen-only))
- the active preset isn't known yet (**Waiting for the Pedal**)
- a capture is replaying
