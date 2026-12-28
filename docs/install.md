# Installing farhand

The files are in the [newest release](https://github.com/YrFnS/farhand/releases/latest).

## Windows

1. Run the file that ends in `windows-x64-setup.exe`. Windows warns because it
   isn't signed with a paid certificate: **More info**, then **Run anyway**. It
   installs for you alone and needs no administrator.
2. When Windows asks about the firewall, allow private networks. If your devices
   can't reach the PC, look in Windows' settings whether it takes your home
   network for a public one, and make it private.

A newer farhand installs over the old one. To take it away, use Windows' list of
installed apps.

## Android

1. Open the file that ends in `android.apk` on the phone. Android asks whether
   your browser may install apps.
2. To control other devices, that is all.
3. **Basic control** of the phone from another device takes nothing but the phone.
   farhand's first screen lists what is still missing: notifications, touch and,
   if you want it, sound. If the switch for touch is grey, open farhand's **App
   info**, press the three dots and **Allow restricted settings**, then try
   again. Android asks on the phone at each connection.

**Full control** is for those who want more: no question at each connection, and
the lock screen too. It needs farhand's helper, which a computer starts:

1. Turn on USB debugging in the phone's developer options and plug it into a
   computer. Some phones, such as Realme, Oppo, OnePlus and Xiaomi, also want
   "Disable permission monitoring" or "USB debugging (Security settings)", and a
   restart.
2. Get [Android's platform tools](https://developer.android.com/tools/releases/platform-tools)
   and [`farhand-setup.sh`](../android/scripts/farhand-setup.sh).
3. Run these two. On Windows use PowerShell:

   ```
   adb push farhand-setup.sh /data/local/tmp/
   adb shell sh /data/local/tmp/farhand-setup.sh setup
   ```

After each restart of the phone and each update of farhand, run the last one
again with `helper` in place of `setup`. With `undo` it takes everything back;
then turn USB debugging off.

**Without a computer after each restart**, if you want that: run these once, with
the phone on the Wi-Fi where it usually is.

```
adb shell sh /data/local/tmp/farhand-setup.sh trust
adb tcpip 5555
adb shell sh /data/local/tmp/farhand-setup.sh key 5555
adb usb
adb shell sh /data/local/tmp/farhand-setup.sh return
```

At `key` the phone asks whether to allow USB debugging. This time the "computer"
is farhand on the phone itself: compare the fingerprint with the one that the
command shows, tick "Always allow" and press Allow. At `return` it asks the same
about wireless debugging on this network. If one of them fails, run `adb usb` and
then the one with `helper`.

From `trust` to `return` the phone is in no Wi-Fi and has no mobile data. ADB
listens on a port then, and anybody in the same network could have the phone ask
about their own key.

After a restart, once you have unlocked the phone, farhand then waits for a Wi-Fi,
turns wireless debugging on for a
few seconds, starts its helper and turns it off again. Before you do this:

- `trust` gives farhand the right to change all of Android's own settings. It
  uses it for two of them, those of wireless debugging and of how long computers
  stay allowed. Only `undo` takes that right back.

- farhand keeps a key that can do anything on the phone, as a computer can that
  you allowed. The key is locked with Android's key store and only starts the
  helper.
- Android usually forgets a computer that stays away for a week. That would lock
  farhand out too, so it stops for all of them.
- It works only on a Wi-Fi where you ticked "Always allow". At home with more
  than one access point, each counts by itself.
  After a restart elsewhere Android asks about that Wi-Fi. Say yes only to one
  that you trust. farhand waits a minute for it: a later yes leaves wireless
  debugging on until you leave that Wi-Fi.
- USB debugging has to stay on, as for the helper anyway.
- The switch in farhand's settings ends it: the key is thrown away, and Android
  forgets computers again. To turn it on takes these commands again. Use the
  switch or `undo` before you uninstall farhand, or Android goes on to forget no
  computer.

A farhand that you built yourself has another signature. Take it off the phone
before you install the download, and pair again.

## Linux

1. Take the file that ends in `linux-x86_64.AppImage` and put it where it can
   stay, such as `~/.local/bin/farhand`.
2. Make it a program and start it: `chmod +x ~/.local/bin/farhand`, then
   `~/.local/bin/farhand`. If something is missing on your system, it says what.
3. `farhand --help` ends with the lines for Hyprland's settings, among them the
   key that ends every session. If your PC has a firewall, let UDP port 47800 in
   from your home network.

It starts on Ubuntu 24.04 and on anything newer. To be controlled it needs
Hyprland or Sway: GNOME and KDE don't offer what farhand uses.

A newer farhand takes the place of the file. To take it away, turn off its start
with the PC in its settings and delete the file.

# Building it yourself

One command for each device. Each script installs nothing by itself: it names
what is missing with the command that gets it. Run that, then the script again.

Get the code on each PC: `git clone https://github.com/YrFnS/farhand`, then
`cd farhand`.

## A Windows PC

```powershell
powershell -ExecutionPolicy Bypass -File scripts\windows.ps1 -Check
```

- It needs Rust, Microsoft's C++ build tools, FFmpeg and LLVM, all from
  `winget`. Open a new terminal after installing them.
- `-Check` tries the graphics card, the screen and the sound for two minutes.
  What it finds is in `target\farhand-check-windows.txt`.
- Start farhand from the Start menu. When Windows asks about the firewall,
  allow private networks.
- If your devices can't reach this PC, run the script again. It says whether
  Windows blocks farhand or takes your network for a public one, with the
  command that changes it.
- Another Rust may stay the default on this PC. The script picks the right one
  for itself.

## A Linux PC

```sh
scripts/linux.sh --check
```

- `scripts/linux.sh --check-locked` does the same from a locked, dark screen.
  One PC froze that way once, and the file then ends with the step it froze in.
  Save your work first.
- Made for Arch with Hyprland. What the check finds is in
  `target/farhand-check-linux.txt`.
- It ends with the lines for Hyprland's settings, and with one for the firewall
  if there is one.
- To lock it from afar it needs `hypridle` with a lock screen, such as
  `hyprlock`, as its `lock_cmd`. A dark screen can't start without `hyprlock` or
  `swaylock`: farhand starts it at the end if nothing else has locked the PC.

## A phone

Android 13 or newer, plugged into either PC, with USB debugging on.

```sh
scripts/android.sh
```

```powershell
powershell -ExecutionPolicy Bypass -File scripts\android.ps1
```

- It needs a JDK and Android's SDK with its NDK.
- After each restart of the phone, run the same with `helper` at the end. Until
  then farhand works without the helper, only slower to touch.
- Or run it once with `trust`: the phone then starts its helper by itself. What
  that costs is [above](#android).

# Afterwards

## Pair them

Open farhand on both. On one press **Pair a device**. On the other type the
code, scan it with the phone, or paste the link. Do this once for each two
devices. They have to be on the same network, or in the same VPN.

## Files from the other device

1. On the device that has the files, open the other one's settings in farhand and
   turn on **Look through all files here**. An Android phone then opens its own
   page: allow access to all files there.
2. On the other device press **Get files**, pick, and press **Get**.

Pairing alone never allows this, and the device says when somebody looks.

## Later

- **A newer farhand** that you built: `git pull`, then the same command. A running farhand is
  replaced and started again.
- **A smaller farhand on Windows**:
  `scripts/ffmpeg.sh` on the Linux laptop builds an FFmpeg with only what
  farhand uses, 12 MB in place of the full one. Take `target/ffmpeg-windows` to
  the PC, name it with `$env:FFMPEG_DIR = 'C:\...\ffmpeg-windows'`, and run
  the usual command in the same window.
- **Start with the PC**: a switch in farhand's settings.
- **Something is wrong**: `farhand status` in a terminal says what is
  connected, `farhand stop` ends every session that controls this PC. On
  Windows type the whole name: `%LOCALAPPDATA%\Programs\farhand\farhand`.

## Taking away one that you built

| | |
| --- | --- |
| Windows | `powershell -ExecutionPolicy Bypass -File scripts\windows.ps1 -Uninstall` |
| Linux | `scripts/linux.sh --uninstall` |
| Phone | `scripts/android.sh uninstall`, or `android.ps1 uninstall` |

Each leaves the key and the paired devices on the PC and says how to delete
them.
