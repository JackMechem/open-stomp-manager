# Open Stomp Manager

**An open-source editor for the SORAN Dual Stomp Lite, Dual Stomp and Tiny Stomp guitar pedals, for Linux, macOS and Windows.**

[![CI](https://github.com/JackMechem/open-stomp-manager/actions/workflows/ci.yml/badge.svg)](https://github.com/JackMechem/open-stomp-manager/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/JackMechem/open-stomp-manager)](https://github.com/JackMechem/open-stomp-manager/releases)
[![Docs](https://img.shields.io/badge/docs-site-blue)](https://open-stomp.dev/)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

Version **0.13.1** · [Download](https://github.com/JackMechem/open-stomp-manager/releases) ·
[User guide](https://open-stomp.dev/manager/) · [Changelog](CHANGELOG.md)

Open Stomp Manager does what the vendor's *Stomp Manager* does, and also runs on Linux. Edit presets, watch the
pedal live, and import NAM amp models and cab IRs with conversions that sound closer to the original than the
official app's.

![Open Stomp Manager](docs/images/main-window.png)

## Compatibility

| Pedal | Status |
|---|---|
| SORAN Dual Stomp Lite | Tested (firmware V1.1.1, USB and Bluetooth) |
| Strich Master Tone | Tested by [Matt Garman](https://github.com/matt-garman) (firmware V1.1.0, USB and Bluetooth). A rebranded Dual Stomp Lite. |
| SORAN Dual Stomp | Tested (firmware V1.1.1, USB). The expression pedal works on the pedal but isn't sent over USB, so it can't be shown or set. |
| SORAN Tiny Stomp | Tested (firmware V1.1.1, USB) |

Any pedal that shows up as USB `3962:2000` "JME STOMPBOX" is likely the same hardware. Tried the app with another pedal or
firmware? Please send a [hardware report](https://github.com/JackMechem/open-stomp-lib/issues/new?template=hardware_report.yml).
More on the [compatibility page](https://open-stomp.dev/compatibility).

## Features

- **Connects by itself** over USB or Bluetooth, with no driver, and reads all 99 presets, settings and user slots.
- **Live view** of the active preset, signal chain, every block's parameters, tuner, looper and drum machine.
  Changes made on the pedal show up instantly.
- **Editing:** pick models, switch blocks, turn knobs, set preset volume, run the looper and drum machine.
- **Save and rename** presets, and change system settings (input trim, global EQ, wireless, USB loopback).
- **Import NAM models and cab IRs** into the user slots
  ([how the conversion compares](https://open-stomp.dev/nam/#re-amp-comparison)).
- **Browse [TONE3000](https://www.tone3000.com)** (Open Stomp firmware): pick amp captures and IRs from its library
  and import them. Powered by TONE3000.
- **Open Stomp firmware:** installs it, and edits a pedal that runs it (sound, models, modules, settings,
  screen, backups).
- **Activity log** of everything happening on the pedal, in plain English, with filters and search.
- **Listen-only mode** that never sends anything, and **capture replay** to try the app without a pedal.

Live editing and imports are verified on hardware. Preset save and settings writes send exactly what the official
app sends, but haven't been run on hardware yet, so back up your presets first.

## Install

Download the package for your platform from [Releases](https://github.com/JackMechem/open-stomp-manager/releases):

| Platform | Package |
|---|---|
| Linux (x86_64) | `…-linux-x86_64.deb` (Debian, Ubuntu), `….rpm` (Fedora, openSUSE) or `….AppImage` (any distribution) |
| macOS 11+ (Apple Silicon and Intel) | `…-macos-universal.dmg`, or the same app as a `.zip` |
| Windows 10+ (x86_64) | `…-windows-x86_64-setup.exe`, or the portable `.zip` |

- **macOS:** the app isn't notarized, so macOS blocks it the first time. Open it, click *Done* on the warning, then
  go to *System Settings → Privacy & Security*, scroll down and click *Open Anyway*. (On macOS 14 and older,
  right-clicking the app and choosing *Open* also works.) If macOS says the app is damaged, run
  `xattr -dr com.apple.quarantine "/Applications/Open Stomp Manager.app"` in Terminal and open it again.
- **Windows:** the app isn't signed, so SmartScreen may show *Windows protected your PC*. Click *More info*, then
  *Run anyway*. Quit the official Stomp Manager first; only one program can use the pedal's MIDI port at a time.
  The app uses Windows' built-in WebView2, which the installer adds if it's missing.
- **Linux:** the app uses the system's WebKitGTK; the `.deb` and `.rpm` pull it in.
- **Nix:** `nix run github:JackMechem/open-stomp-manager/stable`. Use `/unstable` for pre-releases.

### Betas

New features come out first as **betas** (pre-releases, marked *Pre-release* on the
[releases page](https://github.com/JackMechem/open-stomp-manager/releases), versions like `0.13.0-beta.1`). To get them
as they come out, choose **App Settings > About > Updates > Update Channel: Beta**; the Manager then also says when there's
a new beta of the Open Stomp firmware, which its Install page offers beside the stable release. Betas may have bugs:
please [report them](https://github.com/JackMechem/open-stomp-manager/issues). More in
[Updates](https://open-stomp.dev/manager/updates).

Then plug in the pedal. The [user guide](https://open-stomp.dev/manager/) explains everything in the window.

## Building from source

The app is a Rust ([Tauri](https://tauri.app)) program with a React and TypeScript interface. It depends on the
[open-stomp](https://github.com/JackMechem/open-stomp-lib) library through a sibling checkout, so clone both side by
side:

```sh
git clone https://github.com/JackMechem/open-stomp-lib
git clone https://github.com/JackMechem/open-stomp-manager
cd open-stomp-manager/app
pnpm install
pnpm tauri dev
```

You need Rust 1.95 or newer, Node 22 or newer and pnpm. On Linux, also install the WebKitGTK, ALSA and D-Bus headers
(`libwebkit2gtk-4.1-dev librsvg2-dev libasound2-dev libdbus-1-dev` on Debian/Ubuntu). With Nix, `nix develop` has
everything, and `nix run` builds and starts the app.

`pnpm tauri dev` reloads the window as you edit the interface. No pedal? Replay a recorded session:

```sh
pnpm tauri dev -- -- --replay ../captures/logs/01-main-session.log --speed 8
```

See [docs/building.md](docs/building.md) for packaging and platform details.

## Documentation

- [User guide](https://open-stomp.dev/manager/): using the app, troubleshooting
- [Building](docs/building.md) and [releasing](docs/releasing.md): builds, packaging, CI and releases
- [Architecture](docs/architecture.md): how the app is put together

The pedal's protocol, the library and the NAM/IR analysis are documented in
[open-stomp-lib](https://github.com/JackMechem/open-stomp-lib). Everything is on the
[documentation site](https://open-stomp.dev/).

## Contributing

Bug reports, feature ideas and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) to get started.
Changes to how the app talks to the pedal usually belong in the
[library](https://github.com/JackMechem/open-stomp-lib) first.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option. Unless you
state otherwise, any contribution you submit is dual-licensed the same way, without additional terms.

The bundled Inter font is licensed under the SIL Open Font License 1.1
([details](app/src/assets/fonts/README.md)).

## Disclaimer

Open Stomp Manager is an independent interoperability project. It is not affiliated with or endorsed by SORAN,
NUX/Cherub or JiYou; product names are trademarks of their owners. This repository contains no vendor binaries or
firmware. Use it at your own risk.

The TONE3000 and T3K logos in `app/src/assets/tone3000/` belong to TONE3000. They are not covered by the licences
above: they are used unchanged, as TONE3000's [API terms](https://www.tone3000.com/api/terms) ask of an
integration.
