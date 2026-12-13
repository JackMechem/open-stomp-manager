# Contributing to Open Stomp Manager

Thanks for your interest in Open Stomp Manager! You don't need to know Rust to help: bug reports, UI feedback,
testing on your OS or pedal, and docs fixes are all valuable.

## Ways to help

- **Report a bug or suggest a feature.**
  [Open an issue](https://github.com/JackMechem/open-stomp-manager/issues/new/choose).
- **Test on your setup.** Your OS, desktop environment, or a pedal other than the Dual Stomp Lite.
- **Improve the docs**, especially the [user guide](docs/index.md) (one page per part of the app, in `docs/`).
- **Write code.** See [where help is wanted](#where-help-is-wanted) below.

For anything bigger than a small fix, please open an issue first so we can agree on the approach before you spend
time on it.

## Which repository?

| Repository | What goes there |
|---|---|
| **open-stomp-manager** (this one) | The app's UI, packaging, and the capture and reverse-engineering tools |
| [open-stomp-lib](https://github.com/JackMechem/open-stomp-lib) | SORAN's firmware: the protocol, device behaviour, NAM/IR conversion, protocol docs |
| [open-stomp-firmware](https://github.com/JackMechem/open-stomp-firmware) | The Open Stomp firmware, its user guide, and the flasher crate the installer uses |
| [open-stomp-site](https://github.com/JackMechem/open-stomp-site) | The website, [open-stomp.dev](https://open-stomp.dev), which copies in the docs of the other three |

If a feature needs a pedal on SORAN's firmware to do something new (a message, a record field, a command), add it
to the library first, then use it here. If it needs something new from the Open Stomp firmware (a setting, a control,
a USB command), that is a firmware pull request, with this one beside it. Each has its own contributing guide:
[library](https://github.com/JackMechem/open-stomp-lib/blob/main/CONTRIBUTING.md),
[firmware](https://github.com/JackMechem/open-stomp-firmware/blob/main/CONTRIBUTING.md).

## Setting up

You need [Rust](https://rustup.rs) 1.95 or newer, [Node](https://nodejs.org) 22 or newer and
[pnpm](https://pnpm.io) (`corepack enable` gets the right version). On Linux, also install the WebKitGTK, ALSA and
D-Bus headers:

```sh
sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev libasound2-dev libdbus-1-dev pkg-config   # Debian, Ubuntu
sudo dnf install webkit2gtk4.1-devel librsvg2-devel alsa-lib-devel dbus-devel pkgconf         # Fedora
```

The app uses the library from a sibling checkout, so clone both side by side:

```sh
git clone https://github.com/JackMechem/open-stomp-lib
git clone https://github.com/JackMechem/open-stomp-manager
cd open-stomp-manager/app
pnpm install
pnpm tauri dev
```

Library changes in `../open-stomp-lib` are picked up by the next build. With Nix, `nix develop` gives you a shell
with everything.

### Project layout

```
app/src/                    the interface (React, TypeScript, CSS): components/, store.ts, types.ts
app/src-tauri/              the Rust side: hub.rs (engine and state), view.rs (what the interface sees),
                            log.rs (activity log), import.rs (NAM/IR import), tauri.conf.json (packaging)
docs/                       user guide, building, architecture
packaging/                  release helpers
tools/dev/                  scripts that drive the app (WebDriver) and take screenshots
tools/, captures/, analysis/  reverse-engineering tools and data (see below)
```

### Working without a pedal

Replay a recorded session to develop without a pedal:

```sh
cd app
pnpm tauri dev -- -- --replay ../captures/logs/01-main-session.log --speed 8
```

For the pages of a pedal on Open Stomp, the firmware's `tools/pedal_pty.py` runs the real firmware in an emulator
behind a serial port; start a debug build with `STOMP_FIRMWARE_PORT` pointing at it
([docs/building.md](docs/building.md#develop)).

Editing a `.tsx` or `.css` file updates the window at once. Right-click → **Inspect** opens the web inspector.
[docs/building.md](docs/building.md#develop) has more development shortcuts.

### Working with a pedal

Live edits only change the pedal's current sound, so they are safe to experiment with. Saving presets and changing
settings overwrite stored data: back up your presets first. **Listen only** in the top bar stops the app from
sending anything.

## Checks

CI runs these on Linux, macOS and Windows. Run them before opening a pull request:

```sh
(cd app && pnpm typecheck)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Code guidelines

- **Match the surrounding code.** The Rust isn't formatted with `rustfmt`, so please don't reformat code you aren't
  otherwise changing. Lines go up to about 120 columns.
- **Read state, send through the hub.** Components only read the store; user actions go through `send` and the
  hub's commands, which use the `Device` helpers so listen-only mode and the activity log keep working.
  [docs/architecture.md](docs/architecture.md) explains why.
- **Keep `types.ts` in step** with `view.rs` and `hub::Cmd` when you change what the two sides exchange.
- **Keep `fwParams.ts` in step with the firmware.** It mirrors the Open Stomp firmware's blocks, keys, ranges, lists
  and Settings groups (its first lines name the firmware files). A firmware change to any of them needs a change
  here.
- **Reuse the styles.** Colours, spacing and buttons are in `app/src/styles/global.css`; each component has its own
  `.css` next to it.
- **Include a screenshot** in pull requests that change the UI.

## Pull requests

1. Fork the repository and create a branch from `main`.
2. Make your change, and update the [user guide](docs/) page for it if users would see it.
3. Add a line to the `[Unreleased]` section of [CHANGELOG.md](CHANGELOG.md) if users would notice the change.
4. Run the [checks](#checks).
5. Open a pull request that says what changed and why. Link the issue if there is one, and say which OS you tested
   on and whether you used a real pedal.

If your change needs an unreleased library change, open the library pull request first and link it.

## Where help is wanted

- **Preset and settings writes on hardware.** They send exactly what the official app sends, but haven't been run
  on a pedal from the app yet. Reports either way help.
- **Linux packaging** beyond `.deb`, `.rpm`, AppImage and Nix: Flatpak, distribution repositories.
- **New captures** for the library's [open questions](https://open-stomp.dev/protocol/open-questions)
  (see below).

## Reverse-engineering tools

This repository also holds the tools that recovered the protocol. You only need them to investigate something the
library doesn't know yet.

| Path | What it is |
|---|---|
| `tools/sniffer/` | macOS CoreMIDI interposer that records the official app's MIDI traffic |
| `tools/decode/` | Python decoders for capture logs, and screenshot OCR |
| `tools/namconv/` | Harness and scripts used to work out the official NAM conversion |
| `captures/logs/` | Recorded sessions (also the library's test vectors) |
| `captures/LAB_NOTES.md` | The notebook from the original capture session |
| `analysis/` | Static-analysis dumps of the vendor app, and the scripts that made them |

How to make new captures is described in the library's
[capture methodology](https://open-stomp.dev/protocol/capturing).
Never commit vendor binaries, firmware, or third-party NAM/IR files; `.gitignore` already excludes the usual
locations.

## Releases

Releases are made by the maintainer; [docs/releasing.md](docs/releasing.md) describes the steps.

## Code of conduct and security

Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md). Found a security problem? Please report it
privately, as [SECURITY.md](SECURITY.md) explains, not in an issue.

## License

By contributing, you agree that your contributions are dual-licensed under [MIT](LICENSE-MIT) and
[Apache-2.0](LICENSE-APACHE), like the rest of the project.
