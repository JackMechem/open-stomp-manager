# Passthrough

Passthrough plays the pedal's USB audio on another output of your computer, such as its speakers, headphones or an audio interface for your monitors. Use it to hear the pedal while you record it in another program, without a second app to route the sound.

It is in **App Settings > Audio**. It uses the pedal only as the computer's audio input and never talks to the pedal itself, so it works the same with SORAN's firmware and the [Open Stomp firmware](/manager/open-stomp).

## Turn it on

1. Connect the pedal with a USB cable. It shows up on the computer as an audio device (**JME STOMPBOX**, or the Open Stomp firmware's name).
2. Open **App Settings** (Ctrl+, or ⌘, on macOS) and choose **Audio**.
3. **Input:** the pedal. The app picks it the first time if it finds it. Any other input works too.
4. **Output:** where to hear it. The app starts with your computer's default output (unless that is the pedal itself).
5. Switch **Play Through This Computer** on, under **Passthrough**.

It plays until you switch it off or quit the app. While it plays, **Passthrough** shows in the top bar; click it to come back to these settings.

| Control | What it does |
|---|---|
| **Play Through This Computer** | On or off. The line under it says what is playing where |
| **Input**, **Output** | The devices. Changing one while it plays moves it there |
| **Volume** | From **Off** up to the pedal's own level (0 dB). It doesn't change the pedal's volume or your computer's |
| **Refresh Devices** | Lists the devices again, after you plug something in |

The app remembers the devices and the volume. Passthrough itself always starts off when you open the app.

Under the controls, while it plays: the sample rates and channels of both devices, how far behind the pedal the sound is (*about 50 ms behind*), and the audio system in use.

## Good to know

- **Latency.** The sound comes out a little after the pedal plays it, from the two devices' buffers and a small reserve between them. On Linux the app goes through PulseAudio or PipeWire, which adds the most: about 50 ms. On macOS and Windows it is usually lower. If it ever runs out of sound it waits a moment and keeps a slightly larger reserve; the line under the controls counts these dropouts.
- **Different sample rates.** The pedal sends 48 kHz. An output at another rate (such as 44.1 kHz) works: the app converts the rate itself and keeps your system's settings as they are.
- **Mono and stereo.** A mono input plays on both sides; a mono output gets both sides mixed.
- **Recording at the same time** is fine: on Linux with PulseAudio or PipeWire, on macOS and on Windows, other programs can use the pedal's input while Passthrough plays it.
- **Don't choose the pedal as the output.** That sends the pedal's sound back into itself; the app warns you if you do.

## If the pedal is unplugged

Passthrough stops and says so (*JME STOMPBOX was disconnected. Passthrough is off.*). Plug it back in, press **Refresh Devices** if the input shows **Not connected**, and switch **Play Through This Computer** on again. The same happens if the output goes away.

On Linux it stops within half a second: PulseAudio and PipeWire would otherwise move the sound to another input, such as the laptop's microphone.
