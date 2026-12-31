# Install the Open Stomp firmware

How to put the [Open Stomp firmware](/firmware/) on a Dual Stomp Lite, Dual Stomp or Tiny Stomp with Open Stomp Manager, update it, and put the original firmware back: the Install page, step by step.

Read the firmware's own [Install](/firmware/install) page first. It is unofficial firmware, installed at your own risk.

## Open the Install page

**App Settings > Firmware** (at the bottom of the App Settings list) opens the **Install Firmware** page in the middle of the window. It also opens from the arrow button in the top bar when a new Open Stomp release is out.

- It works with a pedal on SORAN's firmware, a pedal on Open Stomp, or no pedal at all, and it stays open while the pedal restarts in update mode.
- **Back to App Settings** (top left; **Back to …** the page you came from, or **Back**) leaves it. It is greyed out while the pedal is being written.
- **Over Bluetooth** the page only says **Connect the Pedal With a USB Cable**: the backup, the pedal data and the update itself all need the cable. Disconnect Bluetooth, plug the pedal in with a USB cable, and the page opens once the pedal is connected over USB.

Each time the page opens, two things come first:

1. **Before You Start**: what replacement firmware means, that SORAN doesn't support it, and that update mode can usually undo an install. Click **I Understand, Continue** (or **Cancel**).
2. **Install Custom Firmware at Your Own Risk**: the disclaimer. Tick **I have read this and accept the risk.**, then **I Agree**. **Cancel**, Esc or a click outside closes the Install page.

Then the four steps show as tabs: **1 Backup**, **2 Firmware File**, **3 Update Mode**, **4 Install**. Click an earlier step to go back to it; a later one opens once the step before it is done.

## Step 1: Backup

**Back Up the Pedal** reads a full copy of the pedal's memory (16 MB). It takes a few minutes and changes nothing on the pedal. Every check in the next steps is made against this copy, and it is how you put the original firmware back later.

::: warning Keep the backup private
It holds your unit's identifiers. Don't post it or attach it to an issue.
:::

1. Connect the pedal **with its stock firmware** (SORAN's V1.1.1, or another stock version such as the Strich Master Tone's V1.1.0), over a **USB cable**, with **Listen Only** off, and wait until the app has read it.
2. Click **Back Up This Pedal**. The page shows *Asking the pedal which model it is…*, then *Reading the pedal's memory: 40%* with the time left, then *Checking and saving the backup…*. **Cancel** stops it; nothing is saved. Leave the pedal connected and don't use it meanwhile.
3. The page says *Saved* and the file's name. The new backup appears in **Backups** and is chosen. Click **Next**.

If it fails it says *The backup failed: … Nothing was saved.*; try again, with another cable or USB port if it keeps failing.

The line above the button says why it can't be pressed, for example:

| It says | Do this |
|---|---|
| *Connect the pedal with its stock firmware over a USB cable…* | Connect it |
| *The backup needs a USB cable; the pedal is connected over Bluetooth.* | Use the cable |
| *Wait until the pedal has been read.* | Wait a moment |
| *Turn Listen only off to back up the pedal.* | **App Settings > Advanced > Listen Only** |
| *Wait until the pedal has said which firmware it runs.* | Wait a moment |
| *This pedal runs the Open Stomp firmware. A backup can only be read from the stock firmware…* | Choose the backup you made before installing it |

On stock firmware other than V1.1.1 the line above the button says so: the button works, and the Manager first
looks for where that firmware lets it read (a few seconds, reading only). If the pedal doesn't answer, it stops and
nothing is saved.

### The backups list

**Backups** lists every backup in `Documents/Open Stomp/Backups` (the **Backups** folder). Choose the one of the pedal you are installing on.

- Each row shows the model, the date, the firmware it was read from and the file name. **This pedal** marks the pedal's own backup, once the pedal runs Open Stomp build 66 or later.
- **Show in Folder** opens the folder at the file; **Save a Copy…** saves a copy elsewhere, to keep it safe.
- A row that can't be used says why: *Can't be used: …* (a damaged or wrong file), or *Not this pedal: the pedal connected is a Tiny Stomp.*
- **Open Backups Folder** opens the folder. **Refresh** looks at it again; the page also looks every few seconds. A 16 MB backup made with another tool can be put there too.
- Each backup is two files, `<model>-<date>-<time>.bin` and a `.json` beside it.

::: warning Use only this pedal's own backup
Until the pedal runs Open Stomp build 66 or later, the Manager can't tell two pedals of the same model apart. Another pedal's backup makes the safety check compare the file with the wrong pedal's memory.
:::

### Skip the backup

**Skip the Backup…** (bottom left) is for when you can't make one. It says plainly what you lose: without a backup there is no way to put back this pedal's own firmware and data, and the check can only compare the file with the model you choose.

1. Under **Which pedal is it?**, choose **Dual Stomp / Dual Stomp Lite** or **Tiny Stomp**. Choosing the wrong model leaves the pedal not starting until you flash it again from update mode.
2. Tick **I understand that I have no backup of this pedal**.
3. Type `SKIP` under **Type SKIP to go on:**.
4. Click **Continue without a backup**, or **Make a Backup Instead**.

Every later step then shows **NO BACKUP — installing without a backup of this pedal**, with **Make a Backup Instead**. Without a backup only an Open Stomp file for that model, or SORAN's official update file, can be installed.

## Step 2: Firmware file

**Choose the Firmware**: **Firmware Files Found** lists the update files (`.bin`) in `Documents/Open Stomp/Firmware` (the **Firmware** folder) and in Downloads.

- **The newest release** is downloaded into the Firmware folder by itself while this page is open, checked against the release's SHA-256, and marked **newest release**. **Release Notes** opens its page. If the lookup or download fails, the line says why, with **Try Again**.
- **The newest beta**, when it is newer than the stable release, shows in a second box. **Download the Beta** downloads it; it is then marked **beta**. See [Betas](/manager/open-stomp#betas).
- If a release needs a newer Manager, the box says so instead of downloading it: update the Manager first ([Updates](/manager/updates)). A release made for a newer Manager than this one still installs, with a note that some features may not show or work.
- Each file says what it is (*Open Stomp 1.2.0 build 159*, *SORAN's official firmware V1.1.1*), which model it is for, its folder and date. A file for the other model says *Not for this pedal*.
- **Use This File** checks a file (**Check Again** for the one in use). **Choose Another File…** checks any other `.bin`.
- **Open Firmware Folder** opens the Firmware folder; **Refresh** looks again.

### The safety check

The check works out exactly what the pedal's memory will hold after the update, from your backup, and refuses anything that would touch the parts the pedal needs to start or to be updated again.

- **Passed every check: Open Stomp 1.2.0 build 159** shows the file, its size and model, and **What changes on the pedal**: each area and the addresses written. **Details of the check** lists everything that was checked.
- **This file can't be installed on this pedal** lists the reasons. Nothing was sent to the pedal; choose another file.

Click **Next** once the file has passed.

### Back to the original firmware

**Restore the Original Firmware** (needs a backup) checks a restore of everything the original firmware uses, exactly as it is in the backup, including the pedal's own original NAM and IR slots, which SORAN's file doesn't bring back. It takes about a minute to write, like SORAN's file. See [Going back to stock](#going-back-to-stock).

## Step 3: Update mode

**Start the Pedal in Update Mode**. Update mode is built into the pedal and is never written by an update. The USB cable has to be plugged in when the pedal turns on: on the Dual Stomp and the Tiny Stomp, turning on from the battery alone starts Open Stomp instead.

1. Keep the pedal connected to this computer with the USB cable.
2. Turn the pedal off.
3. Hold both footswitches down, then turn the pedal on. Keep holding them for a second or two after it is on.

The line under the steps says what the Manager sees:

| It says | Meaning |
|---|---|
| *Waiting for the pedal in update mode…* | Not found yet: check the cable and try the steps again |
| *The pedal is in update mode (update loader …).* | Found. Click **Next** |
| *2 pedals are in update mode. Connect just the one you are installing on.* | Unplug the others |
| *No permission to open the pedal's update-mode device.* | Linux: set up USB access (the box below the line offers it; see [USB access on Linux](/manager/troubleshooting#usb-access-on-linux)) |
| *The pedal in update mode didn't answer: …* or *Couldn't open the pedal in update mode: …* | Unplug it, start it in update mode again |

## Step 4: Install

The step lists the **Firmware**, the **File**, the **Backup** and the **Pedal**. The file is checked once more against the backup before anything is written.

1. Tick **I've read this…**: the pedal stays connected and switched on until the Manager says the update is done.
2. Click **Install**.
3. The page shows *Writing …* with a progress bar. Don't unplug the cable or turn the pedal off. An Open Stomp update takes a few seconds; the original firmware about a minute.
4. **Installed** says *Done in 4 s. Power-cycle the pedal normally (off, then on, without holding anything).*

Then **Install Another File** goes back to step 2 with the same backup, and **Close** goes back to the app, which finds the pedal once it has restarted.

### If the update stops

**The update did not finish** says at which record it stopped and why. The pedal is not lost:

- Don't just turn the pedal on. Power it on with **both footswitches held**, so it starts in update mode instead of the half-written firmware.
- Click **Try Again** once the page sees it in update mode, or go back and restore the backup.

## Your data when you switch firmware

SORAN's firmware overwrites part of the memory Open Stomp keeps its data in.

- **Before going back to stock** (SORAN's file or **Restore the Original Firmware**, on a pedal that ran Open Stomp), step 2 says: *Installing the original firmware erases Open Stomp's NAM/IR slots 11-100 and presets 21-100. Back up the pedal's data first.* Open Stomp's settings, presets 1–20 and slots 1–10 stay. **Back Up the Pedal's Data** (while the pedal still runs Open Stomp) saves an `.osdata` file in `Documents/Open Stomp/Data`.
- If you go on without it, step 4 asks you to tick *Go on without backing up the data: Open Stomp's NAM/IR slots 11-100 and presets 21-100 are lost.*
- **After installing Open Stomp again**, when the Data folder has a backup of this pedal, the **Installed** box offers **Put your data back**: **Put the Newest Back**, or **Put the Older One Back** when an older backup holds more (one made after stock was installed has less in it).

How data backups work: [Pedal data](/manager/open-stomp-pedal#pedal-data).

## Updating Open Stomp

An update is the same steps with a newer file: your backup from before the first install stays the one to choose. The Manager never installs anything by itself. See [Updates](/manager/open-stomp#updates) for how it tells you about new releases.

### Going back to an older version

From firmware build 196 on, NAM models, IRs, effects and shells share one storage. An older version finds only what is where its fixed places were, and can write over the rest. Presets and settings stay. The Manager can convert a data backup for the older version:

1. When you pick the older version, step 2 says so and asks for a backup (**Back Up the Pedal's Data**). It then lists what won't fit there: older versions hold at most 63 effects and 10 shells, and versions before build 185 have no shells. Effects your presets use are kept first.
2. Install it. Step 4 lets you go on without a backup, but then models, IRs, effects and shells may be lost.
3. Turn the pedal off and on. When it is connected again, click **Put Your Things Back** in the **Installed** box, look at what is left out, and put the data back. Then switch the pedal off and on once more.

The backup file itself doesn't change: put it back again after updating and everything returns. Versions before build 67 can't take a data backup.

## Going back to stock

1. Back up the pedal's data first if you want to come back to Open Stomp later ([above](#your-data-when-you-switch-firmware)).
2. Open the Install page and choose your backup in step 1.
3. In step 2, click **Restore the Original Firmware**, or use SORAN's official update file (V1.1.1).
4. Do steps 3 and 4 as for any install.

**Restore the Original Firmware** puts back exactly what your pedal had, its original user slots included. SORAN's file puts back the firmware only.

## Linux, Windows and macOS

- **Linux:** the pedal in update mode and Open Stomp's USB port need a udev rule. The `.deb` and `.rpm` packages install it; with the AppImage or on NixOS, see [USB access on Linux](/manager/troubleshooting#usb-access-on-linux).
- **Windows:** after the install Windows may still use what it remembered about the pedal from SORAN's firmware: see [Pedal not found](/manager/troubleshooting#pedal-not-found).
- **macOS:** nothing to set up.

Problems: [Install problems](/manager/troubleshooting#installing-firmware).
