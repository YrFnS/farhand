# Phase 0 tests

Throwaway tests that decide how the remote control app gets built. Nothing here goes into the app.

| Test | Question | Needs |
| --- | --- | --- |
| 1. Capture | Does capture work without a prompt, through the lock screen and after a reboot? | Phone, USB once |
| 2. Touch | How far behind are accessibility touches, compared with a helper that has ADB's rights? | Phone, USB |
| 3. Speed | How long from a tap on the phone to the changed picture from the PC? | Phone, PC, same Wi-Fi |

## Before you start

- Phone: Android 13 or newer, Developer options on, USB debugging on. On Xiaomi also "USB debugging (Security settings)".
- PC for the phone app: Android Studio or the SDK, and `adb` on the PATH.
- PC for the speed test: Rust, and ffmpeg on the PATH (`winget install Gyan.FFmpeg`, or `sudo pacman -S ffmpeg`).

Install the app and set up the phone. The commands are the same on Windows and Linux, except `gradlew`
instead of `./gradlew` on Windows.

```sh
cd phase0/phone
./gradlew installDebug
cd ..
adb push scripts/phone.sh /data/local/tmp/phase0.sh
```

## 1. Capture

First without the setup, to see what a normal app gets:

1. Open "Phase 0 test", press **1**, allow the prompt.
2. Lock the phone, wake it, swipe up to the PIN pad, unlock.

Then with it:

```sh
adb shell sh /data/local/tmp/phase0.sh setup
```

3. Press **1** again and repeat step 2.
4. Restart the phone, unlock it, wait 15 seconds, open the app.

`setup` lets this one app capture without asking and switches its accessibility service on. Other
accessibility services stay on.

## 2. Touch

```sh
adb shell sh /data/local/tmp/phase0.sh helper
```

It opens the app. Press **2** and keep your hands off for 30 seconds. The helper runs until the phone restarts.

## 3. Speed

On each PC, once without the phone, then with it:

```sh
cd phase0/pc
cargo run --release -- --self-test
cargo run --release
```

The second command prints an address and a code. Enter both in the app and press **3**. It takes about a minute.
Esc closes the pattern on the PC.

- Use 5 GHz Wi-Fi for the phone, and note whether the PC is on cable or Wi-Fi.
- `--look` in place of the pattern shows your normal desktop on the phone.
- Windows asks about the firewall: allow private networks only.
- If the phone can't connect to the laptop, a firewall or WARP may be in the way. With ufw:
  `sudo ufw allow from 192.168.0.0/16 to any port 47800 proto tcp`, and `sudo ufw delete allow ...` afterwards.

**The speed test isn't encrypted.** Anyone on the same network could read the picture, so run it at home only.
The code keeps others from connecting, and the phone can only click the middle of the screen.

## Send back

"Share the results" in the app, which starts with the phone's model and Android version, and the text of each `--self-test`.

## Reading the numbers

- Target: 50 ms typical and 80 ms at worst for test 3 on home Wi-Fi.
- On Hyprland the picture passes through main memory, which the real app will avoid. The program prints that
  cost at the end, so take it off. Windows has no such detour with NVIDIA or AMD.
- The time doesn't include the touch screen's own delay or the last few milliseconds of the display. Only a
  slow-motion video of both screens shows those.
- H.264 over plain TCP. HEVC, iroh and loss on bad Wi-Fi come later.

## Undo

```sh
adb shell sh /data/local/tmp/phase0.sh undo
```

It removes the app, its accessibility entry and the helper.

## Checks run so far

- PC side: unit tests, and a full run on a virtual Sway desktop with software encoding.
- Windows side: built with the GNU toolchain. Window, clicks and connection ran under Wine with a stand-in for
  ffmpeg, so Windows capture and NVENC have never run.
- Phone side: compiled against Android's API list, and its network and timing code ran against the PC program.
  Built with Gradle, its capture and touch tests ran on emulated Android 13 and 17. It has never run on a phone.
