# Tuner, looper and drums

How to use the pedal's tuner, looper and drum machine from Open Stomp Manager with SORAN's firmware on the pedal. Each one opens in a popup.

With the Open Stomp firmware, **Tuner**, **Looper** and **Drums** in the top bar open that firmware's own popups: see [Looper](/manager/open-stomp-sound#looper) and [Drums](/manager/open-stomp-pedal#drums).

## The popups

- **From the app:** click **Tuner**, **Looper** or **Drums** in the top bar. Like the official app, this also brings the tool up on the pedal: the tuner switches on, or the pedal's display turns to the looper or drum page.
- **From the pedal:** a popup opens by itself when you switch the tuner on, or turn the pedal's display to the looper or drum page. It closes again when the pedal leaves it.
- A small light on the top-bar button shows while that tool is running: the tuner on, a loop recorded or playing, the drums playing.
- Close a popup with its **×** or Esc. **Closing the tuner popup switches the pedal's tuner off**, as leaving it on the pedal does.

## Tuner

1. Click **Tuner** in the top bar (or switch the tuner on at the pedal).
2. Play a string. The popup shows the note, how many cents sharp or flat it is, and **In tune**, **Flat** or **Sharp**.
3. Close the popup, or click **Turn Off**, when you're done.

- The needle shows −50 to +50 cents around the centre line. The marked zone in the middle is ±5 cents: within it the note counts as **In tune** and turns the theme's success colour.
- With the tuner on and no note it says *Play a string*; with it off, *The tuner is off*, and **Turn On** switches it on.
- The pedal only reports pitch while its tuner is on.
- **Speak Tuning** has a screen reader say the note, then *in tune* or how many cents flat or sharp, when it settles or changes. It is off until you turn it on, and is remembered on this computer. The tuner popup of the Open Stomp firmware has it too.

## Looper

The **Looper** popup shows the state (*Empty*, *Recording*, *Playing*, *Overdubbing*, *Stopped*) and what is recorded (*Nothing recorded*, *One layer*, or *An overdub on top; Undo removes it*).

| Button | Action |
|---|---|
| **Record** / **Play** / **Overdub** | The pedal's main looper switch. Its label shows what it does next: start recording, close the loop and play, overdub, or stop overdubbing and play |
| **Stop** | Stop |
| **Undo** | Undo or redo the last overdub |
| **Clear** | Clear the loop |

Below the buttons:

- **Record Level** and **Playback Level**: the record and playback levels.
- **Loop Sync** on / off.
- **Mode** **NR** / **AR**: the loop mode. Click to switch.

## Drum machine

The **Drums** popup shows the pattern name, whether it is *Playing* or *Stopped*, and the BPM. Under them, the ten styles (Pop to Metro) and the selected style's ten patterns: click a style, then a pattern. The style of a pattern picked on the pedal is shown by itself.

- **Play** / **Stop** starts and stops the drums.
- **Level** sets the drum volume.
- To pick a pattern, choose a style in the popup (Pop to Metro), then one of its ten patterns.
- The BPM can't be set from the app on the stock firmware: use the pedal's tap tempo. On the
  [Open Stomp firmware](/manager/open-stomp), its **Drums** popup has **Tempo** and **Tap**.

## When the controls are hidden

Unless you are connected with **Listen Only** off, the buttons, levels, switches and patterns are greyed out, and a note at the top of the popup says why (*Connect your pedal to use this.*). The popups still show what the pedal is doing.
