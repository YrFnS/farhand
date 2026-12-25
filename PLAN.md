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

As of December 25, 2026. Nothing here has run on a real phone. On one Hyprland
PC and one Windows 11 PC, both with an NVIDIA card, the screen and media checks
ran, not the app itself. "Sway" is a headless desktop with the same
protocols as Hyprland, "JVM" is the phone's Kotlin on a PC, and "emulator" is
Android 13 on a PC, without a graphics card or a video chip.

| Part | Linux | Windows | Android |
| --- | --- | --- | --- |
| Pairing, sessions, rights | runs | stand-in (Wine) | stand-in (emulator) |
| Screen capture | runs (Hyprland) | runs | stand-in (emulator) |
| Capture kept on the graphics card | runs, on NVIDIA | runs, on NVIDIA | compiles |
| Encoding and decoding on the processor | runs | encoding runs, decoding stand-in (Wine) | none |
| Encoding on the graphics card | compiles | runs, on NVIDIA | compiles |
| Decoding on the graphics card | runs, on NVIDIA | runs, on NVIDIA | compiles |
| Mouse and keyboard | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Touch | as the mouse | compiles | stand-in (emulator) |
| Clipboard | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Files | runs | stand-in (Wine) | stand-in (emulator) |
| A screen in the viewer's shape | stand-in (played Hyprland) | none | none |
| Sound | runs | capture runs, playing compiles | stand-in (emulator), never listened to |
| App windows, viewer | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Sign and stop while controlled | stand-in (Sway) | stand-in (Wine) | stand-in (emulator) |
| Start by itself | compiles | stand-in (Wine) | compiles |
| Own relay | runs | compiles | compiles |
| Wake on LAN | runs, packet only | stand-in (Wine) | compiles |
| Lock screen and admin prompts | none | none | see below |
| Install script | runs, on Ubuntu | unbuilt | stand-in |
| Sleep and restart from a viewer | stand-in (a played systemctl) | compiles | none |
| Back after a crash | compiles | stand-in (Wine) | none |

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

On the Windows PC, with a GeForce RTX 2080 Ti and driver 610.88, a 1440p picture
took about 13 ms from the screen to encoded with NVENC, and 6 ms to decode on
the card. Only 31 a second came, and NVENC by itself took 160 to 190 ms for a
picture. A game and Unreal Editor kept the card at 98% meanwhile, so none of
these say how quick farhand is there. The test that listens to a tone needs
silence and didn't get it.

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
| `scripts/windows.ps1 -Check` on a PC that does nothing else | its checks went through on a busy one, so Desktop Duplication into NVENC stays; at 1440p it reaches 60 a second | find out which step is slow, from its file |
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
| Two devices that look at one screen of a Windows PC | the second is told who has it, and starts when the first stops | let both share one capture |
| The strip and the stop key over a full-screen game on Windows | the strip shows or comes back within a second, and the key works | an exclusive game hides every window: say so in the settings |
| A Windows PC without speakers, then with some | sound starts once they are there | read what `windows/src/sound.rs` waits for |
| Sleep and restart of a Windows PC from a viewer | it does either, and a program with unsaved work holds a restart up on its screen | read what the viewer is told, in `windows/src/power.rs` |
| "Get files" from a Windows PC | the window to pick them in is in front | `desktop/src/sys/in_front_windows.rs` |
| "Get files" from a phone | the picker opens there | the notification that asks for them is tapped |
| Hyprland started after farhand, and a restart of Hyprland | the PC can be controlled without a restart of farhand | read how it is found, in `linux/src/place.rs` |
| `scripts/linux.sh --check-locked`, with all work saved | no freeze: the first one had another cause | the last line of its file names the step |
| A phone behind a second router at home, on its battery, left alone for an hour with its screen off | the PC reaches it | knock from an alarm, or keep the processor awake, in `core/src/knock.rs` |
| The phone's screen off during a session or a file | both go on | read what Android stopped, with the report in the settings |
| A second app that plays sound on the phone | farhand's sound gets out of its way | `SoundFocus.kt` |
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
   **Not built:** the Windows service for the sign-in, the lock screen and
   admin prompts.
   It waited for the capture test, which went through on December 25. Its
   design is in [`docs/windows-service.md`](docs/windows-service.md) and waits
   for a yes and a trial on a real PC.

## Everyday gaps

Decided on December 24, 2026, from issues 45 to 48. Say so if any is wrong.

- **Files from the other device: built.** The viewer has "Get files". The other
  device then opens its own window to pick files in. Whoever sits at either end
  picks them there, and they come like any other file. It needs the rights to
  see and to control that device: who has them can already send any file from
  there, so nothing new can be seen. The files also need the right to arrive
  here. A list of the other device's folders would need a right of its own.
- **A folder from the window: built,** as a second button beside "Send files".
- **What is picked in a viewer stays for the next one: built.** Size, pictures a
  second, data, sound and the numbers. Whether system shortcuts go to the other
  PC doesn't stay: Ctrl+Alt+Shift+Z is for one moment.
- **Send a failed file again: built.** It carries on where it stopped. The last
  200 can be, until farhand ends.
- **Open a file that arrived: built.** Programs and scripts are left out. Their
  folder opens instead.
- **The phone's clipboard without a session: built,** as a button on a device's
  page. The other device has to let this one at its clipboard, and says so if
  it doesn't.
- **Lock, sleep and restart another PC: built,** under the right to control. Sleep
  and restart want a second press.
- **Back after a crash on Windows: built,** where farhand starts at login, as on
  Linux, and only when it ran for a minute.
- **A device behind a second router at home: built.** Added on December 25. A
  phone whose Wi-Fi hangs on a router of its own can call the PC, but not the
  other way round. It now knocks at its paired devices every 20 seconds, and
  they call back where the knock came from. Where no router is in between it
  asks again only every 5 minutes. With a relay in the settings the two meet
  there instead. No server is needed. A phone and a Windows PC on two such
  routers paired and controlled each other. After a minute without a session, the
  phone charging with its screen off, the PC still reached it.
- **Running as administrator on Windows: built, as a setting that is off.**
  Added on December 25, for games that run as administrator. farhand starts
  itself again with those rights, after Windows has asked. The price: whoever
  controls the PC can change all of Windows, and so can a bad program of the
  same account that gets at farhand's files or its memory. The service in
  `docs/windows-service.md` is the safer way, and a much larger job. A device
  that controls the PC can't turn the setting on.
  With it on, a phone controlled a game that runs as administrator.
- **Sharp when zoomed in on the phone: built.** Added on December 25, and seen
  to be sharp on a phone that looked at a 1440p PC. The phone asks for a picture of its own screen's size, which is
  quicker. Zoomed in, that one was stretched. Now it asks for all of the other
  screen as long as it is zoomed in, if its hardware decodes that size.
- **A ready-made Windows build: not now.** It was turned down on December 22.
- **The Windows service: not now.** Its design waits for a yes, as phase 4 says.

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
- On NVIDIA and AMD cards a still screen on a slow line takes longer to get
  sharp than from other encoders: a higher bitrate costs a key frame there. At
  1440p and 1 Mbit/s text stays unreadable from an NVIDIA card. From 3 Mbit/s
  on it gets readable.
- A laptop whose lid is closed still sleeps.
- Thin coloured edges on small text, as from Windows' ClearType, stay a little
  blurred: phones' decoders take colours at half the size only.
- A screen that never rests, such as one with a moving wallpaper, is never sent
  again to get sharp.
- A farhand that is to run as administrator asks at each start, also at login.
  Until someone at the PC says yes it runs without those rights, and while the
  question is open devices get no picture.
- Two devices on different routers at home don't see each other under "Nearby".
  A phone behind the inner router has to scan the other's picture, and a PC
  takes its link. Two that are each behind an inner router of their own need a relay.
- A phone behind a second router that sleeps on its battery may stop knocking,
  and can't be called until it wakes. Not tried yet: a charging one goes on.
- That Hyprland PC froze during the first run of the screen check. Later runs
  went through, and the cause is not known. The check now has each step on the
  disk before it takes it, and `--check-locked` repeats the first run's way.
- After a restart a PC can be reached once someone has signed in.
- A Linux PC without systemd can't be put to sleep or restarted from a viewer.
- Some tests of `core` failed now and then on one PC. Each cause that was found
  is fixed, and 23 runs in a row went through elsewhere, 8 of them on a busy
  PC. Whether they are gone shows on that PC.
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
- A Windows PC shows each of its screens to one device at a time. The same
  device's newer session takes it over, another one is told and waits.
- farhand asks to run as administrator only where its settings say so, which
  they don't at first. Without it no device controls a program that does.
  Windows' own prompts stay out of reach until the service is there.
- A screen in the phone's shape is off until it is picked under "Screens". All
  workspaces go to it, and each real screen shows an empty one meanwhile.
- No AndroidX and no Compose in the phone app.
- No licence yet. It is needed before the repository goes public.
