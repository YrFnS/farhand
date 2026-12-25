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
3. For touch from another device, switch on farhand's accessibility service in
   Android's settings. If the switch is grey, open farhand's **App info**, press
   the three dots and **Allow restricted settings**, then try again.

**To reach the phone at any time**, also when it is locked, farhand needs its
helper, which a computer starts:

1. Turn on USB debugging in the phone's developer options and plug it into a
   computer.
2. Get [Android's platform tools](https://developer.android.com/tools/releases/platform-tools)
   and [`farhand-setup.sh`](../android/scripts/farhand-setup.sh).
3. Run these two. On Windows use PowerShell:

   ```
   adb push farhand-setup.sh /data/local/tmp/
   adb shell sh /data/local/tmp/farhand-setup.sh setup
   ```

After each restart of the phone and each update of farhand, run the last one
again with `helper` in place of `setup`.

A farhand that you built yourself has another signature. Take it off the phone
before you install the download, and pair again.

## Linux

Made for Arch with Hyprland. There is no download: the script below builds it.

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

# Afterwards

## Pair them

Open farhand on both. On one press **Pair a device**. On the other type the
code, scan it with the phone, or paste the link. Do this once for each two
devices. They have to be on the same network, or in the same VPN.

## Later

- **A newer farhand** that you built: `git pull`, then the same command. A running farhand is
  replaced and started again.
- **A smaller farhand on Windows**, for a PC with an NVIDIA card:
  `scripts/ffmpeg.sh` on the Linux laptop builds an FFmpeg with only what
  farhand uses, 9 MB in place of the full one. Take `target/ffmpeg-windows` to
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
