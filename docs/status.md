# What works

As of December 27, 2026. The app has run between one Windows 11 PC with an
NVIDIA card and one Android 13 phone. On one Hyprland PC with an NVIDIA card
two farhands controlled each other, each on a private Hyprland 0.57.2 without a
monitor, with keys and mouse played by the tests. Nobody has used it there by
hand, or between that PC and another device. What no real device has shown yet
is listed in
[issue 43](https://github.com/YrFnS/farhand/issues/43).

- **runs**: someone ran it there and saw it work.
- **stand-in**: it ran, but not on the real thing: Sway for Hyprland, Wine for
  Windows, an emulator for Android.
- **compiles**: a compiler accepted it, and it has never run.
- **unbuilt**: no compiler has seen it.
- **none**: it isn't there.

| Part | Linux | Windows | Android |
| --- | --- | --- | --- |
| Pairing, sessions, rights | runs | runs | runs |
| Screen capture | runs (Hyprland) | runs | runs |
| Capture kept on the graphics card | runs, on NVIDIA | runs, on NVIDIA | runs |
| Encoding and decoding on the processor | runs | encoding runs, decoding stand-in (Wine) | none |
| Encoding on the graphics card | runs, on NVIDIA | runs, on NVIDIA | runs |
| Decoding on the graphics card | runs, on NVIDIA | runs, on NVIDIA | runs |
| Mouse and keyboard | runs (Hyprland) | mouse runs, keyboard stand-in (Wine) | stand-in (emulator) |
| The pointer's own shape at the viewer | stand-in (a played Hyprland) | stand-in (Wine) | none |
| Touch | as the mouse | compiles | runs |
| Clipboard | runs (Hyprland) | stand-in (Wine) | stand-in (emulator) |
| Copied files, pasted on the other device | stand-in (Sway) | stand-in (Wine) | taking them compiles, giving them none |
| Files | runs | runs | runs. Picking a folder compiles |
| Looking through another device's files | stand-in (tests, made-up devices in the window) | compiles | stand-in (emulator), both ways |
| A screen in the viewer's shape | stand-in (played Hyprland) | none | none |
| A dark screen while controlled | stand-in (a played Hyprland and a played desktop) | stand-in (GitHub's Windows, without a monitor) | compiles. How it ends: stand-in (a played phone) |
| Sound | runs | capture runs, playing compiles | stand-in (emulator), never listened to |
| App windows, viewer | runs (Hyprland) | runs | runs |
| Arabic, from right to left | stand-in (Sway) | compiles | stand-in (emulator) |
| Sign and stop while controlled | runs (Hyprland) | stand-in (Wine) | stand-in (emulator) |
| Start by itself | compiles | stand-in (Wine) | compiles |
| Own relay | runs | compiles | compiles |
| Wake on LAN | runs, packet only | stand-in (Wine) | compiles |
| Helper back after a restart, without a computer | none | none | compiles, off at first |
| Lock screen and admin prompts | none | none | through its helper: stand-in (emulator) |
| Install script | runs, on Ubuntu | unbuilt | stand-in |
| Installer | AppImage: stand-in (Sway) | runs | compiles |
| Sleep and restart from a viewer | stand-in (a played systemctl or elogind) | compiles | none |
| Awake with the lid closed | stand-in (a played login service) | none | none |
| Back after a crash | compiles | stand-in (Wine) | none |

## Speed

Measured on a Windows PC with a GeForce RTX 2080 Ti whose card was busy with
other programs: a 1440p picture took about 13 ms from the screen to encoded, and
6 ms to decode. Only 31 pictures a second came. On a PC that does nothing else
it isn't measured yet.

From a key at the viewer to the changed picture there took 47 ms, and 54 ms for
the slowest tenth. That was at 1080p between two programs on one Linux machine
without a graphics card.

## Known gaps

- No desktop on Linux says what its pointer looks like, and the picture that
  Hyprland 0.57 gives of it over `ext-image-copy-capture` is empty. So farhand
  copies a small part of the screen with the pointer and without it, and sends
  the difference to the viewer. It looks when the pointer comes to rest and
  when something near it changes, so a new shape shows up to a second late,
  and one that moves, as a waiting wheel does, moves in steps. On a turned
  screen it stays an arrow.
- The FFmpeg in the Windows installer has the encoders of NVIDIA, AMD and Intel
  cards. Only NVIDIA's has run on a real card.
- Once a key kept repeating on the Windows PC around the time a phone was
  connected, until a restart. Nothing in farhand was found that does this:
  Windows doesn't repeat a key that a program presses, and the presses that
  repeat one come from the viewer and end with its session.
- On NVIDIA cards under Linux pictures go through main memory: FFmpeg has no
  direct way from the desktop to the card. Accepted, as it costs little: on a
  GTX 1050 Ti a 1440p picture takes 6.6 ms to encode from there, and 1080p 4 ms,
  where 60 pictures a second leave 16.7 ms.
- The phone's helper ends at each restart, and `scripts/android.sh helper`
  starts it again. After `scripts/android.sh trust` farhand is to do that by
  itself, through wireless debugging. That has only talked to a made-up phone in
  tests so far: no real one, and no emulator. Without the helper the clipboard
  is read only while farhand is open or after Copy is pressed.
- A direct connection that breaks while a relay is in use can freeze the
  picture for up to 10 seconds: a bug in noq-proto 1.7.0, shortened here.
- On a slow line a still screen takes long to get sharp. A 1440p page full of
  small text gets there in 2.7 seconds at 3 Mbit/s from an NVIDIA card, and in
  4.5 from the processor. At 1 Mbit/s neither gets it readable, which is
  accepted as the line's limit. AMD's cards weren't measured.
- A farhand that is to run as administrator asks at each start, also at login.
  Until someone at the PC says yes it runs without those rights, and while the
  question is open devices get no picture.
- Two devices on different routers at home don't see each other under "Nearby":
  no network carries that further. Pairing says which of the two has to scan
  or take the link: the one behind the inner router. Two that are each behind
  an inner router of their own need a relay.
- A phone behind a second router that sleeps on its battery may stop knocking,
  and can't be called until it wakes. Not tried yet: a charging one goes on.
- The Hyprland PC froze during the first run of the screen check. Later runs
  went through, and the cause is not known. The check now has each step on the
  disk before it takes it, and `--check-locked` repeats the first run's way.
- After a restart a PC can be reached once someone has signed in. The network
  part of a Windows service that is to change this is in `core`, and so far
  only tests use it (issue 45).
- A dark screen on Linux shows black, but the light behind it stays on. No real
  monitor has shown it yet: whether an NVIDIA card gives it black is open.
  Hyprland doesn't say when a card refuses, so look once before you trust it.
  It can't start while a night light such as wlsunset or gammastep runs;
  hyprsunset is in nobody's way. If farhand and the program that keeps the
  screens dark are both ended by force, they light up and nothing locks the PC.
  The same goes for a lock screen that doesn't come up within seven seconds.
  Whether its lock screen can be opened from afar afterwards is untried.
- A phone's screen gets dark only with the helper. The way to switch it off is
  not one that Android gives to apps: it follows scrcpy, and no phone has tried
  it here. Its power button always ends it. If the helper and the program that
  it leaves beside itself are both ended by force, as switching USB debugging off
  may do, farhand locks the phone with its touch service. Where that is off too,
  the screen stays dark until the button is pressed. A phone without a screen
  lock only goes to sleep.
- A dark screen on Windows is a black window over all others that pictures leave
  out. Windows keeps its pointer, its taskbar, the Start menu, its own menus and
  notifications above it, and doesn't let it onto the lock screen or an
  administrator's question. A game that has a screen to itself may show too. It
  takes Windows 10 version 2004. Afterwards the PC is locked, and farhand can't
  unlock it before it has a service of its own (issue 45).
- Some tests of `core` failed now and then on one PC. Each cause that was found
  is fixed, and 23 runs in a row went through elsewhere, 8 of them on a busy
  PC.
- What an HDR screen on Windows shows brighter than plain white, as in films,
  arrives as bright as white. No real HDR screen was tried yet.
- `spake2`, which pairing uses, has had no public audit, and no other library
  for it in Rust was found that has. What limits the harm: a code works once,
  for two minutes unless the settings say more and for three tries, and only while someone has it open.
- On Windows, finding nearby devices and the notice that a relay is out of
  reach are untested: Wine can't list network adapters.
- farhand speaks Arabic on phones and on PCs, but what another device says and
  most reasons why something failed stay English, as do its commands on a
  terminal. The boxes to type in and the lists to pick from are Slint's own and
  keep their arrow on the right in Arabic.

## Choices

- A device sees another one's files only with a right of its own, which pairing
  never gives and which can't be turned on while that device controls this one.
  It then sees all files the person at that device could open, except farhand's
  own, and can fetch but not change them. The device says when somebody looks.
  An Android phone also needs Android's own switch for all files.
- During a session files can also be picked in the other device's own window.
  That needs the right to control it and not the one above.
- Files copied on a PC go to the other device at once, so that pasting never
  waits. The limit is the one for every copy, 16 MB at first. Larger ones go
  through "Send files". Both rights are needed, for the clipboard and for
  files. They lie in farhand's own folder until two newer copies or its next
  start.
- Files dropped on farhand's window are sent on Windows only. The library that
  draws the windows doesn't hear of a drop under Wayland, and the window
  doesn't offer it there.
- Thin coloured edges on small text, as from Windows' ClearType, stay a little
  blurred. Phones' decoders take colours at half the size only.
- What is copied on a phone goes as text or a picture and never as a file:
  Android's apps share files through their own menu, which has farhand in it.
- Programs and scripts that arrive aren't opened from farhand. Their folder is.
- Nothing outside the home network is contacted until a relay is set.
- A phone behind a second router knocks at its paired devices every 20 seconds,
  so that they can call it.
- A Windows PC shows each of its screens to one device at a time. The same
  device's newer session takes it over, another one is told and waits.
- farhand asks to run as administrator only where its settings say so, which
  they don't at first. Without it no device controls a program that does. A
  device that controls the PC can't turn that on.
- While the viewer draws the pointer, it isn't in the pictures. When somebody
  else moves it, as with the PC's own mouse, it is, until the viewer moves
  again. Sway doesn't say where the pointer is, so it stays unseen there.
- What a viewer that vanished held down is let go of after 1.5 seconds. Three
  signs of life are missing then. Its session ends after 5, so a short gap in
  the line loses a held key and not the session.
- A laptop on Linux stays on with its lid closed while a device is connected,
  until that is turned off. On Windows no program can hold that back: it is set
  in Windows' own power settings.
- A screen in the phone's shape is off until it is picked under "Screens". All
  workspaces go to it, and each real screen shows an empty one meanwhile. Only
  Hyprland is asked for one. Windows lets only a signed display driver add a
  screen, which farhand has none of, and Sway doesn't let a program name it.
