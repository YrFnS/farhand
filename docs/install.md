# Installing farhand

One command for each device, in this order. Each script installs nothing by
itself: it names what is missing with the command that gets it. Run that, then
the script again.

Get the code on each PC: `git clone https://github.com/YrFnS/farhand`, then
`cd farhand`.

## 1. The Windows PC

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

## 2. The Linux laptop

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

## 3. The phone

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

## 4. Pair them

Open farhand on both. On one press **Pair a device**. On the other type the
code, scan it with the phone, or paste the link. Do this once for each two
devices. They have to be on the same network, or in the same VPN.

## Later

- **A newer farhand**: `git pull`, then the same command. A running farhand is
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

## Taking it away

| | |
| --- | --- |
| Windows | `powershell -ExecutionPolicy Bypass -File scripts\windows.ps1 -Uninstall` |
| Linux | `scripts/linux.sh --uninstall` |
| Phone | `scripts/android.sh uninstall`, or `android.ps1 uninstall` |

Each leaves the key and the paired devices on the PC and says how to delete
them.
