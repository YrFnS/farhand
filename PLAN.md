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

As of December 24, 2026. Nothing here has run on a real phone or a real Windows
PC. On one Hyprland PC with an NVIDIA card the screen and media checks ran, not
the app itself. "Sway" is a headless desktop with the same
protocols as Hyprland, "JVM" is the phone's Kotlin on a PC, and "emulator" is
Android 13 on a PC, without a graphics card or a video chip.

| Part | Linux | Windows | Android |
| --- | --- | --- | --- |
| Pairing, sessions, rights | runs | stand-in (Wine) | stand-in (emulator) |
| Screen capture | runs (Hyprland) | compiles | stand-in (emulator) |
| Capture kept on the graphics card | runs, on NVIDIA | compiles | compiles |
| Encoding and decoding on the processor | runs | stand-in (Wine) | none |
| Encoding on the graphics card | compiles | compiles | compiles |
| Decoding on the graphics card | runs, on NVIDIA | compiles | compiles |
| Mouse and keyboard | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Touch | as the mouse | compiles | stand-in (emulator) |
| Clipboard | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Files | runs | stand-in (Wine) | stand-in (emulator) |
| A screen in the viewer's shape | stand-in (played Hyprland) | none | none |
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

On the Hyprland PC, whose driver is too old for FFmpeg 9.1's NVENC, a 1080p
picture took about 15 to 21 ms from the screen to encoded with libx264, at close
to 60 a second, and 2.5 ms to decode on the card.

The viewer draws a PC's pointer itself. From a movement of the hand to the
pointer on the screen takes 0.3 ms typical and 17 ms for the slowest tenth, the
screen's own refresh; the host's pointer, in the picture, takes 18 and 34 ms on
the same machine, and on a real network that and its delay. On a made-up home
network the picture may use 30 Mbit/s within 1.5 seconds, and at once the next
time. Hidden, the PC app takes 47 MB on Linux; the target is 50.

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
| The phone's shape under "Screens", on the Hyprland laptop | all windows come to the phone and go back after | read what Hyprland answers, in `linux/src/own_screen` |
| An NVIDIA card's encoder on a good network | the picture gets better in a few steps, without flashes | rarer steps, in `media/src/encoder.rs` |
| A Windows PC with no mouse | Mouse Keys make its pointer show, so the viewer hears what it looks like | the viewer shows an arrow for "hidden" where there is no mouse |
| A Windows PC after a touch | the viewer still shows the pointer | count that as an arrow too |
| Hyprland with the viewer's own pointer | one pointer | with two, the setting is off by default for a Linux host |
| A game on the PC, from the phone's trackpad | the PC hides its pointer, so steps go out and not places | a switch in the viewer, as on the PC |
| Ctrl+Shift+Esc from a viewer on a Windows PC, then an ordinary window in front | Ctrl isn't stuck, also after the session | read what Windows says of such a window, in `windows/src/input/owed.rs` |
| A change of the resolution or of the graphics driver on a Windows PC while it is looked at | the picture comes back by itself | see which error stays, in `windows/src/capture/source.rs` |
| The first connection to a Windows PC | it goes through, or the script named what is in the way | read the firewall's rules there |
| The small FFmpeg on the Windows PC | NVENC and the card's decoder work with it | read what `-Check` says, and add what it lacks |
| The first seconds on Wi-Fi | sharp at once, without a stall | a lower `START_NEAR_KBPS`, in `core/src/video/rate.rs` |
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

- Over a Linux PC the viewer's pointer is always an arrow: `wlr-screencopy`
  leaves it out and doesn't say what it looks like. The newer
  `ext-image-copy-capture` can; whether Hyprland's does is not known yet.
- While the viewer draws the pointer, it doesn't show what the PC's own mouse
  does. A viewer that may only look sees it in the picture.
- On a screen in the phone's shape, floating windows keep their size and place,
  so a large one can stick out. A reload of Hyprland's settings gives that
  screen its ordinary shape back until the phone is turned.
- Only Hyprland is asked for such a screen. Windows needs a display driver for
  one, and Sway can't give it a name.
- The small FFmpeg for Windows encodes on NVIDIA cards and on the processor.
  An AMD or Intel card needs the full one.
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
- That Hyprland PC froze during the first run of the screen check. Later runs
  went through, and the cause is not known. Save your work before that check.
- Some tests of `core` fail now and then, on a quiet PC too:
  `knocking_without_end_is_ignored` and
  `the_next_session_starts_with_the_rate_that_the_last_one_reached`.
  `the_address_of_the_last_session_is_enough` did once.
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
- A screen in the phone's shape is off until it is picked under "Screens". All
  workspaces go to it, and each real screen shows an empty one meanwhile.
- No AndroidX and no Compose in the phone app.
- No licence yet. It is needed before the repository goes public.
