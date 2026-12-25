# The Windows service: a design

Issue 45. **Nothing here is built.** It waits for the owner's yes and for the
trial in step 1. What is marked *to try* isn't known yet.

## What it is for

A paired device should be able to use a Windows PC while that PC

1. shows its lock screen, also after it woke up,
2. asks for an administrator's yes,
3. has a window in front that runs as administrator,
4. has just been restarted from a viewer.

Today the viewer gets no picture and no input in 1 and 2, and no input in 3.

Left out: a PC on which nobody has signed in, such as after a power cut (see
"The other way"), Remote Desktop sessions, sound and clipboard on the lock
screen.

## What Windows asks for

- Only a program that runs as LocalSystem can copy the secure desktop, where
  the lock screen and the prompts are ([DuplicateOutput]).
- Services live in session 0 and can't reach a person's screen. They start a
  program in that person's session instead ([interactive services]).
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
its memory. So **the service must not trust farhand itself.** If it did, every
bad program on the PC could give itself administrator's rights through it.
Checking which program calls, by its path or its signature, doesn't help: the
bad code would sit inside the right program.

## The design

The network, pairing, the encoders and the windows stay where they are, without
special rights. A small second program, `farhand-service.exe`, gets three jobs:
copy the secure desktop, press keys and the mouse there, and check who asks.

```
viewer                  the PC, as the person        the PC, as LocalSystem
------                  ---------------------        ----------------------
signs each event  --->  farhand passes it on   --->  helper checks and presses
shows the picture <---  farhand encodes it     <---  helper copies the screen
```

**Two processes, one file.** The service waits in session 0 and does nothing but
start the helper in the session at the PC's own screen, and again when that
session changes. The helper runs as LocalSystem in that session.

**Every event is signed by the viewer.** A `DeviceId` is already an Ed25519
public key, and the viewer has the private one.

1. The secure desktop comes up. The helper makes 32 random bytes, good for this
   one time, and farhand passes them to the viewer.
2. The viewer signs each event together with a fixed text that names this use,
   the PC's `DeviceId`, those bytes and a number that only rises.
3. The helper presses only what a device on its own list signed, for this PC,
   for these bytes, with a higher number than the last.

The PC's `DeviceId` is in it so that a PC which someone took over can't pass a
viewer's presses on to another PC. The viewer signs only for the PC that it is
connected to. This changes the wire, so `PROTOCOL` goes up.

**The helper keeps its own list** of the devices that may do this, in a place
only administrators can write. A switch on the device's page, "Lock screen and
administrator prompts", starts `farhand-service.exe allow <id>`, and Windows
asks for an administrator's yes. It is **off for every device at first**, unlike
the other rights. Taking it away also works at once: farhand stops passing
anything on, and the entry goes with the next administrator's yes.
While any device controls the PC, and for 3 seconds after, farhand doesn't offer
the switch, as `core/src/guard.rs` does for pairing. The helper refuses it too
while a listed device has its hands on the secure desktop.

**The picture** goes to farhand as plain pixels in shared memory, and the
encoders that are there take them as `Pixels::Cpu`. So FFmpeg and the graphics
driver's encoder never run as LocalSystem. The lock screen hardly moves, so 10
pictures a second are enough. The helper copies nothing while the ordinary
desktop is in front, and nothing before a listed device has signed an opening.

**The person at the PC** sees a sign there too, drawn by the helper, with who is
controlling. The stop key works there as well. If the sign can't be shown above
the lock screen (*to try*), then there is no control there: the rule in
`AGENTS.md` has no exception.

**The pipe.** The service makes it when Windows starts, for the local machine
only. The helper takes calls only from the session it is in. farhand checks that
the pipe belongs to LocalSystem, as `desktop/src/sys/owner.rs` does for its own.
Every message has a limit that is checked first, and one viewer is served at a
time. When the pipe closes or the desktop changes, held keys are let go of.

**Ctrl+Alt+Del** is a switch of its own when installing, and off by default. It
changes a rule of the whole PC and lets every service there do it. Most lock
screens don't need it. Removing farhand puts the old value back.

**A restart from a viewer** needs no service. Windows can sign the last person
in again and lock the PC ([ARSO]). It does so after an ordinary restart on a PC
that no company manages, unless that is switched off, and by default only with
BitLocker on. For the rest there is a flag, `EWX_ARSO`. farhand then starts at
login as always, behind the lock screen (*to try*).

## What stays possible

- A bad program on the PC can see what the helper sends while a listed viewer
  looks at the secure desktop. Windows shows passwords there as dots.
- It can show the viewer a false picture and hope that they press where the real
  "Yes" is. It can't press by itself.
- A listed device that is stolen and unlocked can do all this until it is taken
  off the list, as it can with the ordinary desktop today.
- A mistake in the helper is a mistake with all rights. So it is small, has no
  network, reads no message above a small limit, and loads libraries only from
  Windows' own folder.
- On a PC whose administrator's prompts are switched off, any program of an
  administrator already gets all rights unasked, and can add itself to the list.
  The service can't mend that.

## The other way

The whole network part could move out of the person's session, into the service,
under an account with few rights. That would close the second point above and
make the PC reachable before anyone signs in, also after a power cut.

It costs far more: the private key, the paired devices and the settings move to
another account, and the windows, the clipboard and the files talk to it over a
pipe. **What would change the choice:** if the PC has to be reachable after a
power cut. Then build this one, and not both.

## Where it goes in the code

| Part | Change |
| --- | --- |
| `proto` | the opening and the signed event, `PROTOCOL` |
| `core` | the viewer signs, the host passes on; Android gets it from here |
| `platform` | one method of `HostBackend`, whose default is "not here" |
| `windows` | follow the desktop in front, copy it, press there |
| `service`, new | the program: service, helper, list, pipe. No Slint, FFmpeg or iroh |
| `desktop` | the switch, and the change between the two sources of pictures |
| `scripts/windows.ps1` | `-Service` and its removal, as administrator |

The program goes to Program Files, because the person's own folder can be
written by any program of theirs. Checking signatures takes `ed25519-dalek`,
which iroh already brings.

## Steps

1. **A trial, thrown away after.** One small program, started by hand as
   administrator on a real PC. It answers what the design rests on:
   - Does copying the lock screen work, as plain pixels, and for how long after
     the screen was locked?
   - Do keys and clicks arrive there, on the clock page and at the PIN?
   - Does a sign show above it, and does the stop key arrive?
   - Does farhand stay connected while the PC is locked?
   - After a restart with `EWX_ARSO`, does farhand start behind the lock screen?
2. `EWX_ARSO` in `windows/src/power.rs`, if the trial says yes. It is useful
   without the rest.
3. The signed events in `proto` and `core`, tested against the fake device: a
   wrong key, another PC's id, old random bytes, a number used twice.
4. The service and the helper, for the lock screen only.
5. Administrator's prompts, and windows that run as administrator.
6. Ctrl+Alt+Del, with its switch.

A review of the helper by someone who didn't write it comes before step 5.

## For the owner to decide

What is in bold is what will be built if nothing else is said.

1. After a power cut: **not reachable until someone signs in**, or the other way.
2. The right for a device: **off until it is given at the PC**, or on with the
   others.
3. Ctrl+Alt+Del: **a switch that is off**, or part of the service.

[DuplicateOutput]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutput1-duplicateoutput
[interactive services]: https://learn.microsoft.com/en-us/windows/win32/services/interactive-services
[SendInput]: https://learn.microsoft.com/en-us/archive/blogs/alejacma/sendinput-doesnt-work-but-it-doesnt-return-an-error
[SetThreadDesktop]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddesktop
[SendSAS]: https://learn.microsoft.com/en-us/windows/win32/api/sas/nf-sas-sendsas
[ARSO]: https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/manage/component-updates/winlogon-automatic-restart-sign-on--arso-
