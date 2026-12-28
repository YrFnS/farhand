# farhand

Control your phone from your PC, your PC from your phone, or one PC from
another. For Android, Windows and Linux with Hyprland. Direct and encrypted,
with no account, no ads and no server.

![The list of paired devices in farhand on Windows, each with a button to connect and to send files](docs/images/devices.png)

[Download](#download) · [What it does](#what-it-does) · [Start](#start) · [How far it is](#how-far-it-is) · [Safety](#safety)

## Download

| | |
| --- | --- |
| **Windows 10 or 11** | The file that ends in `windows-x64-setup.exe` |
| **Android 13 or newer** | The file that ends in `android.apk` |
| **Linux with Hyprland or Sway** | The file that ends in `linux-x86_64.AppImage` |

**[Get the newest release](https://github.com/YrFnS/farhand/releases/latest)**

Windows warns about the installer, because it isn't signed with a paid
certificate: **More info**, then **Run anyway**. Android asks whether your
browser may install apps.

## What it does

Not all of this has run on real devices yet: see [how far it is](#how-far-it-is).

**Control**

- See and control a device from any other, in every direction, phones included.
- From a phone: tap, use it as a trackpad, or pass every finger through. Pinch
  to zoom.
- From a PC: send shortcuts such as Alt+Tab over too, and lock the mouse for
  games.
- A PC with several screens: pick which one to see, and change it at any time.
  One shows at a time.
- On Hyprland, a PC can make a screen in your phone's shape.
- Choose the size, the pictures a second and the data rate, and see the speed
  and the delay.

**Share**

- One clipboard for both devices, small files copied on a PC included, and the
  other device's sound.
- Send files and folders, on Android also from the share menu. Or look through
  the other device's folders and get what you need, if it allows that.

**Reach**

- Wake a PC that sleeps, and lock it, put it to sleep or restart it from afar.
- Make the screen of a PC or a phone dark while you control it, so that nobody
  near it sees what you do. It is locked when you disconnect. On Windows a few
  things still show, such as the Start menu and notifications.
- Away from home through [a relay of your own](docs/relay.md).

**Stay in charge**

- Each device has its own rights: see, control, clipboard, files, looking
  through all files, and whether it may connect without asking.
- The controlled device always shows it, unless the one who controls it has made
  its screen dark. A stop key ends every session on a PC.

| What a device may do | Files on their way |
| --- | --- |
| ![The rights of a paired phone, each with a switch](docs/images/rights.png) | ![A file arriving and one that has arrived](docs/images/transfers.png) |

The pictures show made-up devices.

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
- **Windows**: 10 (21H2) or 11, 64-bit. Only 11 has been tried. The graphics
  card sends the picture: NVIDIA's has been tried, AMD's and Intel's not yet.
  Where the card can't, the processor does it.
- **Linux**: Arch with Hyprland.

## Does the phone need developer mode?

| | |
| --- | --- |
| To control other devices | No |
| To be controlled | No. But Android asks before each look at the screen, and may stop it when the phone locks. Touch needs farhand's accessibility service, which you switch on in Android's settings. |
| To be controlled at any time, also when locked | Yes, with USB debugging left on. After each restart of the phone and each update of farhand, a computer has to start its helper again, unless you [let the phone do it](docs/install.md#android) once it is unlocked. |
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
