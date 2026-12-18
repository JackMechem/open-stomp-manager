# Install

How to download and install Open Stomp Manager on Linux, macOS and Windows, or run it with Nix. No pedal driver is needed on any system: the pedal is a class-compliant USB audio and MIDI device.

## Downloads

Get the package for your system from the [releases page](https://github.com/JackMechem/open-stomp-manager/releases). Every file is named `open-stomp-manager-vX.Y.Z-<platform>.<ext>`, for example `open-stomp-manager-v0.13.0-linux-x86_64.deb`.

| System | File | Use it for |
|---|---|---|
| Linux (x86_64) | `…-linux-x86_64.deb` | Debian, Ubuntu |
| | `…-linux-x86_64.rpm` | Fedora, openSUSE |
| | `…-linux-x86_64.AppImage` | Any distribution |
| macOS 11+ (Apple Silicon and Intel) | `…-macos-universal.dmg` | The usual install |
| | `…-macos-universal.zip` | The same app, zipped |
| Windows 10+ (x86_64) | `…-windows-x86_64-setup.exe` | The installer (recommended) |
| | `…-windows-x86_64.zip` | Portable copy, no install |

::: info
The `.app.tar.gz`, `.sig` and `latest.json` files on the release page are for the app's [self-update](/manager/updates). You don't need to download them.
:::

## Linux

- **`.deb` / `.rpm`:** install it with your package manager. It pulls in what the app needs: WebKitGTK, GTK, ALSA and D-Bus (D-Bus is for Bluetooth, through BlueZ).
- **AppImage:** make it executable (`chmod +x open-stomp-manager-*.AppImage`) and run it. It bundles WebKitGTK, so it is much larger than the packages.

::: tip Blank or flickering window
On NVIDIA with Wayland, start the app with `WEBKIT_DISABLE_DMABUF_RENDERER=1 open-stomp-manager`.
:::

Bluetooth works on Linux with no setup since 0.10.1, including on distributions whose BlueZ has its MIDI plugin. If it doesn't, see [Bluetooth on Linux](/manager/troubleshooting#bluetooth-on-linux).

## macOS

1. Open the `.dmg` and drag **Open Stomp Manager** to Applications.
2. Open the app. macOS blocks it the first time, because it is ad-hoc signed and not notarized. Click **Done** on the warning.
3. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

- **macOS 14 and older:** you can also right-click the app and choose **Open**.
- **"The app is damaged":** run this in Terminal, then open the app again:

  ```sh
  xattr -dr com.apple.quarantine "/Applications/Open Stomp Manager.app"
  ```

- **Bluetooth:** the first time, macOS asks whether the app may use Bluetooth. If you refuse, the app carries on with USB only.

## Windows

1. Run `…-windows-x86_64-setup.exe`.
2. If SmartScreen shows **Windows protected your PC**, click **More info**, then **Run anyway**. The app isn't code-signed, so Windows warns about it.
3. Quit the official Stomp Manager before you start this app. Only one program can use the pedal's MIDI port at a time.

- **WebView2:** the app uses Windows' built-in WebView2. The installer downloads it if it's missing (Windows 10 before 21H2).
- **Portable `.zip`:** unzip it and run `open-stomp-manager.exe`. It needs WebView2 already installed, and it can't [update itself](/manager/updates).

## Nix

```sh
nix run github:JackMechem/open-stomp-manager/stable     # the newest release
nix run github:JackMechem/open-stomp-manager/unstable   # the newest release or pre-release
nix run github:JackMechem/open-stomp-manager/v0.13.0    # one release
nix run github:JackMechem/open-stomp-manager           # the latest commit on main
```

On NixOS, add it to a flake-based system:

```nix
# flake.nix
inputs.open-stomp-manager.url = "github:JackMechem/open-stomp-manager/stable";

# configuration.nix
environment.systemPackages = [ inputs.open-stomp-manager.packages.${pkgs.system}.default ];
```

Following `/stable`, `nix flake update` brings in each new release.

## Try it without a pedal

The app can replay a recorded session between the official app and the pedal:

```sh
open-stomp-manager --replay 01-main-session.log --speed 8
```

The capture logs are in the repository's [`captures/logs`](https://github.com/JackMechem/open-stomp-manager/tree/main/captures/logs). You can also start a replay from the window: see [Replaying a capture](/manager/activity-log#replaying-a-capture).

## Next

- [Connect your pedal](/manager/connect)
- To build the app yourself, see [Building](/manager/building).
