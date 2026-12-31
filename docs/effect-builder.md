# Effect Builder

Make your own effects for a pedal on Open Stomp by drawing them: boxes joined by wires. No code, and nothing to install
besides the Manager. The result is an [effect module](/firmware/effect-modules) like any other.

Open it with **Effect Builder** at the top (no pedal connected) or on the **Modules** page. It needs a computer screen.

## Draw

- **Add a box**: click it in the list, or drag it to where you want it. A right click on an empty place also lists them.
- **Wire two boxes**: pull from a round output to a round input, or click one and then the other. Let go on an empty place
  to choose a new box that is wired straight away.
- **Move a setting**: every setting has a square input. Wire a **Knob**, **LFO**, **Envelope** or **Combine** to it. The setting then
  has two sliders: where 0% and where 100% of that wire put it.
- **Knobs** are the ones the pedal shows, up to 8, from top to bottom as drawn. A knob wired to one setting shows that setting's values.
- **Remove**: select a box or a wire and press Delete. Pull a wire off its input to put it elsewhere.
- Drag an empty place to move around; Ctrl and the wheel (or a pinch) zooms; Shift and drag selects several boxes.
  Ctrl+Z undoes, Ctrl+D duplicates.

Wires may go round in a loop: that is how repeats go through a filter. Put a Delay in the loop, or what goes round arrives
0.7 ms late.

Wire both inputs of the **Output** for a stereo effect. With **Tails** on, the effect rings out when it's turned off, and the pedal
adds the dry signal itself: wire only the wet sound to the Output.

**Effects…** has examples to start from and the effects you made, which are kept as you draw.

## Listen

**Listen** plays a guitar part through the effect, with the same code the pedal runs. You can also choose an audio file, and in
the browser an audio input (use headphones).

## Put It on the Pedal

**Install on Pedal…** works over USB, and over Bluetooth with firmware build 191 or later. Then choose the effect as the Type of its block. Installing it again after a change
replaces the one on the pedal. **Save As** makes a module file that anyone can install, or a drawing to open here again.

The numbers at the bottom say about how much of the pedal's processing and memory it takes. Drives (except Rough) and the
Reverb take the most, over a tenth each. Every built effect takes about 13 KB of the 55 KB that all loaded effects share for their code.

## How It Works

Every built effect is the same small program, the player, with your drawing as its data. The player is
`firmware/sdk/graph/` in the firmware repository; `tools/graph.py` there makes `app/src/builder/assets/player.osfx` (for the pedal)
and `player.wasm` (for listening). `app/src/builder/compile.ts` turns the drawing into that data.
