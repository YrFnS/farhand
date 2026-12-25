# The Windows service: a design

Issue 45. **Nothing here is built.** It waits for the trial in step 1. What is
marked *to try* isn't known yet.

## What it is for

A paired device should be able to use a Windows PC

1. before anyone has signed in, such as after a power cut or a restart,
2. while it shows its lock screen, also after it woke up,
3. while it asks for an administrator's yes,
4. while a window in front runs as administrator.

Today farhand runs only once someone has signed in. After that the viewer gets
no picture and no input in 2 and 3, and no input in 4.

Left out: Remote Desktop sessions, and sound, clipboard and files on these
screens.

**What farhand can't do after a power cut.** The PC has to come on by itself:
that is a setting of its firmware, often called "restore on AC power loss". A
PC that asks for a BitLocker PIN before Windows starts can't be reached there.
The network has to be up before the sign-in, which a cable is; Wi-Fi is *to try*.

## What Windows asks for

- Only a program that runs as LocalSystem can copy the secure desktop, where
  the sign-in, the lock screen and the prompts are ([DuplicateOutput]).
- Services live in session 0 and can't reach a person's screen. They start a
  program in the session at the PC's own screen instead ([interactive services]).
- `SendInput` and the copying of the screen work only from a thread that is on
  the desktop in front. Without the right `DESKTOP_JOURNALPLAYBACK` on that
  desktop `SendInput` does nothing and reports success ([SendInput]). A thread
  can change desktops only while it has no window or hook ([SetThreadDesktop]).
- Ctrl+Alt+Del from software needs the policy `SoftwareSASGeneration` ([SendSAS]).
  It is 0 for nobody, 1 for services, 2 for accessibility programs and 3 for
  both. Where it isn't set, services may not. This is from `WinLogon.admx` on a
  Windows 11 PC.

## The danger

Whoever can press "Yes" on an administrator's prompt owns the PC. farhand runs
as an ordinary program, and any other program of the same person can write into
its memory. So **the service must not trust the farhand in the person's
session.** If it did, every bad program on the PC could give itself
administrator's rights through it. Checking which program calls doesn't help:
the bad code would sit inside the right program.

## The design: a door of its own

The farhand that is there stays as it is. Beside it runs a second, small one
that belongs to Windows and not to a person: **the door**. It has its own key, so
it is a device of its own on the network, and it can only be looked at and
controlled. Viewers connect to it directly, with the same encryption as always.
Nothing of the person's lies in between.

```
viewer  <------>  farhand, as the person           the ordinary desktop
        <------>  door, an account with few rights
                    |  pixels, keys and the mouse
                  helper, as LocalSystem           sign-in, lock screen, prompts
```

**Three parts, two programs.**

| Part | Runs as | Does |
| --- | --- | --- |
| `farhand-door.exe` | a service with an account of its own, few rights | network, paired devices, encoding on the processor |
| `farhand-service.exe` | a service, LocalSystem | starts the helper in the session at the PC's screen, and again when that changes |
| the same, as helper | LocalSystem, in that session | copies the secure desktop, presses there, shows the sign |

So what talks to the network has few rights, and what has all rights has no
network. FFmpeg and the graphics driver's encoder never run as LocalSystem.

**The door is farhand's own `core`.** A `Node` takes its folder and its
`HostBackend` from whoever starts it, so a second one needs no second network
code. Its backend asks the helper. It answers no pairing, asks nobody for a yes,
isn't announced on the network, and has a port of its own. Its key and its list
of devices are in a folder under `ProgramData` that only its account, LocalSystem
and administrators can read.

**It serves only what farhand can't.** While the ordinary desktop is in front the
helper copies nothing and presses nothing, and says so. The one exception, from
step 5 on, is a window in front that runs as administrator: the door has the
desktop for as long as it is there. Whoever quits farhand isn't looked at through
the door otherwise.

**Letting a device in.** A switch on the device's page, "Sign-in, lock screen and
administrator prompts", starts `farhand-service.exe allow`, and Windows asks for
an administrator's yes. That program shows the device's name and the first
digits of its key, which the device shows as well, and asks once more. It is
**off for every device at first**, unlike the other rights. No code has to be
typed: the PC and the device know each other's keys from their pairing. Unpairing
a device in farhand also asks to take it off the door's list.

While any device controls the PC, and for 3 seconds after, farhand doesn't offer
the switch, as `core/src/guard.rs` does for pairing. The door refuses it too
while someone is connected to it.

**The viewer shows one PC, not two.** farhand tells its paired devices the door's
key, next to its relays and its network cards in `Reach`. This changes the wire,
so `PROTOCOL` goes up. The viewer keeps that key with the PC. It connects to both
and shows whichever has a picture, so locking and unlocking only changes the
source. After a power cut only the door answers; once someone has signed in,
farhand starts at login and takes over. A door whose key changed is not used
until its owner says yes to the new one.

**The picture** goes from the helper to the door as plain pixels in shared
memory, which the encoders take as `Pixels::Cpu`. These screens hardly move, so
10 pictures a second are enough.

**The person at the PC** sees a sign there too, drawn by the helper, with who is
controlling. The stop key works there as well. If the sign can't be shown above
the sign-in (*to try*), then there is no control there: the rule in `AGENTS.md`
has no exception.

**Between the door and the helper** is a pipe that the service makes when Windows
starts, for this machine only, and that only the door's account may open. Every
message has a limit that is checked first, and one viewer is served at a time.
When it closes or the desktop changes, held keys are let go of.

**Ctrl+Alt+Del** is a switch of its own when installing, and off by default. It
changes a rule of the whole PC and lets every service there do it. Most sign-in
screens don't need it. Removing farhand puts the old value back.

## What stays possible

- The PC answers on the network before anyone has signed in. Strangers get no
  further than the handshake, as with farhand today. A mistake in the network
  code would let them at the sign-in, where they still need the password, and
  at the prompts of someone who is signed in, where they don't.
- A listed device that is stolen and unlocked can do all this until it is taken
  off the list, as it can with the ordinary desktop today.
- A bad program on the PC can tell a viewer about a false door before the viewer
  knows the real one, and show it a false sign-in. The first digits of the key,
  shown on both sides, are against that.
- Someone who takes the disk out of a PC without BitLocker can read the door's
  key and pass for that PC.
- On a PC whose administrator's prompts are switched off, any program of an
  administrator already gets all rights unasked, and can add itself to the list.
  The service can't mend that.
- A mistake in the helper is a mistake with all rights. So it is small, has no
  network, reads no message above a small limit, and loads libraries only from
  Windows' own folder.

## The other ways

- **Move all of farhand's network part into a service.** It is reachable as
  early as the door. But the key, the paired devices and the settings move to
  another account, the windows, the clipboard, the sound and the files talk to
  it over a pipe, and the ordinary picture, which is the fast one, takes a
  detour. Every pairing has to survive that move.
- **Only a helper, and viewers that sign each key.** The least to build, and the
  first draft of this design. It needs a farhand that runs, so nothing answers
  before someone has signed in.

**What would change the choice:** if clipboard or files are ever needed before
the sign-in, or if two connections to one PC turn out to be trouble. Then it is
the first of these.

## Where it goes in the code

| Part | Change |
| --- | --- |
| `proto` | the door's key in `Reach`, `PROTOCOL` |
| `core` | a node that only hosts and never pairs; a device let in by an administrator; the door kept with its PC |
| `windows` | follow the desktop in front, copy it, press there |
| `door`, new | the door's program: `core`, `media` and a backend that asks the helper. No Slint |
| `service`, new | the service, the helper, the list's program, the pipe. No Slint, FFmpeg or iroh |
| `desktop` and Android | the switch, two connections behind one window |
| `scripts/windows.ps1` | `-Service` and its removal, as administrator, with the firewall's rule |

The programs and the door's FFmpeg go to Program Files, because the person's own
folder can be written by any program of theirs.

## Steps

1. **A trial, thrown away after,** in `phase0/windows-service`: written, not run.
   One small program, installed by hand as
   administrator on a real PC, that writes what it finds to a file. It answers
   what the design rests on:
   - Does copying the sign-in and the lock screen work, as plain pixels?
   - Do keys and clicks arrive there, on the clock page and at the PIN?
   - Does a sign show above it, and does the stop key arrive?
   - After a restart, and after the plug was pulled: how long until a service can
     send and receive, by cable and by Wi-Fi?
   - Can a service account encode on the processor in session 0?
2. A node that only hosts and never pairs, in `core`, tested against the fake
   device: a stranger, a paired device that isn't listed, a try to pair, a
   listed device that is taken off while it is connected.
3. The door, the service and the helper, for the sign-in and the lock screen.
   The door is added to a viewer as a second device by hand, so that it can be
   used and tested before step 4.
4. One PC in the viewer: the key in `Reach`, and the change between the two.
5. Administrator's prompts, and windows that run as administrator.
6. Ctrl+Alt+Del, with its switch.

A review of the door and the helper by someone who didn't write them comes
before step 5.

## For the owner to decide

What is in bold is what will be built if nothing else is said. That the PC is to
be reachable before anyone has signed in was decided on December 25, 2026.

1. The right for a device: **off until it is given at the PC**, or on with the
   others.
2. Ctrl+Alt+Del: **a switch that is off**, or part of the service.

[DuplicateOutput]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutput1-duplicateoutput
[interactive services]: https://learn.microsoft.com/en-us/windows/win32/services/interactive-services
[SendInput]: https://learn.microsoft.com/en-us/archive/blogs/alejacma/sendinput-doesnt-work-but-it-doesnt-return-an-error
[SetThreadDesktop]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddesktop
[SendSAS]: https://learn.microsoft.com/en-us/windows/win32/api/sas/nf-sas-sendsas
