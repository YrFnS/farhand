# PLAN.md

What farhand does, how it is built and how far each part is.
[`AGENTS.md`](AGENTS.md) has the rules and says what the state words mean.

## Shape

```
proto <- platform <- core <- desktop, android
            ^------- media, linux, windows <- desktop
android/   the Kotlin app, over crates/android
phase0/    throwaway tests for real devices
```

A session has one QUIC connection with a stream for each job, sent in this
order of importance: input, control, sound, picture, clipboard, files. A big
file never slows the mouse.

The host sends a picture only when the viewer has answered for all but a few
of the last ones. Late pictures are never encoded, so none queue up.

## State

As of December 24, 2026. Nothing here has run on a real phone, a real Windows
PC, Hyprland or a graphics card. "Sway" is a headless desktop with the same
protocols as Hyprland, "JVM" is the phone's Kotlin on a PC, and "emulator" is
Android 13 on a PC, without a graphics card or a video chip.

| Part | Linux | Windows | Android |
| --- | --- | --- | --- |
| Pairing, sessions, rights | runs | stand-in (Wine) | stand-in (emulator) |
| Screen capture | stand-in (Sway, main memory) | compiles | stand-in (emulator) |
| Capture kept on the graphics card | compiles | compiles | compiles |
| Encoding and decoding on the processor | runs | stand-in (Wine) | none |
| Encoding and decoding on the graphics card | compiles | compiles | compiles |
| Mouse and keyboard | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Touch | as the mouse | compiles | stand-in (emulator) |
| Clipboard | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Files | runs | stand-in (Wine) | stand-in (emulator) |
| Sound | runs | compiles | stand-in (emulator), never listened to |
| App windows, viewer | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Sign and stop while controlled | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Start by itself | compiles | stand-in (Wine) | compiles |
| Own relay | runs | compiles | compiles |
| Wake on LAN | runs, packet only | stand-in (Wine) | compiles |
| Lock screen and admin prompts | none | none | see below |
| Install script | runs, on Ubuntu | unbuilt | stand-in |

Gradle builds the Android app and the phase 0 app on Linux, and lint finds no
errors. On an emulated Android 13 farhand paired by its QR code and showed its
screen with the helper and without. On an emulated Android 17, which had no
network, it started and took its setup, and phase 0 captured and touched.

Two emulated phones and the PC app on Sway found each other on a network of
their own. A phone controlled the PC, and one phone the other: pairing by code,
picture, touch, trackpad, mouse, typing with a test keyboard, clipboard, files
both ways, sound and stopping at either end. The emulator is far too slow to say
anything about speed. Its encoder missed the 1.5 seconds that a phone's encoder
has for a picture, so the controlled phone had a screen of 270 by 570. With two
phones at once its Android ended its own sound service whenever the helper asked
for sound; without the helper sound arrived.

Speed, measured on Sway with software codecs on four shared cores, from a key
at the viewer to the changed picture there: 47 ms typical and 54 ms for the
slowest tenth at 1080p, 63 and 76 ms at 1440p. Moving full-screen pictures
reached 25 to 33 a second at 1080p. The targets need a graphics card's encoder:
50 ms typical, 80 ms at worst, 60 a second.

## Waiting for a device

What each test decides. Both ways stay in the code until it has run.

| Test | If it works | If not |
| --- | --- | --- |
| `phase0` 1: capture with the ADB setup, no prompt | the app shares its screen by itself | each session needs a yes on the phone |
| `phase0` 1: capture goes on when locked | the app's own capture is enough | the helper captures |
| `phase0` 1: capture after a restart | the phone can be reached unattended | the owner taps a notification first |
| `phase0` 2: accessibility against helper | whichever is quicker is the default | the other one |
| `scripts/linux.sh --check` | pictures stay on the graphics card | main memory, about 3 ms slower |
| `scripts/windows.ps1 -Check` | Desktop Duplication into NVENC | find out which step, from its file |
| Look at a Hyprland laptop that went dark | it comes on, and stays on while it is looked at | ask Hyprland itself, over its socket |
| Switch the laptop's keyboard language while connected | the next letter is in that language | read what `activelayout` says there |
| An NVIDIA card's encoder on a good network | the picture gets better in a few steps, without flashes | rarer steps, in `media/src/encoder.rs` |
| A Windows PC with no mouse | its pointer shows, thanks to Mouse Keys | farhand draws one itself |
| A Windows PC after a touch | the pointer is back with the next movement | farhand draws one itself |
| A week of use on Wi-Fi | QUIC stays | WebRTC under the same `Viewer` and `Node` |

These numbers are guesses until then: the stall limits in `core/src/video`
and of the phone's encoder in `Pace.kt`, the 200 ms that a phone's decoder gets,
two pictures under way, the echo times in `core/src/clipboard.rs`, gesture times
in the phone's viewer.

## Phases

0. Prove it: tests on real devices, in `phase0/`. **Written, not run.**
1. PC from phone. **Built.**
2. Phone from PC. **Built.**
3. Every direction, sound, pictures in the clipboard, folders and resume.
   **Built.**
4. Anywhere, any time. **Built:** own relay, start at login, wake on LAN.
   **Not built:** the Windows service for the lock screen and admin prompts.
   It runs with system rights on top of a capture that hasn't run once, so it
   waits for the capture test.

## Known gaps

- Hidden, the PC app takes 64 MB; the target is 50. Most of it is libraries.
- Keys held when a viewer dies are let go of after 5 seconds.
- On NVIDIA cards under Linux pictures go through main memory: FFmpeg has no
  direct way from the desktop to the card.
- The phone's helper ends at each restart, and `scripts/android.sh helper`
  starts it again. Without it the clipboard is read only while farhand is open
  or after Copy is pressed.
- A direct connection that breaks while a relay is in use can freeze the
  picture for up to 10 seconds: a bug in noq-proto 1.7.0, shortened here.
- On NVIDIA and AMD cards a still screen on a slow line ends up a little less
  sharp than from other encoders: a higher bitrate costs a key frame there.
- A laptop whose lid is closed still sleeps.
- HDR screens on Windows are shown with ordinary brightness.
- `spake2`, which pairing uses, has had no public audit.
- On Windows, finding nearby devices and the notice that a relay is out of
  reach are untested: Wine can't list network adapters.
- English only.

## Decided by default

Say so if any of these is wrong.

- A newly paired device gets every right, unattended access included. It is
  one setting, and one switch for each device.
- Nothing outside the home network is contacted until a relay is set.
- No AndroidX and no Compose in the phone app.
- No licence yet. It is needed before the repository goes public.
