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

## Phases

0. Prove it: tests on real devices, in `phase0/`.
1. PC from phone.
2. Phone from PC.
3. Every direction, sound, pictures in the clipboard, folders and resume.
4. Anywhere, any time: relay, start at boot, Windows lock screen and admin
   prompts, wake on LAN.
