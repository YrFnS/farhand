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

[`PLAN.md`](PLAN.md) says it for each part, with the known gaps.

## What it needs

- **Phone**: Android 13 or newer, and a USB cable for the setup. After each
  restart of the phone the cable starts the quicker helper again.
- **Windows**: 10 (21H2) or 11, with Rust, LLVM, FFmpeg and Microsoft's C++
  build tools. Only 11 has been tried.
- **Linux**: Arch with Hyprland.

[`docs/install.md`](docs/install.md) has one command for each device.

## Safety

Devices talk to each other directly and encrypted, and only once they are
paired. The one that is controlled always shows it, and can stop it. Away from
home they need a relay, which is a server of your own.

Nobody from outside has reviewed the code yet. [`SECURITY.md`](SECURITY.md)
says what to know first, and how to report a hole.

## More

- [`docs/relay.md`](docs/relay.md): reach your devices away from home
- [`docs/wake.md`](docs/wake.md): wake a sleeping PC
- [`docs/windows-service.md`](docs/windows-service.md): the design for the
  Windows lock screen
- [`AGENTS.md`](AGENTS.md): the rules for working on the code

## Licence

[Apache License 2.0](LICENSE). [`NOTICE`](NOTICE) names the code that farhand
takes from scrcpy. The PC app's windows are made with
[Slint](https://slint.dev), under its royalty-free licence.
