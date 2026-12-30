`doom.bin`: Doom for the pedal (Pedal Settings › Doom, `fw/doom.rs`), GPL-2.0-or-later. Its source is in open-stomp-firmware:
`firmware/doom/` (the port) and `firmware/third_party/doomgeneric/` (the game). From `firmware/` there:

    python3 -I doom/build.py third_party/doomgeneric OUT

The game's data (a WAD) isn't here and must not be added: people choose their own.
