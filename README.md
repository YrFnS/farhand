# farhand

Control any of your own devices from any other: Android phones, Windows PCs
and Linux PCs running Hyprland. Screen, touch, mouse, keyboard, clipboard,
files and sound. No account, no ads, no server.

## Download

| | |
| --- | --- |
| **Windows 10 or 11** | The file that ends in `windows-x64-setup.exe` |
| **Android 13 or newer** | The file that ends in `android.apk` |
| **Arch with Hyprland** | One command builds it: [`docs/install.md`](docs/install.md#linux) |

**[Get the newest release](https://github.com/YrFnS/farhand/releases/latest)**

Windows warns about the installer, because it isn't signed with a paid
certificate: **More info**, then **Run anyway**. Android asks whether your
browser may install apps.

## Start

1. Install farhand on two devices and open it. When Windows asks about the
   firewall, allow private networks.
2. On one press **Pair a device**. On the other scan the code, type it, or paste
   the link.
3. Pick the other device in the list.

Both have to be on the same network. No cable is needed.

## How far it is

farhand is young, so expect rough edges.

| | |
| --- | --- |
| **Used on real devices** | A Windows 11 PC and an Android 13 phone, both ways: pairing, picture, control and files. Only one of each, the PC with an NVIDIA card. |
| **Tested on one PC** | The app on Hyprland, between two private desktops of the same PC. Not yet by hand, or with another device. |
| **Built, tried only on stand-ins** | Clipboard and sound between a phone and a PC, waking a PC, and more. |
| **Not there yet** | A Windows PC's sign-in, lock screen and administrator prompts. |

[`docs/status.md`](docs/status.md) says it for each part, with the known gaps.

## What it needs

- **Phone**: Android 13 or newer, with a 64-bit ARM processor, as nearly all have.
- **Windows**: 10 (21H2) or 11, 64-bit. Only 11 has been tried. An NVIDIA card
  sends the picture best. With another card the download uses the processor,
  and a farhand you build yourself uses the card.
- **Linux**: Arch with Hyprland.

## Does the phone need developer mode?

| | |
| --- | --- |
| To control other devices | No |
| To be controlled | No. But Android asks before each look at the screen, and may stop it when the phone locks. Touch needs farhand's accessibility service, which you switch on in Android's settings. |
| To be controlled at any time, also when locked | Yes, with USB debugging left on. After each restart of the phone and each update of farhand, a computer has to start its helper again. |
| To install farhand | No |

## Safety

Devices talk to each other directly and encrypted, and only once they are
paired. The one that is controlled always shows it, and can stop it. Away from
home they need a relay, which is a server of your own.

Nobody from outside has reviewed the code yet. [`SECURITY.md`](SECURITY.md)
says what to know first, and how to report a hole.

## More

- [`docs/install.md`](docs/install.md): each device step by step, and building it yourself
- [`docs/relay.md`](docs/relay.md): reach your devices away from home
- [`docs/wake.md`](docs/wake.md): wake a sleeping PC
- [`AGENTS.md`](AGENTS.md): the rules for working on the code

## Licence

[Apache License 2.0](LICENSE). [`NOTICE`](NOTICE) names the code that farhand
takes from scrcpy. The Windows download comes with an FFmpeg that is under the
GPL, which makes that download as a whole GPL 3. Each release has its source. The PC app's windows are made with
[Slint](https://slint.dev), under its royalty-free licence.
