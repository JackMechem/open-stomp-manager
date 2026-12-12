# Tuner, looper and drums

How to use the pedal's tuner, looper and drum machine from Open Stomp Manager. Their cards sit under the signal chain; the Looper and Drum blocks in the chain open the same controls.

## Tuner

1. Switch the tuner on at the pedal, or click **Start tuner** on the **Tuner** card.
2. Play a string. The card shows the note and how many cents sharp or flat it is.
3. Click **Stop tuner** when you're done.

| Colour | Meaning |
|---|---|
| Green | Within ±5 cents |
| Amber | Within ±20 cents |
| Red | Further off |

- The needle shows −50 to +50 cents around the centre line.
- The card says *listening* while the tuner is on, and *tuner off* otherwise.
- The pedal only reports pitch while its tuner is on.

## Looper

The **Looper** card shows the state (*Empty*, *Recording*, *Playing*, *Overdubbing*, *Stopped*) and the layers (*no layers*, *base layer*, or *overdub layer · undo available*).

| Button | Action |
|---|---|
| **Rec** / **Play** / **Dub** | The pedal's main looper switch. Its label shows what it does next: start recording, close the loop and play, overdub, or stop overdubbing |
| ■ (stop) | Stop |
| ↺ (undo) | Undo or redo the last overdub |
| Bin | Clear the loop |

Below the buttons:

- **Rec level** and **Playback**: the record and playback levels.
- **Sync** on / off: loop sync.
- **Mode** NR / AR: the loop mode. Click to switch.

## Drum machine

The **Drum machine** card shows the pattern name, the BPM and whether it is playing.

- **Play** / **Stop** starts and stops the drums.
- **Level** sets the drum volume.
- To pick a pattern, click the **Drum** block in the [signal chain](/manager/signal-chain). Choose a style (Pop to Metro), then one of its ten patterns.
- The BPM can't be set from the app on the stock firmware: use the pedal's tap tempo. On the
  [Open Stomp firmware](/manager/open-stomp), **Pedal Settings > Drums** has the **Tempo** and **Tap Tempo**.

## When the controls are hidden

The buttons and pattern picker appear only when you are connected with **Listen only** off. Otherwise the cards still show what the pedal is doing.
