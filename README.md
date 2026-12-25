# farhand

Control any of your own devices from any other: Android phones, Windows PCs
and Linux PCs running Hyprland. Screen, touch, mouse, keyboard, clipboard,
files and sound. No account, no ads, no server.

## How far it is

farhand is young. You build it yourself: there is no ready-made download.

| | |
| --- | --- |
| **Used on real devices** | A Windows 11 PC and an Android 13 phone, both ways: pairing, picture, control and files. Only one of each, the PC with an NVIDIA card. |
| **Built, tried only on stand-ins** | The app on Hyprland, clipboard and sound between a phone and a PC, waking a PC, and more. |
| **Not there yet** | A Windows PC's sign-in, lock screen and administrator prompts. |

[`docs/status.md`](docs/status.md) says it for each part, with the known gaps.

## What it needs

- **Phone**: Android 13 or newer.
- **Windows**: 10 (21H2) or 11, with Rust, LLVM, FFmpeg and Microsoft's C++
  build tools. Only 11 has been tried.
- **Linux**: Arch with Hyprland.

## Start

1. Install farhand on each device. [`docs/install.md`](docs/install.md) has one
   command for each.
2. Open it on two of them. On one press **Pair a device**. On the other scan the
   code, type it, or paste the link.
3. Pick the other device in the list.

## Does the phone need developer mode?

| | |
| --- | --- |
| To control other devices | No |
| To be controlled | No. But Android asks before each look at the screen, and may stop it when the phone locks. Touch needs farhand's accessibility service, which you switch on in Android's settings. |
| To be controlled at any time, also when locked | Yes, with USB debugging left on. After each restart of the phone and each update of farhand, a computer has to start its helper again. |
| To install farhand | Yes, for now: a PC builds it and puts it on the phone over USB. |

## Safety

Devices talk to each other directly and encrypted, and only once they are
paired. The one that is controlled always shows it, and can stop it. Away from
home they need a relay, which is a server of your own.

Nobody from outside has reviewed the code yet. [`SECURITY.md`](SECURITY.md)
says what to know first, and how to report a hole.

## More

- [`docs/relay.md`](docs/relay.md): reach your devices away from home
- [`docs/wake.md`](docs/wake.md): wake a sleeping PC
- [`AGENTS.md`](AGENTS.md): the rules for working on the code

## Licence

[Apache License 2.0](LICENSE). [`NOTICE`](NOTICE) names the code that farhand
takes from scrcpy. The PC app's windows are made with
[Slint](https://slint.dev), under its royalty-free licence.
