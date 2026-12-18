# Updates

How Open Stomp Manager finds and installs new versions. Whether it can update itself depends on how you installed it.

## When the app checks

- **At startup**, every time.
- **When you ask:** **App Settings > About > Updates > Check for Updates**. It then says *Checking…*, *You have the latest version.* or *Version 0.9.4 is available.*, with a **Get Version 0.9.4** button that opens its release page. The same button also looks for a new [Open Stomp firmware](/manager/open-stomp#updates) release.
- While an update downloads or installs, **Check for Updates** and the channel are greyed out, and About says *Updating to 0.9.4.*

Which releases you're offered depends on the **update channel** (below): stable releases only, or betas too.

## Update channel: Stable or Beta

**App Settings > About > Updates > Update Channel**, under the app's version:

- **Stable** (the default): only full releases.
- **Beta**: also pre-releases (versions like `0.13.0-beta.1`). Betas are for trying new features early, and they may
  have bugs. On Beta the app offers whichever is newest, a beta or a stable release, so once the next stable
  version is out you move on to it by yourself.

Changing the channel checks for updates on the new channel straight away.

On Beta, the top bar also says when there's a new beta of the [Open Stomp firmware](/manager/open-stomp#betas).

Changing the channel back to Stable doesn't put an older version on: you stay on your beta until a newer stable
release comes out. To go back right away, install the stable release from the
[releases page](https://github.com/JackMechem/open-stomp-manager/releases).

On Nix, the channel is the branch you follow: `stable` for stable releases, `unstable` for betas
(`github:JackMechem/open-stomp-manager/unstable`).

## What happens next

| You installed | What happens |
|---|---|
| macOS (`.dmg` or `.zip`) | Downloads the update, installs it and restarts the app |
| Windows, with the `-setup.exe` installer | Downloads the update, installs it and restarts the app |
| Linux (`.deb`, `.rpm`, AppImage) | A bar says a newer version is out; **Get it** opens its release page |
| Windows portable `.zip` | Same as Linux |
| Nix | Same as Linux; update with `nix flake update` |

### Self-updating copies (macOS, Windows installer)

1. A bar at the top of the page shows *Downloading Open Stomp Manager 0.9.4…* with a progress bar.
2. If an import, restore or export is running, the bar says *Open Stomp Manager 0.9.4 installs and restarts when the pedal work in progress is done.* It waits for it to finish.
3. The bar says *Installing Open Stomp Manager 0.9.4…*, and the app restarts into the new version.

The update is signed; the app only installs one signed with the project's key.

### Everywhere else

- The bar says *Open Stomp Manager 0.9.4 is out (you have 0.9.3).*
- Click **Get it** to open the release page, then install it the way you installed this copy (see [Install](/manager/install)).
- Click **×** to hide the bar.

## When a check fails

- **At startup** (no network, say): the app says nothing.
- **A check you started:** the bar shows *Couldn't check for updates: …* and a **Releases** button that opens the releases page. **App Settings > About** shows the same message.
- **A failed download or install** is always shown (*Couldn't download 0.9.4: …*, *Couldn't install 0.9.4: …*), with **Releases**, which opens that release's page. Install it by hand from there.
- Close the bar with its **×**.

See [Troubleshooting](/manager/troubleshooting#updates) for more.

See the [changelog](/manager/changelog) for what's in each version.
